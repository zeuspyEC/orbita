import { type Conversacion, pedir } from "./api";
import { nombreDe, tipoVisible } from "./texto";

/** Avisos del sistema: se encienden a mano y solo suenan si nadie está mirando Órbita. */
const puede = "Notification" in window;
let quiere = $state(localStorage.getItem("avisos") === "si");
let permiso = $state(puede ? Notification.permission : "denied");

export const encendidos = () => quiere && permiso === "granted";

/** Devuelve por qué no se pudo, o nada. */
export async function cambiar(): Promise<string> {
  if (encendidos()) quiere = false;
  else {
    if (puede && permiso !== "granted") permiso = await Notification.requestPermission();
    if (permiso !== "granted") return "El navegador tiene bloqueados los avisos de Órbita. Permítelos en el candado de la dirección.";
    quiere = true;
  }
  localStorage.setItem("avisos", quiere ? "si" : "no");
  return "";
}

function mostrar(titulo: string, texto: string, marca: string, alPulsar: () => void) {
  // Con la misma marca, uno nuevo ocupa el sitio del anterior en vez de amontonarse.
  const n = new Notification(titulo, { body: texto, tag: marca, icon: "/icono.svg" });
  n.onclick = () => {
    window.focus();
    n.close();
    alPulsar();
  };
}

/** Lo último que se avisó de cada conversación: un «leído» o un cambio de estado no vuelve a avisar. */
const vistos = new Map<number, number>();
/** Por qué se avisó de que cada una necesita a una persona. */
const pedidas = new Map<number, string>();
const RECIENTE = 10 * 60_000;

export async function llegaron(ids: number[], abrir: (c: Conversacion) => void, verLista: () => void) {
  if (!encendidos() || (document.visibilityState === "visible" && document.hasFocus())) return;
  if (ids.length > 5) return mostrar("Órbita", "Hay movimiento en varias conversaciones", "varias", verLista);
  for (const id of ids) {
    const c = await pedir<Conversacion>(`conversaciones/${id}`).catch(() => null);
    const u = c?.ultimo;
    if (c?.ignorado) continue;
    if (c?.ayuda && pedidas.get(id) !== c.ayuda) {
      pedidas.set(id, c.ayuda);
      mostrar(`${nombreDe(c)} te necesita`, c.ayuda, `c${id}`, () => abrir(c));
      continue;
    }
    if (c && !c.ayuda) pedidas.delete(id);
    if (!c || !u || u.propio || u.tipo === "aviso" || c.tipo === "grupo" || !c.fecha) continue;
    if (c.fecha < Date.now() - RECIENTE || c.fecha <= (vistos.get(id) ?? 0)) continue;
    vistos.set(id, c.fecha);
    mostrar(nombreDe(c), u.texto ?? tipoVisible(u.tipo) ?? "", `c${id}`, () => abrir(c));
  }
}

/** Una vez al día, desde las 8: a quién quedó en escribirle. */
export function recordar(cuantos: number, ver: () => void) {
  const d = new Date();
  const hoy = d.toDateString();
  if (!cuantos || !encendidos() || d.getHours() < 8 || localStorage.getItem("recordado") === hoy) return;
  localStorage.setItem("recordado", hoy);
  mostrar("Seguimiento de hoy", cuantos === 1 ? "Te toca escribirle a 1 cliente" : `Te toca escribirles a ${cuantos} clientes`, "seguir", ver);
}
