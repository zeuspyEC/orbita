<!-- Iniciar conversaciones: el número, el nombre si se sabe y, a la derecha, lo que el dueño sabe de esa persona. Órbita arma un
     mensaje para cada una, él lo revisa y sale de uno en uno: jamás a dos personas a la vez. -->
<script lang="ts">
  import { type Campana, type Conexion, type Leida, type Previa, leerCaptura, pedir } from "./api";
  import Icono from "./Icono.svelte";
  import Ventana from "./Ventana.svelte";

  interface Props {
    conexiones: Conexion[];
    fallo: (e: unknown) => void;
    abrir: (conversacion: number) => void;
    /** Vuelve a pedir los números: aquí se puede encender uno. */
    releer: () => Promise<void>;
  }
  let { conexiones, fallo, abrir, releer }: Props = $props();

  interface Fila {
    id: number;
    telefono: string;
    nombre: string;
    contexto: string;
    /** Lo que propone Órbita, y cómo lo dejó el dueño. */
    previa: Previa | null;
    /** Uno por mensaje: así como se ven, así salen. */
    mensajes: string[];
    va: boolean;
    /** Salió de una captura: lo que se entendió y lo que falta. */
    leida: Leida | null;
  }
  let siguiente = 0;
  const vacia = (telefono = "", nombre = "", contexto = ""): Fila => ({ id: siguiente++, telefono, nombre, contexto, previa: null, mensajes: [], va: true, leida: null });

  const ORIGENES = ["", "Messenger", "Marketplace", "Facebook", "Instagram", "TikTok", "Live", "Llamada", "Vino al patio"];
  const numeros = $derived(conexiones.filter((c) => c.canal === "whatsapp"));

  let ventana: Ventana<string>;
  let filas = $state<Fila[]>([vacia()]);
  let origen = $state("Messenger");
  let pais = $state(localStorage.getItem("pais") ?? "593");
  let piloto = $state(true);
  let conexion = $state<number>();
  let paso = $state<"escribir" | "revisar">("escribir");
  let confirmando = $state(false);
  let ocupado = $state(false);
  let error = $state("");
  let enCurso = $state.raw<Campana[]>([]);

  /** Los párrafos de una propuesta son mensajes distintos. */
  const partir = (t: string) => t.split(/\n\s*\n/).map((x) => x.trim()).filter(Boolean);
  const junto = (f: Fila) => f.mensajes.flatMap(partir).join("\n\n");

  const llenas = $derived(filas.filter((f) => f.telefono.trim()));
  const salen = $derived(llenas.filter((f) => f.va && f.previa && !f.previa.impide && junto(f)));
  const numero = $derived(numeros.find((n) => n.id === conexion));
  /** Uno sale enseguida; entre uno y otro pasan de 4 a 9 minutos. */
  const demora = $derived(Math.round((salen.length - 1) * 6.5));

  async function hacer(f: () => Promise<unknown>) {
    if (ocupado) return;
    ocupado = true;
    error = "";
    try {
      await f();
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    } finally {
      ocupado = false;
    }
  }

  const verEnCurso = async () => void (enCurso = (await pedir<Campana[]>("campanas")).filter((c) => c.propia).slice(0, 5));

  export function mostrar() {
    conexion ??= numeros[0]?.id;
    ventana.mostrar();
    hacer(verEnCurso);
  }

  /** Pegar varios renglones crea varias filas: «0990000001 Ana, por Messenger el Vitara». */
  function pegar(e: ClipboardEvent, f: Fila) {
    const t = e.clipboardData?.getData("text") ?? "";
    const renglones = t.split(/\r?\n/).filter((l) => l.trim());
    if (renglones.length < 2 && !/[A-Za-zÁÉÍÓÚÑáéíóúñ]/.test(t)) return;
    e.preventDefault();
    const nuevas = renglones.map((l) => {
      const m = l.trim().match(/^([+\d][\d\s().-]{5,})\s*[-,;:\t]?\s*([^,;\t]*)[,;\t]?\s*(.*)$/);
      return m ? vacia(m[1]!.trim(), m[2]!.trim(), m[3]!.trim()) : vacia(l.trim());
    });
    const i = filas.indexOf(f);
    filas.splice(i, f.telefono.trim() ? 0 : 1, ...nuevas);
  }

  let leyendo = $state("");
  let encima = $state(false);
  /** Suma lo leído a la lista. Si a nadie le falta nada, pasa directo a revisar los mensajes. */
  async function sumar(leidas: Leida[]) {
    const ya = new Set(filas.map((f) => f.telefono.replace(/\D/g, "")).filter(Boolean));
    const suman = leidas.map((l) => ({ ...vacia(l.telefono ?? "", l.nombre ?? "", l.contexto), leida: l })).filter((f) => !f.telefono || !ya.has(f.telefono));
    filas = [...filas.filter((f) => f.telefono.trim() || f.nombre || f.contexto), ...suman];
    if (!filas.length) filas = [vacia()];
    if (suman.length && !error && filas.every((f) => f.telefono)) await armar();
  }

  /** Las que se comparten a la aplicación del teléfono llegan ya leídas. */
  export async function recibir(leidas: Leida[]) {
    while (ocupado) await new Promise((r) => setTimeout(r, 200));
    conexion ??= numeros[0]?.id;
    paso = "escribir";
    ventana.mostrar();
    hacer(() => sumar(leidas));
  }

  /** Una captura de Messenger basta: de ahí salen el nombre, el teléfono, el carro y lo que pidió. */
  function capturas(archivos: Iterable<File>) {
    const v = [...archivos].filter((a) => a.type.startsWith("image/"));
    if (!v.length) return;
    hacer(async () => {
      const leidas: Leida[] = [];
      for (const [i, a] of v.entries()) {
        leyendo = v.length > 1 ? `Leyendo ${i + 1} de ${v.length}…` : "Leyendo la captura…";
        try {
          leidas.push(await leerCaptura(a));
        } catch (e) {
          error = `${a.name}: ${(e as Error).message}`;
        }
      }
      leyendo = "";
      await sumar(leidas);
    }).finally(() => (leyendo = ""));
  }
  /** Copiar la captura y pegarla con Ctrl+V también vale. */
  function pegado(e: ClipboardEvent) {
    const v = [...(e.clipboardData?.files ?? [])];
    if (v.some((a) => a.type.startsWith("image/"))) {
      e.preventDefault();
      capturas(v);
    }
  }

  const preparar = () => hacer(armar);
  const armar = async () => {
      localStorage.setItem("pais", pais);
      const v = await pedir<Previa[]>("campanas/preparar", {
        conexion,
        pais,
        origen,
        filas: llenas.map((f) => ({ telefono: f.telefono, nombre: f.nombre, contexto: f.contexto })),
      });
      llenas.forEach((f, i) => {
        f.previa = v[i]!;
        f.mensajes = partir(v[i]!.texto ?? "");
        f.va = !v[i]!.impide;
      });
      paso = "revisar";
      confirmando = false;
    };

  const empezar = () =>
    hacer(async () => {
      const v = await pedir<Campana[]>("campanas", {
        conexion,
        nombre: `Conversaciones del ${new Date().toLocaleDateString("es", { day: "numeric", month: "long" })}`,
        texto: "Cada uno con su mensaje",
        catalogo: false,
        sigue: piloto,
        porDia: 30,
        clientes: [],
        telefonos: "",
        pais,
        aperturas: salen.map((f) => ({
          telefono: f.telefono,
          nombre: f.nombre || f.previa!.nombre || "",
          contexto: [f.contexto, origen && !f.contexto.toLowerCase().includes(origen.toLowerCase()) ? `por ${origen}` : ""].filter(Boolean).join(", "),
          texto: junto(f),
          // Si el dueño cambió el mensaje, ya no se compara con los demás.
          vehiculos: f.previa!.vehiculos ?? [],
          gancho: junto(f) === partir(f.previa!.texto ?? "").join("\n\n") ? f.previa!.gancho : null,
          sigue: piloto,
        })),
      });
      await pedir(`campanas/${v[0]!.id}`, { enviar: true });
      filas = [vacia()];
      paso = "escribir";
      confirmando = false;
      await verEnCurso();
    });

  const encender = () =>
    hacer(async () => {
      await pedir(`conexiones/${conexion}/responder`, { permitir: true });
      await releer();
    });

  const mover = (c: Campana, enviar: boolean) =>
    hacer(async () => {
      await pedir(`campanas/${c.id}`, { enviar });
      await verEnCurso();
    });

  const ESTADOS = { pausada: "En pausa", enviando: "Saliendo de uno en uno", terminada: "Terminado" };
