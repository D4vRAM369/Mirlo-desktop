<script lang="ts">
  // Bandeja: comando arriba, filtros a la izquierda, lista en el centro, lectura a la derecha.
  // Todo se maneja con teclado; los atajos están siempre a la vista en el pie.
  import { onMount } from 'svelte'
  import * as api from './lib/api'
  import type { Detail, Facets, Filter, Kind, PostRow, Status, Translation } from './lib/api'
  import ArticleReader from './lib/ArticleReader.svelte'
  import Backup from './lib/Backup.svelte'
  import TranslateAll from './lib/TranslateAll.svelte'
  import Gallery from './lib/Gallery.svelte'
  import Integration from './lib/Integration.svelte'
  import NameEditor from './lib/NameEditor.svelte'
  import Organizer from './lib/Organizer.svelte'
  import Phone from './lib/Phone.svelte'
  import Updater from './lib/Updater.svelte'
  import { errorParts, errorText, formatDate, formatSize, i18n, setLang, t, withKeys } from './lib/i18n.svelte'

  let input = $state('')
  let filter = $state<Filter>({})
  let posts = $state<PostRow[]>([])
  let counts = $state<Facets>({ authors: [], ok: 0, partial: 0, error: 0, favorites: 0, collections: [], tags: [] })
  let selectedId = $state<string | null>(null)
  let detail = $state<Detail | null>(null)
  let saving = $state<string[]>([]) // enlaces en cola de guardado
  let message = $state('')

  let field: HTMLInputElement
  const organizers: Record<string, ReturnType<typeof Organizer> | undefined> = {}
  let integration = $state<ReturnType<typeof Integration>>()
  let xConnected = $state(false)
  let phone = $state<ReturnType<typeof Phone>>()
  // sidebar: qué colección o etiqueta se está editando, y el campo de "nueva colección"
  let editing = $state<{ kind: 'collection' | 'tag'; id: number } | null>(null)
  let newCollection = $state<string | null>(null)
  const rows: Record<string, HTMLElement> = {}

  const KINDS: Kind[] = ['video', 'photo', 'gif', 'document', 'text']
  const status = (s: Status) => t(`status.${s}`)
  const total = $derived(counts.ok + counts.partial + counts.error)
  const media = $derived(detail?.files.filter((f) => f.status === 'ok' && f.path.startsWith('media/')) ?? [])
  const title = $derived(
    filter.favorite ? t('side.favorites')
    : filter.collection_id != null ? (counts.collections.find((c) => c.id === filter.collection_id)?.name ?? '')
    : filter.tag_id != null ? `#${counts.tags.find((tag) => tag.id === filter.tag_id)?.name ?? ''}`
    : filter.status === 'partial' ? t('side.partial')
    : filter.status === 'error' ? t('side.error')
    : filter.kind ? t(`kind.${filter.kind}`)
    : filter.handle ? `@${filter.handle}`
    : t('side.all'),
  )

  // ---- tema: sin elegir, Bandeja sigue al sistema; el elegido se recuerda en este equipo ----
  // ponytail: los nombres propios no se traducen; solo "sistema" y "oscuro" pasan por i18n
  const THEMES = ['light', 'dark', 'pizarra', 'papel', 'pico', 'niebla', 'fosforo', 'mesa'] as const
  type Theme = (typeof THEMES)[number]
  const themeName: Record<Theme, () => string> = {
    light: () => 'Bandeja', dark: () => t('theme.dark'), pizarra: () => 'Pizarra', papel: () => 'Papel',
    pico: () => 'Pico', niebla: () => 'Niebla', fosforo: () => 'Fósforo', mesa: () => 'Mesa de luz',
  }
  function readTheme(): Theme | '' {
    try {
      const t = localStorage.getItem('theme')
      return THEMES.includes(t as Theme) ? (t as Theme) : ''
    } catch {
      return ''
    }
  }
  let theme = $state(readTheme())
  // vista: forma de la lista (Bandeja = filas, Mesa de luz = hoja de contactos). Independiente del tema.
  let view = $state<'bandeja' | 'mesa'>((() => { try { return localStorage.getItem('view') === 'mesa' ? 'mesa' : 'bandeja' } catch { return 'bandeja' } })())
  $effect(() => {
    try { localStorage.setItem('view', view) } catch {}
  })
  $effect(() => {
    if (theme) document.documentElement.dataset.theme = theme
    else delete document.documentElement.dataset.theme
    try {
      if (theme) localStorage.setItem('theme', theme)
      else localStorage.removeItem('theme')
    } catch {}
  })

  // ---- datos ----
  async function refresh() {
    try {
      ;[posts, counts] = await Promise.all([api.listPosts(filter), api.facets()])
    } catch (e) {
      message = errorText(e)
    }
  }

  // Al cambiar un filtro se recarga la lista; la búsqueda espera a que dejes de teclear.
  $effect(() => {
    const snapshot = { ...filter }
    const t = setTimeout(() => refresh(), snapshot.q ? 150 : 0)
    return () => clearTimeout(t)
  })

  let detailRequest = 0
  async function loadDetail(id: string) {
    const request = ++detailRequest
    try {
      const next = await api.getPost(id)
      // Si vuelves al mismo post, una lectura anterior puede llegar después de la nueva.
      if (request === detailRequest && selectedId === id) detail = next
    } catch (e) {
      if (request === detailRequest && selectedId === id) message = errorText(e)
    }
  }

  function selectPost(id: string) {
    if (selectedId === id) return
    selectedId = id
    detail = null
    void loadDetail(id)
  }

  function isCurrentPost(id: string) {
    return selectedId === id && detail?.post.id === id
  }

  function currentOrganizer() {
    if (selectedId && isCurrentPost(selectedId)) return organizers[selectedId]
  }

  // ---- traducir: la guardada se enseña sin red; «Traducir» es lo único que llama a Google ----
  let translation = $state<Translation | null>(null)
  let hideTranslation = $state(false)
  let translating = $state(false)
  let translationsVersion = $state(0) // «Traducir todos» lo sube al terminar: vuelve a leer la del post abierto
  $effect(() => {
    const id = selectedId
    const lang = i18n.lang
    void translationsVersion
    translation = null
    hideTranslation = false
    // una «traducción» al mismo idioma no se enseña: sería el original repetido
    if (id) api.getTranslation(id, lang).then((tr) => selectedId === id && i18n.lang === lang && tr?.source_lang !== lang && (translation = tr))
  })
  const langName = (code: string) => {
    try {
      return new Intl.DisplayNames(i18n.lang, { type: 'language' }).of(code) ?? code
    } catch {
      return code
    }
  }
  async function toggleTranslation(id: string) {
    if (!isCurrentPost(id)) return
    if (translation) return void (hideTranslation = !hideTranslation)
    translating = true
    try {
      const tr = await api.translatePost(id, i18n.lang)
      if (selectedId !== id) return
      if (tr.source_lang === tr.lang) message = t('msg.already_in_lang', { lang: langName(tr.lang) })
      else translation = tr
    } catch (e) {
      message = t('msg.translate_failed', { error: errorParts(e).text })
    } finally {
      translating = false
    }
  }
  const showTr = $derived(translation && !hideTranslation ? translation : null)

  // ---- organizar ----
  async function reload() {
    await refresh()
    if (selectedId) await loadDetail(selectedId)
  }

  /** Cambio de organización desde el sidebar: si va bien, cierra el editor y recarga. */
  async function organize(action: Promise<unknown>) {
    try {
      await action
      editing = null
      await reload()
    } catch (e) {
      message = errorText(e)
    }
  }

  // `autofocus` solo vale al cargar la página: un campo que aparece después se enfoca a mano
  const focusOnMount = (node: HTMLInputElement) => {
    node.focus()
    node.select()
  }

  async function addCollection(e: KeyboardEvent) {
    if (e.key === 'Escape') return void (newCollection = null)
    if (e.key !== 'Enter') return
    e.preventDefault()
    try {
      const c = await api.createCollection(newCollection ?? '')
      newCollection = null
      await refresh()
      setFilter({ collection_id: c.id })
    } catch (err) {
      message = errorText(err)
    }
  }

  async function removeCollection(id: number) {
    if (filter.collection_id === id) setFilter({})
    await organize(api.deleteCollection(id))
  }

  async function removeTag(id: number) {
    if (filter.tag_id === id) setFilter({})
    await organize(api.deleteTag(id))
  }

  // Alt+↑/↓ mueve la colección enfocada; F2 la edita (igual en etiquetas)
  function onSideKey(e: KeyboardEvent, kind: 'collection' | 'tag', id: number) {
    if (e.key === 'F2') {
      e.preventDefault()
      editing = { kind, id }
    } else if (kind === 'collection' && e.altKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault()
      const i = counts.collections.findIndex((c) => c.id === id)
      const to = i + (e.key === 'ArrowUp' ? -1 : 1)
      if (to < 0 || to >= counts.collections.length) return
      organize(api.moveCollection(id, to)).then(() => document.getElementById(`collection-${id}`)?.focus())
    }
  }

  /** `external`: viene de mirlo://. No cambia el post abierto: podrías estar escribiendo su nota. */
  async function save(url: string, external = false) {
    saving = [...saving, url]
    message = ''
    try {
      const row = await api.savePost(url, i18n.lang)
      if (!external || !selectedId) selectPost(row.id)
      message = t(row.status === 'ok' ? 'msg.saved' : 'msg.saved_partial', { user: row.handle })
    } catch (e) {
      message = t('msg.save_failed', { error: errorParts(e).text })
      if (external) await api.showWindow()
    } finally {
      saving = saving.filter((u) => u !== url)
      await refresh()
    }
  }

  // ---- envíos desde el navegador: de uno en uno, para que dos del mismo post no pisen su .part ----
  let queue = Promise.resolve()
  function drainIncoming() {
    queue = queue
      .then(async () => {
        for (const url of await api.takeIncoming()) await save(url, true)
      })
      .catch((e) => void (message = errorText(e)))
  }
  onMount(() => {
    // primero escuchar y después vaciar: lo que llegue entre medias no se pierde
    const listening = api.onIncoming(drainIncoming)
    listening.then(drainIncoming, (e) => (message = errorText(e)))
    return () => void listening.then((stop) => stop())
  })

  async function retry(id: string) {
    if (!isCurrentPost(id) || detail?.post.status === 'ok') return
    message = t('msg.retrying')
    try {
      const row = await api.retryPost(id, i18n.lang)
      message = t(row.status === 'ok' ? 'msg.retry_ok' : 'msg.retry_partial')
    } catch (e) {
      message = t('msg.retry_failed', { error: errorParts(e).text })
    }
    await refresh()
    if (selectedId === id) await loadDetail(id)
  }

  function openFolder(id: string) {
    if (selectedId === id) api.openFolder(id).catch((e) => (message = errorText(e)))
  }

  function openOnX(id: string) {
    if (isCurrentPost(id)) api.openOnX(id).catch((e) => (message = errorText(e)))
  }

  // ---- entrada: un enlace pegado se guarda al momento; uno tecleado espera a Enter; lo demás busca ----
  function onInput(e: Event) {
    if (!api.looksLikePostUrl(input)) {
      filter.q = input.trim() || undefined
    } else if ((e as InputEvent).inputType === 'insertFromPaste') {
      filter.q = undefined
      save(input.trim())
      input = ''
      // Ctrl+V enfocó el campo para que WebKitGTK pegara; al guardar devolvemos el foco fuera para no atrapar los atajos
      field.blur()
    }
  }

  function onSubmit(e: SubmitEvent) {
    e.preventDefault()
    if (api.looksLikePostUrl(input)) {
      filter.q = undefined
      save(input.trim())
      input = ''
    }
    field.blur()
  }

  function setFilter(patch: Filter) {
    filter = { q: filter.q, from: filter.from, to: filter.to, ...patch }
  }

  function move(step: number) {
    if (!posts.length) return
    const i = posts.findIndex((p) => p.id === selectedId)
    const next = posts[Math.max(0, Math.min(posts.length - 1, i + step))]
    selectPost(next.id)
    rows[next.id]?.focus()
    rows[next.id]?.scrollIntoView({ block: 'nearest' })
  }

  const typing = (t: EventTarget | null) =>
    t instanceof HTMLInputElement ||
    t instanceof HTMLTextAreaElement ||
    t instanceof HTMLSelectElement ||
    (t instanceof HTMLElement && t.isContentEditable)
  const inDialog = () => document.querySelector('dialog[open]') !== null

  function onKey(e: KeyboardEvent) {
    if (e.defaultPrevented) return
    if (typing(e.target) || inDialog()) {
      if (e.key === 'Escape' && !inDialog() && e.target instanceof HTMLElement) e.target.blur()
      return
    }
    // Ctrl+V fuera de un campo: WebKitGTK no dispara `paste` sin un campo editable enfocado,
    // así que se enfoca el campo ANTES de que el navegador pegue y el texto cae ahí (ver onInput).
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'v') {
      field.focus()
      field.select()
      return
    }
    if (e.ctrlKey || e.metaKey || e.altKey) return
    const actions: Record<string, () => void> = {
      j: () => move(1),
      ArrowDown: () => move(1),
      k: () => move(-1),
      ArrowUp: () => move(-1),
      '/': () => {
        field.focus()
        field.select()
      },
      o: () => selectedId && openFolder(selectedId),
      r: () => selectedId && retry(selectedId),
      f: () => currentOrganizer()?.toggleFavorite(),
      t: () => currentOrganizer()?.focusTags(),
      m: () => currentOrganizer()?.focusCollection(),
      n: () => currentOrganizer()?.focusNote(),
    }
    // Bloq Mayús o Shift mandan la letra en mayúscula (como se pinta en el pie); normalizamos a minúscula.
    const key = e.key.length === 1 ? e.key.toLowerCase() : e.key
    const action = actions[key]
    if (action) {
      e.preventDefault()
      action()
    }
  }

  // ---- formato ----
  const mediaLabel = (p: PostRow) =>
    [...p.media_kinds.map((k) => t(`media.${k}`)), p.has_attachments ? t('media.document') : ''].filter(Boolean).join(', ') ||
    (p.status === 'error' ? '' : t('media.text'))
  // color estable por autor: el mismo @usuario siempre tiene el mismo círculo
  const hue = (handle: string) => [...handle].reduce((a, c) => (a * 31 + c.charCodeAt(0)) % 360, 7)
  const queueLabel = (url: string) => {
    const user = url.match(/\.com\/([^/]+)\/(?:status|article)/i)?.[1]
    return user && user !== 'i' ? t('list.saving_user', { user }) : t('list.saving')
  }
  const fileState = (f: Detail['files'][number]) =>
    f.status === 'ok' ? t('read.downloaded') : f.status === 'skipped' ? t('read.skipped', { why: errorText(f.error) }) : `✕ ${errorText(f.error)}`
