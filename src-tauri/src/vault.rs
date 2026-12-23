//! Fase 2: guardar un post en disco.
//! `<raíz>/<usuario>/<YYYY-MM-DD>_<id>/` con post.json, post.md, media/ y attachments/.
//! Todo archivo se escribe como `.part` y se renombra al terminar: un archivo con su nombre final
//! siempre está completo, aunque se corte la luz a mitad de descarga.

use crate::article::{self, ArticleBlock, ArticleSpan, ArticleView};
use crate::error::{fail, fail_with};
use crate::organize::UserData;
use crate::parser::{self, MediaKind, Post};
use crate::shrink;
use crate::sources::{self, Extracted};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Tamaño máximo de un documento enlazado. ponytail: constante; pasa a ajustes en la fase 3.
pub const MAX_DOC_BYTES: u64 = 50 * 1024 * 1024;
/// Tope por vídeo. Uno de horas en 1080p pasa de 2 GB: se baja otra calidad de las que da X.
pub const MAX_VIDEO_BYTES: u64 = 800 * 1024 * 1024;
const MEDIA_HOSTS: [&str; 2] = ["pbs.twimg.com", "video.twimg.com"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedFile {
    /// Relativa a la carpeta del post, con `/`
    pub path: String,
    pub url: String,
    /// "ok" | "error" | "skipped" (documento demasiado grande) | "deleted" (vídeo que la persona borró)
    pub status: String,
    pub size: u64,
    pub sha256: String,
    pub error: Option<String>,
    /// Texto alternativo que puso el autor en X (solo fotos)
    pub alt: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Saved {
    pub dir: PathBuf,
    /// "ok" | "partial": parcial si falta texto o falló algún archivo (se puede reintentar)
    pub status: String,
    pub source: String,
    pub post: Post,
    pub files: Vec<SavedFile>,
}

#[derive(Debug, PartialEq)]
struct Fetched {
    size: u64,
    sha256: String,
    /// Extensión deducida del Content-Type (solo documentos)
    ext: Option<&'static str>,
}

#[derive(Debug, PartialEq)]
enum Fetch {
    Done(Fetched),
    /// None: el enlace no es un documento (una web), se ignora. Some: documento omitido con motivo.
    Skipped(Option<String>),
    Failed(String),
}

/// Preferencias de vídeo que elige la persona (se guardan en la interfaz y llegan con cada guardado).
#[derive(Debug, Default, Clone, Deserialize)]
pub struct VideoPrefs {
    /// Lado corto máximo en píxeles (720 = "720p", también para vídeos verticales). None = la mejor.
    pub max_side: Option<u32>,
    /// Vídeos de más de estos segundos se guardan solo con su audio (.m4a). None = siempre el vídeo.
    pub audio_over_s: Option<u64>,
    /// Ruta de un vídeo borrado a mano que hay que volver a bajar ("media/01.mp4"). Los demás borrados se respetan.
    #[serde(default)]
    pub restore: Option<String>,
}

/// `lang`: idioma de la app al guardar ("es" | "en"); solo afecta a los títulos de post.md.
pub async fn save(root: &Path, ex: Extracted, max_doc: u64, lang: &str, prefs: &VideoPrefs) -> Result<Saved, String> {
    let dir = post_dir(root, &ex.post);
    std::fs::create_dir_all(dir.join("media")).map_err(|e| fail_with("disk_write", format!("{}: {e}", dir.display())))?;
    let client = client()?;
    let mut files = Vec::new();
    let previous: Vec<SavedFile> = read_json(&dir).ok()
        .and_then(|mut json| serde_json::from_value(json["files"].take()).ok())
        .unwrap_or_default();

    // Medios del post y del citado (q01.jpg…). Vídeo que falla por HTTP → yt-dlp.
    let posts = std::iter::once(("", &ex.post)).chain(ex.post.quoted.as_deref().map(|q| ("q", q)));
    for (prefix, p) in posts {
        let mut video_n = 0;
        for (i, m) in p.media.iter().enumerate() {
            let mut rel = media_path(prefix, i + 1, m.kind, &m.url);
            let dest = dir.join(&rel);
            let cached = previous.iter().find(|file| file.path == rel);
            if m.kind != MediaKind::Photo {
                video_n += 1; // yt-dlp cuenta los vídeos del post, también los que ya son audio
                // borrado a mano: sigue borrado aunque se reintente el post, salvo que se pida recuperarlo
                let gone = previous.iter().find(|f| f.status == "deleted" && (f.path == rel || f.path == audio_rel(&rel)));
                if let Some(gone) = gone.filter(|g| prefs.restore.as_deref() != Some(g.path.as_str())) {
                    files.push(gone.clone());
                    continue;
                }
                // ya se pasó a solo audio (al guardar o a mano): un reintento no vuelve a bajar el vídeo
                if let Some(audio) = kept_audio(&dir, &rel, &previous) {
                    files.push(SavedFile { alt: m.alt_text.clone(), ..audio });
                    continue;
                }
            }
            let (url, mut got) = if m.kind == MediaKind::Photo {
                (m.url.as_str(), get_media(&client, &m.url, &dest, u64::MAX, cached).await)
            } else {
                let urls: Vec<&str> = std::iter::once(&m.url).chain(&m.smaller).map(String::as_str).filter(|u| is_media_url(u)).collect();
                let urls = within_cap(urls, prefs.max_side);
                match get_video(&client, &urls, &dest, MAX_VIDEO_BYTES, cached).await {
                    ("", got) => (m.url.as_str(), got),
                    found => found,
                }
            };
            if m.kind != MediaKind::Photo && matches!(got, Fetch::Failed(_)) {
                got = ytdlp_download(&p.url, video_n, &dest, prefs.max_side).await;
            }
            let long = matches!((prefs.audio_over_s, m.duration_ms), (Some(limit), Some(ms)) if ms / 1000 > limit);
            if m.kind == MediaKind::Video && long && matches!(got, Fetch::Done(_)) {
                let video = dest.clone();
                // si ffmpeg falta o falla, se queda el vídeo: mejor ocupar más que perderlo
                if let Ok(Ok(audio)) = tauri::async_runtime::spawn_blocking(move || shrink::to_audio(&video)).await {
                    got = hash_file(&audio);
                    rel = audio_rel(&rel);
                    // post.json se escribe al final de save() con la lista nueva: el vídeo ya sobra
                    let _ = std::fs::remove_file(&dest);
                }
            }
            files.extend(record(rel, url, got).map(|f| SavedFile { alt: m.alt_text.clone(), ..f }));
        }
    }

    // Documentos enlazados: decide el Content-Type, no la URL (el PDF de la NTSB acaba en "/pdf").
    for (i, link) in ex.post.links.iter().enumerate() {
        let url = &link.expanded_url;
        if !reqwest::Url::parse(url).is_ok_and(|u| is_public_url(&u)) {
            continue; // enlaces a la red local o raros: ni se tocan
        }
        let part = dir.join(format!("attachments/.{:02}.part", i + 1));
        let got = fetch_to(&client, url, &part, max_doc, true).await;
        let rel = match &got {
            Fetch::Done(f) => {
                let rel = format!("attachments/{}", attachment_name(i + 1, url, f.ext.unwrap_or("bin")));
                if let Err(e) = std::fs::rename(&part, dir.join(&rel)) {
                    files.extend(record(rel, url, Fetch::Failed(fail_with("disk_write", e))));
                    continue;
                }
                rel
            }
            _ => format!("attachments/{}", attachment_name(i + 1, url, "bin")),
        };
        files.extend(record(rel, url, got));
    }

    let status = if ex.partial || files.iter().any(|f| f.status == "error") { "partial" } else { "ok" };
    let raw: serde_json::Value = serde_json::from_str(&ex.raw_json).unwrap_or(serde_json::Value::Null);
    // lo que añadió la persona (colección, etiquetas…) es suyo, no de X: un re-guardado lo conserva
    let user = read_json(&dir).ok().and_then(|mut j| j.get_mut("user").map(serde_json::Value::take));
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut json = serde_json::json!({
        "mirlo": 1,
        "saved_at": parser::iso_from_unix(now as i64),
        "source": ex.source,
        "status": status,
        "post": &ex.post,
        "files": &files,
        "raw": raw,
        "user": user.unwrap_or_else(|| serde_json::json!(UserData::default())),
    });
    let pretty = serde_json::to_string_pretty(&json).map_err(|e| fail_with("internal", e))?;
    write_atomic(&dir.join("post.json"), pretty.as_bytes())?;
    let article = if ex.source == "fxtwitter-article" {
        article::parse(json["raw"].take(), &ex.post.id).ok().flatten().map(|(_, _, view)| view)
    } else {
        None
    };
    let markdown = match article {
        Some(article) => render_article_markdown(&ex.post, &article, &files, lang),
        None => render_markdown(&ex.post, &files, lang),
    };
    write_atomic(&dir.join("post.md"), markdown.as_bytes())?;

    Ok(Saved { dir, status: status.into(), source: ex.source.into(), post: ex.post, files })
}

fn audio_rel(video_rel: &str) -> String {
    format!("{}.m4a", video_rel.trim_end_matches(".mp4"))
}

/// El audio que sustituyó a este vídeo, si sigue en disco tal como se apuntó.
fn kept_audio(dir: &Path, video_rel: &str, previous: &[SavedFile]) -> Option<SavedFile> {
    let rel = audio_rel(video_rel);
    let prev = previous.iter().find(|f| f.path == rel && f.status == "ok")?;
    match hash_file(&dir.join(&rel)) {
        Fetch::Done(f) if f.sha256 == prev.sha256 => Some(prev.clone()),
        _ => None,
    }
}

/// Un archivo del post cambió en disco (pasó a audio o se recomprimió): post.json apunta la ruta,
/// tamaño y SHA-256 nuevos, y post.md enlaza al archivo nuevo. `old` y `new` pueden ser la misma ruta.
/// Devuelve el tamaño y el SHA-256 nuevos, para apuntarlos también en la BD.
pub fn replace_file(dir: &Path, old: &str, new: &str) -> Result<(u64, String), String> {
    let Fetch::Done(f) = hash_file(&dir.join(new)) else { return Err(fail_with("read_file", new)) };
    let mut json = read_json(dir)?;
    for file in json["files"].as_array_mut().into_iter().flatten().filter(|file| file["path"] == old) {
        file["path"] = new.into();
        file["size"] = f.size.into();
        file["sha256"] = f.sha256.clone().into();
    }
    let pretty = serde_json::to_string_pretty(&json).map_err(|e| fail_with("internal", e))?;
    write_atomic(&dir.join("post.json"), pretty.as_bytes())?;
    if old != new {
        if let Ok(md) = std::fs::read_to_string(dir.join("post.md")) {
            write_atomic(&dir.join("post.md"), md.replace(old, new).as_bytes())?;
        }
    }
    Ok((f.size, f.sha256))
}

/// La persona borró un vídeo: fuera del disco y apuntado como "deleted" (con su URL, para recuperarlo).
pub fn delete_file(dir: &Path, rel: &str) -> Result<(), String> {
    let mut json = read_json(dir)?;
    let entry = json["files"].as_array_mut().into_iter().flatten().find(|f| f["path"] == rel && f["status"] == "ok");
    let Some(entry) = entry else { return Err(fail("unknown_file")) };
    entry["status"] = "deleted".into();
    entry["size"] = 0.into();
    entry["sha256"] = "".into();
    let pretty = serde_json::to_string_pretty(&json).map_err(|e| fail_with("internal", e))?;
    write_atomic(&dir.join("post.json"), pretty.as_bytes())?;
    // primero post.json y después el archivo: si se corta en medio, queda apuntado como borrado y Recuperar lo arregla
    match std::fs::remove_file(dir.join(rel)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(fail_with("disk_write", e)),
        _ => Ok(()),
    }
}

/// Cambia solo el bloque "user" de post.json. Atómico: o queda el archivo viejo entero o el nuevo.
pub fn write_user(dir: &Path, user: &UserData) -> Result<(), String> {
    let mut json = read_json(dir)?;
    json["user"] = serde_json::json!(user);
    let pretty = serde_json::to_string_pretty(&json).map_err(|e| fail_with("internal", e))?;
    write_atomic(&dir.join("post.json"), pretty.as_bytes())
}

/// Un post ya guardado, leído de su post.json. Importar crea las filas desde aquí y no desde el
/// mirlo.db del export: la verdad está en disco.
pub fn load(dir: &Path) -> Result<Saved, String> {
    #[derive(Deserialize)]
    struct OnDisk {
        status: String,
        source: String,
        post: Post,
        files: Vec<SavedFile>,
    }
    let d: OnDisk = serde_json::from_value(read_json(dir)?).map_err(|e| fail_with("read_file", format!("{}: {e}", dir.display())))?;
    Ok(Saved { dir: dir.to_path_buf(), status: d.status, source: d.source, post: d.post, files: d.files })
}

fn read_json(dir: &Path) -> Result<serde_json::Value, String> {
    let path = dir.join("post.json");
    let bytes = std::fs::read(&path).map_err(|e| fail_with("read_file", format!("{}: {e}", path.display())))?;
    serde_json::from_slice(&bytes).map_err(|e| fail_with("read_file", format!("{}: {e}", path.display())))
}

/// Las primeras copias del artículo ya guardaban la respuesta completa de la fuente.
pub fn saved_article(dir: &Path, id: &str) -> Option<ArticleView> {
    let mut json = read_json(dir).ok()?;
    let raw = json.get_mut("raw")?.take();
    article::parse(raw, id).ok().flatten().map(|(_, _, view)| view)
}

/// `<raíz>/<usuario>/<YYYY-MM-DD>_<id>`. El usuario se limpia: nunca puede salir de la raíz.
fn post_dir(root: &Path, post: &Post) -> PathBuf {
    let handle = safe_name(&post.author.handle);
    let date = post
        .created_at
        .as_deref()
        .and_then(|d| d.get(..10))
        .filter(|d| d.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
        .unwrap_or("sin-fecha");
    let id: String = post.id.chars().filter(char::is_ascii_digit).collect();
    root.join(if handle.is_empty() { "_".into() } else { handle }).join(format!("{date}_{id}"))
}

/// Solo letras, dígitos, `_` y `-`: sin `/`, `..` ni caracteres que Windows prohíbe.
fn safe_name(s: &str) -> String {
    s.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').take(60).collect()
}

fn media_path(prefix: &str, n: usize, kind: MediaKind, url: &str) -> String {
    let ext = match kind {
        MediaKind::Video | MediaKind::Gif => "mp4".to_string(),
        MediaKind::Photo => {
            let path = url.split(['?', '#']).next().unwrap_or("");
            let ext = path.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
            if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif") { ext } else { "jpg".into() }
        }
    };
    format!("media/{prefix}{n:02}.{ext}")
}

fn attachment_name(n: usize, url: &str, ext: &str) -> String {
    let last = url.split(['?', '#']).next().unwrap_or("").trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let stem = last.rsplit_once('.').map_or(last, |(s, _)| s);
    let stem = safe_name(stem);
    if stem.is_empty() { format!("{n:02}.{ext}") } else { format!("{n:02}_{stem}.{ext}") }
}

/// Lista blanca de documentos. Una web (text/html) no es un adjunto.
fn doc_ext(content_type: &str) -> Option<&'static str> {
    let ct = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    Some(match ct.as_str() {
        "application/pdf" => "pdf",
        "application/epub+zip" => "epub",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/vnd.ms-excel" => "xls",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/vnd.ms-powerpoint" => "ppt",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.oasis.opendocument.text" => "odt",
        "text/csv" => "csv",
        _ => return None,
    })
}

fn is_media_url(url: &str) -> bool {
    reqwest::Url::parse(url).is_ok_and(|u| u.scheme() == "https" && MEDIA_HOSTS.contains(&u.host_str().unwrap_or("")))
}

/// Anti-SSRF: un enlace dentro de un post no puede hacernos tocar el router o localhost.
/// ponytail: se resuelve el DNS aquí y otra vez al conectar (rebinding posible); cerrarlo exige
/// conectar a la IP ya comprobada con `ClientBuilder::resolve`.
fn is_public_url(url: &reqwest::Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.socket_addrs(|| None).is_ok_and(|a| !a.is_empty() && a.iter().all(|s| is_public_ip(s.ip())))
}

fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, ..] = v4.octets();
            !(v4.is_private()
                || v4.is_loopback()
                || v4.is_link_local()
                || v4.is_unspecified()
                || v4.is_broadcast()
                || v4.is_documentation()
                || a == 0
                || (a == 100 && (64..128).contains(&b)) // CGNAT
                || a >= 224) // multicast y reservado
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let first = v6.segments()[0];
            !(v6.is_loopback() || v6.is_unspecified() || v6.is_multicast()
                || (first & 0xfe00) == 0xfc00 // fc00::/7 local única
                || (first & 0xffc0) == 0xfe80) // fe80::/10 enlace local
        }
    }
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .user_agent(sources::UA)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(30))
        // cada salto de una redirección pasa el mismo control que el enlace original
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() >= 10 {
                a.error("demasiadas redirecciones")
            } else if is_public_url(a.url()) {
                a.follow()
            } else {
                a.stop()
            }
        }))
        .build()
        .map_err(|e| fail_with("internal", e))
}

