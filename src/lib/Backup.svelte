<script lang="ts">
  // Menú "Copia de seguridad": exportar la bóveda a un .zip o importar uno (fusiona, nunca pisa).
  // <details> nativo: se abre y cierra con teclado y ratón sin código, también en WebKitGTK.
  import { ask, message, open, save } from '@tauri-apps/plugin-dialog'
  import { onMount } from 'svelte'
  import * as api from './api'
  import { errorText, i18n, t } from './i18n.svelte'

  let { onmessage, ondone }: { onmessage: (msg: string) => void; ondone: () => void } = $props()

  let withMedia = $state(true)
  let withVideos = $state(true)
  let busy = $state(false)
  let menu: HTMLDetailsElement

  // Progreso que manda Rust ("backup-progress"): al importar en bytes, al exportar en posts.
  // El tiempo restante sale de lo que se lleva tardado: ritmo medio × lo que falta.
  let prog = $state<{ done: number; total: number; started: number; now: number } | null>(null)
  let importing = $state(false)
  onMount(() => {
    const listening = api.onBackupProgress((done, total) => {
      const now = Date.now()
      prog = { done, total, started: prog?.started ?? now, now }
    })
    return () => void listening.then((stop) => stop())
  })
  // Intl pone el % al estilo de cada idioma ("42 %" / "42%"); en los textos de i18n no puede ir (ver check-i18n)
  const percent = $derived(
    (prog && prog.total ? Math.floor((prog.done / prog.total) * 100) / 100 : 0).toLocaleString(i18n.lang, { style: 'percent' }),
  )
  const eta = $derived.by(() => {
    if (!prog || !prog.done || prog.now - prog.started < 3000) return t('backup.eta_calc')
    const left = ((prog.now - prog.started) / prog.done) * (prog.total - prog.done) / 1000
    if (left < 60) return t('backup.eta_soon')
    const min = Math.round(left / 60)
    return min < 60 ? t('backup.eta_min', { min }) : t('backup.eta_h', { h: Math.floor(min / 60), min: min % 60 })
  })
  const zip = [{ name: 'Zip', extensions: ['zip'] }]

  async function run(work: () => Promise<string | null>) {
    menu.open = false
    busy = true
    prog = null
    try {
      const msg = await work()
      if (msg) onmessage(msg)
    } catch (e) {
      onmessage(errorText(e))
    } finally {
      busy = false
      prog = null
    }
  }

  const exportVault = () =>
    run(async () => {
      // dejar fuera contenido: la copia ya no basta si el post desaparece de X
      if ((!withMedia || !withVideos) && !(await ask(t('backup.warn_partial'), { kind: 'warning' }))) return null
      const dest = await save({ defaultPath: `mirlo-export-${new Date().toISOString().slice(0, 10)}.zip`, filters: zip })
      if (!dest) return null
      importing = false
      onmessage(t('backup.exporting'))
      const r = await api.exportVault(dest, withMedia, withMedia && withVideos)
      return t('backup.exported', { posts: r.posts, files: r.files })
    })

  const importVault = () =>
    run(async () => {
      const src = await open({ multiple: false, directory: false, filters: zip })
      if (!src) return null
      importing = true
      onmessage(t('backup.importing'))
      const r = await api.importVault(src)
      ondone()
      const parts = [t('backup.imported', { added: r.added, merged: r.merged })]
      if (r.bad_hash.length) parts.push(t('backup.bad_hash', { n: r.bad_hash.length }))
      if (r.errors.length) {
        parts.push(t('backup.errors', { n: r.errors.length, first: r.errors[0] }))
        // todos, no solo el primero. Sin "%": el diálogo nativo de Linux lo lee como printf (ver i18n)
        const list = r.errors.slice(0, 30).join('\n') + (r.errors.length > 30 ? `\n… +${r.errors.length - 30}` : '')
        await message(`${t('backup.errors_title', { n: r.errors.length })}\n\n${list}`.replaceAll('%', '％'), { kind: 'warning' })
      }
      return parts.join(' ')
    })
</script>

<details class="backup" data-menu bind:this={menu}>
  <summary class="btn" aria-busy={busy}>
    {busy && prog ? t(importing ? 'backup.progress_import' : 'backup.progress_export', { pct: percent, eta }) : busy ? t('backup.menu') + '…' : t('backup.menu')}
  </summary>
  {#if busy && prog}<progress class="bar" max={prog.total || 1} value={prog.done} aria-label={t(importing ? 'backup.progress_import' : 'backup.progress_export', { pct: percent, eta })}></progress>{/if}
  <div class="panel">
    <label><input type="checkbox" bind:checked={withMedia} /> {t('backup.with_media')}</label>
    <label class="sub"><input type="checkbox" bind:checked={withVideos} disabled={!withMedia} /> {t('backup.with_videos')}</label>
    <button type="button" class="btn" disabled={busy} onclick={exportVault}>{t('backup.export')}</button>
    <button type="button" class="btn" disabled={busy} onclick={importVault}>{t('backup.import')}</button>
  </div>
</details>

<style>
  .backup { position: relative; }
  summary { list-style: none; cursor: pointer; }
  summary::-webkit-details-marker { display: none; }
  .panel { position: absolute; right: 0; top: calc(100% + 6px); z-index: 10; display: grid; gap: 8px; width: max-content; padding: 10px; border: 1px solid var(--line); border-radius: 8px; background: var(--paper); box-shadow: 0 6px 20px rgb(0 0 0 / 0.18); }
  label { display: flex; gap: 6px; align-items: center; font-size: 14px; }
  .bar { position: absolute; left: 0; right: 0; bottom: -6px; width: 100%; height: 4px; }
  .sub { padding-left: 22px; }
  .sub:has(:disabled) { opacity: 0.5; }
  .panel .btn { justify-self: stretch; }
</style>
