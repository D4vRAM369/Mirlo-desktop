import { defineConfig, type Plugin } from 'vite'
import { svelte } from '@sveltejs/vite-plugin-svelte'

// En desarrollo, el CSS de cada componente es un módulo aparte (App.svelte?svelte&type=style&lang.css)
// que vite-plugin-svelte saca de la compilación del componente. Si el navegador pide ese CSS antes de
// que el componente se haya compilado (pasa al primer arranque tras reoptimizar dependencias), el plugin
// no lo encuentra, Vite sirve el .svelte ENTERO como CSS y se queda así hasta reiniciar: la ventana
// sale sin estilos. Este plugin compila antes el componente para que el CSS ya exista.
// Solo en desarrollo; la versión final saca el CSS a un archivo y no pasa por aquí.
const compileBeforeCss = (): Plugin => ({
  name: 'mirlo:compile-svelte-before-css',
  apply: 'serve',
  enforce: 'pre',
  async load(id) {
    const env = this.environment
    if (!id.includes('?svelte&type=style') || !('transformRequest' in env)) return
    await env.transformRequest('/@fs' + id.split('?')[0])
    // no devuelve nada: el plugin de Svelte sigue y ahora sí encuentra el CSS compilado
  },
})

export default defineConfig({
  plugins: [
    compileBeforeCss(),
    svelte(),
  ],
  server: {
    port: 1420,
    strictPort: true,
  },
})
