<script lang="ts">
  // Menú "Espacio": calidad de los vídeos nuevos, vídeos largos como solo audio y compactar la bóveda.
  // Mismo patrón que Backup.svelte: <details> nativo, sin código para abrir y cerrar.
  import { ask } from '@tauri-apps/plugin-dialog'
  import { onMount } from 'svelte'
  import * as api from './api'
  import { errorText, t } from './i18n.svelte'
  import { AUDIO_AFTER, MAX_SIDES, setAudioAfter, setMaxSide, videoPrefs } from './video-prefs.svelte'

  let { onmessage, ondone }: { onmessage: (msg: string) => void; ondone: () => void } = $props()

  let ffmpeg = $state(true)
  let progress = $state<api.CompactProgress | null>(null)
  onMount(() => {
    api.ffmpegAvailable().then((ok) => (ffmpeg = ok))
    const listening = api.onCompactProgress((p) => (progress = p))
    return () => void listening.then((stop) => stop())
  })

  const mb = (bytes: number) => Math.round(bytes / 1048576).toLocaleString()
  const sideName = (n: number) => (n ? `${n}p` : t('space.best'))
  const audioName = (min: number) => (min ? t('space.audio_after', { min }) : t('space.audio_never'))

  // elegir "solo audio" pide confirmación; si dice que no, el <select> vuelve a lo que había
  async function changeAudio(e: Event & { currentTarget: HTMLSelectElement }) {
    const min = Number(e.currentTarget.value)
    if (min && !(await ask(t('space.warn_local'), { kind: 'warning' }))) {
      e.currentTarget.value = String(videoPrefs.audioAfterMin)
      return
    }
    setAudioAfter(min)
  }

  async function compact() {
    const cap = videoPrefs.maxSide || 720
    const text = t('space.compact_confirm', { side: cap }) + (videoPrefs.audioAfterMin ? '\n\n' + t('space.warn_local') : '')
    if (!(await ask(text, { kind: 'warning' }))) return
    progress = { done: 0, total: 0, saved_bytes: 0, to_audio: 0, recompressed: 0, errors: [] }
    try {
      const options = { max_side: cap, audio_over_s: videoPrefs.audioAfterMin ? videoPrefs.audioAfterMin * 60 : null }
      const r = await api.compactVault(options)
      const parts = [t('space.compact_done', { mb: mb(r.saved_bytes), audio: r.to_audio, video: r.recompressed })]
      if (r.errors.length) parts.push(t('backup.errors', { n: r.errors.length, first: r.errors[0] }))
      onmessage(parts.join(' '))
      ondone()
    } catch (e) {
      onmessage(errorText(e))
    } finally {
      progress = null
    }
  }
</script>

<details class="space" data-menu>
  <summary class="btn" aria-busy={!!progress}>
    {progress ? t('space.progress', { done: progress.done, total: progress.total, mb: mb(progress.saved_bytes) }) : t('space.menu')}
  </summary>
  <div class="panel">
    <label>
      {t('space.max_side')}
      <select value={videoPrefs.maxSide} onchange={(e) => setMaxSide(Number(e.currentTarget.value))}>
        {#each MAX_SIDES as n (n)}<option value={n}>{sideName(n)}</option>{/each}
      </select>
    </label>
    <label>
      {t('space.long_videos')}
      <select value={videoPrefs.audioAfterMin} onchange={changeAudio} disabled={!ffmpeg}>
        {#each AUDIO_AFTER as min (min)}<option value={min}>{audioName(min)}</option>{/each}
      </select>
    </label>
    {#if progress}
      <progress max={progress.total || 1} value={progress.done}></progress>
      <button type="button" class="btn" onclick={() => api.cancelCompact()}>{t('space.cancel')}</button>
    {:else}
      <button type="button" class="btn" disabled={!ffmpeg} onclick={compact}>{t('space.compact')}</button>
    {/if}
    {#if !ffmpeg}<p class="hint">{t('space.no_ffmpeg')}</p>{/if}
  </div>
</details>

<style>
  .space { position: relative; }
  summary { list-style: none; cursor: pointer; }
  summary::-webkit-details-marker { display: none; }
  .panel { position: absolute; right: 0; top: calc(100% + 6px); z-index: 10; display: grid; gap: 10px; width: 300px; padding: 10px; border: 1px solid var(--line); border-radius: 8px; background: var(--paper); box-shadow: 0 6px 20px rgb(0 0 0 / 0.18); }
  label { display: grid; gap: 4px; font-size: 14px; }
  progress { width: 100%; }
  .hint { margin: 0; color: var(--muted); font-size: 13px; }
</style>
