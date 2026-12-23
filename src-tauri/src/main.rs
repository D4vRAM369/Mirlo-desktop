#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod article;
mod backup;
mod db;
mod error;
mod inbox;
mod syncthing;
mod translate;
mod integration;
mod organize;
mod parser;
mod shrink;
mod sources;
mod vault;
mod x_url;

use error::{fail, fail_with};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tauri::async_runtime::Mutex as AsyncMutex;
use tauri::{Emitter, Manager, State};
use tauri_plugin_deep_link::DeepLinkExt;

/// Tope de envíos en espera: una web no puede llenar la memoria abriendo mirlo:// en bucle.
const MAX_INCOMING: usize = 20;

/// Cada cuánto se mira `~/Mirlo/.inbox/` por si han llegado envíos del móvil. Un `read_dir` de
/// una carpeta casi vacía: mirar cada segundo no cuesta nada y el envío se nota al instante.
const INBOX_EVERY: Duration = Duration::from_secs(1);

/// Lo que dura la dirección local desde la que se instala el script.
const DELIVERY_TTL: Duration = Duration::from_secs(10 * 60);

/// IDs llegados por mirlo://. Esperan aquí porque en un arranque en frío el enlace llega antes
/// que la interfaz, y un evento emitido sin nadie escuchando se pierde.
#[derive(Default)]
struct Incoming(Mutex<Vec<String>>);

/// Estado compartido por todos los comandos: la raíz de la bóveda y la conexión a SQLite.
struct App {
    root: PathBuf,
    db: Mutex<rusqlite::Connection>,
    saves: Mutex<HashMap<String, Weak<AsyncMutex<()>>>>,
}

impl App {
    fn db(&self) -> Result<std::sync::MutexGuard<'_, rusqlite::Connection>, String> {
        self.db.lock().map_err(|_| fail("db_locked"))
    }

    fn save_lock(&self, id: &str) -> Result<Arc<AsyncMutex<()>>, String> {
        let mut locks = self.saves.lock().map_err(|_| fail("internal"))?;
        locks.retain(|_, lock| lock.strong_count() > 0);
        if let Some(lock) = locks.get(id).and_then(Weak::upgrade) {
            return Ok(lock);
        }
        let lock = Arc::new(AsyncMutex::new(()));
        locks.insert(id.to_owned(), Arc::downgrade(&lock));
        Ok(lock)
    }
}

/// La interfaz recoge lo pendiente al arrancar y con cada aviso "incoming". Guarda ella porque
/// es quien sabe el idioma y quien enseña la cola y los errores.
#[tauri::command]
fn take_incoming(incoming: State<'_, Incoming>) -> Result<Vec<String>, String> {
    let ids = std::mem::take(&mut *incoming.0.lock().map_err(|e| fail_with("internal", e))?);
    Ok(ids.into_iter().map(|id| format!("https://x.com/i/status/{id}")).collect())
}

/// Un envío que sale bien no roba el foco al navegador; uno que falla sí se enseña.
#[tauri::command]
fn show_window(app: tauri::AppHandle) {
    show_main(&app);
}

fn receive(app: &tauri::AppHandle, links: &[impl AsRef<str>]) {
    let incoming = app.state::<Incoming>();
    let Ok(mut queue) = incoming.0.lock() else { return };
    let mut greeted = false;
    for link in links {
        match x_url::deep_link(link.as_ref()) {
            Ok(x_url::Link::Save(id)) if queue.len() < MAX_INCOMING && !queue.contains(&id) => queue.push(id),
            Ok(x_url::Link::Hello(code)) => greeted |= app.state::<integration::Hello>().accept(&code),
            _ => {}
        }
    }
    drop(queue);
    let _ = app.emit("incoming", ());
    if greeted {
        // aquí sí se roba el foco: la persona acaba de pulsar "Conectar con Mirlo" y espera la respuesta
        show_main(app);
        let _ = app.emit("x-connected", ());
    }
}

