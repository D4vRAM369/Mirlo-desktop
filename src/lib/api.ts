// Comandos de Rust con sus tipos. El frontend no toca red ni disco: todo pasa por aquí.
import { invoke, convertFileSrc } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { prefsForSave } from './video-prefs.svelte'

export type Status = 'ok' | 'partial' | 'error'
export type Kind = 'photo' | 'video' | 'gif' | 'document' | 'text'

export interface PostRow {
  id: string
  url: string
  handle: string
  author_name: string
  created_at: string | null
  saved_at: string
  text: string
  source: string
  status: Status
  error: string | null
  dir: string | null
  media_kinds: Exclude<Kind, 'document' | 'text'>[]
  has_attachments: boolean
  quoted_handle: string | null
  quoted_text: string | null
  collection_id: number | null
  favorite: boolean
  note: string
}

export interface FileRow {
  path: string
  url: string
  status: 'ok' | 'error' | 'skipped' | 'deleted'
  size: number
  sha256: string
  error: string | null
  alt: string | null
}

export interface ArticleSpan {
  text: string
  styles: string[]
  href?: string | null
}

export type ArticleBlock =
  | { type: 'text'; kind: string; spans: ArticleSpan[] }
  | { type: 'markdown'; text: string }
  | { type: 'image'; url: string; alt?: string }
  | { type: 'divider' }

export interface ArticleView {
  title: string
  blocks: ArticleBlock[]
  cover_url: string | null
}

/** Misma paleta que organize::COLORS; cada nombre es un token --tag-<color> de app.css. */
export const TAG_COLORS = ['red', 'orange', 'yellow', 'green', 'teal', 'blue', 'purple', 'pink'] as const

export interface Tag {
  id: number
  name: string
  /** nombre de la paleta o `#rrggbb` propio (Rust valida que sea uno de los dos) */
  color: string | null
}

/** Valor CSS de un color de etiqueta: los de la paleta cambian con el tema; un HEX propio, no. */
export const tagColor = (c: string | null) => (!c ? 'transparent' : c.startsWith('#') ? c : `var(--tag-${c})`)

export interface Collection {
  id: number
  name: string
}

export interface Detail {
  post: PostRow
  files: FileRow[]
  tags: Tag[]
  article: ArticleView | null
}

export interface Filter {
  q?: string
  handle?: string
  kind?: Kind
  status?: Status
  from?: string
  to?: string
  collection_id?: number
  tag_id?: number
  favorite?: boolean
}

export interface Facets {
  authors: { handle: string; name: string; count: number }[]
  ok: number
  partial: number
  error: number
  favorites: number
  collections: (Collection & { count: number })[]
  tags: (Tag & { count: number })[]
}

/** `lang`: idioma de la app, para los títulos de post.md */
export const savePost = (url: string, lang: string) => invoke<PostRow>('save_post', { url, lang, video: prefsForSave() })
/** Enlaces llegados por mirlo://, ya validados en Rust. Al leerlos, la cola se vacía. */
export const takeIncoming = () => invoke<string[]>('take_incoming')
export const showWindow = () => invoke<void>('show_window')
export const onIncoming = (handler: () => void) => listen('incoming', handler)
/** `restore`: ruta de un vídeo borrado a mano que hay que volver a bajar; los demás borrados se respetan. */
export const retryPost = (id: string, lang: string, restore?: string) =>
  invoke<PostRow>('retry_post', { id, lang, video: { ...prefsForSave(), restore: restore ?? null } })
export const listPosts = (filter: Filter) => invoke<PostRow[]>('list_posts', { filter })
export const getPost = (id: string) => invoke<Detail | null>('get_post', { id })
/** Traducción de texto y cita. `source_lang`: idioma detectado en el original (vacío si no había texto). */
export interface Translation {
  lang: string
  source_lang: string
  text: string
  quoted_text: string | null
}
/** La ya guardada, sin red. */
export const getTranslation = (id: string, lang: string) => invoke<Translation | null>('get_translation', { id, lang })
/** Única llamada que envía el texto a Google (y solo si aún no estaba guardada). */
export const translatePost = (id: string, lang: string) => invoke<Translation>('translate_post', { id, lang })
/** «Traducir todos»: posts guardados sin traducción a `lang`, más recientes primero. */
export const untranslatedIds = (lang: string) => invoke<string[]>('untranslated_ids', { lang })
export const facets = () => invoke<Facets>('facets')
export const openFolder = (id: string) => invoke<void>('open_folder', { id })

/** URL que el WebView puede cargar para un archivo de la bóveda (protocolo asset:). */
export const fileUrl = (dir: string, path: string) => convertFileSrc(`${dir}/${path}`)

/** Misma regla que x_url.rs, solo para decidir si el campo guarda o busca. Rust valida de verdad. */
export const looksLikePostUrl = (s: string) =>
  /^https?:\/\/(www\.|mobile\.)?(x|twitter)\.com\/(?:.+\/status(?:es)?|\w+\/article)\/\d+/i.test(s.trim())
