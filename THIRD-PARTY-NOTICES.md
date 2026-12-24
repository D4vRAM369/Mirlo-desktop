# Third-party software · Software de terceros

Mirlo's Windows and macOS installers include an unmodified copy of **FFmpeg 9.1**, used to turn long videos into audio and to recompress videos ("Space" menu). On Linux, Mirlo uses the system's FFmpeg.

Los instaladores de Windows y macOS de Mirlo incluyen una copia sin modificar de **FFmpeg 9.1**. Mirlo la usa para pasar vídeos largos a audio y para recomprimir vídeos (menú «Espacio»). En Linux, Mirlo usa el FFmpeg del sistema.

FFmpeg is free software licensed under the **GNU GPL v3** (these builds include libx264, which is GPL), the same license as Mirlo. It ships as a separate program (`mirlo-ffmpeg`) next to Mirlo.

FFmpeg es software libre con licencia **GNU GPL v3** (estas builds incluyen libx264, que es GPL), la misma licencia que Mirlo. Va como un programa aparte (`mirlo-ffmpeg`) junto a Mirlo.

| Platform | Build | Source code / build scripts |
|---|---|---|
| Windows x64 | [gyan.dev](https://www.gyan.dev/ffmpeg/builds/) `ffmpeg-9.1-essentials_build` | [FFmpeg 9.1 source](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) · [commit 74e4393595](https://github.com/FFmpeg/FFmpeg/commit/74e4393595) · the zip's `README.txt` lists every bundled library and version |
| macOS Apple Silicon | [martin-riedl.de](https://ffmpeg.martin-riedl.de/) `9.1` (build 1795207104) | [FFmpeg 9.1 source](https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz) · [build scripts](https://gitlab.com/martinr92/ffmpeg) · [codecs.txt](https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/codecs.txt) |

The exact files and their SHA-256 are pinned in [`scripts/fetch-ffmpeg.mjs`](scripts/fetch-ffmpeg.mjs). If a link above stops working, open an issue and the corresponding source will be provided.

Los archivos exactos y su SHA-256 están fijados en [`scripts/fetch-ffmpeg.mjs`](scripts/fetch-ffmpeg.mjs). Si un enlace deja de funcionar, abre un *issue* y se te facilitará el código fuente correspondiente.

FFmpeg is a trademark of Fabrice Bellard. · FFmpeg es una marca registrada de Fabrice Bellard.