/// Recoge los `<ID>.mirlo` de la bandeja y los mete en la misma cola que mirlo://save/. No roba
/// el foco: igual que un envío desde el navegador, si falla ya lo enseñará la interfaz.
fn watch_inbox(app: tauri::AppHandle, dir: PathBuf) {
    std::thread::spawn(move || loop {
        let incoming = app.state::<Incoming>();
        let taken = match incoming.0.lock() {
            Ok(mut queue) => inbox::drain(&dir, |id| {
                if queue.iter().any(|q| q == id) {
                    return true; // ya va a guardarse: el archivo sobra
                }
                if queue.len() >= MAX_INCOMING {
                    return false; // llena: el resto espera a la siguiente pasada
                }
                queue.push(id.to_string());
                true
            }),
            Err(_) => 0,
        }; // aquí se suelta el candado, antes de avisar a la interfaz
        if taken > 0 {
            let _ = app.emit("incoming", ());
        }
        std::thread::sleep(INBOX_EVERY);
    });
}

/// Pegar enlace → leer → descargar → indexar. Si falla, queda apuntado como error para reintentar.
#[tauri::command]
async fn save_post(app: State<'_, App>, url: String, lang: String, video: Option<vault::VideoPrefs>) -> Result<db::PostRow, String> {
    let id = x_url::status_id(&url)?;
    save_by_id(&app, &id, &lang, &video.unwrap_or_default()).await
}

#[tauri::command]
async fn retry_post(app: State<'_, App>, id: String, lang: String, video: Option<vault::VideoPrefs>) -> Result<db::PostRow, String> {
    if id.is_empty() || id.len() > 20 || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(fail("invalid_post_id"));
    }
    save_by_id(&app, &id, &lang, &video.unwrap_or_default()).await
}

async fn save_by_id(app: &App, id: &str, lang: &str, video: &vault::VideoPrefs) -> Result<db::PostRow, String> {
    let lang = if lang == "en" { "en" } else { "es" };
    let extracted = sources::extract(id).await;
    store_extraction(app, id, extracted, lang, video).await
}

async fn store_extraction(app: &App, id: &str, extracted: Result<sources::Extracted, String>, lang: &str, video: &vault::VideoPrefs) -> Result<db::PostRow, String> {
    // Dos guardados del mismo ID comparten los destinos y deben comprobar la copia anterior por turno.
    let lock = app.save_lock(id)?;
    let _saving = lock.lock().await;
    let result = match extracted {
        Ok(extracted) => {
            let keep_article = extracted.source != sources::ARTICLE_SOURCE
                && db::has_saved_article(&*app.db()?, id).map_err(db_err)?;
            if keep_article {
                Err(fail("article_copy_preserved"))
            } else {
                vault::save(&app.root, extracted, vault::MAX_DOC_BYTES, lang, video).await
            }
        }
        Err(e) => Err(e),
    };
    // el candado se toma después de las esperas de red: nunca se bloquea la BD mientras se descarga
    let conn = app.db()?;
    match result {
        Ok(saved) => db::upsert(&conn, &saved).map_err(db_err)?,
        Err(e) => {
            db::record_error(&conn, id, &format!("https://x.com/i/status/{id}"), &e).map_err(db_err)?;
            return Err(e);
        }
    }
    db::get(&conn, id).map_err(db_err)?.map(|d| d.post).ok_or_else(|| fail("internal"))
}