</script>

<svelte:window onpaste={pegado} />
<Ventana bind:this={ventana} titulo="Iniciar conversaciones" ancho={920}>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if paso === "escribir"}
    <label
      class={["captura", { encima }]}
      ondragover={(e) => (e.preventDefault(), (encima = true))}
      ondragleave={() => (encima = false)}
      ondrop={(e) => {
        e.preventDefault();
        encima = false;
        capturas(e.dataTransfer?.files ?? []);
      }}
    >
      <input type="file" accept="image/*" multiple disabled={ocupado} onchange={(e) => (capturas(e.currentTarget.files ?? []), (e.currentTarget.value = ""))} />
      <b>{leyendo || "Subir capturas de Messenger"}</b>
      <span>Órbita saca el nombre, el teléfono, el carro y lo que pidió. Puedes elegir varias, soltarlas aquí o pegarlas.</span>
    </label>
    <p class="nota">O escríbelos tú: un número por renglón. A la derecha, lo que sepas de esa persona: mientras más pongas, más suyo será el mensaje. Esa nota no se le envía.</p>
    <div class="todos">
      <label>
        De dónde salieron
        <select bind:value={origen}>{#each ORIGENES as o (o)}<option value={o}>{o || "No decirlo"}</option>{/each}</select>
      </label>
      <label class="pais">País<input bind:value={pais} inputmode="numeric" maxlength="3" /></label>
      {#if numeros.length > 1}
        <label>Sale por<select bind:value={conexion}>{#each numeros as n (n.id)}<option value={n.id}>{n.nombre}</option>{/each}</select></label>
      {/if}
      <label class="palanca"><input type="checkbox" role="switch" bind:checked={piloto} /><span><b>Piloto automático</b>Órbita sigue la conversación hasta la cita</span></label>
    </div>
    <ul class="filas">
      {#each filas as f, i (f.id)}
        <li>
          <input class="tel" type="tel" bind:value={f.telefono} onpaste={(e) => pegar(e, f)} placeholder="099 000 0001" aria-label="Número {i + 1}" autocomplete="off" />
          <input class="nom" bind:value={f.nombre} placeholder="Nombre, si lo sabes" maxlength="80" aria-label="Nombre {i + 1}" autocomplete="off" />
          <textarea class="ctx" rows="1" bind:value={f.contexto} maxlength="1000" placeholder="Le interesa el Vitara, tiene 5000 y una moto para dar" aria-label="Lo que sabes de {f.nombre || `el número ${i + 1}`}"></textarea>
          <button type="button" class="icono" onclick={() => (filas = filas.length > 1 ? filas.filter((x) => x !== f) : [vacia()])} aria-label="Quitar renglón {i + 1}" title="Quitar"><Icono n="cerrar" lado={18} /></button>
          {#if f.leida && !f.telefono.trim()}<span class="falta">{f.leida.falta ?? "Falta su teléfono"}</span>
          {:else if f.leida?.otros.length}<span class="falta">Hay más de un teléfono en la captura. También vi {f.leida.otros.join(" y ")}</span>{/if}
        </li>
      {/each}
    </ul>
    <button class="agregar" onclick={() => filas.push(vacia())}><Icono n="mas" lado={18} />Otro número</button>
    <p class="nota">También puedes pegar una lista: «0990000001 Ana, le interesa el Vitara». Escribe solo a quien te dejó su número o te pidió información.</p>

    {#if enCurso.length}
      <h3>Lo que ya empezaste</h3>
      <ul class="curso">
        {#each enCurso as c (c.id)}
          <li>
            <div>
              <b>{c.nombre}</b>
              <span>{c.freno ?? ESTADOS[c.estado]} · {c.enviados} de {c.total} · {c.contestaron} contestaron{c.omitidos ? ` · ${c.omitidos} sin escribir` : ""}</span>
            </div>
            {#if c.estado === "enviando"}<button class="boton suave" disabled={ocupado} onclick={() => mover(c, false)}>Pausar</button>
            {:else if c.estado === "pausada"}<button class="boton suave" disabled={ocupado} onclick={() => mover(c, true)}>Seguir</button>{/if}
          </li>
        {/each}
      </ul>
    {/if}
  {:else}
    <ul class="previas">
      {#each llenas as f (f.id)}
        {const p = $derived(f.previa)}
        <li class={{ fuera: !f.va || p?.impide }}>
          <div class="quien">
            <label><input type="checkbox" bind:checked={f.va} disabled={!!p?.impide} /><b>{f.nombre || p?.nombre || f.telefono}</b></label>
            {#if p?.impide}<span class="impide">{p.impide}</span>
            {:else if p?.puntos !== undefined}<span class={["nota-natural", { baja: p.puntos < 70 }]} title={p.peros?.join(". ") || "Suena natural"}>Natural {p.puntos}</span>{/if}
          </div>
          {#if p && !p.impide}
            {#if p.sabe?.length}<p class="sabe">{#each p.sabe as s (s)}<span>{s}</span>{/each}</p>{/if}
            <ol class="globos" aria-label="Mensajes para {f.nombre || f.telefono}">
              {#each f.mensajes as _, n (n)}
                <li>
                  <textarea bind:value={f.mensajes[n]} rows="1" maxlength="1000" aria-label="Mensaje {n + 1} para {f.nombre || f.telefono}"></textarea>
                  {#if f.mensajes.length > 1}<button type="button" class="icono" onclick={() => f.mensajes.splice(n, 1)} aria-label="Quitar el mensaje {n + 1}" title="Quitar"><Icono n="cerrar" lado={16} /></button>{/if}
                </li>
              {/each}
            </ol>
            <button type="button" class="ver" onclick={() => f.mensajes.push("")}>Agregar otro mensaje</button>
            {#if p.adjuntos?.length}<p class="con">{p.adjuntos.length > 6 ? `Con la foto y el precio de los ${p.adjuntos.length} disponibles` : `Con fotos y ficha: ${p.adjuntos.join(", ")}`}</p>{/if}
          {/if}
          {#if p?.conversacion}<button class="ver" onclick={() => (ventana.cerrar(), abrir(p.conversacion!))}>Ver lo que ya hablaron</button>{/if}
        </li>
      {/each}
    </ul>
    <p class="nota">Cada globo sale como un mensaje aparte, uno tras otro. Puedes cambiar lo que quieras.</p>
  {/if}

  {#snippet pie()}
    {#if paso === "escribir"}
      <button class="boton" disabled={ocupado || !llenas.length || !conexion} onclick={preparar}>{ocupado ? "Preparando…" : llenas.length > 1 ? `Ver los ${llenas.length} mensajes` : "Ver el mensaje"}</button>
    {:else}
      {#if numero && !numero.envia}
        <span class="impide">Órbita todavía no puede escribir por {numero.nombre}. WhatsApp no ofrece esta conexión de manera oficial y podría limitar el número si se abusa.</span>
        <button class="boton suave" disabled={ocupado} onclick={encender}>Permitirlo</button>
      {/if}
      <button class="boton suave" onclick={() => ((paso = "escribir"), (confirmando = false))}>Volver</button>
      {#if confirmando}
        <span role="alert">Sale uno por vez{salen.length > 1 ? `, en unos ${demora} minutos` : ""}. ¿Empezar?</span>
        <button class="boton" disabled={ocupado} onclick={empezar}>{ocupado ? "Empezando…" : "Sí, empezar"}</button>
      {:else}
        <button class="boton" disabled={ocupado || !salen.length || !numero?.envia} onclick={() => (confirmando = true)}>Escribirle a {salen.length}</button>
      {/if}
    {/if}
  {/snippet}
</Ventana>

<style>
  .captura {
    position: relative;
    display: grid;
    gap: 2px;
    margin-bottom: var(--e-4);
    padding: var(--e-4);
    border: 2px dashed var(--borde);
    border-radius: var(--radio-lg);
    text-align: center;
    cursor: pointer;
    transition: border-color 150ms, background-color 150ms;
  }
  .captura:hover,
  .captura:focus-within,
  .encima {
    border-color: var(--accion);
    background: var(--sup-2);
  }
  .captura input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    opacity: 0;
    cursor: pointer;
  }
  .captura b {
    font-size: 16px;
  }
  .captura span {
    font-size: 14px;
    color: var(--tenue);
    text-wrap: balance;
  }
  .falta {
    grid-column: 1 / -1;
    font-size: 13px;
    color: var(--aviso-letra);
  }
  .nota {
    color: var(--tenue);
    font-size: 13px;
    margin-bottom: var(--e-3);
    text-wrap: pretty;
  }
  .error,
  .impide {
    color: var(--peligro);
    font-size: 13px;
  }
  .error {
    margin-bottom: var(--e-3);
  }
  h3 {
    margin: var(--e-5) 0 var(--e-2);
    font-size: 13px;
    font-weight: 600;
    color: var(--tenue);
  }
  label {
    display: grid;
    gap: var(--e-1);
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
  }
  input:not([type="checkbox"]),
  select,
  textarea {
    width: 100%;
    min-height: 40px;
    padding: var(--e-2) var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
    background: var(--sup-0);
    color: var(--tinta);
    font: 400 15px/1.45 var(--fuente);
  }
  /* Crece con lo que se escribe; donde el navegador no sabe, se desplaza por dentro. */
  textarea {
    field-sizing: content;
    max-height: 420px;
    resize: none;
    scrollbar-width: thin;
  }
  .todos {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--e-3);
    margin-bottom: var(--e-4);
  }
  .todos label {
    flex: 0 1 190px;
  }
  .todos .pais {
    flex-basis: 84px;
  }
  .todos .palanca {
    flex: 1 1 240px;
    display: flex;
    align-items: center;
    gap: var(--e-3);
    min-height: 40px;
    cursor: pointer;
  }
  .palanca b {
    display: block;
    color: var(--tinta);
  }
  .palanca span {
    font-weight: 400;
  }
  [role="switch"] {
    appearance: none;
    flex-shrink: 0;
    width: 44px;
    height: 26px;
    border-radius: var(--radio-lg);
    background: radial-gradient(circle at 13px 13px, #fff 0 9px, transparent 9.500px) var(--borde);
    transition: background-color 0.15s;
    cursor: pointer;
  }
  [role="switch"]:checked {
    background: radial-gradient(circle at 31px 13px, #fff 0 9px, transparent 9.500px) var(--ok);
  }
  .filas {
    display: grid;
    gap: var(--e-2);
  }
  .filas li {
    display: grid;
    grid-template-columns: 160px 170px 1fr 40px;
    gap: var(--e-2);
    align-items: start;
  }
  .agregar {
    display: inline-flex;
    align-items: center;
    gap: var(--e-2);
    min-height: 40px;
    margin: var(--e-1) 0 var(--e-2);
    padding: 0 var(--e-2);
    color: var(--tinta);
    font-weight: 600;
  }
  .curso {
    display: grid;
    gap: var(--e-2);
  }
  .curso li,
  .previas > li {
    padding: var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
    background: var(--sup-0);
  }
  .curso li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--e-3);
  }
  .curso span {
    display: block;
    color: var(--tenue);
    font-size: 13px;
  }
  .previas {
    display: grid;
    gap: var(--e-3);
    margin-bottom: var(--e-3);
  }
  .fuera {
    opacity: 0.6;
  }
  .quien {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--e-1) var(--e-3);
  }
  .quien label {
    display: flex;
    align-items: center;
    gap: var(--e-2);
    min-height: 32px;
    color: var(--tinta);
    font-size: 15px;
  }
  .nota-natural {
    font-size: 12px;
    font-weight: 600;
    color: var(--ok);
  }
  .nota-natural.baja {
    color: var(--peligro);
  }
  .sabe {
    display: flex;
    flex-wrap: wrap;
    gap: var(--e-1);
    margin: var(--e-1) 0 var(--e-2);
  }
  .sabe span {
    padding: 2px var(--e-2);
    border-radius: var(--radio-sm);
    background: var(--sup-2);
    font-size: 12px;
  }
  .globos {
    display: grid;
    gap: var(--e-1);
  }
  .globos li {
    display: flex;
    align-items: center;
    gap: var(--e-1);
  }
  .globos textarea {
    width: auto;
    min-width: min(200px, 60%);
    max-width: min(62ch, 100%);
    border-color: transparent;
    border-radius: var(--radio-lg) var(--radio-lg) var(--radio-sm) var(--radio-lg);
    background: var(--sup-2);
  }
  .con {
    margin-top: var(--e-2);
    color: var(--tenue);
    font-size: 13px;
  }
  .ver {
    min-height: 32px;
    padding: 0;
    color: var(--tenue);
    font-size: 13px;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  @media (max-width: 720px) {
    /* En el teléfono: número y nombre arriba, lo que se sabe debajo. */
    .filas li {
      grid-template-columns: 1fr 1fr 40px;
      padding-bottom: var(--e-3);
      border-bottom: 1px solid var(--borde);
    }
    .ctx {
      grid-column: 1 / -1;
      grid-row: 2;
    }
    input:not([type="checkbox"]),
    select,
    textarea {
      font-size: 15px;
    }
  }
</style>
