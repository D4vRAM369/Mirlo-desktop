//! Ahorro de espacio con ffmpeg: un vídeo largo pasa a solo audio, y los vídeos ya guardados se
//! pueden recomprimir. Nunca se pierde el original sin tener antes la versión nueva entera en disco.

use crate::db;
use crate::error::{fail, fail_with};
use crate::vault;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

/// ffmpeg empaquetado junto al ejecutable (`mirlo-ffmpeg`, como yt-dlp) o, si no está, el del PATH.
pub fn ffmpeg_binary() -> PathBuf {
    let exe = if cfg!(windows) { ".exe" } else { "" };
    std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(|dir| dir.join(format!("mirlo-ffmpeg{exe}"))))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(format!("ffmpeg{exe}")))
}

pub fn ffmpeg_available() -> bool {
    Command::new(ffmpeg_binary()).arg("-version").output().is_ok_and(|o| o.status.success())
}

/// `media/01.mp4` → `media/01.m4a` con la misma pista de audio, sin recodificar (segundos, sin pérdida).
/// **No borra el vídeo**: quien llama lo borra después de apuntar el audio en post.json y en la BD.
/// Así, si apuntarlo falla, post.json sigue señalando un vídeo que existe. Un vídeo mudo (GIF) da error.
pub fn to_audio(video: &Path) -> Result<PathBuf, String> {
    let audio = video.with_extension("m4a");
    // "ipod" es el nombre que da ffmpeg al contenedor .m4a; hay que decirlo porque escribe a un .part
    convert(video, &audio, &["-vn", "-c:a", "copy", "-f", "ipod"], &AtomicBool::new(false))?;
    Ok(audio)
}

/// Recomprime un vídeo a H.264 con el lado corto en `max_side` como mucho.
/// Devuelve los bytes ahorrados. Si no ahorra al menos un 10 %, se queda la original (0): cada
/// recodificación pierde algo de calidad y no compensa por unos pocos bytes.
/// H.264 y no H.265/AV1: es lo único que reproducen todas las vistas web (WebKitGTK, WebView2, WKWebView).
/// `cancel` corta ffmpeg a mitad de vídeo (uno largo tarda minutos) y deja el original intacto.
pub fn recompress(video: &Path, max_side: u32, cancel: &AtomicBool) -> Result<u64, String> {
    let tmp = video.with_extension("compact.mp4");
    // vídeo horizontal: se limita el alto; vertical: el ancho. -2 = el otro lado proporcional y par
    let scale = format!("scale='if(gt(iw,ih),-2,min({max_side},iw))':'if(gt(iw,ih),min({max_side},ih),-2)'");
    let args = ["-vf", &scale, "-c:v", "libx264", "-crf", "26", "-preset", "medium", "-c:a", "aac", "-b:a", "96k",
        "-movflags", "+faststart", "-f", "mp4"];
    convert(video, &tmp, &args, cancel)?;
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let (before, after) = (size(video), size(&tmp));
    if after == 0 || after > before / 10 * 9 {
        let _ = std::fs::remove_file(&tmp);
        return Ok(0);
    }
    std::fs::rename(&tmp, video).map_err(|e| fail_with("disk_write", e))?;
    Ok(before - after)
}

/// Lado corto y duración (segundos) de un vídeo. Con `ffmpeg -i` y no con ffprobe: así los instaladores
/// llevan un solo programa. ffmpeg sin salida «falla» (código 1), pero antes describe el archivo:
/// `  Duration: 00:01:02.50, …` y `  Stream #0:0…: Video: h264 (High) (avc1 / 0x31637661), yuv420p, 1280x720 [SAR 1:1 …], …`
pub fn probe(video: &Path) -> Option<(u32, f64)> {
    let out = Command::new(ffmpeg_binary()).args(["-nostdin", "-hide_banner", "-i"]).arg(video).output().ok()?;
    parse_probe(&String::from_utf8_lossy(&out.stderr))
}