#[tauri::command]
fn list_posts(app: State<'_, App>, filter: db::Filter) -> Result<Vec<db::PostRow>, String> {
    db::list(&*app.db()?, &filter).map_err(db_err)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_fallback_keeps_the_saved_article_on_disk_and_in_the_index() {
        let root = std::env::temp_dir().join(format!("mirlo-keep-article-{}", std::process::id()));
        let app = App { root, db: Mutex::new(db::tests::db()), saves: Mutex::default() };
        let raw = include_str!("../../tests/fixtures/fxtwitter_article.json");
        let (mut post, _, _) = article::parse_fxtwitter_article(raw, "123").unwrap().unwrap();
        post.media.clear();

        tauri::async_runtime::block_on(async {
            let original = store_extraction(&app, "123", Ok(sources::Extracted {
                post: post.clone(),
                source: sources::ARTICLE_SOURCE,
                partial: false,
                raw_json: raw.into(),
            }), "es", &vault::VideoPrefs::default()).await.unwrap();
            let dir = PathBuf::from(original.dir.as_deref().unwrap());
            let json = std::fs::read(dir.join("post.json")).unwrap();
            let markdown = std::fs::read(dir.join("post.md")).unwrap();
            post.text = "Solo la vista previa".into();

            let retry = store_extraction(&app, "123", Ok(sources::Extracted {
                post,
                source: "oembed",
                partial: true,
                raw_json: "{}".into(),
            }), "es", &vault::VideoPrefs::default()).await;
            assert!(matches!(retry, Err(e) if e == "article_copy_preserved"));

            let detail = db::get(&app.db().unwrap(), "123").unwrap().unwrap();
            assert_eq!(detail.post.text, original.text);
            assert_eq!(detail.post.source, sources::ARTICLE_SOURCE);
            assert_eq!(detail.post.status, "ok");
            assert_eq!(detail.post.error.as_deref(), Some("article_copy_preserved"));
            assert_eq!(std::fs::read(dir.join("post.json")).unwrap(), json);
            assert_eq!(std::fs::read(dir.join("post.md")).unwrap(), markdown);
        });
        std::fs::remove_dir_all(&app.root).unwrap();
    }

    #[test]
    fn only_saves_for_the_same_post_share_a_lock() {
        let app = App { root: PathBuf::new(), db: Mutex::new(db::tests::db()), saves: Mutex::default() };
        let first = app.save_lock("123").unwrap();
        let same_post = app.save_lock("123").unwrap();
        let different_post = app.save_lock("456").unwrap();
        assert!(Arc::ptr_eq(&first, &same_post));
        assert!(!Arc::ptr_eq(&first, &different_post));
        drop(first);
        drop(same_post);
        let _ = app.save_lock("789").unwrap();
        assert!(!app.saves.lock().unwrap().contains_key("123"));
    }
}

#[tauri::command]
fn get_post(app: State<'_, App>, id: String) -> Result<Option<db::Detail>, String> {
    let mut detail = db::get(&*app.db()?, &id).map_err(db_err)?;
    if let Some(detail) = detail.as_mut().filter(|d| d.post.source == sources::ARTICLE_SOURCE) {
        if let Some(dir) = detail.post.dir.as_deref().map(Path::new).filter(|dir| dir.starts_with(&app.root)) {
            detail.article = vault::saved_article(dir, &id);
        }
    }
    Ok(detail)
}

/// Traducción ya guardada (sin red): se pide al abrir un post.
#[tauri::command]
fn get_translation(app: State<'_, App>, id: String, lang: String) -> Result<Option<translate::Translation>, String> {
    translate::load(&*app.db()?, &id, translate::target_lang(&lang)).map_err(db_err)
}

/// «Traducir todos»: lo que falta por traducir; la interfaz los recorre con `translate_post`.
#[tauri::command]
fn untranslated_ids(app: State<'_, App>, lang: String) -> Result<Vec<String>, String> {
    translate::untranslated(&*app.db()?, translate::target_lang(&lang)).map_err(db_err)
}

