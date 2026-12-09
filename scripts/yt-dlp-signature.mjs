// Verifica que una lista SHA2-256SUMS de yt-dlp va firmada con su clave GPG oficial.
// La usa fetch-yt-dlp.mjs; check-yt-dlp-signature.mjs la prueba sin red.
import { readFileSync } from 'node:fs'
import { readKey, readSignature, createMessage, verify } from 'openpgp'

// Huella de la clave de firma de yt-dlp (Simon Sawicki, yt-dlp signing key). Si yt-dlp la rota,
// comprobar la nueva en su README/repositorio y cambiar aquí la huella y el .asc a la vez.
export const SIGNING_FINGERPRINT = 'ac0cbbe6848d6a873464af4e57cf65933b5a7581'

/** Lanza un error salvo que `sig` sea una firma válida de los bytes `sums` hecha con la clave fijada. */
export async function verifySums(sums, sig, armoredKey = readFileSync(new URL('./yt-dlp-signing-key.asc', import.meta.url), 'utf8')) {
  const key = await readKey({ armoredKey })
  if (key.getFingerprint() !== SIGNING_FINGERPRINT) {
    throw new Error(`la clave de scripts/yt-dlp-signing-key.asc no es la de yt-dlp (${key.getFingerprint()})`)
  }
  const { signatures } = await verify({
    message: await createMessage({ binary: sums }), // bytes tal cual: sin normalizar saltos de línea
    signature: await readSignature({ binarySignature: sig }),
    verificationKeys: key,
    format: 'binary',
  })
  await signatures[0].verified // lanza si la firma no cuadra
}

