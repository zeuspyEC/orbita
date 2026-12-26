export interface Persona {
  nombre: string;
  rol: "dueno" | "vendedor";
}

export type Vista = "atendiendo" | "esperando" | "resueltas" | "grupos" | "seguir" | "contestadas" | "ignoradas" | "listos";
/** Si Órbita responde sola, en general. */
export type Modo = "apagado" | "observando" | "respondiendo";

/** Un grupo de clientes con su propio interruptor. */
export interface ListaClientes {
  id: number;
  nombre: string;
  modo: "ignorar" | "avisar" | "responder" | "retomar";
  miembros: number;
  /** Llevan una semana o más sin escribir. */
  dormidos: number;
}
export const MODOS_LISTA: [ListaClientes["modo"], string, string][] = [
  ["ignorar", "No les escribe", "Órbita no les contesta nunca, aunque lo general esté encendido."],
  ["avisar", "Solo avisar", "No envía nada: anota qué habría contestado y te avisa."],
  ["responder", "Contesta sola", "Les contesta como a cualquiera, aunque lo general esté apagado."],
  ["retomar", "Contesta y retoma", "Les contesta y puedes preparar un mensaje para los que se quedaron callados; sale solo cuando tú lo empiezas."],
];
export const PRIORIDADES: [1 | 2 | 3, string][] = [
  [1, "Alta"],
  [2, "Media"],
  [3, "Baja"],
];
export type Contadores = Record<Vista | "ayuda" | "pendientes", number> & { modo: Modo; /** AutoPublicador no tiene listo el catálogo en PDF. */ sinPdf: boolean };

export type Canal = "whatsapp" | "facebook" | "messenger" | "instagram" | "tiktok";

export interface Conversacion {
  id: number;
  canal: Canal;
  tipo: "individual" | "grupo";
  estado: "esperando" | "atendiendo" | "resuelta";
  nombre: string | null;
  telefono: string | null;
  responsable: string | null;
  /** La atiende quien inició sesión. */
  mia: boolean;
  fecha: number | null;
  ultimo: { tipo: string; texto: string | null; propio: boolean; fallido: boolean | null } | null;
  conexion: number;
  /** Una persona permitió responder por ese número. */
  envia: boolean;
  /** Órbita le contesta sola. */
  automatico: boolean;
  /** Lo que se eligió para este cliente; nulo, como su grupo o el ajuste general. */
  automaticoPropio: boolean | null;
  dePrueba: boolean;
  /** En qué punto va, la misma etiqueta que en WhatsApp Business. */
  marca: string | null;
  /** Su grupo de clientes. */
  lista: number | null;
  listaNombre: string | null;
  listaModo: ListaClientes["modo"] | null;
  /** 1 alta, 2 media, 3 baja. */
  prioridad: 1 | 2 | 3 | null;
  /** Órbita la dejó en manos de una persona. */
  entregada: boolean;
  /** Por qué hace falta una persona. */
  ayuda: string | null;
  /** Por qué ya no se trata con él; nulo si sí. */
  ignorado: Ignorado | null;
  etapa: Etapa | null;
  /** AAAA-MM-DD. */
  seguirEl: string | null;
  seguirMotivo: string | null;
  /** Qué tantas ganas de comprar se le notan, de 0 a 100, y por qué. Nulo: todavía no se midió. */
  interes: number | null;
  interesPor: string[];
  /** El vehículo del que se viene hablando. Nulo: no se sabe con certeza. */
  quiere: string | null;
  /** En pausa por el último precio: cuándo contesta Órbita si nadie lo hace. */
  pausaHasta: number | null;
  /** La visita que tiene por delante. */
  cita: { id: number; para: number; estado: EstadoCita; sinHora: boolean; otros: number[] } | null;
}