/// «Traducir»: devuelve la guardada o traduce texto y cita con Google y la guarda.
#[tauri::command]
async fn translate_post(app: State<'_, App>, id: String, lang: String) -> Result<translate::Translation, String> {
    let lang = translate::target_lang(&lang);
    let post = {
        let conn = app.db()?;
        if let Some(t) = translate::load(&conn, &id, lang).map_err(db_err)? {
            return Ok(t);
        }
        db::get(&conn, &id).map_err(db_err)?.ok_or_else(|| fail("not_found"))?.post
    }; // el candado se suelta antes de esperar a la red
    let mut t = translate::Translation { lang: lang.into(), source_lang: String::new(), text: String::new(), quoted_text: None };
    if !post.text.trim().is_empty() {
        (t.text, t.source_lang) = translate::translate(&post.text, lang).await?;
    }
    if let Some(q) = post.quoted_text.filter(|q| !q.trim().is_empty()) {
        let (text, source) = translate::translate(&q, lang).await?;
        t.quoted_text = Some(text);
        if t.source_lang.is_empty() {
            t.source_lang = source;
        }
    }
    translate::store(&*app.db()?, &id, &t).map_err(db_err)?;
    Ok(t)
}

#[tauri::command]
fn facets(app: State<'_, App>) -> Result<db::Facets, String> {
    db::facets(&*app.db()?).map_err(db_err)
}

// ---- organizar: cada cambio va a la BD y, después, al bloque "user" de post.json ----

#[tauri::command]
fn set_favorite(app: State<'_, App>, id: String, value: bool) -> Result<(), String> {
    let conn = app.db()?;
    organize::set_favorite(&conn, &id, value)?;
    sync_user(&app, &conn, &[id])
}

#[tauri::command]
fn set_note(app: State<'_, App>, id: String, note: String) -> Result<(), String> {
    let conn = app.db()?;
    organize::set_note(&conn, &id, &note)?;
    sync_user(&app, &conn, &[id])
}

#[tauri::command]
fn set_collection(app: State<'_, App>, id: String, collection_id: Option<i64>) -> Result<(), String> {
    let conn = app.db()?;
    organize::set_collection(&conn, &id, collection_id)?;
    sync_user(&app, &conn, &[id])
}

#[tauri::command]
fn add_tag(app: State<'_, App>, id: String, name: String) -> Result<organize::Tag, String> {
    let conn = app.db()?;
    let tag = organize::add_tag(&conn, &id, &name)?;
    sync_user(&app, &conn, &[id])?;
    Ok(tag)
}

#[tauri::command]
fn remove_tag(app: State<'_, App>, id: String, tag_id: i64) -> Result<(), String> {
    let conn = app.db()?;
    organize::remove_tag(&conn, &id, tag_id)?;
    sync_user(&app, &conn, &[id])
}

#[tauri::command]
fn create_collection(app: State<'_, App>, name: String) -> Result<organize::Collection, String> {
    organize::create_collection(&*app.db()?, &name)
}

#[tauri::command]
fn rename_collection(app: State<'_, App>, id: i64, name: String) -> Result<(), String> {
    let conn = app.db()?;
    let touched = organize::rename_collection(&conn, id, &name)?;
    sync_user(&app, &conn, &touched)
}

#[tauri::command]
fn delete_collection(app: State<'_, App>, id: i64) -> Result<(), String> {
    let conn = app.db()?;
    let touched = organize::delete_collection(&conn, id)?;
    sync_user(&app, &conn, &touched)
}

#[tauri::command]
fn move_collection(app: State<'_, App>, id: i64, position: usize) -> Result<(), String> {
    organize::move_collection(&*app.db()?, id, position)
}

#[tauri::command]
fn rename_tag(app: State<'_, App>, id: i64, name: String) -> Result<(), String> {
    let conn = app.db()?;
    let touched = organize::rename_tag(&conn, id, &name)?;
    sync_user(&app, &conn, &touched)
}

/// El color no va a post.json: es cosa de cómo se ve la etiqueta en esta bóveda, no del post.
#[tauri::command]
fn set_tag_color(app: State<'_, App>, id: i64, color: Option<String>) -> Result<(), String> {
    organize::set_tag_color(&*app.db()?, id, color.as_deref())
}