export const openOnX = (id: string) => invoke<void>('open_on_x', { id })
export const openArticleLink = (url: string) => invoke<void>('open_article_link', { url })

/** Vídeo como URL blob: (WebKitGTK no reproduce vídeos por el protocolo asset:). Libérala con URL.revokeObjectURL. */
export async function videoUrl(id: string, path: string) {
  const bytes = await invoke<ArrayBuffer>('read_media', { id, path })
  return URL.createObjectURL(new Blob([bytes], { type: path.endsWith('.m4a') ? 'audio/mp4' : 'video/mp4' }))
}

// ---- ahorro de espacio (ffmpeg) ----
export type CompactProgress = { done: number; total: number; saved_bytes: number; to_audio: number; recompressed: number; errors: string[] }
export const ffmpegAvailable = () => invoke<boolean>('ffmpeg_available')
export const deleteMedia = (id: string, path: string) => invoke<void>('delete_media', { id, path })
export const postToAudio = (id: string) => invoke<number>('post_to_audio', { id })
export const compactVault = (options: { max_side: number; audio_over_s: number | null }) => invoke<CompactProgress>('compact_vault', { options })
export const cancelCompact = () => invoke<void>('cancel_compact')
export const onCompactProgress = (handler: (p: CompactProgress) => void) => listen<CompactProgress>('compact-progress', (e) => handler(e.payload))

// ---- organizar (los nombres de los argumentos van en camelCase: así los espera Tauri) ----
export const setFavorite = (id: string, value: boolean) => invoke<void>('set_favorite', { id, value })
export const setNote = (id: string, note: string) => invoke<void>('set_note', { id, note })
export const setCollection = (id: string, collectionId: number | null) => invoke<void>('set_collection', { id, collectionId })
/** Crea la etiqueta si no existe (sin distinguir mayúsculas). */
export const addTag = (id: string, name: string) => invoke<Tag>('add_tag', { id, name })
export const removeTag = (id: string, tagId: number) => invoke<void>('remove_tag', { id, tagId })
export const createCollection = (name: string) => invoke<Collection>('create_collection', { name })
export const renameCollection = (id: number, name: string) => invoke<void>('rename_collection', { id, name })
export const deleteCollection = (id: number) => invoke<void>('delete_collection', { id })
export const moveCollection = (id: number, position: number) => invoke<void>('move_collection', { id, position })
export const renameTag = (id: number, name: string) => invoke<void>('rename_tag', { id, name })
export const setTagColor = (id: number, color: string | null) => invoke<void>('set_tag_color', { id, color })
export const deleteTag = (id: number) => invoke<void>('delete_tag', { id })

// ---- integrar con X ----
export type Browser = 'firefox' | 'chromium'
/** `links`: qué copia abre los enlaces mirlo:// */
export type XStatus = { links: 'here' | 'other' | 'nobody' | 'unknown'; can_register: boolean }
export const xStatus = () => invoke<XStatus>('x_status')
export const xRegister = () => invoke<XStatus>('x_register')
/** Abre el instalador del script en el navegador y devuelve su dirección. */
export const xInstall = () => invoke<string>('x_install')
export const xScript = () => invoke<string>('x_script')
export type Manager = 'violentmonkey' | 'tampermonkey'
export const xOpenManager = (manager: Manager) => invoke<void>('x_open_manager', { manager })
/** Abre X con el código del saludo y devuelve esa dirección. */
export const xCheck = () => invoke<string>('x_check')
export const xTakeConnected = () => invoke<boolean>('x_take_connected')
export const onXConnected = (handler: () => void) => listen('x-connected', handler)

// ---- conectar el móvil (Syncthing) ----
export type PhoneDevice = { id: string; name: string }
/** `qr`: PNG del ID de este ordenador; `phones`: ya reciben la bandeja; `pending`: piden conectar */
export type PhoneStatus = { my_id: string; qr: number[]; phones: PhoneDevice[]; pending: PhoneDevice[] }
export const phoneStatus = () => invoke<PhoneStatus>('phone_status')
export const phoneAccept = (id: string, name: string) => invoke<void>('phone_accept', { id, name })

// ---- copias de seguridad ----

export type ExportSummary = { posts: number; files: number }
export type ImportSummary = { added: number; merged: number; bad_hash: string[]; errors: string[] }
/** `dest`: ruta del .zip elegida en el diálogo de guardar */
export const exportVault = (dest: string, withMedia: boolean, withVideos: boolean) =>
  invoke<ExportSummary>('export_vault', { dest, withMedia, withVideos })
export const importVault = (src: string) => invoke<ImportSummary>('import_vault', { src })
/** Avance de exportar/importar: (hecho, total) en bytes al importar y en posts al exportar. */
export const onBackupProgress = (handler: (done: number, total: number) => void) =>
  listen<[number, number]>('backup-progress', (e) => handler(e.payload[0], e.payload[1]))