async fn get_media(client: &reqwest::Client, url: &str, dest: &Path, max: u64, previous: Option<&SavedFile>) -> Fetch {
    if is_media_url(url) {
        get_file(client, url, dest, max, previous).await
    } else {
        Fetch::Failed(fail("media_host_not_allowed"))
    }
}

/// La mejor calidad que quepa en `max`. `urls` va de mejor a peor (X da cada vídeo en varios MP4)
/// y el `Content-Length` llega antes que el cuerpo: descartar uno grande no cuesta bajarlo.
/// Si ninguno cabe queda "Supera N MB". Devuelve también la URL que se usó.
/// Lado corto de un vídeo de X, leído de su URL (".../avc1/1280x720/abc.mp4" → 720).
fn short_side(url: &str) -> Option<u32> {
    url.split('/').find_map(|seg| {
        let (w, h) = seg.split_once('x')?;
        Some(w.parse::<u32>().ok()?.min(h.parse().ok()?))
    })
}

/// Deja las variantes (de mejor a peor) que no pasan del tope. Si ninguna cabe, la más pequeña.
/// Las que no dicen su tamaño se quedan: mejor bajar algo que nada.
fn within_cap(urls: Vec<&str>, cap: Option<u32>) -> Vec<&str> {
    let Some(cap) = cap else { return urls };
    let fit: Vec<&str> = urls.iter().copied().filter(|u| short_side(u).is_none_or(|s| s <= cap)).collect();
    if fit.is_empty() { urls.last().copied().into_iter().collect() } else { fit }
}