#[tauri::command]
fn delete_tag(app: State<'_, App>, id: i64) -> Result<(), String> {
    let conn = app.db()?;
    let touched = organize::delete_tag(&conn, id)?;
    sync_user(&app, &conn, &touched)
}

/// Copia a disco los datos de la persona de cada post. La verdad sigue en disco: si la BD se
/// pierde, una importación los recupera de post.json.
/// ponytail: BD y disco no van en la misma transacción; si falla el disco, la BD queda por delante
/// hasta el siguiente cambio de ese post (el error se muestra).
fn sync_user(app: &App, conn: &rusqlite::Connection, ids: &[String]) -> Result<(), String> {
    for id in ids {
        let Some(dir) = db::get(conn, id).map_err(db_err)?.and_then(|d| d.post.dir).map(PathBuf::from) else {
            continue; // post que nunca llegó a guardarse: no tiene post.json
        };
        if !dir.starts_with(&app.root) {
            return Err(fail("outside_vault"));
        }
        vault::write_user(&dir, &organize::user_data(conn, id)?)?;
    }
    Ok(())
}

// ---- copias de seguridad: en un hilo aparte y con su propia conexión, para que la ventana
// y los demás comandos sigan respondiendo mientras se comprime o se descomprime ----

#[tauri::command]
async fn export_vault(app: State<'_, App>, handle: tauri::AppHandle, dest: String, with_media: bool, with_videos: bool) -> Result<backup::ExportSummary, String> {
    let root = app.root.clone();
    blocking(move || {
        let conn = db::open(&root.join("mirlo.db")).map_err(db_err)?;
        backup::export(&conn, &root, Path::new(&dest), with_media, with_videos, |done, total| {
            let _ = handle.emit("backup-progress", (done, total));
        })
    })
    .await
}

// ---- ahorro de espacio (ffmpeg) ----

#[tauri::command]
async fn ffmpeg_available() -> bool {
    tauri::async_runtime::spawn_blocking(shrink::ffmpeg_available).await.unwrap_or(false)
}

/// Deja solo el audio de los vídeos de un post. Devuelve cuántos cambió.
#[tauri::command]
async fn post_to_audio(app: State<'_, App>, id: String) -> Result<u32, String> {
    let root = app.root.clone();
    let lock = app.save_lock(&id)?; // que no coincida con un Reintentar del mismo post
    let _busy = lock.lock().await;
    blocking(move || shrink::post_to_audio(&db::open(&root.join("mirlo.db")).map_err(db_err)?, &root, &id)).await
}

/// Borra un vídeo (o su audio) de un post. Se puede volver a bajar con `retry_post` + `restore`.
#[tauri::command]
async fn delete_media(app: State<'_, App>, id: String, path: String) -> Result<(), String> {
    let lock = app.save_lock(&id)?;
    let _busy = lock.lock().await;
    let detail = db::get(&*app.db()?, &id).map_err(db_err)?.ok_or_else(|| fail("not_found"))?;
    // solo vídeos y audios que Mirlo apuntó para ese post: nada de rutas que lleguen del frontend
    if !(path.ends_with(".mp4") || path.ends_with(".m4a")) || !detail.files.iter().any(|f| f.path == path && f.status == "ok") {
        return Err(fail("unknown_file"));
    }
    let dir = PathBuf::from(detail.post.dir.ok_or_else(|| fail("no_folder"))?);
    if !dir.starts_with(&app.root) {
        return Err(fail("outside_vault"));
    }
    vault::delete_file(&dir, &path)?;
    db::mark_deleted(&*app.db()?, &id, &path).map_err(db_err)
}

static COMPACTING: AtomicBool = AtomicBool::new(false);
static CANCEL_COMPACT: AtomicBool = AtomicBool::new(false);