fn parse_probe(text: &str) -> Option<(u32, f64)> {
    let duration = text.lines().find_map(|l| l.trim().strip_prefix("Duration: "))?.split(',').next()?;
    let mut hms = duration.split(':').map(|n| n.trim().parse::<f64>());
    let secs = hms.next()?.ok()? * 3600.0 + hms.next()?.ok()? * 60.0 + hms.next()?.ok()?;
    // el tamaño es la parte «ANCHOxALTO» de la línea del vídeo; «0x31637661» (código del formato) no cuenta
    let video = text.lines().find(|l| l.contains("Stream #") && l.contains(": Video:"))?;
    let (w, h) = video.split(", ").find_map(|part| {
        let (w, h) = part.split_whitespace().next()?.split_once('x')?;
        Some((w.parse::<u32>().ok().filter(|w| *w > 0)?, h.parse::<u32>().ok()?))
    })?;
    Some((w.min(h), secs))
}

/// Escribe en `<dest>.part` y renombra al acabar: si ffmpeg se corta, no queda un archivo a medias.
fn convert(src: &Path, dest: &Path, args: &[&str], cancel: &AtomicBool) -> Result<(), String> {
    let part = vault::part_path(dest);
    let mut child = Command::new(ffmpeg_binary())
        .args(["-nostdin", "-v", "error", "-y", "-i"])
        .arg(src)
        .args(args)
        .arg(&part)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| fail_with("ffmpeg_missing", e))?;
    // se mira cada 200 ms si piden cancelar; con `-v error` ffmpeg apenas escribe, el tubo no se llena
    let status = loop {
        if cancel.load(Ordering::Relaxed) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&part);
            return Err(fail("cancelled"));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(200)),
            Err(e) => return Err(fail_with("ffmpeg_failed", e)),
        }
    };
    if !status.success() || !part.is_file() {
        let _ = std::fs::remove_file(&part);
        let mut msg = String::new();
        let _ = std::io::Read::read_to_string(&mut child.stderr.take().unwrap(), &mut msg);
        return Err(fail_with("ffmpeg_failed", msg.lines().last().unwrap_or("")));
    }
    std::fs::rename(&part, dest).map_err(|e| fail_with("disk_write", e))
}

/// Pasa a solo audio todos los vídeos de un post. Devuelve cuántos cambió (los mudos se quedan).
pub fn post_to_audio(conn: &Connection, root: &Path, id: &str) -> Result<u32, String> {
    let detail = db::get(conn, id).map_err(db_err)?.ok_or_else(|| fail("not_found"))?;
    let dir = PathBuf::from(detail.post.dir.ok_or_else(|| fail("no_folder"))?);
    if !dir.starts_with(root) {
        return Err(fail("outside_vault"));
    }
    let mut changed = 0;
    for f in detail.files.iter().filter(|f| f.status == "ok" && f.path.ends_with(".mp4")) {
        if let Ok(audio) = to_audio(&dir.join(&f.path)) {
            let rel = format!("{}.m4a", f.path.trim_end_matches(".mp4"));
            debug_assert_eq!(audio, dir.join(&rel));
            let (size, sha) = vault::replace_file(&dir, &f.path, &rel)?;
            db::replace_file(conn, id, &f.path, &rel, size, &sha).map_err(db_err)?;
            let _ = std::fs::remove_file(dir.join(&f.path)); // ya apuntado: el vídeo sobra
            changed += 1;
        }
    }
    Ok(changed)
}

#[derive(Debug, Clone, Deserialize)]
pub struct CompactOptions {
    /// Lado corto máximo al recomprimir (720 = 720p)
    pub max_side: u32,
    /// Vídeos de más de estos segundos pasan a solo audio. None = ninguno.
    pub audio_over_s: Option<u64>,
}