async fn get_video<'a>(client: &reqwest::Client, urls: &[&'a str], dest: &Path, max: u64, previous: Option<&SavedFile>) -> (&'a str, Fetch) {
    if let Some(previous) = previous {
        if let Some(&url) = urls.iter().find(|&&url| url == previous.url) {
            if let Some(file) = cached_media(url, dest, max, Some(previous)) {
                return (url, Fetch::Done(file));
            }
        }
    }
    let mut last = ("", Fetch::Failed(fail("media_host_not_allowed")));
    for &url in urls {
        last = (url, get_file(client, url, dest, max, None).await);
        if !matches!(last.1, Fetch::Skipped(Some(_))) {
            break;
        }
    }
    last
}

/// La posición del medio puede reutilizarse tras una edición. El manifiesto acredita su origen.
fn cached_media(url: &str, dest: &Path, max: u64, previous: Option<&SavedFile>) -> Option<Fetched> {
    let previous = previous.filter(|file| file.url == url && file.status == "ok" && file.size <= max)?;
    match hash_file(dest) {
        Fetch::Done(file) if file.size == previous.size && file.sha256 == previous.sha256 => Some(file),
        _ => None,
    }
}

async fn get_file(client: &reqwest::Client, url: &str, dest: &Path, max: u64, previous: Option<&SavedFile>) -> Fetch {
    if let Some(file) = cached_media(url, dest, max, previous) {
        return Fetch::Done(file);
    }
    let part = part_path(dest);
    match fetch_to(client, url, &part, max, false).await {
        Fetch::Done(f) => match std::fs::rename(&part, dest) {
            Ok(()) => Fetch::Done(f),
            Err(e) => Fetch::Failed(fail_with("disk_write", e)),
        },
        other => other,
    }
}

