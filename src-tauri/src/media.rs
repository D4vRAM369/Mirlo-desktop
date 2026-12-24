//! Servidor de vídeos y audios para el <video>/<audio> de la interfaz, solo para este equipo.
//!
//! Por qué existe: en Linux, WebKitGTK reproduce con GStreamer, que no sabe leer el protocolo `asset:`
//! de Tauri. Antes Mirlo leía el vídeo ENTERO y lo pasaba como `blob:` (2,6 GB de vídeo = 2,6 GB de RAM).
//! Ahora el reproductor pide trozos por HTTP («dame los bytes 1.000.000–2.000.000», cabecera `Range`)
//! y solo se lee del disco lo que se va a ver. Saltar al minuto 90 es inmediato.
//!
//! Seguridad:
//! - Escucha solo en 127.0.0.1 (otro equipo de la red no llega) y en un puerto que elige el sistema.
//! - No entiende rutas: solo sirve archivos que `register` apuntó antes, por una clave al azar de
//!   128 bits. `register` lo llama `media_url` tras comprobar el archivo en la BD y dentro de la bóveda.
//! - Sin internet: es el mismo equipo hablando consigo mismo.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Server {
    port: u16,
    // ponytail: las claves no caducan; son unos bytes por vídeo abierto y se borran al cerrar Mirlo
    files: Arc<Mutex<HashMap<String, PathBuf>>>,
}

impl Server {
    pub fn start() -> std::io::Result<Server> {
        let listener = TcpListener::bind("127.0.0.1:0")?; // puerto 0: el sistema da uno libre
        let server = Server { port: listener.local_addr()?.port(), files: Arc::default() };
        let files = server.files.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let files = files.clone();
                // un hilo por conexión: el reproductor abre pocas y cada una se cierra al responder
                std::thread::spawn(move || {
                    let _ = serve(stream, &files);
                });
            }
        });
        Ok(server)
    }

    /// Apunta un archivo ya validado y devuelve su URL. El mismo archivo da siempre la misma URL,
    /// para que el navegador aproveche lo que ya tenga en caché.
    pub fn register(&self, file: PathBuf) -> String {
        let mut files = self.files.lock().unwrap_or_else(|e| e.into_inner());
        let key = match files.iter().find(|(_, f)| **f == file) {
            Some((key, _)) => key.clone(),
            None => {
                // RandomState se siembra con el azar del sistema; dos valores = 128 bits imposibles de adivinar
                let key = format!("{:016x}{:016x}", RandomState::new().build_hasher().finish(), RandomState::new().build_hasher().finish());
                files.insert(key.clone(), file.clone());
                key
            }
        };
        let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("mp4");
        format!("http://127.0.0.1:{}/{key}.{ext}", self.port)
    }
}

fn serve(stream: TcpStream, files: &Mutex<HashMap<String, PathBuf>>) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    // «GET /clave.mp4 HTTP/1.1»
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut range = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            if name.trim().eq_ignore_ascii_case("range") {
                range = Some(value.trim().to_string());
            }
        }
    }
    let mut out = stream;
    let key = target.trim_start_matches('/').split('.').next().unwrap_or("");
    let file = files.lock().unwrap_or_else(|e| e.into_inner()).get(key).cloned();
    let (Some(file), "GET" | "HEAD") = (file, method) else {
        return out.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
    };
    let mut f = std::fs::File::open(&file)?;
    let size = f.metadata()?.len();
    let kind = if file.extension().is_some_and(|e| e == "m4a") { "audio/mp4" } else { "video/mp4" };
    let (status, start, end) = match range.as_deref().map(|r| parse_range(r, size)) {
        None => ("200 OK", 0, size.saturating_sub(1)),
        Some(Some((start, end))) => ("206 Partial Content", start, end),
        Some(None) => {
            let head = format!("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{size}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
            return out.write_all(head.as_bytes());
        }
    };
    let len = if size == 0 { 0 } else { end - start + 1 };
    let mut head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {len}\r\nAccept-Ranges: bytes\r\nCache-Control: no-store\r\nConnection: close\r\n");
    if status.starts_with("206") {
        head += &format!("Content-Range: bytes {start}-{end}/{size}\r\n");
    }
    out.write_all(head.as_bytes())?;
    out.write_all(b"\r\n")?;
    if method == "GET" {
        f.seek(SeekFrom::Start(start))?;
        // el reproductor suele cortar la conexión a mitad al saltar: ese error no importa
        std::io::copy(&mut f.take(len), &mut out)?;
    }
    Ok(())
}

