/** Llama a `f` cuando el elemento está por verse en el panel que lo contiene. */
export const alVer = (f: () => void) => (nodo: Element) => {
  const o = new IntersectionObserver((e) => e.some((x) => x.isIntersecting) && f(), {
    // Sin «root», el margen se mide contra la ventana y no adelanta nada dentro de un panel con desplazamiento.
    root: nodo.parentElement,
    rootMargin: "400px",
  });
  o.observe(nodo);
  return () => o.disconnect();
};