/// Descarga a `part` con hasta 3 intentos (esperas de 2 s y 4 s). Solo se reintenta lo que
/// puede arreglarse esperando: conexión caída, 429 y 5xx. Un 404 no mejora por insistir.
async fn fetch_to(client: &reqwest::Client, url: &str, part: &Path, max: u64, doc: bool) -> Fetch {
    let mut last = String::new();
    for attempt in 0..3u32 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
        }
        match fetch_once(client, url, part, max, doc).await {
            Ok(done) => return done,
            Err(e) => last = e,
        }
    }
    Fetch::Failed(last)
}

/// Err = vale la pena reintentar
async fn fetch_once(client: &reqwest::Client, url: &str, part: &Path, max: u64, doc: bool) -> Result<Fetch, String> {
    let mut res = client.get(url).send().await.map_err(|e| fail_with("network", e))?;
    let status = res.status();
    if status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS {
        return Err(fail_with("http", status));
    }
    if !status.is_success() {
        return Ok(Fetch::Failed(fail_with("http", status)));
    }
    let ext = if doc {
        let ct = res.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("");
        match doc_ext(ct) {
            Some(e) => Some(e),
            None => return Ok(Fetch::Skipped(None)),
        }
    } else {
        None
    };
    // el detalle es el límite en MB: el frontend lo pone en la frase ("Supera 50 MB")
    let too_big = || Fetch::Skipped(Some(fail_with("too_big", max.div_ceil(1024 * 1024))));
    if res.content_length().is_some_and(|n| n > max) {
        return Ok(too_big());
    }
    let disk = |e: std::io::Error| Fetch::Failed(fail_with("disk_write", e));
    if let Some(parent) = part.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            return Ok(disk(e));
        }
    }
    let mut file = match std::fs::File::create(part) {
        Ok(f) => f,
        Err(e) => return Ok(disk(e)),
    };
    let mut hasher = Sha256::new();
    let mut size = 0u64;
    loop {
        match res.chunk().await {
            Ok(Some(chunk)) => {
                size += chunk.len() as u64;
                if size > max {
                    drop(file);
                    let _ = std::fs::remove_file(part);
                    return Ok(too_big());
                }
                hasher.update(&chunk);
                if let Err(e) = file.write_all(&chunk) {
                    drop(file);
                    let _ = std::fs::remove_file(part);
                    return Ok(disk(e));
                }
            }
            Ok(None) => break,
            Err(e) => {
                drop(file);
                let _ = std::fs::remove_file(part);
                return Err(fail_with("network", e));
            }
        }
    }
    if let Err(e) = file.sync_all() {
        return Ok(disk(e));
    }
    Ok(Fetch::Done(Fetched { size, sha256: format!("{:x}", hasher.finalize()), ext }))
}

/// Respaldo para vídeos: yt-dlp sabe pedirlos aunque el enlace directo caduque o dé 403.
/// `n` es la posición del vídeo entre los vídeos del post (yt-dlp los trata como lista).
async fn ytdlp_download(post_url: &str, n: usize, dest: &Path, max_side: Option<u32>) -> Fetch {
    let tmp = dest.with_extension("ytdlp.mp4");
    // yt-dlp puede dar por completada una descarga si encuentra un temporal de otro intento.
    if let Err(e) = std::fs::remove_file(&tmp) {
        if e.kind() != std::io::ErrorKind::NotFound {
            return Fetch::Failed(fail_with("disk_write", e));
        }
    }
    let (url, out) = (post_url.to_string(), tmp.clone());
    let ran = tauri::async_runtime::spawn_blocking(move || {
        std::process::Command::new(sources::ytdlp_binary())
            // mismo tope que la descarga directa: la mejor calidad que quepa (`<?` deja pasar
            // formatos sin tamaño conocido; a esos los corta --max-filesize)
            .args(["--no-warnings", "--no-part", "--max-filesize", &MAX_VIDEO_BYTES.to_string()])
            .args(["-f", &{
                // ponytail: el tope mira la altura; un vertical sale algo más pequeño de lo pedido
                let cap = max_side.map(|c| format!("[height<=?{c}]")).unwrap_or_default();
                let fits = format!("[filesize<?{MAX_VIDEO_BYTES}][filesize_approx<?{MAX_VIDEO_BYTES}]{cap}");
                format!("best[ext=mp4]{fits}/best{fits}")
            }])
            .args(["--playlist-items", &n.to_string(), "-o"])
            .arg(out.to_string_lossy().replace('%', "%%")) // -o es una plantilla: % literal se escapa
            .arg(&url)
            .output()
    })
    .await;
    let result = match ran {
        Ok(Ok(o)) if o.status.success() && tmp.is_file() => match hash_file(&tmp) {
            Fetch::Done(file) => match std::fs::rename(&tmp, dest) {
                Ok(()) => return Fetch::Done(file),
                Err(e) => Fetch::Failed(fail_with("disk_write", e)),
            },
            failure => failure,
        },
        _ => Fetch::Failed(fail("video_unavailable")),
    };
    let _ = std::fs::remove_file(&tmp);
    result
}

fn hash_file(path: &Path) -> Fetch {
    let mut hasher = Sha256::new();
    match std::fs::File::open(path).and_then(|mut f| std::io::copy(&mut f, &mut hasher)) {
        Ok(size) => Fetch::Done(Fetched { size, sha256: format!("{:x}", hasher.finalize()), ext: None }),
        Err(e) => Fetch::Failed(fail_with("disk_write", e)),
    }
}

pub(crate) fn part_path(dest: &Path) -> PathBuf {
    let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    dest.with_file_name(format!("{name}.part"))
}

pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let part = part_path(path);
    std::fs::write(&part, bytes)
        .and_then(|()| std::fs::rename(&part, path))
        .map_err(|e| fail_with("disk_write", format!("{}: {e}", path.display())))
}

/// Fetch → fila del manifiesto. Un enlace que no es documento no deja fila.
fn record(path: String, url: &str, got: Fetch) -> Option<SavedFile> {
    let (status, size, sha256, error) = match got {
        Fetch::Done(f) => ("ok", f.size, f.sha256, None),
        Fetch::Skipped(None) => return None,
        Fetch::Skipped(Some(why)) => ("skipped", 0, String::new(), Some(why)),
        Fetch::Failed(why) => ("error", 0, String::new(), Some(why)),
    };
    Some(SavedFile { path, url: url.to_string(), status: status.into(), size, sha256, error, alt: None })
}

