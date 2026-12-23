/** Una sola cámara para todo el cielo: el dibujo de la tarjeta gráfica y los botones comparten la perspectiva. */

/** Distancia al sol, en radios de la escena: menos es más perspectiva. */
export const LEJOS = 2.3;

export const camara = {
  /** Cuánto se inclina el disco y hacia dónde mira, en radianes. */
  cabeceo: 0.9,
  giro: 0,
  /** Crece al entrar en una conversación. */
  cerca: 1,
};

/** Píxeles que mide un radio de la escena: el disco llena el hueco, sea ancho o alto. */
export const radioDe = (ancho: number, alto: number) => Math.min(ancho * 0.5, alto * 0.74);

let [px, py] = [0, 0];
addEventListener(
  "pointermove",
  (e) => {
    px = (e.clientX / innerWidth) * 2 - 1;
    py = (e.clientY / innerHeight) * 2 - 1;
  },
  { passive: true },
);

let ultimo = 0;
/** Avanza la cámara una vez por cuadro, la llame quien la llame. */
export function mirar(ms: number, proporcion: number, dentro: boolean) {
  const s = Math.min(0.1, (ms - ultimo) / 1000);
  if (s <= 0) return;
  ultimo = ms;
  const v = 1 - Math.exp(-s * 2.6);
  // Una pantalla alta ve el disco casi de frente; una ancha, tumbado.
  const base = Math.acos(Math.min(0.97, Math.max(0.6, proporcion * 0.74)));
  const t = ms / 1000;
  camara.cabeceo += (base + py * 0.16 + Math.sin(t * 0.21) * 0.035 - camara.cabeceo) * v;
  camara.giro += (px * 0.26 + Math.sin(t * 0.16) * 0.06 - camara.giro) * v;
  camara.cerca += ((dentro ? 1.9 : 1) - camara.cerca) * v;
}

/** De un punto del disco (z sale hacia quien mira) a la pantalla. `escala` vale 1 a la distancia del sol. */
export function proyectar(x: number, y: number, z: number) {
  const [cg, sg, cc, sc] = [Math.cos(camara.giro), Math.sin(camara.giro), Math.cos(camara.cabeceo), Math.sin(camara.cabeceo)];
  const x1 = x * cg + z * sg;
  const z1 = -x * sg + z * cg;
  const fondo = y * sc + z1 * cc;
  const escala = LEJOS / (LEJOS + fondo);
  return { x: x1 * escala, y: -(y * cc - z1 * sc) * escala, escala, fondo };
}
