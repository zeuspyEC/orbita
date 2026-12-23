import { CUADRO, alDespertar, despierto } from "./descanso";

/** Llama a `mover` en cada cuadro con los segundos que lleva girando y los que pasaron desde el anterior. Se detiene mientras alguien apunta o navega dentro, y descansa cuando nadie mira. */
export function orbitar(mover: (nodo: HTMLElement, segundos: number, paso: number) => void) {
  return (nodo: HTMLElement) => {
    const quieto = matchMedia("(prefers-reduced-motion: reduce)");
    let cuadro = 0;
    let antes = -1e9;
    let t = 0;
    let marcha = 1;
    const pedir = () => {
      cuadro ||= requestAnimationFrame(paso);
    };
    const paso = (ms: number) => {
      cuadro = 0;
      if (ms - antes < CUADRO) return pedir();
      const s = Math.min(0.25, (ms - antes) / 1000);
      antes = ms;
      if (despierto()) pedir();
      if (!nodo.offsetParent) return; // oculto: en el teléfono, detrás de la lista
      // Frena y arranca con suavidad, no de golpe.
      const meta = quieto.matches || nodo.matches(":hover, :focus-within") ? 0 : 1;
      marcha += (meta - marcha) * Math.min(1, s * 5);
      t += s * marcha;
      mover(nodo, t, quieto.matches ? 1e3 : s);
    };
    const dejar = alDespertar(pedir);
    pedir();
    return () => {
      dejar();
      cancelAnimationFrame(cuadro);
    };
  };
}