/// Recomprime la bóveda. Avisa del avance con el evento "compact-progress". Una sola a la vez.
#[tauri::command]
async fn compact_vault(app: State<'_, App>, handle: tauri::AppHandle, options: shrink::CompactOptions) -> Result<shrink::CompactProgress, String> {
    if COMPACTING.swap(true, Ordering::SeqCst) {
        return Err(fail("compact_running"));
    }
    CANCEL_COMPACT.store(false, Ordering::SeqCst);
    let root = app.root.clone();
    let result = blocking(move || {
        let conn = db::open(&root.join("mirlo.db")).map_err(db_err)?;
        shrink::compact(&conn, &root, &options, &CANCEL_COMPACT, |p| {
            let _ = handle.emit("compact-progress", p);
        })
    })
    .await;
    COMPACTING.store(false, Ordering::SeqCst);
    result
}

#[tauri::command]
fn cancel_compact() {
    CANCEL_COMPACT.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn import_vault(app: State<'_, App>, handle: tauri::AppHandle, src: String) -> Result<backup::ImportSummary, String> {
    let root = app.root.clone();
    blocking(move || {
        let conn = db::open(&root.join("mirlo.db")).map_err(db_err)?;
        backup::import(&conn, &root, Path::new(&src), backup::MAX_IMPORT_BYTES, |done, total| {
            let _ = handle.emit("backup-progress", (done, total));
        })
    })
    .await
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| fail_with("internal", e))?
}

/// Abre la carpeta del post en el explorador de archivos del sistema.
#[tauri::command]
fn open_folder(app: State<'_, App>, id: String) -> Result<(), String> {
    let detail = db::get(&*app.db()?, &id).map_err(db_err)?;
    let dir = detail.and_then(|d| d.post.dir).map(PathBuf::from).ok_or_else(|| fail("no_folder"))?;
    // la ruta sale de la BD, pero se comprueba igual: nunca se abre nada fuera de la bóveda
    if !dir.starts_with(&app.root) || !dir.is_dir() {
        return Err(fail("folder_missing"));
    }
    open_with_system(dir.as_os_str())
}

/// Bytes de un vídeo guardado. WebKitGTK (Linux) no reproduce `<video>` servido por el protocolo
/// `asset:`, así que el frontend lo pide aquí y lo reproduce como `blob:`.
/// ponytail: el vídeo entero pasa a memoria; con vídeos de varios cientos de MB, servir por rangos.
#[tauri::command]
fn read_media(app: State<'_, App>, id: String, path: String) -> Result<tauri::ipc::Response, String> {
    let detail = db::get(&*app.db()?, &id).map_err(db_err)?.ok_or_else(|| fail("not_found"))?;
    // solo archivos que Mirlo apuntó para ese post: nada de rutas que lleguen del frontend
    if !detail.files.iter().any(|f| f.path == path && f.status == "ok") {
        return Err(fail("unknown_file"));
    }
    let file = PathBuf::from(detail.post.dir.ok_or_else(|| fail("no_folder"))?).join(&path);
    if !file.starts_with(&app.root) {
        return Err(fail("outside_vault"));
    }
    std::fs::read(&file).map(tauri::ipc::Response::new).map_err(|e| fail_with("read_file", format!("{path}: {e}")))
}

/// Abre el post original en el navegador. La URL sale de la BD y se vuelve a validar.
#[tauri::command]
fn open_on_x(app: State<'_, App>, id: String) -> Result<(), String> {
    let post = db::get(&*app.db()?, &id).map_err(db_err)?.ok_or_else(|| fail("not_found"))?.post;
    x_url::status_id(&post.url)?;
    open_with_system(post.url.as_ref())
}

#[tauri::command]
fn open_article_link(url: String) -> Result<(), String> {
    let url = article::web_url(&url).ok_or_else(|| fail("invalid_link"))?;
    open_with_system(url.as_str().as_ref())
}

// ---- integrar con X (src/integration.rs) ----

#[derive(serde::Serialize)]
struct XStatus {
    links: integration::Owner,
    can_register: bool,
}

