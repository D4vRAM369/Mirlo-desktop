// Descarga ffmpeg para empaquetarlo como sidecar en Windows y macOS (bundle.externalBin en
// src-tauri/tauri.windows.conf.json y tauri.macos.conf.json). Tauri lo deja junto al ejecutable como
// `mirlo-ffmpeg`, que es donde lo busca `shrink::ffmpeg_binary()`. En Linux no hace nada: allí se usa
// el ffmpeg del sistema (`sudo apt install ffmpeg`), que el gestor de paquetes mantiene al día.
// Uso: `npm run sidecar` (lo lanza tauri dev/build). Si el archivo ya está, no descarga nada.
//
// Cadena de confianza: no hay firma GPG que comprobar, así que el SHA-256 de cada zip va fijado aquí.
// Se comprobó a mano el 2026-12-24 contra el que publica cada proyecto (GitHub `digest` en gyan.dev,
// `ffmpeg.zip.sha256` en martin-riedl.de). Si la descarga cambia, el script se para: no se empaqueta.
// Las dos builds son GPLv3 (incluyen libx264, que Mirlo usa para recomprimir) como Mirlo.
import { createHash } from 'node:crypto'
import { execFileSync } from 'node:child_process'
import { chmodSync, existsSync, mkdirSync, renameSync, writeFileSync } from 'node:fs'
import { inflateRawSync } from 'node:zlib'

const BUILDS = {
  // https://www.gyan.dev/ffmpeg/builds/ (essentials: estática, con libx264)
  'x86_64-pc-windows-msvc': {
    url: 'https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip',
    sha256: 'b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd',
    entry: 'ffmpeg-9.1-essentials_build/bin/ffmpeg.exe',
  },
  // https://ffmpeg.martin-riedl.de/ (estática, firmada por su autor, con libx264)
  'aarch64-apple-darwin': {
    url: 'https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/ffmpeg.zip',
    sha256: '1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1',
    entry: 'ffmpeg',
  },
}

const triple = execFileSync('rustc', ['-vV'], { encoding: 'utf8' }).match(/^host: (.+)$/m)[1]
const build = BUILDS[triple]
if (!build) {
  if (triple.includes('linux')) process.exit(0) // Linux: ffmpeg del sistema
  throw new Error(`No hay build de ffmpeg fijada para ${triple}: añádela en scripts/fetch-ffmpeg.mjs`)
}
const windows = triple.includes('windows')
const dest = `src-tauri/binaries/mirlo-ffmpeg-${triple}${windows ? '.exe' : ''}`
if (existsSync(dest)) {
  console.log(`ffmpeg ya está en ${dest}`)
  process.exit(0)
}

console.log(`Descargando ffmpeg (${build.url})…`)
const res = await fetch(build.url)
if (!res.ok) throw new Error(`${build.url}: HTTP ${res.status}`)
const zip = Buffer.from(await res.arrayBuffer())
const got = createHash('sha256').update(zip).digest('hex')
if (got !== build.sha256) throw new Error(`SHA-256 de ffmpeg no coincide: esperado ${build.sha256}, recibido ${got}`)

mkdirSync('src-tauri/binaries', { recursive: true })
writeFileSync(dest + '.part', unzipEntry(zip, build.entry))
chmodSync(dest + '.part', 0o755)
renameSync(dest + '.part', dest) // .part y rename: nunca un binario a medias con su nombre final
console.log(`ffmpeg verificado (${got.slice(0, 12)}…) en ${dest}`)

/** Saca un archivo de un .zip leyendo su índice (al final del zip). Sin dependencias: zlib basta. */
function unzipEntry(zip, name) {
  const end = zip.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06])) // fin del índice central
  if (end < 0) throw new Error('no es un zip')
  let at = zip.readUInt32LE(end + 16) // dónde empieza el índice
  for (let i = 0, n = zip.readUInt16LE(end + 10); i < n; i++) {
    const method = zip.readUInt16LE(at + 10)
    const size = zip.readUInt32LE(at + 20)
    const [nameLen, extraLen, commentLen] = [zip.readUInt16LE(at + 28), zip.readUInt16LE(at + 30), zip.readUInt16LE(at + 32)]
    if (zip.toString('utf8', at + 46, at + 46 + nameLen) === name) {
      const local = zip.readUInt32LE(at + 42) // cabecera local del archivo: sus datos van detrás
      const start = local + 30 + zip.readUInt16LE(local + 26) + zip.readUInt16LE(local + 28)
      const data = zip.subarray(start, start + size)
      if (method === 0) return data
      if (method === 8) return inflateRawSync(data)
      throw new Error(`${name}: compresión ${method} no soportada`)
    }
    at += 46 + nameLen + extraLen + commentLen
  }
  throw new Error(`${name} no está en el zip`)
}
