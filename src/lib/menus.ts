// Menús desplegables de la barra (<details data-menu>): Traducir todos, Copia de seguridad, Espacio…
// Cada <details> se abre y cierra solo, sin saber de los demás: abrir uno dejaba el otro abierto encima.
// Aquí, para todos a la vez: uno abierto como mucho, y se cierran con un clic fuera o con Esc.
// (No se usa <details name="…">, que hace lo primero sin código: WebKitGTK antiguo no lo entiende
// y no cubre el clic fuera ni Esc.)

export function menuBehavior() {
  const opened = () => [...document.querySelectorAll<HTMLDetailsElement>('details[data-menu][open]')]

  // `toggle` no sube por el DOM (no burbujea): se escucha en fase de captura
  const onToggle = (e: Event) => {
    const menu = e.target
    if (menu instanceof HTMLDetailsElement && menu.matches('[data-menu]') && menu.open) {
      for (const other of opened()) if (other !== menu) other.open = false
    }
  }

  // un clic dentro de un menú (un <select>, una casilla) no lo cierra; fuera, sí
  const onPointerDown = (e: PointerEvent) => {
    for (const menu of opened()) if (!menu.contains(e.target as Node)) menu.open = false
  }

  // en captura y antes que los atajos de App.svelte: con un menú abierto, Esc solo lo cierra
  const onKeyDown = (e: KeyboardEvent) => {
    const menus = opened()
    if (e.key !== 'Escape' || !menus.length) return
    e.preventDefault()
    for (const menu of menus) {
      menu.open = false
      menu.querySelector('summary')?.focus() // el foco vuelve al botón, no se pierde en la página
    }
  }

  document.addEventListener('toggle', onToggle, true)
  document.addEventListener('pointerdown', onPointerDown)
  document.addEventListener('keydown', onKeyDown, true)
  return () => {
    document.removeEventListener('toggle', onToggle, true)
    document.removeEventListener('pointerdown', onPointerDown)
    document.removeEventListener('keydown', onKeyDown, true)
  }
}
