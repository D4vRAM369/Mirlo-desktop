# Changelog

Formato: [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) · Versiones: [SemVer](https://semver.org/lang/es/).

## [0.8.4] — 2026-12-25

La barra superior ya no se corta al abrir Mirlo. · *The top bar is no longer cut off when Mirlo opens.*

### Español

- Mirlo se abre con ancho suficiente para ver la barra superior entera en todos los temas, también en Fósforo. Si la pantalla o la ventana son más estrechas, los botones bajan a otra línea en vez de quedar fuera.
- En el selector de temas, «Bandeja (sigue al sistema)» se llama ahora «Sistema».

### English

- Mirlo opens wide enough to show the whole top bar in every theme, including Fósforo. On a narrower screen or window, the buttons move to another line instead of being cut off.
- In the theme selector, "Bandeja (follows system)" is now called "System".

## [0.8.3] — 2026-12-24

Windows y macOS traen ffmpeg: «Espacio» funciona sin instalar nada. · *Windows and macOS ship ffmpeg: "Space" works without installing anything.*

### Español

- Los instaladores de Windows y macOS incluyen **FFmpeg 9.1**: «Solo audio», «Vídeos largos» y «Compactar bóveda» funcionan sin instalar nada más. En Linux se sigue usando el ffmpeg del sistema (`sudo apt install ffmpeg`).
- Los instaladores pesan más por eso: unos 56 MB en Windows (antes 27 MB) y unos 80 MB en macOS (antes 45 MB).
- FFmpeg es GPL v3, como Mirlo. Origen y código fuente en `THIRD-PARTY-NOTICES.md`.

### English

- The Windows and macOS installers include **FFmpeg 9.1**: "Audio only", "Long videos" and "Compact vault" work without installing anything else. Linux still uses the system's ffmpeg (`sudo apt install ffmpeg`).
- The installers are bigger because of it: about 56 MB on Windows (was 27 MB) and about 80 MB on macOS (was 45 MB).
- FFmpeg is GPL v3, like Mirlo. Origin and source code in `THIRD-PARTY-NOTICES.md`.

## [0.8.2] — 2026-12-24

Los vídeos largos ya no llenan la memoria. · *Long videos no longer fill up memory.*

### Español

- Mirlo lee los vídeos **por trozos**: solo carga del disco lo que se va a ver. Antes cargaba el archivo entero, y un vídeo de 2,6 GB ocupaba más de 2,6 GB de RAM. Ahora Mirlo entero ronda los 750 MB con ese mismo vídeo abierto, y saltar a cualquier minuto es casi inmediato.
- Para eso, Mirlo sirve los vídeos desde un pequeño servidor que solo atiende a tu propio equipo (`127.0.0.1`). Solo entrega los archivos de tu bóveda que la interfaz pide, cada uno con una clave al azar. No usa internet.

### English

- Mirlo reads videos **in chunks**: it only loads from disk the part being watched. It used to load the whole file, so a 2.6 GB video took more than 2.6 GB of RAM. Now all of Mirlo stays around 750 MB with that same video open, and jumping to any minute is almost instant.
- To do this, Mirlo serves videos from a small server that only answers your own computer (`127.0.0.1`). It only hands out vault files the interface asks for, each behind a random key. It does not use the internet.

## [0.8.1] — 2026-12-23

Los menús ya no se quedan abiertos unos encima de otros. · *Menus no longer stay open on top of each other.*

### Español

- Al abrir **Traducir todos**, **Copia de seguridad** o **Espacio**, se cierra el que estuviera abierto. También se cierran con un clic fuera o con Esc.
- Al pasar un vídeo a solo audio, Mirlo borra el vídeo después de apuntar el audio, no antes: si algo falla a mitad, el post sigue señalando un archivo que existe.

### English

- Opening **Translate all**, **Backup** or **Space** closes whichever one was open. They also close when you click outside or press Esc.
- When a video is turned into audio only, Mirlo deletes the video after recording the audio, not before: if something fails halfway, the post still points to a file that exists.

## [0.8.0] — 2026-12-23

Ahorra espacio con los vídeos. · *Save space with videos.*

### Español

- Menú **Espacio**: elige la calidad máxima de los vídeos nuevos (1080p, 720p o 480p) y, si quieres, guarda solo el audio de los vídeos largos.
- Botón **Solo audio** en cada post con vídeo: un vídeo de 92 minutos pasa de 541 MB a 85 MB en segundos, sin perder calidad de sonido.
- **Compactar bóveda** recomprime los vídeos ya guardados, con barra de progreso y botón para cancelar. Un vídeo solo se sustituye si ocupa al menos una décima parte menos.
- Cada vídeo tiene un botón **Eliminar vídeo**. En su sitio queda un recuadro con **Volver a bajar vídeo**, que trae solo ese vídeo. «Reintentar» respeta los vídeos que borraste a propósito.
- Importar y exportar una copia muestra una barra con el porcentaje y el tiempo restante. Si algún post no se puede importar, sale la lista completa.
- Al importar, los posts conservan la fecha en que se guardaron: antes salían en orden alfabético. Para arreglar una bóveda ya importada, vuelve a importar la misma copia.
- La copia de seguridad puede dejar fuera los vídeos; al importarla, **Reintentar** los vuelve a bajar.
- Antes de dejar contenido fuera, Mirlo avisa: si el post se borra de X, no podrás volver a verlo.
- «Solo audio» y «Compactar» necesitan ffmpeg instalado.

### English

- **Space** menu: choose the maximum quality of new videos (1080p, 720p or 480p) and, if you want, keep only the audio of long videos.
- **Audio only** button on every post with video: a 92-minute video goes from 541 MB to 85 MB in seconds, with no loss in sound quality.
- **Compact vault** recompresses the videos you already saved, with a progress bar and a cancel button. A video is only replaced if it gets at least a tenth smaller.
- Every video has a **Delete video** button. In its place you get a box with **Download video again**, which brings back only that video. "Retry" keeps the videos you deleted on purpose.
- Importing and exporting a backup shows a bar with the percentage and the time left. If a post can't be imported, you get the full list.
- Imported posts keep the date they were saved: before, they showed up in alphabetical order. To fix a vault you already imported, import the same backup again.
- Backups can leave videos out; when you import one, **Retry** downloads them again.
- Before leaving content out, Mirlo warns you: if the post is deleted from X, you won't be able to see it again.
- "Audio only" and "Compact" need ffmpeg installed.

## [0.7.2] — 2026-12-20

Los posts vuelven a guardarse completos. · *Posts are saved in full again.*

### Español

- X cerró el 18 de diciembre la vía que usaba Mirlo para leer los posts, y desde entonces se guardaban como parciales (sin fotos, o solo con el texto). Mirlo los pide ahora a X por la misma vía que usa su web sin iniciar sesión: vuelven el texto, el autor, la fecha, las fotos, los vídeos y las citas.
- Los posts largos llegan enteros directamente desde X, sin pasar por FxTwitter.
- Para recuperar una copia parcial, pulsa **Reintentar**.
- Mirlo busca actualizaciones al abrirse y también cada 6 horas: como vive en la bandeja, a veces pasaban días sin que mirase.

### English

- On December 18 X shut down the route Mirlo used to read posts, and since then they were saved as partial (no photos, or text only). Mirlo now asks X the same way its website does when you are signed out: text, author, date, photos, videos and quotes are back.
- Long posts now arrive whole straight from X, without going through FxTwitter.
- To recover a partial copy, press **Retry**.
- Mirlo checks for updates when it opens and also every 6 hours: since it lives in the tray, days could go by without a check.

## [0.7.1] — 2026-12-15

Actualiza yt-dlp. · *Updates yt-dlp.*

### Español

- yt-dlp actualizado a 2026.12.12.

### English

- yt-dlp updated to 2026.12.12.

## [0.7.0] — 2026-12-10

Ocho temas para elegir. · *Eight themes to choose from.*

### Español

- El botón de tema claro/oscuro pasa a ser un selector con ocho temas: Bandeja (claro u oscuro; por defecto sigue al sistema), Pizarra, Papel, Pico, Niebla, Fósforo y Mesa de luz.
- Cada tema tiene sus colores y sus fuentes. Papel usa una serif para leer los posts y Fósforo una monoespaciada. Todas las fuentes van dentro de Mirlo: la app no se conecta a ningún sitio para cargarlas.
- Si ya habías elegido claro u oscuro, Mirlo lo mantiene.

### English

- The light/dark theme button is now a selector with eight themes: Bandeja (light or dark; follows your system by default), Pizarra, Papel, Pico, Niebla, Fósforo and Mesa de luz.
- Each theme has its own colors and fonts. Papel uses a serif for reading posts and Fósforo a monospace font. All fonts ship inside Mirlo: the app never connects anywhere to load them.
- If you had already picked light or dark, Mirlo keeps it.

## [0.6.0] — 2026-12-09

Guarda y lee Artículos de X con formato. · *Save and read formatted X Articles.*

### Español

- Guarda Artículos públicos desde el enlace del Artículo con autor o el post que lo publicó. El texto se puede buscar y leer sin conexión.
- El lector muestra títulos, imágenes en su posición original y bloques Markdown y de código. Puedes copiar un bloque completo con su sangría.
- Las copias anteriores recuperan el formato desde sus datos guardados. Reintenta una copia parcial para descargar las imágenes interiores que faltan.
- El Markdown de los posts conserva el tipo y el texto alternativo de cada archivo aunque falle una descarga anterior.
- El userscript 0.3.0 reconoce los enlaces de Artículos con autor.
- Un reintento que solo recupera la vista previa ya no sustituye un Artículo guardado completo.
- Si cambia la URL de una imagen, se descarga de nuevo en lugar de reutilizar el archivo anterior.
- `F`, `R` y el resto de atajos de la ficha actúan solo sobre el post que tienes abierto, aunque cambies de post rápido.
- El texto de posts y Artículos se ve con peso normal, sin parecer negrita.
- yt-dlp actualizado a 2026.12.06. Al compilar se verifica la firma GPG oficial de yt-dlp antes de empaquetarlo.
- Mirlo avisa al abrirse cuando hay una versión nueva y la instala con un clic, en el mismo formato con el que lo instalaste (.deb, .rpm, AppImage, MSI, instalador .exe o .app). Las actualizaciones van firmadas y Mirlo comprueba la firma antes de instalar. Esta es la última versión que tendrás que descargar a mano.

### English

- Save public X Articles from an author’s Article URL or from the post that published them. Their text is searchable and available offline.
- The reader shows headings, images in their original positions, Markdown, and code blocks. Copy whole blocks with their indentation intact.
- Existing Article copies recover their formatting from saved data. Retry a partial copy to download missing inline images.
- Markdown exports retain the right media type and alt text when an earlier download fails.
- Userscript 0.3.0 recognizes Article links containing an author handle.
- A retry that only gets the preview no longer replaces a complete saved Article.
- When an image URL changes, Mirlo downloads it again instead of reusing the old file.
- `F`, `R` and the other post shortcuts only act on the open post, even when you switch posts quickly.
- Post and Article text renders at regular weight instead of looking bold.
- yt-dlp updated to 2026.12.06. The build verifies yt-dlp's official GPG signature before bundling it.
- Mirlo tells you when a new version is out and installs it in one click, in the same format you installed it with (.deb, .rpm, AppImage, MSI, .exe installer or .app). Updates are signed and Mirlo checks the signature before installing. This is the last version you will need to download by hand.

## [0.5.2] — 2026-12-03

Actualiza yt-dlp. · *Updates yt-dlp.*

### Español

- yt-dlp actualizado a 2026.11.23.

### English

- yt-dlp updated to 2026.11.23.

## [0.5.1] — 2026-12-03

Los vídeos muy largos ya no dejan un post minutos en «Guardando…». · *Very long videos no longer leave a post stuck on "Saving…" for minutes.*

### Español

- **Tope de 800 MB por vídeo:** X ofrece cada vídeo en varias calidades y Mirlo guarda la mejor que quepa. Un vídeo de casi 3 horas en 1080p (2,7 GB) se guarda en 720p (777 MB) en vez de tardar minutos y ocupar el triple. Si ni la calidad más baja cabe, el vídeo queda omitido con «Supera 800 MB» y el resto del post se guarda igual.
- Vale también para los vídeos de los posts citados y para el respaldo con yt-dlp.

### English

- **800 MB cap per video:** X serves each video in several qualities and Mirlo saves the best one that fits. A nearly 3-hour 1080p video (2.7 GB) is saved in 720p (777 MB) instead of taking minutes and three times the space. If even the lowest quality doesn't fit, the video is skipped with "Larger than 800 MB" and the rest of the post is saved as usual.
- It also applies to videos in quoted posts and to the yt-dlp fallback.

## [0.5.0] — 2026-11-28

Traduce posts y citas sin salir de Mirlo. · *Translate posts and quotes without leaving Mirlo.*

### Español

- **Traducir:** un botón en cada post traduce el texto y la cita al español (o al inglés si la app no está en español), con Google Traductor. La traducción se guarda y se relee sin conexión.
- **Traducir todos:** traduce de una vez los posts que aún no lo están, uno a uno con una pausa entre ellos. Avisa antes de enviar nada, se puede parar y, si falla, sigue después con los que faltan.
- El texto solo sale hacia Google cuando lo pides; el README lo detalla en «Qué sale de tu equipo».

### English

- **Translate:** a button on each post translates its text and quote into English (or Spanish if the app is in Spanish), using Google Translate. The translation is stored and can be reread offline.
- **Translate all:** translates every post that isn't translated yet, one by one with a pause in between. It warns before sending anything, can be stopped and, if it fails, resumes later with the rest.
- Text only goes to Google when you ask for it; the README covers it under "What leaves your computer".

## [0.4.0] — 2026-11-24

Guarda posts desde la app de X en Android con un toque. · *Save posts from the X Android app with one tap.*

### Español

- **Bandeja `.inbox`:** Mirlo recoge cada `<ID>.mirlo` que llega a `~/Mirlo/.inbox` (por Syncthing), guarda el post y borra el archivo. Funciona con la app abierta o en la bandeja del sistema, y al abrirla recoge lo pendiente.
- **Conectar móvil:** prepara Syncthing por ti. Crea la carpeta en «Enviar y recibir», enseña un QR para Syncthing-Fork y acepta el móvil con un clic.
- **Integrar con X:** elige Violentmonkey o Tampermonkey, con enlace a su web oficial (algunos navegadores restringen Violentmonkey).
- Para el móvil: [Send with Mirlo](https://github.com/D4vRAM369/sendwithmirlo-for-x-twitter), módulo LSPatch / LSPosed que añade el botón Mirlo a la hoja Compartir de X.

### English

- **`.inbox` folder:** Mirlo picks up every `<ID>.mirlo` that lands in `~/Mirlo/.inbox` (via Syncthing), saves the post and deletes the file. Works with the app open or in the system tray, and catches up when you open it.
- **Connect phone:** sets up Syncthing for you. Creates the folder as Send & Receive, shows a QR code for Syncthing-Fork and accepts the phone in one click.
- **Integrate with X:** pick Violentmonkey or Tampermonkey, with a link to its official site (some browsers restrict Violentmonkey).
- For the phone: [Send with Mirlo](https://github.com/D4vRAM369/sendwithmirlo-for-x-twitter), an LSPatch / LSPosed module that adds the Mirlo button to X's Share sheet.

## [0.3.1] — 2026-11-23

Corrección de los atajos de teclado de la barra inferior. · *Fix for the bottom-bar keyboard shortcuts.*

### Español

- **Atajos con mayúsculas o `Bloq Mayús`:** <kbd>J</kbd>, <kbd>K</kbd>, <kbd>O</kbd>, <kbd>R</kbd>, <kbd>F</kbd>, <kbd>T</kbd>, <kbd>M</kbd> y <kbd>N</kbd> ahora funcionan tanto en minúscula como con `Bloq Mayús` activado o pulsando `Shift`.
- **Foco tras <kbd>Ctrl</kbd>+<kbd>V</kbd> y <kbd>/</kbd>:** guardar un enlace pegado ya suelta el foco del buscador (y limpia una búsqueda previa) para que los atajos sigan funcionando al instante. Pulsar <kbd>/</kbd> selecciona el texto anterior del buscador, y <kbd>Intro</kbd> o <kbd>Esc</kbd> sacan el foco del campo.
- **Selector de colección (<kbd>M</kbd>):** pulsar <kbd>↑</kbd> o <kbd>↓</kbd> dentro de Colección ya no salta a otro post de la lista.
- **Atajos y vídeo:** pulsar <kbd>F</kbd>, <kbd>T</kbd>, <kbd>M</kbd> o <kbd>N</kbd> con un vídeo reproduciéndose ya no lo devuelve al principio ni lo pausa.

### English

- **Shortcuts with uppercase or Caps Lock:** <kbd>J</kbd>, <kbd>K</kbd>, <kbd>O</kbd>, <kbd>R</kbd>, <kbd>F</kbd>, <kbd>T</kbd>, <kbd>M</kbd> and <kbd>N</kbd> now work both in lowercase and with Caps Lock on or Shift held.
- **Focus after <kbd>Ctrl</kbd>+<kbd>V</kbd> and <kbd>/</kbd>:** saving a pasted link now blurs the search bar (and clears any previous search) so shortcuts keep working immediately. Pressing <kbd>/</kbd> selects existing search text, and <kbd>Enter</kbd> or <kbd>Esc</kbd> leaves the field.
- **Collection selector (<kbd>M</kbd>):** pressing <kbd>↑</kbd> or <kbd>↓</kbd> inside Collection no longer jumps to another post in the list.
- **Shortcuts and video:** pressing <kbd>F</kbd>, <kbd>T</kbd>, <kbd>M</kbd> or <kbd>N</kbd> while a video is playing no longer rewinds or pauses it.

## [0.3.0] — 2026-11-22

Mirlo trae el script de X y te guía para instalarlo, sin buscarlo en el README. · *Mirlo brings the X script and guides you through installing it, no README digging.*

### Español

- **Integrar con X**: Mirlo lo ofrece una vez y queda siempre en la barra superior. Guía la instalación del gestor y del script en cada navegador.
- El userscript va dentro de la app: se instala desde una dirección local y temporal o se copia.
- **Comprobar**: «Conectado con X» solo aparece cuando llega el saludo del script, con un código de un solo uso.
- La AppImage puede registrar los enlaces `mirlo://`, pidiendo permiso antes.
- Userscript 0.2.0, con el saludo. Si tienes el 0.1.0, reinstálalo con **Instalar script**: se actualiza.

#### Cómo empezar

1. Sal de Mirlo desde el icono de la bandeja si está abierto e instala la 0.3.0. Tu bóveda sigue en `~/Mirlo`.
2. Pulsa **Integrar con X**, elige tu navegador y sigue los pasos. Lo que se instala lo confirmas tú en el navegador.
3. Pulsa **Comprobar** y, en X, **Conectar con Mirlo**. Después, en cualquier post: **Compartir → Enviar a Mirlo**.

### English

- **Integrate with X**: Mirlo offers it once and it always stays in the top bar. It guides you through installing the manager and the script in each browser.
- The userscript ships inside the app: install it from a temporary local address or copy it.
- **Check**: "Connected to X" only appears when the script's greeting arrives, with a single-use code.
- The AppImage can register `mirlo://` links, asking for permission first.
- Userscript 0.2.0, with the greeting. If you have 0.1.0, reinstall it with **Install script**: it gets updated.

#### Getting started

1. Quit Mirlo from its tray icon if it is running, then install 0.3.0. Your vault stays in `~/Mirlo`.
2. Click **Integrate with X**, pick your browser and follow the steps. You confirm every install in the browser.
3. Click **Check** and, on X, **Connect to Mirlo**. Then, on any post: **Share → Send to Mirlo**.

### Limitaciones conocidas · *Known limitations*

- Probado en Linux con X sin iniciar sesión: el `.deb`, de principio a fin en Firefox con Violentmonkey; la AppImage, el registro de enlaces y el saludo; en Chromium, la pantalla de instalación de Tampermonkey y la comprobación cargando el script a mano. · *Tested on Linux with X signed out: the `.deb` end to end on Firefox with Violentmonkey; the AppImage, link registration and the greeting; on Chromium, Tampermonkey's install screen and the check with the script loaded by hand.*
- Sin probar: X con sesión iniciada, Tampermonkey con su permiso activado, `.rpm`, Windows y macOS. · *Untested: signed-in X, Tampermonkey with its permission turned on, `.rpm`, Windows and macOS.*
- Con la AppImage en una ruta con espacios, algunos escritorios sin GNOME ni KDE no abren `mirlo://`. · *With the AppImage in a path with spaces, some desktops other than GNOME and KDE do not open `mirlo://`.*
- La comprobación necesita Mirlo abierto, y al terminar algunos escritorios solo lo resaltan en la barra en vez de traerlo al frente. · *The check needs Mirlo running, and when it finishes some desktops only highlight it in the taskbar instead of bringing it to the front.*

## [0.2.0] — 2026-11-22

Enviar desde X. · *Send from X.*

### Español

- **Enviar a Mirlo** en el menú Compartir de X, con el userscript `userscript/mirlo-x.user.js`.
- Enlaces `mirlo://save/<id>`: guardan con Mirlo abierto, oculto o cerrado. Solo aceptan un número de post.
- Los envíos se guardan de uno en uno, sin quitarte el foco ni cambiar el post que tienes abierto. Si uno falla, aparece la ventana con el error.
- Una sola instancia: volver a abrir Mirlo muestra la ventana que ya había.
- Icono en la bandeja del sistema: al minimizar, Mirlo se esconde ahí.
- Para desarrollo: una PR semanal avisa cuando sale un yt-dlp nuevo.
- La documentación interna (`docs/`) deja de publicarse en el repositorio.

### English

- **Send to Mirlo** in X's Share menu, through the `userscript/mirlo-x.user.js` userscript.
- `mirlo://save/<id>` links: they save with Mirlo open, hidden or closed, and accept nothing but a post number.
- Incoming posts are saved one at a time, without stealing focus or changing the post you have open. If one fails, the window appears with the error.
- Single instance: opening Mirlo again shows the window that was already running.
- System tray icon: minimizing hides Mirlo there.
- For development: a weekly PR flags new yt-dlp versions.
- Internal documentation (`docs/`) is no longer published in the repository.

### Limitaciones conocidas · *Known limitations*

- El userscript depende de la página de X y puede necesitar ajustes cuando X cambie. · *The userscript depends on X's page and may need fixes when X changes.*
- Probado en Linux con Chromium y X sin iniciar sesión; sin probar con sesión iniciada, con gestores de userscripts ni en Firefox. · *Tested on Linux with Chromium and X signed out; untested while signed in, with userscript managers, or on Firefox.*
- La AppImage todavía no registra `mirlo://`: usa `.deb` o `.rpm`. · *The AppImage does not register `mirlo://` yet: use `.deb` or `.rpm`.*
- Windows y macOS sin probar, con instaladores sin firmar. · *Windows and macOS are untested and their installers are unsigned.*

## [0.1.0] — 2026-10-28

Primera versión pública. · *First public release.*

### Español

- Guarda posts de X pegando su enlace (<kbd>Ctrl</kbd>+<kbd>V</kbd> en cualquier parte de la ventana): texto, autor, fecha, fotos a resolución original, vídeos, GIF (como MP4), el post citado y documentos enlazados (PDF, DOCX…, hasta 50 MB).
- Texto completo de los posts largos (más de 280 caracteres).
- Todo en tu disco, en `~/Mirlo/<usuario>/<fecha>_<id>/`, con `post.json`, `post.md` y la huella SHA-256 de cada archivo.
- Búsqueda de texto completo sin distinguir acentos, filtros por tipo, autor, estado y fecha.
- Posts parciales o con error marcados y con reintento (<kbd>R</kbd>).
- Organiza tus posts: favoritos (<kbd>F</kbd>), colecciones (<kbd>M</kbd>), etiquetas con color (<kbd>T</kbd>; 8 tonos o cualquier color con la rueda) y notas personales (<kbd>N</kbd>). Las notas y etiquetas entran en la búsqueda, y nada de esto se pierde al volver a guardar un post.
- Copias de seguridad: exporta la bóveda a un `.zip` (con o sin fotos y vídeos) e impórtala en otro equipo. Importar fusiona y nunca sobrescribe: suma etiquetas y favoritos, conserva tus notas y colecciones, y comprueba la huella de cada archivo.
- Interfaz en español e inglés, tema claro y oscuro, manejo completo con teclado.
- yt-dlp incluido.
- Licencia GPL-3.0 o posterior.

### English

- Saves X posts by pasting their link (<kbd>Ctrl</kbd>+<kbd>V</kbd> anywhere in the window): text, author, date, photos at original resolution, videos, GIFs (as MP4), the quoted post and linked documents (PDF, DOCX…, up to 50 MB).
- Full text of long posts (over 280 characters).
- Everything on your disk, in `~/Mirlo/<user>/<date>_<id>/`, with `post.json`, `post.md` and the SHA-256 fingerprint of every file.
- Accent-insensitive full-text search, filters by type, author, status and date.
- Partial or failed posts are flagged and can be retried (<kbd>R</kbd>).
- Organize your posts: favorites (<kbd>F</kbd>), collections (<kbd>M</kbd>), colored tags (<kbd>T</kbd>; 8 tones or any color from the wheel) and personal notes (<kbd>N</kbd>). Notes and tags are searchable, and saving a post again never loses them.
- Backups: export the vault to a `.zip` (with or without photos and videos) and import it on another computer. Importing merges and never overwrites: it adds tags and favorites, keeps your notes and collections, and checks the fingerprint of every file.
- Spanish and English interface, light and dark themes, full keyboard control.
- yt-dlp bundled.
- Licensed under GPL-3.0 or later.

### Limitaciones conocidas · *Known limitations*

- No guarda hilos completos ni posts protegidos. · *No full threads or protected posts.*
- Probado en Linux (Ubuntu, X11). Windows y macOS se compilan automáticamente pero no se han probado, y los instaladores no están firmados: el sistema mostrará un aviso de seguridad. · *Tested on Linux (Ubuntu, X11). Windows and macOS builds are automatic but untested, and installers are unsigned: the OS will show a security warning.*