/** Lo que se sabe de un cliente, de un vistazo. */
export interface QuienEs {
  nombre: string | null;
  /** Como se puso en su WhatsApp. */
  perfil: string | null;
  ganas: number;
  temple: string;
  porque: string[];
  vehiculos: { id: number; nombre: string; precio: number | null; estado: string }[];
  /** Lo que busca y no hay. */
  pedidos: { id: number; busca: string }[];
  dinero: { min: number | null; max: number | null } | null;
  ofrecio: number | null;
  /** De dónde dijo que es, y cuánto tarda en venir si es de otra ciudad. */
  vive: { donde: string; region: string; lejos: boolean; tarda: string | null } | null;
  daCambio: boolean;
  /** Segundos que tarda en contestar por lo general. */
  tarda: number | null;
  mensajes: number;
  ultimo: number | null;
  sigue: { para: number; por: string } | null;
  /** Por qué no se le va a escribir. */
  detenido: string | null;
  ojo: string[];
}

/** Los números de un día. */
export interface DiaMedido {
  clientes: number;
  piden: number;
  orbita: { respuestas: number; siguieron: number; espera: number | null; mensajes: number };
  personas: { respuestas: number; siguieron: number; espera: number | null; mensajes: number };
  sin_respuesta: number;
  no_entendio: number;
  callo_de_mas: number;
  demoras: number;
  corregidas: number;
  reclamos: number;
  citas: number;
  vinieron: number;
  faltaron: number;
}

/** Lo que Órbita aprendió, lo que le falta saber y cómo le va. */
export interface Cerebro {
  preguntas: { id: number; conversacion: number; cliente: string | null; vehiculo: string | null; texto: string; fecha: number }[];
  saberes: { id: number; vehiculo: string | null; pregunta: string; respuesta: string; usos: number }[];
  notas: string[];
  recientes: { conversacion: number; cliente: string | null; clase: string; dijo: string | null; hizo: string | null; fecha: number }[];
  hoy: DiaMedido;
  dias: { fecha: number; datos: DiaMedido }[];
  /** Cuántas frases de clientes conoce. */
  frases: number;
  /** Ya usa la red que aprendió con los chats de aquí. */
  propia: boolean;
}

export type EstadoCita = "por_confirmar" | "confirmada" | "cumplida" | "no_vino" | "cancelada";
export interface Cita {
  id: number;
  conversacion: number;
  cliente: string | null;
  /** Milisegundos desde 1970. */
  para: number;
  estado: EstadoCita;
  sinHora: boolean;
  /** Los otros días en que tal vez venga. */
  otros: number[];
  vehiculo: string | null;
}

/** Un día que no es como los demás. `dia`: días desde 1970, donde está el negocio; las horas, en minutos del día. */
export interface DiaEspecial {
  dia: number;
  atiende: boolean;
  desde: number | null;
  hasta: number | null;
  /** Por qué no se atiende, como se le dice al cliente. */
  motivo: string | null;
}
export interface Dias {
  hoy: number;
  /** El horario de siempre para recibir visitas. */
  abre: number;
  cierra: number;
  dias: DiaEspecial[];
}

/** Una reserva o una venta en marcha. El dinero, en centavos. */
export interface Trato {
  id: number;
  conversacion: number;
  cliente: string;
  vehiculo: string;
  estado: "reserva_pedida" | "por_verificar" | "pagado" | "saldo_pendiente" | "papeles_pendientes" | "papeles_pagados";
  /** El estado, dicho para leerlo. */
  dicho: string;
  /** En cuánto quedaron, en dólares. Nulo: nadie lo ha dicho. */
  precio: number | null;
  recibido: number;
  enRevision: number;
  porVerificar: number;
  /** Nulo si no se sabe el precio. */
  saldo: number | null;
  /** El que tiene firmado: el de la reserva o, con todo pagado, el de la compra total. */
  contrato: "reserva" | "compra" | null;
  /** Todavía no se le puede entregar. */
  enArreglo: boolean;
  papelesIncluidos: boolean;
  papelesPagados: boolean;
  /** Abierto desde el chat del dueño, probando. */
  prueba: boolean;
  movido: number;
  historial: { dicho: string; centavos: number | null; quien: string; medio: string | null; nota: string | null; fecha: number; comprobante: number | null }[];
}