/// `bytes=100-199`, `bytes=100-` o `bytes=-50` (los últimos 50) → (inicio, fin) incluidos.
/// None si no cabe en el archivo. Varios rangos a la vez («0-1,5-9») no se aceptan: ningún reproductor los pide.
fn parse_range(header: &str, size: u64) -> Option<(u64, u64)> {
    let (start, end) = header.strip_prefix("bytes=")?.split_once('-')?;
    let (start, end) = match (start.trim(), end.trim()) {
        ("", suffix) => {
            let n: u64 = suffix.parse().ok()?;
            (size.checked_sub(n.min(size))?, size.checked_sub(1)?)
        }
        (start, "") => (start.parse().ok()?, size.checked_sub(1)?),
        (start, end) => (start.parse().ok()?, end.parse::<u64>().ok()?.min(size.checked_sub(1)?)),
    };
    (start <= end && end < size && size > 0).then_some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn range_header_is_read_like_a_browser_sends_it() {
        assert_eq!(parse_range("bytes=0-", 1000), Some((0, 999)));
        assert_eq!(parse_range("bytes=100-199", 1000), Some((100, 199)));
        assert_eq!(parse_range("bytes=900-5000", 1000), Some((900, 999)), "el fin se recorta al tamaño");
        assert_eq!(parse_range("bytes=-50", 1000), Some((950, 999)), "los últimos 50");
        assert_eq!(parse_range("bytes=1000-", 1000), None, "empieza fuera del archivo");
        assert_eq!(parse_range("bytes=5-1", 1000), None);
        assert_eq!(parse_range("bytes=0-", 0), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
    }

    fn get(port: u16, path: &str, range: Option<&str>) -> (String, Vec<u8>) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let range = range.map(|r| format!("Range: {r}\r\n")).unwrap_or_default();
        write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n{range}\r\n").unwrap();
        let mut all = Vec::new();
        s.read_to_end(&mut all).unwrap();
        let split = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        (String::from_utf8_lossy(&all[..split]).into(), all[split + 4..].to_vec())
    }

    #[test]
    fn serves_only_registered_files_and_only_the_part_asked_for() {
        let dir = std::env::temp_dir().join(format!("mirlo-media-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("01.mp4");
        std::fs::write(&file, (0..=255u8).collect::<Vec<_>>()).unwrap();
        let server = Server::start().unwrap();
        let url = server.register(file.clone());
        assert_eq!(url, server.register(file), "mismo archivo, misma URL");
        let path = url.split_once(&format!(":{}", server.port)).unwrap().1;

        let (head, body) = get(server.port, path, Some("bytes=10-19"));
        assert!(head.starts_with("HTTP/1.1 206") && head.contains("Content-Range: bytes 10-19/256"), "{head}");
        assert_eq!(body, (10..20u8).collect::<Vec<_>>(), "solo el trozo pedido");

        let (head, body) = get(server.port, path, None);
        assert!(head.starts_with("HTTP/1.1 200") && head.contains("Accept-Ranges: bytes"));
        assert_eq!(body.len(), 256);

        assert!(get(server.port, path, Some("bytes=300-")).0.starts_with("HTTP/1.1 416"));
        assert!(get(server.port, "/0000000000000000.mp4", None).0.starts_with("HTTP/1.1 404"), "clave inventada");
        assert!(get(server.port, "/../../etc/passwd", None).0.starts_with("HTTP/1.1 404"), "las rutas no significan nada");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
