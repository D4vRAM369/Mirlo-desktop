// La firma oficial de yt-dlp se acepta, y una lista manipulada o una clave ajena se rechazan.
// Sin red: usa la lista y la firma reales de la release 2026.12.06 (tests/fixtures/yt-dlp).
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { generateKey } from 'openpgp'
import { verifySums } from './yt-dlp-signature.mjs'

const dir = new URL('../tests/fixtures/yt-dlp/', import.meta.url)
const sums = readFileSync(new URL('SHA2-256SUMS-2026.12.06', dir))
const sig = readFileSync(new URL('SHA2-256SUMS-2026.12.06.sig', dir))

await verifySums(sums, sig) // la buena: no lanza

// un solo carácter cambiado en un hash: la firma ya no vale
const tampered = Buffer.from(sums)
tampered[0] = tampered[0] === 0x30 ? 0x31 : 0x30
await assert.rejects(verifySums(tampered, sig), (e) => !/no es la de yt-dlp/.test(e.message))

// una clave que no es la de yt-dlp: rechazada por huella antes de mirar la firma
const { publicKey } = await generateKey({ userIDs: [{ name: 'impostor' }], format: 'armored' })
await assert.rejects(verifySums(sums, sig, publicKey), /no es la de yt-dlp/)

console.log('yt-dlp: firma oficial aceptada; lista manipulada y clave ajena rechazadas')