</script>

<svelte:window onkeydown={onKey} />

{#snippet translated(text: string, tr: Translation)}
  <div class="translation" lang={tr.lang}>
    <p>{text}</p>
    <small>{t('read.translated_by', { from: langName(tr.source_lang) })}</small>
  </div>
{/snippet}

{#snippet keyed(text: string)}
  {#each withKeys(text) as part}{#if part.key}<kbd>{part.text}</kbd>{:else}{part.text}{/if}{/each}
{/snippet}

<div class="app">
  <div class="top">
  <form class="cmd" onsubmit={onSubmit}>
    <label class="field">
      <input
        bind:this={field}
        bind:value={input}
        oninput={onInput}
        placeholder={t('cmd.placeholder')}
        aria-label={t('cmd.label')}
      />
      <kbd>/</kbd>
    </label>
    <button class="btn primary" disabled={!api.looksLikePostUrl(input)}>{t('cmd.save')}</button>
    <button type="button" class="btn" onclick={() => integration?.show()}>{xConnected ? t('x.connected') : t('x.menu')}</button>
    <button type="button" class="btn" onclick={() => phone?.show()}>{t('phone.menu')}</button>
    <TranslateAll onmessage={(m) => (message = m)} ondone={() => translationsVersion++} />
    <Backup onmessage={(m) => (message = m)} ondone={reload} />
    <select class="btn" bind:value={view} aria-label={t('view.label')} title={t('view.label')}>
      <option value="bandeja">{t('view.bandeja')}</option>
      <option value="mesa">{t('view.mesa')}</option>
    </select>
    <select class="btn" bind:value={theme} aria-label={t('theme.label')} title={t('theme.label')}>
      <option value="">{t('theme.system')}</option>
      {#each THEMES as id (id)}<option value={id}>{themeName[id]()}</option>{/each}
    </select>
    <button type="button" class="btn" lang={i18n.lang === 'es' ? 'en' : 'es'} onclick={() => setLang(i18n.lang === 'es' ? 'en' : 'es')}>{t('cmd.other_lang')}</button>
  </form>
  <Phone bind:this={phone} />
  <Updater onmessage={(m) => (message = m)} />
  <Integration bind:this={integration} bind:connected={xConnected} onmessage={(m) => (message = m)} />
  </div>

  <div class="panes" class:mesa={view === 'mesa'}>
    <nav class="side" aria-label={t('side.label')}>
      <button aria-pressed={!filter.status && !filter.kind && !filter.handle && !filter.favorite && filter.collection_id == null && filter.tag_id == null} onclick={() => setFilter({})}>
        {t('side.all')} <span>{total}</span>
      </button>
      <button aria-pressed={!!filter.favorite} onclick={() => setFilter({ favorite: true })}>
        ★ {t('side.favorites')} <span>{counts.favorites}</span>
      </button>
      <button aria-pressed={filter.status === 'partial'} onclick={() => setFilter({ status: 'partial' })}>
        {t('side.partial')} <span>{counts.partial}</span>
      </button>
      <button aria-pressed={filter.status === 'error'} onclick={() => setFilter({ status: 'error' })}>
        {t('side.error')} <span>{counts.error}</span>
      </button>
      <div class="side-head">
        <h2>{t('side.collections')}</h2>
        <button class="add" aria-label={t('side.new_collection')} title={t('side.new_collection')} onclick={() => (newCollection = '')}>+</button>
      </div>
      {#if newCollection !== null}
        <input class="new" use:focusOnMount bind:value={newCollection} onkeydown={addCollection} onblur={() => (newCollection = null)} placeholder={t('side.new_collection')} aria-label={t('side.new_collection')} />
      {/if}
      {#each counts.collections as c (c.id)}
        {#if editing?.kind === 'collection' && editing.id === c.id}
          <NameEditor
            name={c.name}
            deleteHint={t('edit.delete_collection_hint')}
            onrename={(name) => organize(api.renameCollection(c.id, name))}
            ondelete={() => removeCollection(c.id)}
            onclose={() => (editing = null)}
          />
        {:else}
          <button
            id="collection-{c.id}"
            aria-pressed={filter.collection_id === c.id}
            title={t('side.edit_hint').replace(/[[\]]/g, '')}
            onclick={() => setFilter({ collection_id: c.id })}
            ondblclick={() => (editing = { kind: 'collection', id: c.id })}
            onkeydown={(e) => onSideKey(e, 'collection', c.id)}
          >
            <span class="name">{c.name}</span> <span>{c.count}</span>
          </button>
        {/if}
      {/each}
      <h2>{t('side.tags')}</h2>
      {#if counts.tags.length}
        <div class="tag-list">
          {#each counts.tags as tag (tag.id)}
            {#if editing?.kind === 'tag' && editing.id === tag.id}
              <NameEditor
                name={tag.name}
                color={tag.color}
                deleteHint={t('edit.delete_tag_hint')}
                onrename={(name) => organize(api.renameTag(tag.id, name))}
                oncolor={(color) => organize(api.setTagColor(tag.id, color)).then(() => (editing = { kind: 'tag', id: tag.id }))}
                ondelete={() => removeTag(tag.id)}
                onclose={() => (editing = null)}
              />
            {:else}
              <button
                class="tag"
                aria-pressed={filter.tag_id === tag.id}
                title={t('side.edit_hint_tag').replace(/[[\]]/g, '')}
                onclick={() => setFilter({ tag_id: tag.id })}
                ondblclick={() => (editing = { kind: 'tag', id: tag.id })}
                onkeydown={(e) => onSideKey(e, 'tag', tag.id)}
              >
                <i class="tag-dot" style:background={api.tagColor(tag.color)} aria-hidden="true"></i>{tag.name} <span>{tag.count}</span>
              </button>
            {/if}
          {/each}
        </div>
      {:else}
        <p class="hint">{@render keyed(t('side.no_tags'))}</p>
      {/if}
      <h2>{t('side.by_type')}</h2>
      {#each KINDS as kind}
        <button aria-pressed={filter.kind === kind} onclick={() => setFilter({ kind })}>{t(`kind.${kind}`)}</button>
      {/each}
      {#if counts.authors.length}
        <h2>{t('side.authors')}</h2>
        {#each counts.authors as a}
          <button aria-pressed={filter.handle === a.handle} onclick={() => setFilter({ handle: a.handle })} title={a.name}>
            <span class="handle"><i class="dot" style="background: hsl({hue(a.handle)} 32% 46%)" aria-hidden="true"></i><span class="name">{a.handle}</span></span>
            <span>{a.count}</span>
          </button>
        {/each}
      {/if}
      <details open={!!(filter.from || filter.to)}>
        <summary>{t('side.date', { range: filter.from || filter.to ? t('side.date_range', { from: filter.from ?? '…', to: filter.to ?? '…' }) : t('side.date_any') })}</summary>
        <label>{t('side.from')} <input type="date" bind:value={filter.from} /></label>
        <label>{t('side.to')} <input type="date" bind:value={filter.to} /></label>
        {#if filter.from || filter.to}
          <button class="btn" onclick={() => (filter = { ...filter, from: undefined, to: undefined })}>{t('side.clear_dates')}</button>
        {/if}
      </details>
    </nav>

    <section class="list" aria-label={t('list.label')}>
      <div class="list-head">
        <h1>{title}</h1>
        <small>{filter.q ? t('list.searching', { q: filter.q }) : t('list.newest')}</small>
      </div>
      {#each saving as url}
        <div class="queue" role="status">{queueLabel(url)}<div class="bar"><i></i></div></div>
      {/each}
      <div role="listbox" aria-label={t('list.items_label')}>
        {#each posts as p, i (p.id)}
          {#if view === 'mesa'}
          <!-- tira de negativos: número de fotograma, un fotograma por medio, marca de lápiz si no está completo -->
          <div
            bind:this={rows[p.id]}
            class="strip"
            role="option"
            tabindex={p.id === selectedId || (!selectedId && p === posts[0]) ? 0 : -1}
            aria-selected={p.id === selectedId}
            onclick={() => selectPost(p.id)}
            onkeydown={(e) => e.key === 'Enter' && selectPost(p.id)}
          >
            <!-- ponytail: número = posición en la lista actual, no un contador global de la bóveda -->
            <span class="num" aria-hidden="true">{posts.length - i}</span>
            <div class="frames">
              {#each p.media_kinds as k}<span class="frame">{k === 'video' ? '▶ ' : ''}{t(`media.${k}`)}</span>{/each}
              {#if p.has_attachments}<span class="frame">{t('media.document')}</span>{/if}
              {#if !p.media_kinds.length && !p.has_attachments}<span class="frame text">{p.text || errorParts(p.error).text}</span>{/if}
            </div>
            <div class="caption">
              <b>{p.handle ? `@${p.handle}` : t('list.post_id', { id: p.id })}</b>
              <span class="t">{p.text || errorParts(p.error).text}</span>
              {#if p.favorite}<span aria-label={t('org.favorite')}>★</span>{/if}
            </div>
            {#if p.status !== 'ok'}
              <svg class="mark {p.status}" viewBox="0 0 64 40" aria-hidden="true">
                {#if p.status === 'error'}<path d="M6 6 L58 34 M58 6 L8 35" />{:else}<path d="M6 20 C 8 4, 56 2, 58 18 C 60 36, 10 40, 8 22" />{/if}
              </svg>
              <span class="mark-label {p.status}">{status(p.status)}</span>
            {/if}
          </div>
          {:else}
          <div
            bind:this={rows[p.id]}
            class="row"
            role="option"
            tabindex={p.id === selectedId || (!selectedId && p === posts[0]) ? 0 : -1}
            aria-selected={p.id === selectedId}
            onclick={() => selectPost(p.id)}
            onkeydown={(e) => e.key === 'Enter' && selectPost(p.id)}
          >
            <span class="who">{p.handle ? `@${p.handle}` : t('list.post_id', { id: p.id })}</span><time>{formatDate(p.created_at)}</time>
            <p>{p.text || errorParts(p.error).text}</p>
            <div class="meta">{#if p.favorite}<span class="fav" aria-label={t('org.favorite')}>★</span>{/if}<span>{mediaLabel(p)}</span><span class="st {p.status}">{status(p.status)}</span></div>
          </div>
          {/if}
        {:else}
          <p class="empty">
            {#if filter.collection_id != null && !filter.q}
              {@render keyed(t('list.empty_collection'))}
            {:else if filter.q || filter.kind || filter.handle || filter.status || filter.from || filter.to || filter.favorite || filter.tag_id != null}
              {t('list.no_match')}
            {:else}
              {@render keyed(t('list.empty'))}
            {/if}
          </p>
        {/each}
      </div>
    </section>

    <article class="read" aria-label={t('read.label')}>
      {#if detail}
        {@const p = detail.post}
        <header>
          <i class="dot big" style="background: hsl({hue(p.handle || p.id)} 32% 46%)" aria-hidden="true">{(p.author_name || '?')[0]}</i>
          <div>
            <b>{p.author_name || t('list.post_id', { id: p.id })}</b>
            <span>{p.handle ? `@${p.handle}, ${formatDate(p.created_at, true)}` : p.url}</span>
          </div>
          <div class="btns">
            {#if p.status !== 'ok'}<button class="btn primary" onclick={() => retry(p.id)}>{t('read.retry')}</button>{/if}
            {#if p.dir}<button class="btn" onclick={() => openFolder(p.id)}>{t('read.open_folder')}</button>{/if}
            {#if p.text || p.quoted_text}
              <button class="btn" disabled={translating} onclick={() => toggleTranslation(p.id)}>
                {translating ? t('read.translating') : showTr ? t('read.hide_translation') : t('read.translate')}
              </button>
            {/if}
            <button class="btn" onclick={() => openOnX(p.id)}>{t('read.view_on_x')}</button>
          </div>
        </header>
        {#if p.status !== 'error' || p.dir}
          {#key p.id}
            <Organizer bind:this={organizers[p.id]} {detail} collections={counts.collections} allTags={counts.tags} onchange={reload} onerror={(m) => (message = m)} />
          {/key}
        {/if}
        {#if p.error}
          {@const err = errorParts(p.error)}
          <div class="alert" role="alert">
            <p><b class="st {p.status}">{status(p.status)}.</b> {err.text}</p>
            {#if err.detail}<p class="detail">{t('read.details', { detail: err.detail })}</p>{/if}
          </div>
        {/if}
        {#if detail.article}
          <ArticleReader article={detail.article} files={detail.files} dir={p.dir} onerror={(error) => (message = errorText(error))} />
        {:else if p.text}
          <p class="body">{p.text}</p>
        {/if}
        {#if showTr?.text}{@render translated(showTr.text, showTr)}{/if}
        {#if !detail.article && media.length && p.dir}
          <Gallery id={p.id} dir={p.dir} files={media} />
        {/if}
        {#if p.quoted_handle}
          <div class="quoted">
            <b>{t('read.quoting', { user: p.quoted_handle })}</b>
            <p>{p.quoted_text}</p>
            {#if showTr?.quoted_text}{@render translated(showTr.quoted_text, showTr)}{/if}
          </div>
        {/if}
        {#if detail.files.length}
          <table>
            <caption>{t('read.files')}</caption>
            <thead><tr><th>{t('read.file')}</th><th>{t('read.state')}</th><th class="num">{t('read.size')}</th></tr></thead>
            <tbody>
              {#each detail.files as f}
                <tr>
                  <td>{f.path}</td>
                  <td class:st={f.status !== 'ok'} class:error={f.status === 'error'}>{fileState(f)}</td>
                  <td class="num">{f.status === 'ok' ? formatSize(f.size) : ''}</td>
                </tr>
              {/each}
              <tr><td>post.json</td><td>{t('read.source', { source: p.source || t('read.source_none') })}</td><td class="num"></td></tr>
            </tbody>
          </table>
        {/if}
      {:else}
        <div class="empty">
          <p>{@render keyed(t('read.pick'))}</p>
          <p>{@render keyed(t('read.how_to_save'))}</p>
        </div>
      {/if}
    </article>
  </div>

  <footer class="keys" aria-label={t('keys.label')}>
    <span><kbd>J</kbd> <kbd>K</kbd> {t('keys.nav')}</span>
    <span><kbd>/</kbd> {t('keys.search')}</span>
    <span><kbd>Ctrl</kbd> <kbd>V</kbd> {t('keys.save')}</span>
    <span><kbd>O</kbd> {t('keys.open')}</span>
    <span><kbd>R</kbd> {t('keys.retry')}</span>
    <span><kbd>F</kbd> {t('keys.favorite')}</span>
    <span><kbd>T</kbd> {t('keys.tags')}</span>
    <span><kbd>M</kbd> {t('keys.collection')}</span>
    <span><kbd>N</kbd> {t('keys.note')}</span>
    <span class="msg" role="status" aria-live="polite">{message}</span>
  </footer>
</div>

<style>
  .app { display: grid; grid-template-rows: auto minmax(0, 1fr) auto; height: 100vh; }

  .cmd { display: flex; gap: 10px; align-items: center; padding: 10px 14px; border-bottom: 1px solid var(--line); background: var(--pane); }
  .field { flex: 1; display: flex; align-items: center; gap: 8px; background: var(--paper); border: 1px solid var(--line); border-radius: 6px; padding: 7px 10px; }
  .field:focus-within { border-color: var(--accent); }
  .field input { flex: 1; border: 0; outline: none; background: transparent; min-width: 0; }

  .panes { display: grid; grid-template-columns: 220px 400px minmax(0, 1fr); min-height: 0; }
  /* Mesa de luz: la lista es la hoja de contactos y se lleva el centro; el lector hace de lupa a la derecha.
     La película es siempre oscura, en cualquier tema: sus colores son fijos (los del mockup). */
  .panes.mesa { grid-template-columns: 210px minmax(0, 1fr) minmax(380px, 38%); }
  .panes.mesa .list { background: var(--bg); }
  .panes.mesa [role='listbox'] { padding: 14px 18px 32px; }
  .strip { position: relative; display: grid; grid-template-columns: 46px minmax(0, 1fr); margin-bottom: 14px; border-radius: 2px; background: #2b3136; color: #e9eef1; cursor: pointer; }
  .strip:hover .frames { filter: brightness(1.08); }
  .strip[aria-selected='true'] { box-shadow: 0 0 0 3px var(--ring, var(--accent)); }
  .strip .num {
    grid-row: span 2; writing-mode: vertical-rl; transform: rotate(180deg); display: flex; align-items: center; justify-content: center;
    font-weight: 700; font-size: 20px; color: #f0c64a; font-variant-numeric: tabular-nums;
    /* perforaciones de la película */
    background: radial-gradient(circle, var(--bg) 3px, transparent 3.5px) 7px 0 / 46px 16px repeat-y;
  }
  .strip .frames { display: flex; gap: 6px; padding: 10px 84px 0 10px; overflow-x: auto; }
  .strip .frame { flex: none; width: 120px; aspect-ratio: 4 / 3; display: grid; place-items: center; border-radius: 2px; background: #3a4248; font-size: 13px; font-weight: 600; }
  .strip .frame.text { width: 220px; aspect-ratio: auto; height: 90px; place-items: start; padding: 8px 10px; background: #eef2f4; color: #1b2228; font-weight: 400; line-height: 1.35; overflow: hidden; display: -webkit-box; -webkit-line-clamp: 4; line-clamp: 4; -webkit-box-orient: vertical; overflow-wrap: anywhere; }
  .strip .caption { display: flex; gap: 12px; align-items: baseline; min-width: 0; padding: 8px 12px 10px; font-size: 13px; }
  .strip .caption .t { flex: 1; min-width: 0; color: #b9c3ca; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  /* marca de lápiz graso: ✕ roja = error, círculo amarillo = parcial; la palabra va siempre al lado */
  .strip .mark { position: absolute; right: 12px; top: 10px; width: 60px; height: 38px; fill: none; stroke-linecap: round; stroke-width: 4; pointer-events: none; }
  .strip .mark.error { stroke: #f06060; }
  .strip .mark.partial { stroke: #f0b840; stroke-width: 3.5; }
  .strip .mark-label { position: absolute; right: 10px; top: 50px; font-size: 12px; font-weight: 700; transform: rotate(-4deg); }
  .strip .mark-label.error { color: #f06060; }
  .strip .mark-label.partial { color: #f0b840; }
  .side, .list { border-right: 1px solid var(--line); overflow-y: auto; }

  .side { background: var(--pane); padding: 12px 8px; }
  .side h2 { font-size: 13px; color: var(--muted); font-weight: 500; margin: 14px 8px 4px; }
  .side > button { display: flex; width: 100%; justify-content: space-between; gap: 8px; padding: 5px 8px; border: 0; border-radius: 6px; background: none; text-align: left; cursor: pointer; }
  .side > button:hover { background: var(--paper); }
  .side > button[aria-pressed='true'] { background: var(--accent-soft); color: var(--accent); font-weight: 700; }
  .side > button > span:last-child { color: var(--muted); font-variant-numeric: tabular-nums; }
  .side-head { display: flex; justify-content: space-between; align-items: center; margin-right: 4px; }
  .side-head .add { border: 1px solid var(--line); background: var(--paper); border-radius: 6px; width: 24px; height: 24px; line-height: 1; cursor: pointer; margin-top: 10px; }
  .side .new { display: block; width: 100%; margin: 2px 0 6px; background: var(--paper); border: 1px solid var(--accent); border-radius: 6px; padding: 4px 8px; }
  .side .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tag-list { display: flex; flex-wrap: wrap; gap: 5px; padding: 0 4px; }
  .tag-list :global(.editor) { flex-basis: 100%; }
  .side { min-width: 0; }
  .tag { display: inline-flex; align-items: center; gap: 5px; border: 1px solid var(--line); background: var(--paper); border-radius: 999px; padding: 2px 9px; font-size: 14px; cursor: pointer; }
  .tag span { color: var(--muted); font-variant-numeric: tabular-nums; }
  .tag[aria-pressed='true'] { border-color: var(--accent); background: var(--accent-soft); color: var(--accent); font-weight: 700; }
  .hint { color: var(--muted); font-size: 13px; margin: 0 8px; }
  .fav { color: var(--warn); }
  .handle { display: flex; gap: 8px; align-items: center; min-width: 0; }
  .handle .name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .side details { margin: 14px 8px 0; font-size: 14px; }
  .side summary { color: var(--muted); cursor: pointer; }
  .side details label { display: block; margin-top: 6px; }
  .side details input { display: block; width: 100%; margin-top: 2px; background: var(--paper); border: 1px solid var(--line); border-radius: 6px; padding: 4px 6px; }
  .side details .btn { margin-top: 8px; padding: 4px 10px; }

  .list { background: var(--paper); }
  .list-head { display: flex; justify-content: space-between; align-items: baseline; gap: 8px; padding: 10px 14px; border-bottom: 1px solid var(--line); position: sticky; top: 0; background: var(--paper); z-index: 1; }
  .list-head h1 { margin: 0; font-size: 17px; }
  .list-head small { color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .queue { padding: 10px 14px; border-bottom: 1px solid var(--line); background: var(--accent-soft); font-size: 14px; }
  .queue .bar { height: 4px; background: var(--line); border-radius: 2px; margin-top: 6px; overflow: hidden; }
  /* no hay progreso real que mostrar: una barra que va y viene dice "trabajando" sin inventarse un porcentaje */
  .queue .bar i { display: block; height: 100%; width: 30%; background: var(--accent); animation: slide 1.2s ease-in-out infinite alternate; }
  @keyframes slide { from { transform: translateX(0); } to { transform: translateX(233%); } }

  .row { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 2px 10px; padding: 11px 14px 11px 12px; border-bottom: 1px solid var(--line); border-left: 4px solid transparent; cursor: pointer; }
  .row:hover { background: var(--pane); }
  .row[aria-selected='true'] { background: var(--accent-soft); border-left-color: var(--accent); }
  .row .who { font-weight: 700; overflow: hidden; text-overflow: ellipsis; }
  .row time { color: var(--muted); font-size: 13px; font-variant-numeric: tabular-nums; }
  .row p { grid-column: 1 / -1; margin: 0; color: var(--muted); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; overflow-wrap: anywhere; }
  .row .meta { grid-column: 1 / -1; display: flex; gap: 12px; font-size: 13px; color: var(--muted); margin-top: 3px; }
  .empty { padding: 18px 14px; color: var(--muted); max-width: 46ch; }

  .read { overflow-y: auto; padding: 22px 32px 40px; background: var(--pane); }
  .read header { display: flex; gap: 12px; align-items: center; margin-bottom: 14px; flex-wrap: wrap; }
  .dot.big { width: 44px; height: 44px; font-size: 18px; }
  .read header b { font-size: 18px; display: block; }
  .read header span { color: var(--muted); }
  .read header .btns { margin-left: auto; display: flex; gap: 8px; }
  .alert { max-width: 62ch; background: var(--err-soft); border-radius: 6px; padding: 10px 12px; margin-bottom: 16px; }
  .alert p { margin: 0; }
  .alert .detail { margin-top: 6px; font-size: 13px; color: var(--muted); overflow-wrap: anywhere; }
  /* ponytail: Atkinson y Noto a 400 se ven seminegrita en WebKitGTK; el texto largo va más fino. Ajuste de Apariencia cuando haga falta. */
  .body, .quoted p, .translation p { font-family: var(--read-font); font-weight: var(--read-weight); }
  .body { font-size: 18px; line-height: 1.6; max-width: 62ch; margin: 0 0 18px; white-space: pre-wrap; overflow-wrap: anywhere; }
  .quoted { border: 1px solid var(--line); border-radius: 8px; padding: 12px 14px; max-width: 620px; background: var(--paper); margin-bottom: 22px; }
  .translation { border-left: 3px solid var(--accent); padding: 2px 0 2px 12px; margin: 0 0 18px; max-width: 62ch; }
  .translation p { margin: 0; white-space: pre-wrap; overflow-wrap: anywhere; }
  .translation small { color: var(--muted); font-size: 13px; }
  .quoted .translation { margin: 10px 0 0; }
  .quoted b { font-size: 14px; }
  .quoted p { margin: 4px 0 0; color: var(--muted); white-space: pre-wrap; overflow-wrap: anywhere; }
  table { border-collapse: collapse; width: 100%; max-width: 720px; font-size: 14px; }
  caption { text-align: left; font-weight: 700; padding-bottom: 6px; }
  td, th { text-align: left; padding: 7px 8px; border-top: 1px solid var(--line); font-weight: 400; overflow-wrap: anywhere; }
  th { color: var(--muted); font-weight: 500; }
  .num { text-align: right; font-variant-numeric: tabular-nums; color: var(--muted); white-space: nowrap; }

  .keys { display: flex; gap: 18px; padding: 6px 14px; border-top: 1px solid var(--line); background: var(--pane); font-size: 13px; color: var(--muted); flex-wrap: wrap; }
  .msg { margin-left: auto; color: var(--ink); }

  @media (max-width: 1100px) { .panes { grid-template-columns: 180px 320px minmax(0, 1fr); } .read { padding: 18px 20px 32px; } }
  @media (max-width: 1100px) { .panes.mesa { grid-template-columns: 180px minmax(0, 1fr) 340px; } .strip .frame { width: 96px; } }
</style>