fn escape_markdown(text: &str) -> String {
    let mut escaped = String::new();
    for ch in text.chars() {
        if matches!(ch, '\\' | '`' | '*' | '_' | '~' | '!' | '[' | ']' | '<' | '>' | '#' | '|') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn markdown_span(span: &ArticleSpan) -> String {
    let plain = span.text.trim();
    if plain.is_empty() {
        return span.text.clone();
    }
    let mut content = escape_markdown(plain);
    for style in &span.styles {
        let marker = match style.as_str() {
            "bold" => "**",
            "italic" => "_",
            "strike" | "strikethrough" => "~~",
            "code" => {
                let delimiter = "`".repeat(plain.split(|ch| ch != '`').map(str::len).max().unwrap_or(0) + 1);
                content = if plain.starts_with('`') || plain.ends_with('`') {
                    format!("{delimiter} {plain} {delimiter}")
                } else {
                    format!("{delimiter}{plain}{delimiter}")
                };
                continue;
            }
            _ => continue,
        };
        content = format!("{marker}{content}{marker}");
    }
    if let Some(url) = span.href.as_deref().and_then(|href| reqwest::Url::parse(href).ok()).filter(|url| matches!(url.scheme(), "https" | "http")) {
        content = format!("[{content}](<{url}>)");
    }
    let left = span.text.len() - span.text.trim_start().len();
    let right = span.text.trim_end().len();
    format!("{}{}{}", &span.text[..left], content, &span.text[right..])
}

fn render_article_markdown(post: &Post, article: &ArticleView, files: &[SavedFile], lang: &str) -> String {
    let [unknown_date, view, missing_image] = if lang == "en" {
        ["Unknown date", "View on X", "Image unavailable offline"]
    } else {
        ["Fecha desconocida", "Ver en X", "Imagen sin descarga local"]
    };
    let image = |url: &str| {
        // El manifiesto identifica la foto por su URL aunque otra descarga anterior haya fallado.
        files.iter().find(|f| f.url == url && f.status == "ok" && f.path.starts_with("media/"))
            .map(|f| format!("![{}]({})", escape_markdown(f.alt.as_deref().unwrap_or_default()), f.path))
            .unwrap_or_else(|| format!("*{missing_image}*"))
    };
    let mut md = format!(
        "# {}\n\n{} (@{}) · {} · [{view}]({})\n\n",
        escape_markdown(&article.title), escape_markdown(&post.author.name), escape_markdown(&post.author.handle),
        post.created_at.as_deref().unwrap_or(unknown_date), post.url,
    );
    if let Some(url) = &article.cover_url {
        md += &image(url);
        md += "\n\n";
    }
    for block in &article.blocks {
        let content = match block {
            ArticleBlock::Text { kind, spans } if kind == "code-block" => {
                let code: String = spans.iter().map(|span| span.text.as_str()).collect();
                let fence = "`".repeat((code.split(|ch| ch != '`').map(str::len).max().unwrap_or(0) + 1).max(3));
                format!("{fence}\n{code}\n{fence}")
            }
            ArticleBlock::Text { kind, spans } => {
                let text: String = spans.iter().map(markdown_span).collect();
                let prefix = match kind.as_str() {
                    "header-one" => "# ",
                    "header-two" => "## ",
                    "header-three" => "### ",
                    "header-four" => "#### ",
                    "header-five" => "##### ",
                    "header-six" => "###### ",
                    "blockquote" => "> ",
                    "unordered-list-item" => "- ",
                    "ordered-list-item" => "1. ",
                    _ => "",
                };
                format!("{prefix}{text}")
            }
            ArticleBlock::Markdown { text } => text.clone(),
            ArticleBlock::Image { url } => image(url),
            ArticleBlock::Divider => "---".into(),
        };
        md += &content;
        md += "\n\n";
    }
    md
}

fn render_markdown(post: &Post, files: &[SavedFile], lang: &str) -> String {
    // post.md es para leerlo fuera de Mirlo: títulos en el idioma de la app al guardar
    let [unknown_date, view, media_h, links_h, docs_h, quoting] = if lang == "en" {
        ["Unknown date", "View on X", "Media", "Links", "Attachments", "Quoting"]
    } else {
        ["Fecha desconocida", "Ver en X", "Medios", "Enlaces", "Adjuntos", "Cita a"]
    };
    let mut md = format!("# {} (@{})\n\n", post.author.name, post.author.handle);
    md += &format!("{} · [{view}]({})\n\n", post.created_at.as_deref().unwrap_or(unknown_date), post.url);
    md += &post.text;
    md += "\n";
    let ok = |prefix: &str| files.iter().filter(move |f| f.status == "ok" && f.path.starts_with(prefix)).collect::<Vec<_>>();
    let posts = std::iter::once(("", post)).chain(post.quoted.as_deref().map(|q| ("q", q)));
    let mut media = posts.flat_map(|(prefix, p)| {
        p.media.iter().enumerate().filter_map(move |(i, m)| {
            // Una descarga puede faltar o usar otra URL. La ruta conserva su posición original.
            let path = media_path(prefix, i + 1, m.kind, &m.url);
            files.iter().find(|f| f.path == path && f.status == "ok").map(|f| (f, m))
        })
    }).peekable();
    if media.peek().is_some() {
        md += &format!("\n## {media_h}\n\n");
        for (f, m) in media {
            let alt = m.alt_text.as_deref().unwrap_or("").replace(['[', ']', '\n'], " ");
            md += &if m.kind == MediaKind::Photo { format!("![{alt}]({})\n", f.path) } else { format!("- [{}]({})\n", f.path, f.path) };
        }
    }
    if !post.links.is_empty() {
        md += &format!("\n## {links_h}\n\n");
        for l in &post.links {
            md += &format!("- <{}>\n", l.expanded_url);
        }
    }
    let docs = ok("attachments/");
    if !docs.is_empty() {
        md += &format!("\n## {docs_h}\n\n");
        for f in docs {
            md += &format!("- [{}]({}) ({} KB)\n", f.path, f.path, f.size.div_ceil(1024));
        }
    }
    if let Some(q) = &post.quoted {
        md += &format!("\n## {quoting} @{}\n\n", q.author.handle);
        for line in q.text.lines() {
            md += &format!("> {line}\n");
        }
        md += &format!(">\n> [{view}]({})\n", q.url);
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::net::TcpListener;

    fn post(json: &str) -> Post {
        let path = format!("{}/../tests/fixtures/{json}.json", env!("CARGO_MANIFEST_DIR"));
        parser::parse_tweet(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    fn tmp(name: &str) -> PathBuf {
        // dentro de target/: ignorado por git y se limpia con `cargo clean`
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Servidor HTTP de usar y tirar: responde cada conexión con la siguiente respuesta de la lista.
    fn serve(responses: Vec<String>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (stream, res) in listener.incoming().zip(responses) {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 4096]);
                stream.write_all(res.as_bytes()).unwrap();
            }
        });
        base
    }

    fn http(status: &str, content_type: &str, body: &str) -> String {
        format!("HTTP/1.1 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
    }

    #[test]
    fn folder_is_user_date_and_id() {
        let p = post("photos_4");
        assert_eq!(post_dir(Path::new("/v"), &p), Path::new("/v/NASA/2026-05-04_2051361508181856362"));
    }

    #[test]
    fn hostile_handle_and_missing_date_stay_inside_root() {
        let mut p = post("text_only");
        p.author.handle = "../../etc".into();
        p.created_at = None;
        assert_eq!(post_dir(Path::new("/v"), &p), Path::new("/v/etc/sin-fecha_20"));
        p.author.handle = "..".into();
        assert_eq!(post_dir(Path::new("/v"), &p), Path::new("/v/_/sin-fecha_20"));
    }

    #[test]
    fn media_names_are_numbered_with_safe_extensions() {
        let p = post("photos_4");
        assert_eq!(media_path("", 1, p.media[0].kind, &p.media[0].url), "media/01.jpg");
        assert_eq!(media_path("q", 2, MediaKind::Gif, "https://video.twimg.com/x.mp4"), "media/q02.mp4");
        assert_eq!(media_path("", 3, MediaKind::Photo, "https://pbs.twimg.com/media/a.exe?name=orig"), "media/03.jpg");
        assert_eq!(media_path("", 4, MediaKind::Photo, "https://pbs.twimg.com/media/a.PNG?name=orig"), "media/04.png");
    }

    #[test]
    fn attachments_are_named_from_url_and_content_type() {
        let ntsb = "https://data.ntsb.gov/carol-repgen/api/Aviation/ReportMain/GenerateNewestReport/202401/pdf";
        assert_eq!(attachment_name(1, ntsb, "pdf"), "01_pdf.pdf");
        assert_eq!(attachment_name(2, "https://a.com/docs/Informe%20final.PDF?x=1", "pdf"), "02_Informe20final.pdf");
        assert_eq!(attachment_name(3, "https://a.com/../../", "pdf"), "03.pdf");
        assert_eq!(doc_ext("application/pdf; charset=binary"), Some("pdf"));
        assert_eq!(doc_ext("text/html; charset=utf-8"), None);
        assert_eq!(doc_ext("application/x-msdownload"), None);
    }

    #[test]
    fn only_twitter_media_hosts_and_public_ips() {
        assert!(is_media_url("https://pbs.twimg.com/media/a.jpg?name=orig"));
        assert!(!is_media_url("https://pbs.twimg.com.evil.com/a.jpg"));
        assert!(!is_media_url("http://pbs.twimg.com/a.jpg"));
        for ip in ["127.0.0.1", "10.0.0.1", "192.168.1.1", "172.16.0.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "::1", "fc00::1", "fe80::1", "::ffff:127.0.0.1"] {
            assert!(!is_public_ip(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["8.8.8.8", "151.101.1.1", "2606:4700::1111"] {
            assert!(is_public_ip(ip.parse().unwrap()), "{ip}");
        }
        assert!(!is_public_url(&"http://localhost:8080/a.pdf".parse().unwrap()));
        assert!(!is_public_url(&"file:///etc/passwd".parse().unwrap()));
    }

    #[test]
    fn download_writes_part_then_renames_with_sha256() {
        let dir = tmp("ok");
        let base = serve(vec![http("200 OK", "image/jpeg", "abc")]);
        let dest = dir.join("media/01.jpg");
        let url = format!("{base}/a.jpg");
        let got = tauri::async_runtime::block_on(get_file(&reqwest::Client::new(), &url, &dest, u64::MAX, None));
        let want = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"; // sha256("abc")
        assert_eq!(got, Fetch::Done(Fetched { size: 3, sha256: want.into(), ext: None }));
        assert_eq!(std::fs::read(&dest).unwrap(), b"abc");
        assert!(!part_path(&dest).exists(), "no queda el .part");
        // reintento: el archivo ya está, no se pide otra vez (el servidor ya no responde)
        let previous = record("media/01.jpg".into(), &url, got).unwrap();
        let again = tauri::async_runtime::block_on(get_file(&reqwest::Client::new(), &url, &dest, u64::MAX, Some(&previous)));
        assert!(matches!(again, Fetch::Done(f) if f.sha256 == want));
    }

    #[test]
    fn changed_media_url_never_reuses_previous_bytes() {
        let dest = tmp("changed-media").join("media/01.jpg");
        let client = reqwest::Client::new();
        let base = serve(vec![
            http("200 OK", "image/jpeg", "foto anterior"),
            http("404 Not Found", "text/plain", ""),
            http("200 OK", "image/jpeg", "foto editada"),
        ]);
        let old_url = format!("{base}/old.jpg");
        let new_url = format!("{base}/new.jpg");
        let downloaded = tauri::async_runtime::block_on(get_file(&client, &old_url, &dest, u64::MAX, None));
        let previous = record("media/01.jpg".into(), &old_url, downloaded).unwrap();
        assert_eq!(previous.status, "ok");

        let retry = |url: &str| tauri::async_runtime::block_on(get_file(&client, url, &dest, u64::MAX, Some(&previous)));
        assert!(matches!(retry(&old_url), Fetch::Done(file) if file.sha256 == previous.sha256));
        assert!(matches!(retry(&new_url), Fetch::Failed(error) if error == "http: 404 Not Found"));
        assert_eq!(std::fs::read(&dest).unwrap(), b"foto anterior");
        assert!(matches!(retry(&new_url), Fetch::Done(file) if file.sha256 != previous.sha256));
        assert_eq!(std::fs::read(&dest).unwrap(), b"foto editada");
    }

    #[test]
    fn a_deleted_video_stays_deleted_when_the_post_is_saved_again() {
        let root = tmp("deleted");
        let raw = std::fs::read_to_string(format!("{}/../tests/fixtures/video.json", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let mut post = parser::parse_tweet(&raw).unwrap();
        // si save() intentase bajarlo, fallaría: no es un host de X (y no se llama a yt-dlp porque ni se intenta)
        post.media.truncate(1);
        post.media[0].url = "https://example.invalid/v.mp4".into();
        post.media[0].smaller.clear();
        let dir = post_dir(&root, &post);
        std::fs::create_dir_all(&dir).unwrap();
        let gone = SavedFile { path: "media/01.mp4".into(), url: "https://video.twimg.com/v.mp4".into(), status: "deleted".into(),
            size: 0, sha256: String::new(), error: None, alt: None };
        std::fs::write(dir.join("post.json"), serde_json::to_vec(&serde_json::json!({"files": [&gone]})).unwrap()).unwrap();

        let ex = Extracted { post, source: "syndication", partial: false, raw_json: "{}".into() };
        let saved = tauri::async_runtime::block_on(save(&root, ex, MAX_DOC_BYTES, "es", &VideoPrefs::default())).unwrap();
        assert_eq!(saved.status, "ok", "borrar a propósito no deja el post como parcial");
        assert_eq!((saved.files[0].path.as_str(), saved.files[0].status.as_str(), saved.files[0].url.as_str()),
            ("media/01.mp4", "deleted", "https://video.twimg.com/v.mp4"));
    }

    #[test]
    fn delete_file_removes_it_and_records_it_as_deleted() {
        let dir = tmp("delete-file");
        std::fs::create_dir_all(dir.join("media")).unwrap();
        std::fs::write(dir.join("media/01.mp4"), b"video").unwrap();
        let json = serde_json::json!({"files": [{"path": "media/01.mp4", "url": "u", "status": "ok", "size": 5, "sha256": "abc", "error": null, "alt": null}]});
        std::fs::write(dir.join("post.json"), serde_json::to_vec(&json).unwrap()).unwrap();
        delete_file(&dir, "media/01.mp4").unwrap();
        assert!(!dir.join("media/01.mp4").exists());
        let f = &read_json(&dir).unwrap()["files"][0];
        assert_eq!((&f["status"], &f["size"], &f["url"]), (&"deleted".into(), &0.into(), &"u".into()), "la URL se queda para recuperarlo");
        assert_eq!(delete_file(&dir, "media/01.mp4"), Err("unknown_file".into()), "dos veces no");
    }

    #[test]
    fn resolution_cap_keeps_variants_whose_short_side_fits() {
        let v = |s: &str| format!("https://video.twimg.com/ext_tw_video/1/pu/vid/avc1/{s}/a.mp4");
        let (k4, hd, sd, vert) = (v("3840x2160"), v("1280x720"), v("640x360"), v("720x1280"));
        let all = vec![k4.as_str(), hd.as_str(), sd.as_str()];
        assert_eq!(short_side(&vert), Some(720), "vertical: cuenta el lado corto");
        assert_eq!(within_cap(all.clone(), None), all, "sin tope, todas");
        assert_eq!(within_cap(all.clone(), Some(720)), [hd.as_str(), sd.as_str()]);
        assert_eq!(within_cap(all.clone(), Some(100)), [sd.as_str()], "ninguna cabe: la más pequeña");
        let gif = "https://video.twimg.com/tweet_video/E3oaRJwWQAYxwM-.mp4";
        assert_eq!(within_cap(vec![gif], Some(360)), [gif], "sin tamaño en la URL: se queda");
    }

    #[test]
    fn video_too_big_falls_back_to_a_smaller_variant() {
        let dir = tmp("video");
        let dest = dir.join("media/01.mp4");
        let c = reqwest::Client::new();
        let base = serve(vec![
            http("200 OK", "video/mp4", "1080p demasiado grande"),
            http("200 OK", "video/mp4", "720p"),
        ]);
        let (big, small) = (format!("{base}/1080.mp4"), format!("{base}/720.mp4"));
        let (url, got) = tauri::async_runtime::block_on(get_video(&c, &[&big, &small], &dest, 10, None));
        assert_eq!(url, small, "se queda con la que cabe");
        assert!(matches!(got, Fetch::Done(Fetched { size: 4, .. })));
        assert_eq!(std::fs::read(&dest).unwrap(), b"720p");
        let previous = record("media/01.mp4".into(), url, got).unwrap();
        let (url, got) = tauri::async_runtime::block_on(get_video(&c, &[&big, &small], &dest, 10, Some(&previous)));
        assert_eq!(url, small, "no confundir un archivo cacheado con la variante de mayor calidad");
        assert!(matches!(got, Fetch::Done(file) if file.sha256 == previous.sha256));

        // ninguna cabe: se omite con el tope en MB, sin dejar basura
        let dest = dir.join("media/02.mp4");
        let base = serve(vec![http("200 OK", "video/mp4", "grande"), http("200 OK", "video/mp4", "grande")]);
        let (a, b) = (format!("{base}/a.mp4"), format!("{base}/b.mp4"));
        let (_, got) = tauri::async_runtime::block_on(get_video(&c, &[&a, &b], &dest, 3, None));
        assert_eq!(got, Fetch::Skipped(Some("too_big: 1".into())));
        assert!(!dest.exists() && !part_path(&dest).exists());
    }

    #[test]
    fn documents_are_checked_before_downloading() {
        let dir = tmp("docs");
        let part = dir.join("attachments/.01.part");
        let c = reqwest::Client::new();
        let base = serve(vec![
            http("200 OK", "text/html", "<html>"),
            http("200 OK", "application/pdf", "%PDF-1.7 demasiado largo"),
            http("200 OK", "application/pdf", "%PDF"),
            http("404 Not Found", "text/plain", ""),
        ]);
        let run = |max| tauri::async_runtime::block_on(fetch_to(&c, &format!("{base}/x"), &part, max, true));
        assert_eq!(run(10), Fetch::Skipped(None), "una web no es un adjunto");
        assert_eq!(run(10), Fetch::Skipped(Some("too_big: 1".into())), "demasiado grande, en MB redondeando arriba");
        assert!(!part.exists(), "no queda basura");
        assert!(matches!(run(10), Fetch::Done(Fetched { size: 4, ext: Some("pdf"), .. })));
        assert_eq!(run(10), Fetch::Failed("http: 404 Not Found".into()), "sin reintentos ni esperas");
    }

    #[test]
    fn markdown_has_text_media_and_quote() {
        let p = post("quote");
        let files = vec![SavedFile { path: "media/01.mp4".into(), url: String::new(), status: "ok".into(), size: 1, sha256: String::new(), error: None, alt: None }];
        let md = render_markdown(&p, &files, "es");
        assert!(md.starts_with(&format!("# {} (@{})", p.author.name, p.author.handle)));
        assert!(md.contains(&p.text));
        assert!(md.contains("[media/01.mp4](media/01.mp4)"));
        assert!(md.contains("## Cita a @"));
        assert!(!md.contains("t.co/"));
    }

    #[test]
    fn markdown_keeps_media_metadata_after_a_failed_download() {
        let mut p = post("quote");
        let mut photo = post("photo_1").media.remove(0);
        photo.alt_text = Some("foto principal".into());
        p.media[0].kind = MediaKind::Video;
        p.media.insert(0, photo.clone());
        photo.alt_text = Some("foto citada".into());
        p.quoted.as_mut().unwrap().media.push(photo.clone());

        let saved = |path: &str, url: &str, status: &str| SavedFile {
            path: path.into(), url: url.into(), status: status.into(), size: 1,
            sha256: String::new(), error: None, alt: None,
        };
        let files = [
            saved("media/01.jpg", &photo.url, "error"),
            saved("media/02.mp4", "https://video.twimg.com/smaller.mp4", "ok"),
            saved("media/q01.jpg", &photo.url, "ok"),
        ];
        let md = render_markdown(&p, &files, "es");
        assert!(md.contains("[media/02.mp4](media/02.mp4)\n![foto citada](media/q01.jpg)"));
        assert!(!md.contains("foto principal"));
    }

    #[test]
    fn article_body_survives_saving_and_is_searchable() {
        use crate::article::parse_fxtwitter_article;
        use crate::db::{self, Filter};

        let raw = include_str!("../../tests/fixtures/fxtwitter_article.json");
        let id = crate::x_url::status_id("https://x.com/example/article/123").unwrap();
        let (mut post, partial, article) = parse_fxtwitter_article(raw, &id).unwrap().unwrap();
        assert!(post.text.contains("Último párrafo con ornitología."));
        assert!(!partial);
        assert!(parse_fxtwitter_article(raw, "456").is_err());
        let mut preview_only: serde_json::Value = serde_json::from_str(raw).unwrap();
        preview_only["tweet"]["article"]["content"] = serde_json::Value::Null;
        assert!(parse_fxtwitter_article(&preview_only.to_string(), &id).is_err());

        let cover = "https://pbs.twimg.com/media/cover.jpg";
        let inline = "https://pbs.twimg.com/media/inline.png";
        assert_eq!(post.media.iter().map(|m| m.url.as_str()).collect::<Vec<_>>(), [cover, inline]);
        let files = [record("media/02.png".into(), inline, Fetch::Done(Fetched { size: 1, sha256: "sha".into(), ext: None })).unwrap()];
        let markdown = render_article_markdown(&post, &article, &files, "es");
        assert!(markdown.starts_with("# Una bóveda para artículos\n\n"));
        assert!(markdown.contains("## Un subtítulo\n\n**Primer** párrafo."));
        assert!(markdown.contains("```js\nlet n = 1;\n```\n\n![](media/02.png)\n\nÚltimo párrafo"));
        assert_eq!(markdown.matches("media/02.png").count(), 1);
        assert!(markdown.contains("Imagen sin descarga local"));

        // El guardado del texto se prueba sin descargar las fotos del fixture.
        post.media.clear();
        let extracted = Extracted { post, source: "fxtwitter-article", partial, raw_json: raw.into() };
        let saved = tauri::async_runtime::block_on(save(&tmp("article"), extracted, MAX_DOC_BYTES, "es", &VideoPrefs::default())).unwrap();
        assert!(std::fs::read_to_string(saved.dir.join("post.md")).unwrap().contains("## Un subtítulo"));
        assert_eq!(read_json(&saved.dir).unwrap()["post"]["text"], saved.post.text);
        let legacy = tmp("article-legacy");
        let old_json = serde_json::json!({"raw": serde_json::from_str::<serde_json::Value>(raw).unwrap()});
        std::fs::write(legacy.join("post.json"), old_json.to_string()).unwrap();
        let recovered = saved_article(&legacy, &id).unwrap();
        assert!(recovered.blocks.iter().any(|block| matches!(block, ArticleBlock::Image { url } if url == inline)));
        assert!(saved_article(&legacy, "456").is_none());
        let conn = db::tests::db();
        db::upsert(&conn, &saved).unwrap();
        let rows = db::list(&conn, &Filter { q: Some("ornitología".into()), ..Default::default() }).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, id);
    }

    #[test]
    #[ignore]
    fn live_save_real_article() {
        let id = "2109284255939297357";
        let root = tmp("live-article");
        let saved = tauri::async_runtime::block_on(async {
            let extracted = sources::extract(id).await.unwrap();
            assert_eq!(extracted.source, "fxtwitter-article");
            assert!(extracted.post.text.len() > 5_000);
            save(&root, extracted, MAX_DOC_BYTES, "es", &VideoPrefs::default()).await.unwrap()
        });
        assert_eq!(saved.post.id, id);
        let markdown = std::fs::read_to_string(saved.dir.join("post.md")).unwrap();
        let article = saved_article(&saved.dir, id).unwrap();
        assert_eq!(article.blocks.iter().filter(|block| matches!(block, ArticleBlock::Markdown { .. })).count(), 17);
        assert_eq!(article.blocks.iter().filter(|block| matches!(block, ArticleBlock::Image { .. })).count(), 5);
        assert_eq!(saved.files.iter().filter(|f| f.path.starts_with("media/") && f.status == "ok").count(), 6);
        assert_eq!(markdown.matches("](media/").count(), 6);
        assert!(markdown.lines().any(|line| line.starts_with("## ")));
    }

    /// Contra X de verdad: `cargo test live_save -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_save_real_posts() {
        let root = tmp("live");
        for id in ["2051361508181856362", "1969515038512926823", "1403463121138851843", "1846679441088696480", "2024282115454419182"] {
            let saved = tauri::async_runtime::block_on(async {
                save(&root, sources::extract(id).await.unwrap(), MAX_DOC_BYTES, "es", &VideoPrefs::default()).await.unwrap()
            });
            println!("{id} {} {} {:?}", saved.status, saved.source, saved.dir);
            for f in &saved.files {
                println!("   {} {} {} {:?}", f.status, f.path, f.size, f.error);
                assert_eq!(f.status, "ok", "{id}: {f:?}");
            }
            assert!(saved.dir.join("post.json").is_file() && saved.dir.join("post.md").is_file());
            assert!(!saved.files.is_empty(), "{id}: sin archivos");
        }
    }

    /// La rama de respaldo de vídeo, forzada: `cargo test live_ytdlp -- --ignored`
    #[test]
    #[ignore]
    fn live_ytdlp_fallback_downloads_video() {
        let dest = tmp("ytdlp").join("media/01.mp4");
        std::fs::create_dir_all(dest.parent().unwrap()).unwrap();
        let got = tauri::async_runtime::block_on(ytdlp_download("https://x.com/rauchg/status/1969515038512926823", 1, &dest, None));
        assert!(matches!(&got, Fetch::Done(f) if f.size > 100_000 && f.sha256.len() == 64), "{got:?}");
        assert!(!dest.with_extension("ytdlp.mp4").exists(), "no queda el temporal");
        let head = std::fs::read(&dest).unwrap();
        assert_eq!(&head[4..8], b"ftyp", "es un MP4");
    }

    #[test]
    fn user_block_is_written_atomically_and_survives_saving_again() {
        let root = tmp("user");
        let ex = || Extracted { post: post("text_only"), source: "syndication", partial: false, raw_json: "{}".into() };
        let read = |dir: &Path| -> serde_json::Value { serde_json::from_slice(&std::fs::read(dir.join("post.json")).unwrap()).unwrap() };
        let first = tauri::async_runtime::block_on(save(&root, ex(), MAX_DOC_BYTES, "es", &VideoPrefs::default())).unwrap();
        assert_eq!(read(&first.dir)["user"], serde_json::json!({"collection": null, "tags": [], "favorite": false, "note": ""}));
        let mine = UserData { collection: Some("Recetas".into()), tags: vec!["pan".into()], favorite: true, note: "ojo".into() };
        write_user(&first.dir, &mine).unwrap();
        assert!(!part_path(&first.dir.join("post.json")).exists(), "sin .part");
        let again = tauri::async_runtime::block_on(save(&root, ex(), MAX_DOC_BYTES, "es", &VideoPrefs::default())).unwrap();
        let json = read(&again.dir);
        assert_eq!(serde_json::from_value::<UserData>(json["user"].clone()).unwrap(), mine, "re-guardar no lo pisa");
        assert_eq!(json["post"]["id"], "20", "el resto se reescribió");
    }

    #[test]
    fn markdown_follows_the_app_language() {
        let p = post("quote");
        let es = render_markdown(&p, &[], "es");
        let en = render_markdown(&p, &[], "en");
        assert!(es.contains("[Ver en X]") && es.contains("## Cita a @"));
        assert!(en.contains("[View on X]") && en.contains("## Quoting @"));
        assert!(!en.contains("Ver en X"));
    }
}