/** A quién le va a escribir Órbita sin que él acabe de escribir. */
export interface Toque {
  conversacion: number;
  cliente: string | null;
  clase: "vispera" | "recordar" | "cerrado" | "negociado" | "no_vino" | "paso" | "segunda" | "despues" | "llego" | "novedades" | "silencio" | "retomar" | "apertura";
  para: number;
  por: string;
  interes: number;
  /** Se envía; si no, solo se anota. */
  sale: boolean;
}
export interface Fila {
  sigue: Toque[];
  detenidos: { por: string; cuantos: number }[];
  /** WhatsApp limitó el número: hasta cuándo no se escribe primero. */
  frenado: number | null;
  resultados: { clase: Toque["clase"]; veces: number; contestaron: number }[];
}

export interface Medicion {
  dias: number;
  meta: number;
  frenado: number | null;
  embudo: { hablados: number; siguieron: number; conCita: number; faltaFecha: number; curiosos: number; vinieron: number; noVinieron: number };
  tiempos: { solo: boolean; veces: number; mitad: number; casiTodos: number }[];
  trabajo: { contestadas: number; calladas: number; frenadas: number; retomadas: number; naturalidad: number | null; sinRespuesta: number; enviados: number; /** Pidieron el catálogo y no había un PDF que mandar. */ sinCatalogo: { veces: number; clientes: number } };
  aprendido: {
    acierto: number | null;
    clientes: number | null;
    veces: number;
    historia: { fecha: number; acierto: number; clientes: number; manda: boolean }[];
    empuja: { que: string; peso: number }[];
  };
  frases: { texto: string; veces: number; contestaron: number }[];
  sugerencias: { id: number; conversacion: number; frase: string; tema: string; respuesta: string | null }[];
}

/** Lo que un cliente necesita y solo una persona le puede dar. */
export interface Pendiente {
  conversacion: number;
  cliente: string | null;
  telefono: string | null;
  necesita: string[];
  dijo: string | null;
  desde: number;
  /** Hay que mandarle algo: escribirle no basta. */
  mandar: boolean;
  urgente: boolean;
}

/** Un cliente que ya esperaba respuesta, y lo que se le diría. */
export interface Atrasado {
  conversacion: number;
  mensaje: number;
  cliente: string | null;
  telefono: string | null;
  desde: number;
  dijo: string;
  interes: number;
  enFila: boolean;
  /** Por qué no se le contestó, si se intentó. */
  quedo: string | null;
  mensajes: string[];
  adjunto: string | null;
  puntos: number | null;
  /** Si el cliente contesta lo que suelen contestar, cuántas veces sabría seguir. */
  sigue: { sabe: number; de: number; falla: string[]; lista: boolean };
  /** Por qué lo tiene que ver una persona. */
  impide: string | null;
}

/** Una de las frases con que Órbita lleva hacia la cita. */
export interface FraseEditable {
  clave: string;
  cuando: string;
  texto: string;
  fabrica: string;
  propia: boolean;
}

/** El primer mensaje para un número, antes de enviarlo. */
export interface Previa {
  telefono?: string;
  nombre?: string | null;
  texto?: string;
  gancho?: string | null;
  vehiculos?: number[];
  adjuntos?: string[];
  /** Lo que Órbita sacó de la nota. */
  sabe?: string[];
  puntos?: number;
  peros?: string[];
  conversacion?: number | null;
  /** Por qué no se le escribe. */
  impide: string | null;
}

export type Etapa = "interesado" | "negociando" | "vendido" | "descartado" | "sin_respuesta";
export const ETAPAS: [Etapa, string][] = [
  ["interesado", "Interesado"],
  ["negociando", "Negociando"],
  ["vendido", "Vendido"],
  ["descartado", "Descartado"],
  ["sin_respuesta", "No respondió"],
];

