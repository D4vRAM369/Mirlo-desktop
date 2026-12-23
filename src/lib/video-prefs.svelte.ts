// Preferencias de vídeo: se guardan en este equipo (localStorage, como el tema y el idioma)
// y viajan con cada guardado a Rust (vault::VideoPrefs).

/** Lado corto máximo: 0 = la mejor calidad; 1080, 720, 480 = "1080p"… */
export const MAX_SIDES = [0, 1080, 720, 480] as const
/** Minutos a partir de los cuales un vídeo se guarda solo con su audio; 0 = nunca. */
export const AUDIO_AFTER = [0, 10, 20, 60] as const

const read = (key: string, allowed: readonly number[]) => {
  try {
    const n = Number(localStorage.getItem(key))
    return allowed.includes(n) ? n : 0
  } catch {
    return 0
  }
}

export const videoPrefs = $state({
  maxSide: read('video.max_side', MAX_SIDES),
  audioAfterMin: read('video.audio_after_min', AUDIO_AFTER),
})

export function setMaxSide(n: number) {
  videoPrefs.maxSide = n
  localStorage.setItem('video.max_side', String(n))
}

export function setAudioAfter(min: number) {
  videoPrefs.audioAfterMin = min
  localStorage.setItem('video.audio_after_min', String(min))
}

/** Lo que espera Rust: null = sin límite. */
export const prefsForSave = () => ({
  max_side: videoPrefs.maxSide || null,
  audio_over_s: videoPrefs.audioAfterMin ? videoPrefs.audioAfterMin * 60 : null,
})
