<script lang="ts">
  // Aviso de versión nueva. Al abrir Mirlo pregunta a GitHub por latest.json (lo sube el workflow
  // de Release); si hay versión nueva y su firma cuadra con la clave pública de tauri.conf.json,
  // ofrece instalarla. Cada instalación se actualiza con su formato: .deb, .rpm, AppImage, MSI, NSIS o .app.
  // Sin red o sin release nueva no dice nada: no es un error que deba ver la persona.
  import { onMount } from 'svelte'
  import { check, type Update } from '@tauri-apps/plugin-updater'
  import { relaunch } from '@tauri-apps/plugin-process'
  import { errorText, t } from './i18n.svelte'

  let { onmessage }: { onmessage: (msg: string) => void } = $props()

  let dialog: HTMLDialogElement
  let update = $state<Update | null>(null)
  let progress = $state<number | null>(null) // 0–100 mientras descarga; null antes de empezar
  // .deb y .rpm se instalan con dpkg/rpm: el sistema pide la contraseña en su propia ventana (pkexec)
  const linux = navigator.userAgent.includes('Linux')

  // Mirlo vive en la bandeja y casi nunca se reinicia: además de al abrir, vuelve a mirar cada 6 horas.
  // «Más tarde» significa eso: el aviso vuelve en la siguiente comprobación.
  const EVERY = 6 * 60 * 60 * 1000

  async function lookForUpdate() {
    if (dialog.open || progress !== null) return // ya se está mostrando o instalando
    try {
      const found = await check()
      if (found) {
        update = found
        dialog.showModal()
      }
    } catch {
      // ponytail: sin red, sin latest.json o en `tauri dev`: se calla y lo vuelve a mirar en la siguiente vuelta
    }
  }

  onMount(() => {
    // unos segundos después de abrir: que la bóveda cargue primero
    const first = setTimeout(lookForUpdate, 4000)
    const again = setInterval(lookForUpdate, EVERY)
    return () => {
      clearTimeout(first)
      clearInterval(again)
    }
  })

  async function install() {
    if (!update) return
    let total = 0
    let got = 0
    progress = 0
    try {
      await update.downloadAndInstall((e) => {
        if (e.event === 'Started') total = e.data.contentLength ?? 0
        else if (e.event === 'Progress') {
          got += e.data.chunkLength
          progress = total ? Math.round((got / total) * 100) : null
        }
      })
      await relaunch()
    } catch (e) {
      progress = null
      dialog.close()
      onmessage(t('update.failed', { error: errorText(e) }))
    }
  }
</script>

<!-- con la descarga en marcha, Esc no cierra: el instalador ya está trabajando -->
<dialog bind:this={dialog} aria-labelledby="update-title" oncancel={(e) => progress !== null && e.preventDefault()}>
  {#if update}
    <h2 id="update-title">{t('update.title', { version: update.version })}</h2>
    <p>{t('update.body', { current: update.currentVersion })}</p>
    {#if linux}<p class="hint">{t('update.linux_password')}</p>{/if}
    {#if progress !== null}
      <div class="bar" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={progress} aria-label={t('update.downloading')}>
        <i style:width="{progress}%"></i>
      </div>
      <p class="hint" role="status">{t('update.downloading')} {progress}%</p>
    {:else}
      <div class="actions">
        <form method="dialog"><button class="btn">{t('update.later')}</button></form>
        <button class="btn primary" onclick={install}>{t('update.install')}</button>
      </div>
    {/if}
  {/if}
</dialog>

<style>
  dialog { border: 1px solid var(--line); border-radius: 10px; padding: 20px 22px; background: var(--pane); color: var(--ink); max-width: 440px; }
  dialog::backdrop { background: rgba(10, 14, 18, 0.5); }
  h2 { margin: 0 0 8px; font-size: 18px; }
  p { margin: 0 0 10px; }
  .hint { color: var(--muted); font-size: 14px; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 16px; }
  .actions form { margin: 0; }
  .bar { height: 6px; background: var(--line); border-radius: 3px; overflow: hidden; margin: 14px 0 6px; }
  .bar i { display: block; height: 100%; background: var(--accent); transition: width 0.2s; }
</style>