export type Ignorado = "problema" | "ya_compro" | "no_es_cliente" | "otro" | "hizo_negocio" | "comision" | "hizo_cambio" | "no_responder" | "solo_credito";
export const IGNORADOS: [Ignorado, string][] = [
  ["no_responder", "No molestar nunca más (compró en otro lado, o lo pidió)"],
  ["ya_compro", "Nos compró a nosotros"],
  ["hizo_negocio", "Hizo negocio con nosotros"],
  ["hizo_cambio", "Hizo un cambio con nosotros"],
  ["comision", "Dejó su carro a comisión"],
  ["solo_credito", "Solo buscaba crédito"],
  ["no_es_cliente", "No es cliente"],
  ["problema", "Cliente problema"],
  ["otro", "Otro motivo"],
];

export interface Ficha {
  nombre: string | null;
  etapa: Etapa | null;
  busca: string | null;
  presupuesto: number | null;
  notas: string | null;
  etiquetas: string[];
  seguirEl: string | null;
  seguirMotivo: string | null;
  version: number;
}

/** El último en escribir fue el cliente, o lo que se le respondió no salió. */
export const esperaRespuesta = (c: Conversacion) =>
  c.ultimo !== null && (!c.ultimo.propio || c.ultimo.fallido === true) && c.estado !== "resuelta" && c.tipo === "individual";

export interface Mensaje {
  id: number;
  autor: string;
  autorNombre: string | null;
  propio: boolean;
  tipo: string;
  texto: string | null;
  fecha: number | null;
  entrega: string | null;
  /** Por qué no salió. Solo lo que se escribió desde aquí. */
  motivo: string | null;
  /** Lo mandó Órbita sola. */
  automatico: boolean;
  eliminado: boolean;
  archivo: Archivo | null;
}

export interface Archivo {
  estado: "pendiente" | "disponible" | "no_recuperable";
  nombre: string | null;
  bytes: number | null;
  motivo: string | null;
  /** Alguien lo pidió y está bajando. */
  pedido: boolean;
  ancho: number | null;
  alto: number | null;
  /** Lo que se dice en la nota de voz, y si se oyó con certeza suficiente para fiarse. */
  oido: string | null;
  claro: boolean;
  sinOir: string | null;
  oyendo: boolean;
}

/** El programa que pasa las notas de voz a texto. */
export interface Voz {
  sePuede: boolean;
  lista: boolean;
  bajando: boolean;
  bytes: number;
  total: number;
  error: string | null;
  oidas: number;
  faltan: number;
}

/** Lo que el cliente escribió y nadie ha contestado. */
export interface Pide {
  intenciones: string[];
  presupuesto: { min: number | null; max: number | null } | null;
  audios: number;
  /** Para leer, cambiar y decidir: nunca salen solas. */
  propuestas: string[];
}

export type EstadoVehiculo = "disponible" | "reservado" | "vendido";

export interface Vehiculo {
  id: number;
  /** Lo dijiste en un chat y el catálogo todavía no lo sabe. */
  dichoVendido: boolean;
  /** A los clientes se les puede decir que se vendió; si no, se les dice que está reservado. */
  diceVendido: boolean;
  /** Cómo lo llama el catálogo de fuera. Nulo si se escribió aquí. */
  externo: string | null;
  nombre: string;
  anio: number | null;
  precio: number | null;
  kilometraje: string | null;
  color: string | null;
  transmision: string | null;
  combustible: string | null;
  detalle: string | null;
  /** Matrícula y deudas, si el catálogo lo dice. */
  matricula: string | null;
  /** Lo que escribiste a mano en su ficha: motor, puertas, tracción y carrocería. */
  rasgos?: string | null;
  /** Como «golpe: rayón en la puerta». Nulo: su catálogo no lo dice. */
  detalles?: string[] | null;
  visita?: "patio" | "cita" | "no" | null;
  pruebaManejo?: boolean | null;
  soloContado?: boolean | null;
  /** La foto con precio que se le manda al cliente primero, si su catálogo la tiene. */
  tarjeta?: string | null;
  /** Quién lo está pagando y cuánto le falta, en una línea. */
  trato?: string | null;
  estado: EstadoVehiculo;
  fotos: string[];
}

