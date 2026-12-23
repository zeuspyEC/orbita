/**
 * El cielo se mueve mientras alguien lo mira. Sin nadie, descansa: dibujarlo siempre gastaba 1,7 núcleos de una PC de 2, y
 * con eso se ahogaba lo que de verdad importa (WhatsApp, la base, escuchar los audios).
 */

/** Cuánto sigue despierto sin que nadie toque nada, y después de pasar a otra ventana. */
const CALMA = 20_000;
const FUERA = 1_500;
/** Treinta cuadros por segundo bastan para algo que se mueve despacio. */
export const CUADRO = 30;

let hasta = performance.now() + CALMA;
const oyentes = new Set<() => void>();

export const despierto = () => !document.hidden && performance.now() < hasta;

/** Lo despierta por un rato: alguien tocó algo, o pasó algo que vale la pena ver. */
export function despertar(ms = CALMA) {
  const dormia = !despierto();
  hasta = Math.max(hasta, performance.now() + ms);
  if (dormia && !document.hidden) for (const f of oyentes) f();
}

/** Avisa cuando hay que volver a dibujar. Devuelve cómo dejar de avisar. */
export function alDespertar(f: () => void) {
  oyentes.add(f);
  return () => void oyentes.delete(f);
}

for (const e of ["pointermove", "pointerdown", "keydown", "wheel", "touchstart", "focus", "resize"]) addEventListener(e, () => despertar(), { passive: true });
addEventListener("blur", () => (hasta = Math.min(hasta, performance.now() + FUERA)));
document.addEventListener("visibilitychange", () => !document.hidden && despertar());