#[tauri::command]
async fn x_status(app: tauri::AppHandle) -> Result<XStatus, String> {
    blocking(move || read_x_status(&app)).await
}

fn read_x_status(app: &tauri::AppHandle) -> Result<XStatus, String> {
    #[cfg(target_os = "linux")]
    let (links, can_register) = {
        let data = app.path().data_dir().map_err(|e| fail_with("internal", e))?;
        (integration::linux::links(&data), integration::linux::appimage().is_some())
    };
    #[cfg(windows)]
    let (links, can_register) = match app.deep_link().is_registered("mirlo") {
        Ok(true) => (integration::Owner::Here, false),
        Ok(false) => (integration::Owner::Nobody, false), // lo registra el instalador
        Err(_) => (integration::Owner::Unknown, false),
    };
    #[cfg(not(any(windows, target_os = "linux")))]
    let (links, can_register) = {
        let _ = app;
        (integration::Owner::Unknown, false) // el plugin no sabe mirarlo en macOS
    };
    Ok(XStatus { links, can_register })
}

/// Solo con el botón "Permitir enlaces de Mirlo", y solo en AppImage: el resto trae instalador.
#[tauri::command]
async fn x_register(app: tauri::AppHandle) -> Result<XStatus, String> {
    blocking(move || {
        #[cfg(target_os = "linux")]
        if let Some((file, _)) = integration::linux::appimage() {
            app.deep_link().register("mirlo").map_err(|e| fail_with("register_failed", e))?;
            // el nombre lo pone el plugin: <binario>-handler.desktop
            let exe = std::env::current_exe().map_err(|e| fail_with("register_failed", e))?;
            let name = format!("{}-handler.desktop", exe.file_name().unwrap_or_default().to_string_lossy());
            let entry = app.path().data_dir().map_err(|e| fail_with("internal", e))?.join("applications").join(name);
            let text = std::fs::read_to_string(&entry).map_err(|e| fail_with("register_failed", e))?;
            let plain = integration::linux::plain_exec(&text, &file.to_string_lossy());
            if plain != text {
                std::fs::write(&entry, plain).map_err(|e| fail_with("register_failed", e))?;
            }
            return read_x_status(&app);
        }
        let _ = &app;
        Err(fail("register_failed"))
    })
    .await
}

/// Abre el script en el navegador por una dirección local (la confirmación la pide el gestor) y
/// la devuelve, para pegarla si el navegador elegido no es el predeterminado.
#[tauri::command]
fn x_install(delivery: State<'_, integration::Delivery>) -> Result<String, String> {
    let url = delivery.url(DELIVERY_TTL).map_err(|e| fail_with("delivery_failed", e))?;
    open_with_system(url.as_ref())?;
    Ok(url)
}

#[tauri::command]
fn x_script() -> &'static str {
    integration::SCRIPT
}

/// Del frontend llega una clave; las direcciones están escritas aquí.
#[tauri::command]
fn x_open_manager(manager: String) -> Result<(), String> {
    // sus webs oficiales: cada una enlaza la tienda de cada navegador
    let url = match manager.as_str() {
        "violentmonkey" => "https://violentmonkey.github.io/get-it/",
        "tampermonkey" => "https://www.tampermonkey.net/",
        _ => return Err(fail("invalid_link")),
    };
    open_with_system(url.as_ref())
}

/// El código va tras `#`: esa parte de la dirección no viaja al servidor de X. A /home y no a /:
/// con la sesión iniciada X cambia de / a /home y el código se podría perder por el camino.
/// Con guion y no con `=`, que el explorer de Windows toma por separador de argumentos.
#[tauri::command]
fn x_check(hello: State<'_, integration::Hello>) -> Result<String, String> {
    let url = format!("https://x.com/home#mirlo-hello-{}", hello.begin());
    open_with_system(url.as_ref())?;
    Ok(url) // también para pegarla, si el script está en otro navegador
}