/** Del que se está hablando en una conversación. */
export interface Sugerido extends Vehiculo {
  por: "nombrado" | "presupuesto";
  /** Lo que se le podría mandar. */
  ficha: string;
}

export interface Fuente {
  direccion: string;
  leido: number | null;
  motivo: string | null;
}

export interface Respuesta {
  id: number;
  tema: string;
  texto: string;
}

export interface Regla {
  /** Cero: nueva. */
  id: number;
  nombre: string;
  cuando: "tema" | "primero" | "fuera" | "silencio" | "retomar";
  temas: string[];
  texto: string | null;
  adjunto: "catalogo" | "ficha" | null;
  horas: number | null;
  /** Después de contestar, la deja en manos de una persona. */
  avisa: boolean;
  activa: boolean;
}

export interface Hecha {
  id: number;
  conversacion: number;
  cliente: string | null;
  escribio: string | null;
  resultado: "enviada" | "observada" | "omitida";
  motivo: string | null;
  texto: string | null;
  adjunto: string | null;
  regla: string | null;
  fecha: number;
  puntos: number | null;
  peros: string[];
  /** Nadie intervino y Órbita retomó. */
  rescate: boolean;
  /** Escribió ella primero: por qué. */
  toque: Toque["clase"] | null;
}

export interface Flujos {
  /** Horas en minutos del día; el lunes es 1. */
  ajustes: {
    modo: Modo;
    desde: number;
    hasta: number;
    dias: number[];
    zona: number;
    espera: number;
    pausa: number;
    tope: number;
    reservado: string;
    disponibles: string;
    citas_desde: number;
    citas_hasta: number;
    /** Minutos que espera a una persona antes de retomar. 0: nunca. */
    rescate: number;
    /** Minutos que te espera cuando insisten en el último precio. */
    espera_precio: number;
    respaldo_precio: string;
    /** De noche contesta, pero solo información. */
    fuera_horario: boolean;
    respaldo_noche: string;
    /** Segundos para confirmar que un vehículo sigue disponible, justo antes de mandarlo. */
    comprobacion: number;
    /** Cómo se lee el horario de atención. Lo arma el servidor. */
    horario: string;
    /** Confirma sola una visita dentro del horario. */
    citas_solas: boolean;
    /** De cada 100 que siguieron escribiendo, cuántos deben llegar a una cita. */
    meta: number;
    iniciativa_desde: number;
    iniciativa_hasta: number;
  };
  reglas: Regla[];
  hechas: Hecha[];
  temas: string[];
}

export interface Campana {
  id: number;
  nombre: string;
  estado: "pausada" | "enviando" | "terminada";
  total: number;
  enviados: number;
  omitidos: number;
  contestaron: number;
  envia: boolean;
  /** Cada cliente lleva su mensaje. */
  propia: boolean;
  /** Por qué se detuvo sola. */
  freno: string | null;
}

export interface Candidato {
  id: number;
  conexion: number;
  nombre: string | null;
  telefono: string | null;
  etapa: Etapa | null;
  escribio: boolean;
  callado: boolean;
  /** Ya nos compró: se le ofrece otro, no se le pregunta si todavía busca. */
  nuestro: boolean;
  dias: number;
}

export interface Conexion {
  id: number;
  canal: Canal;
  nombre: string;
  estado: "desconectada" | "vinculando" | "conectada" | "requiere_intervencion";
  motivo: string | null;
  envia: boolean;
  /** Nunca entró un teléfono: se puede quitar. */
  sinUsar: boolean;
}

