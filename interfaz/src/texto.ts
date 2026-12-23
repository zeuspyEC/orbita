import type { Conversacion, Pide } from "./api";

const hora = new Intl.DateTimeFormat("es", { hour: "2-digit", minute: "2-digit" });
const diaCorto = new Intl.DateTimeFormat("es", { day: "numeric", month: "short" });
const diaAnio = new Intl.DateTimeFormat("es", { day: "2-digit", month: "2-digit", year: "2-digit" });
const diaLargo = new Intl.DateTimeFormat("es", { weekday: "long", day: "numeric", month: "long" });
const diaCompleto = new Intl.DateTimeFormat("es", { day: "numeric", month: "long", year: "numeric" });

/** Días de calendario entre esa fecha y hoy. */
function diasAtras(d: Date, hoy = new Date()) {
  const dia = (x: Date) => Date.UTC(x.getFullYear(), x.getMonth(), x.getDate());
  return (dia(hoy) - dia(d)) / 86_400_000;
}

/** El día de dentro de `n` días, como lo guarda el servidor. */
export function enDias(n: number) {
  const d = new Date();
  d.setDate(d.getDate() + n);
  return [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((x) => String(x).padStart(2, "0")).join("-");
}

/** «Hoy», «Atrasado 3 días» o la fecha. */
export function cuandoSeguir(dia: string) {
  const [a, m, d] = dia.split("-").map(Number) as [number, number, number];
  const fecha = new Date(a, m - 1, d);
  const n = diasAtras(fecha);
  if (n === 0) return "Seguir hoy";
  if (n > 0) return n === 1 ? "Para ayer" : `Atrasado ${n} días`;
  return `Seguir el ${diaCorto.format(fecha)}`;
}

export const dinero = (n: number | null) => (n === null ? "Sin precio" : `$${n.toLocaleString("es", { useGrouping: "always" })}`);

export const horaDe = (f: number) => hora.format(f);

/** «hoy a las 10:00», «mañana a las 15:30», «el sábado 26 de diciembre a las 9:00». */
export function diaYHora(f: number) {
  const n = -diasAtras(new Date(f));
  return `${n === 0 ? "hoy" : n === 1 ? "mañana" : `el ${diaLargo.format(new Date(f)).replace(",", "")}`} a las ${horaDe(f)}`;
}

/** Una visita: con hora, sin ella («el sábado») o con dos días posibles («el viernes o el sábado»). */
export function visitaDe(z: { para: number; sinHora: boolean; otros: number[] }) {
  if (!z.sinHora) return diaYHora(z.para);
  return [z.para, ...z.otros].map((f) => diaYHora(f).split(" a las ")[0]).join(" o ");
}

export function fechaCorta(f: number) {
  const d = new Date(f);
  const n = diasAtras(d);
  if (n === 0) return hora.format(d);
  if (n === 1) return "Ayer";
  return (d.getFullYear() === new Date().getFullYear() ? diaCorto : diaAnio).format(d);
}

export function dia(f: number | null) {
  if (f === null) return "Sin fecha";
  const d = new Date(f);
  const n = diasAtras(d);
  if (n === 0) return "Hoy";
  if (n === 1) return "Ayer";
  return (d.getFullYear() === new Date().getFullYear() ? diaLargo : diaCompleto).format(d);
}

export function nombreDe(c: Conversacion) {
  return c.nombre ?? (c.telefono ? `+${c.telefono}` : c.tipo === "grupo" ? "Grupo sin nombre" : "Contacto sin nombre");
}

/** Para el círculo. De quien solo se sabe el teléfono, sus dos últimas cifras: las primeras se repiten. */
export function iniciales(c: Conversacion) {
  if (!c.nombre) return c.telefono?.slice(-2) ?? "?";
  const letra = (p: string | undefined) => p?.match(/[\p{L}\p{N}]/u)?.[0] ?? "";
  const partes = c.nombre.split(/\s+/).filter((p) => letra(p));
  return (letra(partes[0]) + letra(partes[1])).toUpperCase() || [...c.nombre][0]!;
}

export function autorDe(autor: string) {
  const [usuario, servidor] = autor.split("@");
  // Solo estas direcciones contienen el teléfono; las demás son un identificador interno.
  return servidor === "s.whatsapp.net" || servidor === "c.us"
    ? `+${usuario?.split(":")[0]}`
    : servidor
      ? "Participante sin nombre"
      : autor;
}

const PIDE: Record<string, string> = {
  disponible: "Si está disponible",
  precio: "Precio",
  credito: "Crédito",
  contado: "Pago de contado",
  cambio: "Dar algo en parte de pago",
  negociable: "Rebaja",
  fotos: "Fotos",
  tecnico: "Datos técnicos",
  papeles: "Papeles",
  garantia: "Garantía",
  prueba: "Prueba de manejo",
  visita: "Ir a verlo",
  ubicacion: "Ubicación",
  horario: "Horario",
  catalogo: "Otras opciones",
  interes: "Más información",
  despues: "Lo deja para después",
  descarte: "Ya no le interesa",
  tipo: "Busca un tipo de vehículo",
  dia: "Propone un día",
  deuda: "Deudas del vehículo",
  viaje: "Viene de otra ciudad",
  oferta: "Hace una oferta",
  estado: "Estado mecánico",
  vende: "Quiere vender el suyo",
  queja: "Está molesto o reclama",
  humano: "Hablar con una persona",
};

const OTROS_TEMAS: Record<string, string> = {
  presupuesto: "Dice cuánto tiene",
  saludo: "Solo saluda",
  cortesia: "Agradece o se despide",
  si: "Responde que sí",
  no: "Responde que no",
};
export const nombreTema = (t: string) => PIDE[t] ?? OTROS_TEMAS[t] ?? t;

/** En palabras, lo que el cliente espera que le respondan. */
export function enPalabras({ intenciones, presupuesto: p, audios }: Pide) {
  const v = intenciones.map((i) => PIDE[i]).filter((x) => x !== undefined);
  const $ = (n: number) => `$${n.toLocaleString("es", { useGrouping: "always" })}`;
  if (p) v.push(p.min && p.max ? `Tiene entre ${$(p.min)} y ${$(p.max)}` : p.max ? `Tiene hasta ${$(p.max)}` : `Tiene desde ${$(p.min!)}`);
  if (audios) v.push(audios === 1 ? "Un audio por escuchar" : `${audios} audios por escuchar`);
  return v;
}

const TIPOS: Record<string, string> = {
  imagen: "Imagen",
  video: "Video",
  audio: "Audio",
  documento: "Documento",
  sticker: "Sticker",
  archivo: "Archivo",
  contacto: "Contacto",
  ubicacion: "Ubicación",
  encuesta: "Encuesta",
  eliminado: "Mensaje eliminado",
  sin_descifrar: "Llegó un mensaje que Órbita no pudo leer. Míralo en tu teléfono",
  una_vez: "Foto o video de una sola vez. Solo se abre en tu teléfono",
};

/** Qué es un mensaje que no es solo texto. Nulo si lo es. */
export const tipoVisible = (t: string) => (t === "texto" || t === "aviso" ? null : (TIPOS[t] ?? "Mensaje no compatible"));

export interface Trozo {
  texto: string;
  enlace: boolean;
}

/** Separa los enlaces. El texto se muestra siempre como texto, nunca como HTML. */
export function trozos(t: string): Trozo[] {
  return t
    .split(/(https?:\/\/[^\s<>"]*[^\s<>".,;:!?)\]])/)
    .map((texto, i) => ({ texto, enlace: i % 2 === 1 }))
    .filter((x) => x.texto);
}
