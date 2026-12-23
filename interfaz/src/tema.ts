export const TEMAS = ["oscuro", "neutro", "claro"] as const;
export type Tema = (typeof TEMAS)[number];

export function temaGuardado(): Tema {
  const t = localStorage.getItem("tema");
  return TEMAS.find((x) => x === t) ?? "oscuro";
}

export function aplicarTema(t: Tema = temaGuardado()) {
  localStorage.setItem("tema", t);
  document.documentElement.dataset.tema = t;
}

/** El tema nuevo se abre en círculo desde el botón. */
export function cambiarTemaDesde(t: Tema, boton: Element) {
  if (!document.startViewTransition || matchMedia("(prefers-reduced-motion: reduce)").matches) return aplicarTema(t);
  const { x, y, width, height } = boton.getBoundingClientRect();
  const [cx, cy] = [x + width / 2, y + height / 2];
  const radio = Math.hypot(Math.max(cx, innerWidth - cx), Math.max(cy, innerHeight - cy));
  document
    .startViewTransition(() => aplicarTema(t))
    .ready.then(() =>
      document.documentElement.animate(
        { clipPath: [`circle(0 at ${cx}px ${cy}px)`, `circle(${radio}px at ${cx}px ${cy}px)`] },
        { duration: 480, easing: "cubic-bezier(0.4, 0, 0.2, 1)", pseudoElement: "::view-transition-new(root)" },
      ),
    )
    // Si se interrumpe, el tema ya quedó puesto.
    .catch(() => {});
}