#[derive(Debug, Default, Clone, Serialize)]
pub struct CompactProgress {
    pub done: u32,
    pub total: u32,
    pub saved_bytes: u64,
    pub to_audio: u32,
    pub recompressed: u32,
    pub errors: Vec<String>,
}

/// ponytail: por debajo de 5 MB no merece la pena el tiempo de CPU (en los tests, todo)
const MIN_COMPACT_BYTES: u64 = if cfg!(test) { 1 } else { 5 * 1024 * 1024 };

/// Recorre todos los vídeos de la bóveda: los largos a audio (si se pidió) y el resto recomprimido.
/// Se puede cancelar entre vídeos o a mitad de uno; lo ya hecho se queda hecho y apuntado.
pub fn compact(conn: &Connection, root: &Path, opts: &CompactOptions, cancel: &AtomicBool, mut progress: impl FnMut(&CompactProgress)) -> Result<CompactProgress, String> {
    let mut stmt = conn.prepare("SELECT id, dir FROM posts WHERE dir IS NOT NULL ORDER BY id").map_err(db_err)?;
    let posts: Vec<(String, String)> = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).map_err(db_err)?.collect::<rusqlite::Result<_>>().map_err(db_err)?;
    let mut jobs = Vec::new(); // (id, carpeta, ruta del vídeo)
    for (id, dir) in posts {
        let dir = PathBuf::from(dir);
        if !dir.starts_with(root) {
            continue;
        }
        let files = db::get(conn, &id).map_err(db_err)?.map(|d| d.files).unwrap_or_default();
        jobs.extend(files.into_iter().filter(|f| f.status == "ok" && f.path.ends_with(".mp4") && f.size >= MIN_COMPACT_BYTES).map(|f| (id.clone(), dir.clone(), f.path)));
    }
    let mut p = CompactProgress { total: jobs.len() as u32, ..Default::default() };
    progress(&p);
    for (id, dir, rel) in jobs {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let video = dir.join(&rel);
        let before = std::fs::metadata(&video).map(|m| m.len()).unwrap_or(0);
        let long = opts.audio_over_s.is_some_and(|limit| probe(&video).is_some_and(|(_, secs)| secs > limit as f64));
        let audio_rel = format!("{}.m4a", rel.trim_end_matches(".mp4"));
        let result = if long && to_audio(&video).is_ok() {
            p.to_audio += 1;
            let after = std::fs::metadata(dir.join(&audio_rel)).map(|m| m.len()).unwrap_or(0);
            p.saved_bytes += before.saturating_sub(after);
            vault::replace_file(&dir, &rel, &audio_rel)
                .and_then(|(size, sha)| db::replace_file(conn, &id, &rel, &audio_rel, size, &sha).map_err(db_err))
                .map(|_| {
                    let _ = std::fs::remove_file(&video); // ya apuntado: el vídeo sobra
                })
        } else {
            match recompress(&video, opts.max_side, cancel) {
                Ok(0) => Ok(()),
                Ok(saved) => {
                    p.recompressed += 1;
                    p.saved_bytes += saved;
                    vault::replace_file(&dir, &rel, &rel).and_then(|(size, sha)| db::replace_file(conn, &id, &rel, &rel, size, &sha).map_err(db_err))
                }
                Err(e) if e == "cancelled" => break,
                Err(e) => Err(e),
            }
        };
        if let Err(e) = result {
            p.errors.push(format!("{id}/{rel}: {e}"));
        }
        p.done += 1;
        progress(&p);
    }
    Ok(p)
}