#[tauri::command]
fn x_take_connected(hello: State<'_, integration::Hello>) -> bool {
    hello.take_connected()
}

/// Conectar el móvil (bandeja por Syncthing): estado para el asistente.
#[tauri::command]
async fn phone_status(app: State<'_, App>) -> Result<syncthing::Status, String> {
    let (home, inbox) = phone_paths(&app);
    syncthing::status(&home, &inbox).await
}

#[tauri::command]
async fn phone_accept(app: State<'_, App>, id: String, name: String) -> Result<(), String> {
    let (home, inbox) = phone_paths(&app);
    syncthing::accept(&home, &inbox, syncthing::Device { id, name }).await
}

fn phone_paths(app: &App) -> (PathBuf, PathBuf) {
    let home = app.root.parent().map(PathBuf::from).unwrap_or_default();
    (home, app.root.join(inbox::DIR))
}

fn open_with_system(target: &std::ffi::OsStr) -> Result<(), String> {
    let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    #[cfg(target_os = "linux")]
    let mut command = integration::linux::system_command(opener);
    #[cfg(not(target_os = "linux"))]
    let mut command = std::process::Command::new(opener);
    command.arg(target).spawn().map(|_| ()).map_err(|e| fail_with("open_failed", e))
}

fn db_err(e: rusqlite::Error) -> String {
    fail_with("database", e)
}

/// Icono en la bandeja del sistema. En Linux (AppIndicator) el clic sobre el icono no llega a la
/// app, solo el menú: por eso "Mostrar" va en el menú y el clic izquierdo solo sirve en Windows.
/// ponytail: textos solo en español; traducir si el menú crece.
fn tray(app: &tauri::App) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let show = MenuItem::with_id(app, "show", "Mostrar Mirlo", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Salir", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("Mirlo")
        .menu(&Menu::with_items(app, &[&show, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "show" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn show_main(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn main() {
    tauri::Builder::default()
        // el primero: una segunda copia entrega su enlace y sale antes de tocar la BD
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // sin argumentos = la persona ha abierto Mirlo desde el menú: se le enseña la ventana
            if args.len() <= 1 {
                show_main(app);
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        // buscar e instalar versiones nuevas firmadas (src/lib/Updater.svelte); process: reiniciar después
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let root = app.path().home_dir()?.join("Mirlo");
            std::fs::create_dir_all(&root)?;
            let conn = db::open(&root.join("mirlo.db"))?;
            let inbox_dir = root.join(inbox::DIR);
            std::fs::create_dir_all(&inbox_dir)?;
            app.manage(App { root, db: Mutex::new(conn), saves: Mutex::default() });
            app.manage(Incoming::default());
            app.manage(integration::Hello::default());
            app.manage(integration::Delivery::default());
            let handle = app.handle().clone();
            app.deep_link().on_open_url(move |event| receive(&handle, &event.urls()));
            if let Some(urls) = app.deep_link().get_current()? {
                receive(app.handle(), &urls); // arranque en frío
            }
            watch_inbox(app.handle().clone(), inbox_dir);
            tray(app)?;
            Ok(())
        })
        // minimizar = esconderse en la bandeja; se vuelve desde su menú
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::Resized(_) = event {
                if window.is_minimized().unwrap_or(false) {
                    let _ = window.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            save_post, retry_post, take_incoming, show_window, list_posts, get_post, facets, open_folder, open_on_x, open_article_link, read_media,
            set_favorite, set_note, set_collection, add_tag, remove_tag, create_collection, rename_collection,
            delete_collection, move_collection, rename_tag, set_tag_color, delete_tag, export_vault, import_vault, ffmpeg_available, post_to_audio, delete_media, compact_vault, cancel_compact,
            x_status, x_register, x_install, x_script, x_open_manager, x_check, x_take_connected,
            phone_status, phone_accept, get_translation, translate_post, untranslated_ids
        ])
        .run(tauri::generate_context!())
        .expect("error al iniciar Mirlo");
}