export interface Vinculacion {
  etapa: "pedida" | "en_curso" | "vinculada" | "fallida";
  qr: { lado: number; trazo: string } | null;
  codigo: string | null;
  segundos: number | null;
  motivo: string | null;
}

export class SinSesion extends Error {}
/** No existe, o dejó de estar a la vista de esta persona. */
export class NoExiste extends Error {}

/** Pide algo al servidor. Lanza `SinSesion` si hay que volver a entrar. */
export async function pedir<T>(ruta: string, cuerpo?: object): Promise<T> {
  let r: Response;
  try {
    r = await fetch(`/api/${ruta}`, {
      ...(cuerpo && { method: "POST", body: JSON.stringify(cuerpo) }),
      // El servidor no sabe qué día es aquí, y de eso depende a quién toca escribir hoy.
      headers: { "x-desfase": String(-new Date().getTimezoneOffset()), ...(cuerpo && { "content-type": "application/json" }) },
      signal: AbortSignal.timeout(cuerpo || ruta === "al-dia" || ruta === "cerebro" ? 30_000 : 8_000),
    });
  } catch (e) {
    throw new Error((e as Error).name === "TimeoutError" ? "La PC está ocupada y tardó demasiado. Vuelve a intentarlo" : "No hay conexión con el servidor");
  }
  const datos = await r.json().catch(() => ({}));
  if (r.status === 401) throw new SinSesion("Tu sesión terminó");
  if (r.status === 404) throw new NoExiste(datos.error ?? "No existe");
  if (!r.ok) throw new Error(datos.error ?? `Error ${r.status}`);
  return datos;
}

/** Lo que se adjunta desde la PC. Hasta 16 MB, como deja WhatsApp. */
export const SUBIR_MAXIMO = 16 << 20;
export interface Subido {
  huella: string;
  nombre: string;
  tipo: "foto" | "audio" | "video" | "documento";
}

/** Lo que se entendió de una captura de Messenger. */
export interface Leida {
  telefono: string | null;
  /** Había más de un teléfono que podría ser el suyo. */
  otros: string[];
  nombre: string | null;
  contexto: string;
  dijo: string[];
  vehiculos: string[];
  falta: string | null;
}
export async function leerCaptura(a: File): Promise<Leida> {
  if (a.size > SUBIR_MAXIMO) throw new Error("La imagen es demasiado grande");
  let r: Response;
  try {
    r = await fetch("/api/capturas", { method: "POST", body: a, headers: { "content-type": "application/octet-stream" }, signal: AbortSignal.timeout(60_000) });
  } catch (e) {
    throw new Error((e as Error).name === "TimeoutError" ? "La PC está ocupada y tardó demasiado. Vuelve a intentarlo" : "No hay conexión con el servidor");
  }
  const datos = await r.json().catch(() => ({}));
  if (r.status === 401) throw new SinSesion("Tu sesión terminó");
  if (!r.ok) throw new Error(datos.error ?? `Error ${r.status}`);
  return datos;
}

/** Lo guarda en el servidor; sale recién al confirmar el envío. */
export async function subir(a: File): Promise<Subido> {
  if (a.size > SUBIR_MAXIMO) throw new Error("WhatsApp no deja enviar archivos de más de 16 MB");
  if (a.size === 0) throw new Error("El archivo está vacío");
  let r: Response;
  try {
    r = await fetch("/api/subir", {
      method: "POST",
      body: a,
      headers: { "content-type": "application/octet-stream", "x-nombre": encodeURIComponent(a.name) },
      signal: AbortSignal.timeout(120_000),
    });
  } catch {
    throw new Error("No hay conexión con el servidor");
  }
  const datos = await r.json().catch(() => ({}));
  if (r.status === 401) throw new SinSesion("Tu sesión terminó");
  if (!r.ok) throw new Error(datos.error ?? `Error ${r.status}`);
  return datos;
}
