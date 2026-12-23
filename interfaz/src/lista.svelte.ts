import { pedir } from "./api";

const PAGINA = 50;
const MAXIMO = 200;

/** Lista del servidor por páginas, de lo más nuevo a lo más antiguo, que se puede poner al día. */
export class Lista<T extends { id: number }> {
  items = $state.raw<T[]>([]);
  siguiente = $state.raw<string | null>(null);
  cargada = $state(false);
  /** Lo demás que vino con la primera página. */
  resto = $state.raw<Record<string, unknown>>({});
  error = $state("");
  /** Lo que llegó en la última puesta al día, para animar solo eso. */
  nuevos: ReadonlySet<number> = new Set();

  #ocupada = false;
  #pendiente = false;
  #pidiendoMas = false;
  #turno: Promise<void> = Promise.resolve();

  constructor(
    private ruta: string,
    private clave: string,
    private fallo: (e: unknown) => void,
  ) {}

  async #pagina(cantidad: number, cursor?: string) {
    const union = this.ruta.includes("?") ? "&" : "?";
    const r = await pedir<Record<string, unknown>>(
      `${this.ruta}${union}cantidad=${cantidad}${cursor ? `&cursor=${cursor}` : ""}`,
    );
    if (!cursor) this.resto = r;
    return { items: r[this.clave] as T[], siguiente: r.siguiente as string | null };
  }

  /** Una petición a la vez; lo que se pide mientras tanto se hace al terminar. */
  async #hacer(f: () => Promise<void>) {
    this.#ocupada = true;
    let terminar!: () => void;
    this.#turno = new Promise((r) => (terminar = r));
    try {
      await f();
      this.error = "";
      this.cargada = true;
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
      this.fallo(e);
    } finally {
      this.#ocupada = false;
      terminar();
    }
    if (this.#pendiente) {
      this.#pendiente = false;
      await this.refrescar();
    }
  }

  /** `antes` corre justo antes de añadir lo recibido. */
  async mas(antes?: () => void) {
    if (this.#pidiendoMas) return;
    this.#pidiendoMas = true;
    try {
      // Llegar al final avisa una sola vez: si coincide con una puesta al día, se espera; no se descarta.
      while (this.#ocupada) await this.#turno;
      if (this.siguiente) await this.#masDesde(this.siguiente, antes);
    } finally {
      this.#pidiendoMas = false;
    }
  }

  async #masDesde(cursor: string, antes?: () => void) {
    await this.#hacer(async () => {
      const p = await this.#pagina(PAGINA, cursor);
      antes?.();
      const ids = new Set(p.items.map((x) => x.id));
      this.nuevos = new Set();
      this.items = [...this.items.filter((x) => !ids.has(x.id)), ...p.items];
      this.siguiente = p.siguiente;
    });
  }

  /** Para un `$effect`: mientras haya un error, vuelve a pedir sola. */
  insistir(tambien?: () => void) {
    if (!this.error) return;
    const reloj = setInterval(() => {
      this.refrescar();
      tambien?.();
    }, 5000);
    return () => clearInterval(reloj);
  }

  async refrescar() {
    if (this.#ocupada) {
      this.#pendiente = true;
      return;
    }
    await this.#hacer(async () => {
      const antes = this.items;
      const p = await this.#pagina(Math.min(MAXIMO, Math.max(PAGINA, antes.length)));
      const ids = new Set(p.items.map((x) => x.id));
      const conocidos = new Set(antes.map((x) => x.id));
      this.nuevos = this.cargada ? new Set(p.items.filter((x) => !conocidos.has(x.id)).map((x) => x.id)) : new Set();
      // Solo se conserva lo más antiguo si enlaza con lo recibido; si no, quedaría un hueco sin avisar.
      const corte = antes.findLastIndex((x) => ids.has(x.id));
      if (antes.length > MAXIMO && p.siguiente && corte >= 0) {
        this.items = [...p.items, ...antes.slice(corte + 1)];
      } else {
        this.items = p.items;
        this.siguiente = p.siguiente;
      }
    });
  }
}