fn db_err(e: rusqlite::Error) -> String {
    fail_with("database", e)
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_size_and_duration_from_ffmpeg_output() {
        let text = "Input #0, mov,mp4,m4a,3gp,3g2,mj2, from 'a.mp4':\n  Duration: 01:02:03.50, start: 0.000000, bitrate: 1205 kb/s\n  \
                    Stream #0:0[0x1](und): Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 1070 kb/s, 30 fps\n  \
                    Stream #0:1[0x2](und): Audio: aac (LC) (mp4a / 0x6134706D), 44100 Hz, stereo, fltp, 128 kb/s\n\
                    At least one output file must be specified\n";
        assert_eq!(super::parse_probe(text), Some((1080, 3723.5)));
        assert_eq!(super::parse_probe("  Duration: N/A, bitrate: N/A\n"), None, "sin duración ni vídeo");
    }

    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-tmp/shrink").join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Vídeo de prueba de 2 s: 1280x720 con sonido, o 640x360 mudo (como un GIF de X).
    fn sample(dir: &Path, name: &str, with_audio: bool) -> PathBuf {
        let path = dir.join(name);
        let mut cmd = Command::new(ffmpeg_binary());
        cmd.args(["-v", "error", "-y", "-f", "lavfi", "-i", if with_audio { "testsrc=s=1280x720:d=2" } else { "testsrc=s=640x360:d=2" }]);
        if with_audio {
            cmd.args(["-f", "lavfi", "-i", "sine=d=2", "-c:a", "aac"]);
        }
        assert!(cmd.args(["-c:v", "libx264", "-preset", "ultrafast", "-crf", "10", "-shortest"]).arg(&path).status().unwrap().success());
        path
    }

    #[test]
    fn video_becomes_audio_and_a_silent_one_is_kept() {
        if !ffmpeg_available() {
            return eprintln!("sin ffmpeg: se salta");
        }
        let dir = tmp("audio");
        let video = sample(&dir, "01.mp4", true);
        let audio = to_audio(&video).unwrap();
        assert_eq!(audio, dir.join("01.m4a"));
        assert!(audio.is_file() && video.is_file(), "el vídeo se queda hasta que quien llama apunte el audio");
        assert!(!vault::part_path(&audio).exists());

        let gif = sample(&dir, "02.mp4", false);
        assert!(to_audio(&gif).unwrap_err().starts_with("ffmpeg_failed"));
        assert!(gif.is_file(), "sin sonido no hay nada que guardar: el vídeo se queda");
    }

    #[test]
    fn recompress_shrinks_to_the_cap_or_leaves_the_original() {
        if !ffmpeg_available() {
            return eprintln!("sin ffmpeg: se salta");
        }
        let dir = tmp("compact");
        let video = sample(&dir, "01.mp4", true);
        assert_eq!(probe(&video).map(|(side, _)| side), Some(720));
        let saved = recompress(&video, 360, &AtomicBool::new(false)).unwrap();
        assert!(saved > 0, "a 360p ocupa menos");
        let (side, secs) = probe(&video).unwrap();
        assert_eq!(side, 360);
        assert!((secs - 2.0).abs() < 0.2, "misma duración: {secs}");
        let small = std::fs::read(&video).unwrap();
        assert_eq!(recompress(&video, 1080, &AtomicBool::new(false)).unwrap(), 0, "ya cabe en el tope: recodificar no compensa, no se toca");
        assert_eq!(std::fs::read(&video).unwrap(), small);
    }

    /// Un post de fixture con `media/01.mp4` de verdad, apuntado en post.json, post.md y la BD.
    fn post_with_video(name: &str) -> (PathBuf, Connection, PathBuf) {
        let root = tmp(name).join("Mirlo");
        std::fs::create_dir_all(&root).unwrap();
        let conn = db::open(&root.join("mirlo.db")).unwrap();
        let raw = std::fs::read_to_string(format!("{}/../tests/fixtures/text_only.json", env!("CARGO_MANIFEST_DIR"))).unwrap();
        let ex = crate::sources::Extracted { post: crate::parser::parse_tweet(&raw).unwrap(), source: "syndication", partial: false, raw_json: "{}".into() };
        let dir = tauri::async_runtime::block_on(vault::save(&root, ex, vault::MAX_DOC_BYTES, "es", &vault::VideoPrefs::default())).unwrap().dir;
        sample(&dir.join("media"), "01.mp4", true);
        let mut json: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("post.json")).unwrap()).unwrap();
        json["files"] = serde_json::json!([{"path": "media/01.mp4", "url": "https://video.twimg.com/v.mp4", "status": "ok",
            "size": std::fs::metadata(dir.join("media/01.mp4")).unwrap().len(), "sha256": "x", "error": null, "alt": null}]);
        std::fs::write(dir.join("post.json"), serde_json::to_vec_pretty(&json).unwrap()).unwrap();
        std::fs::write(dir.join("post.md"), "[media/01.mp4](media/01.mp4)").unwrap();
        db::upsert(&conn, &vault::load(&dir).unwrap()).unwrap();
        (root, conn, dir)
    }

    #[test]
    fn post_to_audio_updates_disk_json_markdown_and_db_without_moving_the_post() {
        if !ffmpeg_available() {
            return eprintln!("sin ffmpeg: se salta");
        }
        let (root, conn, dir) = post_with_video("post-audio");
        let saved_at = |c: &Connection| c.query_row("SELECT saved_at FROM posts WHERE id = '20'", [], |r| r.get::<_, String>(0)).unwrap();
        let before = saved_at(&conn);
        assert_eq!(post_to_audio(&conn, &root, "20").unwrap(), 1);
        let f = &vault::load(&dir).unwrap().files[0];
        assert_eq!(f.path, "media/01.m4a");
        assert!(!dir.join("media/01.mp4").exists(), "apuntado el audio, el vídeo se borra");
        assert_eq!(f.size, std::fs::metadata(dir.join("media/01.m4a")).unwrap().len());
        assert_eq!(std::fs::read_to_string(dir.join("post.md")).unwrap(), "[media/01.m4a](media/01.m4a)");
        let row = &db::get(&conn, "20").unwrap().unwrap().files[0];
        assert_eq!((row.path.as_str(), &row.sha256), ("media/01.m4a", &f.sha256), "la BD dice lo mismo que post.json");
        assert_eq!(saved_at(&conn), before, "no sube al principio de la lista");
        assert_eq!(post_to_audio(&conn, &root, "20").unwrap(), 0, "ya no quedan vídeos");
    }

    #[test]
    fn compact_turns_long_videos_into_audio_and_recompresses_the_rest() {
        if !ffmpeg_available() {
            return eprintln!("sin ffmpeg: se salta");
        }
        let (root, conn, dir) = post_with_video("compact-audio");
        let opts = CompactOptions { max_side: 360, audio_over_s: Some(1) };
        let mut seen = Vec::new();
        let p = compact(&conn, &root, &opts, &AtomicBool::new(false), |p| seen.push(p.done)).unwrap();
        assert_eq!((p.total, p.done, p.to_audio, p.recompressed), (1, 1, 1, 0));
        assert!(p.saved_bytes > 0 && p.errors.is_empty());
        assert_eq!(seen, [0, 1], "avisa al empezar y tras cada vídeo");
        assert!(dir.join("media/01.m4a").is_file() && !dir.join("media/01.mp4").exists());

        let (root, conn, dir) = post_with_video("compact-video");
        let p = compact(&conn, &root, &CompactOptions { audio_over_s: None, ..opts }, &AtomicBool::new(false), |_| {}).unwrap();
        assert_eq!((p.to_audio, p.recompressed), (0, 1));
        assert_eq!(probe(&dir.join("media/01.mp4")).unwrap().0, 360);
        let f = &db::get(&conn, "20").unwrap().unwrap().files[0];
        assert_eq!(f.size, std::fs::metadata(dir.join("media/01.mp4")).unwrap().len(), "tamaño nuevo apuntado");

        let cancelled = compact(&conn, &root, &opts, &AtomicBool::new(true), |_| {}).unwrap();
        assert_eq!(cancelled.done, 0, "cancelado antes de empezar: no toca nada");
    }
}
