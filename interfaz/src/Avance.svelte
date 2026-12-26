<!-- Cómo va el negocio hacia la cita: las visitas, a quién le va a escribir Órbita y qué está funcionando. -->
<script lang="ts">
  import AlDia from "./AlDia.svelte";
  import Cerebro from "./Cerebro.svelte";
  import Dias from "./Dias.svelte";
  import Pendientes from "./Pendientes.svelte";
  import Tratos from "./Tratos.svelte";
  import { type Cita, type Conexion, type EstadoCita, type Fila, type Medicion, type Toque, pedir } from "./api";
  import { horaDe } from "./texto";
  import Ventana from "./Ventana.svelte";

  let { conexiones, fallo, abrir }: { conexiones: Conexion[]; fallo: (e: unknown) => void; abrir: (conversacion: number) => void } = $props();

  type Parte = "citas" | "aldia" | "sigue" | "vamos" | "cerebro";
  const PARTES: [Parte, string][] = [
    ["citas", "Citas"],
    ["aldia", "Ponerme al día"],
    ["sigue", "Lo que sigue"],
    ["vamos", "Cómo vamos"],
    ["cerebro", "Qué aprende"],
  ];
  const CLASES: Record<Toque["clase"], string> = {
    vispera: "Recordarle la noche anterior",
    recordar: "Recordarle el mismo día",
    cerrado: "Ese día no se atiende",
    negociado: "El carro que miraba ya no está",
    no_vino: "No llegó a la visita",
    paso: "Preguntarle esa noche si pudo venir",
    segunda: "Ofrecerle otro día para venir",
    despues: "Después de la visita",
    llego: "Llegó lo que buscaba",
    novedades: "Llegaron carros que no ha visto",
    silencio: "Dejó de escribir",
    retomar: "Quedó pendiente",
    apertura: "No contestó al primer mensaje",
  };
  const ESTADOS: Record<EstadoCita, string> = { por_confirmar: "Por confirmar", confirmada: "Confirmada", cumplida: "Vino", no_vino: "No vino", cancelada: "Cancelada" };

  let ventana: Ventana<Parte>;
  let parte = $state<Parte>("citas");
  let citas = $state.raw<Cita[] | null>(null);
  let fila = $state.raw<Fila | null>(null);
  let m = $state.raw<Medicion | null>(null);
  let dias = $state(30);
  let ocupado = $state(false);
  let error = $state("");
  /** Lo que diría a ese cliente. */
  let viendo = $state.raw<{ de: number; mensajes: string[]; adjunto: string | null; omitida: string | null } | null>(null);

  async function hacer(f: () => Promise<unknown>) {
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
  const cargar = () =>
    hacer(async () => {
      if (parte === "citas") citas = await pedir<Cita[]>("citas");
      else if (parte === "aldia" || parte === "cerebro") return;
      else if (parte === "sigue") fila = await pedir<Fila>("seguimiento");
      else m = await pedir<Medicion>(`medicion/${dias}`);
    });

  let abierta = $state(false);
  $effect(() => {
    void [parte, dias];
    if (abierta) cargar();
  });

  export function mostrar(p: Parte = "citas") {
    parte = p;
    abierta = true;
    ventana.mostrar();
  }

  const mover = (z: Cita, estado: EstadoCita, avisar: boolean) => hacer(async () => void (citas = await pedir<Cita[]>(`citas/${z.id}`, { estado, avisar })));
  const seguir = (q: Toque, accion: "ya" | "luego" | "quitar") =>
    hacer(async () => {
      fila = await pedir<Fila>(`seguimiento/${q.conversacion}`, { accion });
      viendo = null;
    });
  const verlo = (q: Toque) =>
    viendo?.de === q.conversacion ? (viendo = null) : hacer(async () => void (viendo = { de: q.conversacion, ...(await pedir<{ mensajes: string[]; adjunto: string | null; omitida: string | null }>(`seguimiento/${q.conversacion}`, { accion: "ver" })) }));
  const sugerencia = (id: number, aceptar: boolean) =>
    hacer(async () => {
      await pedir(`sugerencias/${id}`, { aceptar });
      m = await pedir<Medicion>(`medicion/${dias}`);
    });
  const ir = (c: number) => (ventana.cerrar(), abrir(c));

  const diaDe = new Intl.DateTimeFormat("es", { weekday: "long", day: "numeric", month: "long" });
  const fecha = new Intl.DateTimeFormat("es", { day: "numeric", month: "short" });
  function cuando(f: number) {
    const d = new Date(f);
    const hoy = new Date();
    const n = Math.round((new Date(d).setHours(0, 0, 0, 0) - hoy.setHours(0, 0, 0, 0)) / 86_400_000);
    const h = horaDe(f);
    return f < Date.now() ? "Ahora" : n === 0 ? `Hoy ${h}` : n === 1 ? `Mañana ${h}` : `${fecha.format(d)} ${h}`;
  }
  const grupos = $derived.by(() => {
    const g = new Map<string, Cita[]>();
    const vienen = (citas ?? []).filter((z) => z.estado === "por_confirmar" || z.estado === "confirmada");
    for (const z of vienen) {
      const t = z.para < Date.now() - 7_200_000 ? "¿Vinieron?" : diaDe.format(new Date(z.para));
      g.set(t, [...(g.get(t) ?? []), z]);
    }
    return [...g];
  });
  const pasadas = $derived((citas ?? []).filter((z) => ["cumplida", "no_vino", "cancelada"].includes(z.estado)).reverse());
  const tarda = (s: number) => (s < 90 ? `${s} s` : s < 5400 ? `${Math.round(s / 60)} min` : `${(s / 3600).toFixed(1).replace(".", ",")} h`);
  const de100 = (a: number, b: number) => (b ? Math.round((100 * a) / b) : 0);
</script>

<Ventana bind:this={ventana} titulo="Avance" partes={PARTES} bind:parte ancho={860} alCerrar={() => (abierta = false)}>
  {#if error}<p class="error" role="alert">{error}</p>{/if}

  {#if parte === "cerebro" && abierta}<Cerebro {fallo} abrir={ir} />{/if}
  {#if parte === "citas"}
    {#if abierta}<Tratos {fallo} {ir} /><Dias {fallo} />{/if}
    {#if !citas}<p class="nota" role="status">Cargando…</p>
    {:else if !grupos.length && !pasadas.length}
      <p class="nota">Todavía no hay visitas. Cuando un cliente ponga día y hora, aparecen aquí y las confirmas con un toque.</p>
    {/if}
    {#each grupos as [titulo, lista] (titulo)}
      <h3>{titulo}</h3>
      <ul>
        {#each lista as z (z.id)}
          <li class="cita">
            <time>{z.sinHora ? "Sin hora" : horaDe(z.para)}</time>
            <button class="quien" onclick={() => ir(z.conversacion)}><b>{z.cliente ?? "Cliente sin nombre"}</b><span>{[z.vehiculo, ESTADOS[z.estado], z.otros.length ? `o ${z.otros.map((o) => diaDe.format(new Date(o))).join(" o ")}` : ""].filter(Boolean).join(" · ")}</span></button>
            <div class="hace">
              {#if titulo === "¿Vinieron?"}
                <button class="boton suave chico" disabled={ocupado} onclick={() => mover(z, "cumplida", false)}>Vino</button>
                <button class="boton terciario chico" disabled={ocupado} onclick={() => mover(z, "no_vino", false)}>No vino</button>
              {:else}
                {#if z.estado === "por_confirmar"}<button class="boton suave chico" disabled={ocupado} onclick={() => mover(z, "confirmada", true)}>Confirmar</button>{/if}
                <button class="boton terciario chico" disabled={ocupado} onclick={() => mover(z, "cancelada", false)}>Cancelar</button>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {/each}
    {#if pasadas.length}
      <h3>Últimos 30 días</h3>
      <ul>
        {#each pasadas as z (z.id)}
          <li class="cita pasada">
            <time>{fecha.format(new Date(z.para))}</time>
            <button class="quien" onclick={() => ir(z.conversacion)}><b>{z.cliente ?? "Cliente sin nombre"}</b><span>{[z.vehiculo, ESTADOS[z.estado]].filter(Boolean).join(" · ")}</span></button>
          </li>
        {/each}
      </ul>
    {/if}
  {:else if parte === "aldia"}
    {#if abierta}<Pendientes {fallo} {ir} />
      <h3>Sin respuesta</h3>
      <AlDia {conexiones} {fallo} {ir} />{/if}
  {:else if parte === "sigue"}
    <p class="nota">A quién le va a escribir Órbita sin que acabe de escribir, y por qué. Sale una persona por vez, con varios minutos entre una y otra.</p>
    {#if fila?.frenado}<p class="aviso" role="status">WhatsApp limitó el número. Hasta {cuando(fila.frenado).toLowerCase()} solo contesta a quien escriba.</p>{/if}
    {#if !fila}<p class="nota" role="status">Cargando…</p>
    {:else if !fila.sigue.length}<p class="nota">No le toca a nadie por ahora.</p>{/if}
    <ul>
      {#each fila?.sigue ?? [] as q (q.conversacion)}
        <li class="toque">
          <time>{cuando(q.para)}</time>
          <button class="quien" onclick={() => ir(q.conversacion)}><b>{q.cliente ?? "Cliente sin nombre"}</b><span>{q.por}{q.sale ? "" : " · solo observando"}</span></button>
          <span class="ganas" title="Ganas de comprar, de 0 a 100">{q.interes}</span>
          <div class="hace">
            <button class="enlace" aria-expanded={viendo?.de === q.conversacion} onclick={() => verlo(q)}>Qué le diría</button>
            <button class="enlace" disabled={ocupado || !q.sale} onclick={() => seguir(q, "ya")}>Ya</button>
            <button class="enlace" disabled={ocupado} onclick={() => seguir(q, "luego")}>Mañana</button>
            <button class="enlace" disabled={ocupado} onclick={() => seguir(q, "quitar")}>No escribirle</button>
          </div>
          {#if viendo?.de === q.conversacion}
            <div class="diria">
              {#each viendo.mensajes as t, i (i)}<p>{t}</p>{/each}
              {#if viendo.adjunto}<p class="nota">{viendo.adjunto}</p>{/if}
              {#if viendo.omitida}<p class="nota">{viendo.omitida}</p>{/if}
            </div>
          {/if}
        </li>
      {/each}
    </ul>
    {#if fila?.detenidos.length}
      <h3>A quién no, y por qué</h3>
      <ul class="cuenta">{#each fila.detenidos as d (d.por)}<li><span>{d.por}</span><b>{d.cuantos}</b></li>{/each}</ul>
    {/if}
    {#if fila?.resultados.length}
      <h3>Qué ha funcionado, en 90 días</h3>
      <ul class="cuenta">{#each fila.resultados as r (r.clase)}<li><span>{CLASES[r.clase]}</span><b>{r.contestaron} de {r.veces}</b></li>{/each}</ul>
    {/if}
  {:else}
    <div class="rango" role="group" aria-label="Período">
      {#each [7, 30, 90] as d (d)}<button aria-pressed={dias === d} onclick={() => (dias = d)}>{d} días</button>{/each}
    </div>
    {#if m}
      {const e = $derived(m.embudo)}
      <p class="grande"><b>{de100(e.conCita, e.siguieron)}</b> de cada 100 clientes que siguieron escribiendo quedaron en venir. La meta es {m.meta}.</p>
      <div class="tira" role="img" aria-label="{e.conCita} con cita, {e.faltaFecha} con interés sin fecha, {e.curiosos} curiosos o que dejaron de escribir">
        <i class="si" style:flex-grow={e.conCita}></i><i class="casi" style:flex-grow={e.faltaFecha}></i><i class="no" style:flex-grow={e.curiosos}></i>
        <i class="meta" style:left="{m.meta}%" title="Meta: {m.meta}"></i>
      </div>
      <ul class="cuenta">
        <li><span><i class="punto si"></i>Quedaron en venir{e.vinieron || e.noVinieron ? ` (vinieron ${e.vinieron}, faltaron ${e.noVinieron})` : ""}</span><b>{e.conCita}</b></li>
        <li><span><i class="punto casi"></i>Con interés, falta la fecha</span><b>{e.faltaFecha}</b></li>
        <li><span><i class="punto no"></i>Curiosos, o dejaron de escribir</span><b>{e.curiosos}</b></li>
        <li><span>Se habló con</span><b>{e.hablados}</b></li>
      </ul>

      <h3>Cuánto se tarda en contestar</h3>
      <ul class="cuenta">
        {#each m.tiempos as t (t.solo)}<li><span>{t.solo ? "Órbita" : "Una persona"} ({t.veces === 1 ? "1 vez" : `${t.veces} veces`})</span><b>{tarda(t.mitad)} · 9 de 10 en {tarda(t.casiTodos)}</b></li>{/each}
      </ul>

      <h3>Cómo trabajó Órbita</h3>
      <ul class="cuenta">
        <li><span>Contestó</span><b>{m.trabajo.contestadas}</b></li>
        <li><span>Se calló y te dejó el mensaje</span><b>{m.trabajo.calladas}</b></li>
        <li><span>Retomó porque nadie intervino</span><b>{m.trabajo.retomadas}</b></li>
        {#if m.trabajo.naturalidad !== null}<li><span>Qué tan natural sonó, de 0 a 100</span><b>{m.trabajo.naturalidad}</b></li>{/if}
        {#if m.trabajo.frenadas}<li><span>No salieron por no sonar naturales</span><b>{m.trabajo.frenadas}</b></li>{/if}
        <li><span>Pidieron el catálogo y no había PDF</span><b>{m.trabajo.sinCatalogo.veces === 1 ? "1 vez" : `${m.trabajo.sinCatalogo.veces} veces`}</b></li>
        <li><span>Mensajes de 30 días que nadie respondió</span><b>{m.trabajo.sinRespuesta} de {m.trabajo.enviados}</b></li>
      </ul>

      {#if m.sugerencias.length}
        <h3>Frases nuevas para aprender</h3>
        <p class="nota">Órbita no las entendió y tú las contestaste. ¿Está bien lo que dedujo?</p>
        <ul>
          {#each m.sugerencias as s (s.id)}
            <li class="toque">
              <button class="quien" onclick={() => ir(s.conversacion)}><b>«{s.frase}»</b><span>Pide: {s.tema}</span></button>
              <div class="hace"><button class="boton suave chico" disabled={ocupado} onclick={() => sugerencia(s.id, true)}>Sí</button><button class="boton terciario chico" disabled={ocupado} onclick={() => sugerencia(s.id, false)}>No</button></div>
            </li>
          {/each}
        </ul>
      {/if}

      <h3>Qué ha aprendido</h3>
      <p class="nota">
        {m.aprendido.acierto === null
          ? "Todavía usa el sentido común: faltan clientes que terminen en cita para corregirlo."
          : `Con ${m.aprendido.clientes} clientes, reconoce a quién le interesa de verdad ${Math.round(m.aprendido.acierto * 100)} de cada 100 veces (al azar serían 50).`}
      </p>
      <details>
        <summary>Qué le dice que alguien va a comprar</summary>
        <ul class="cuenta">{#each m.aprendido.empuja as x (x.que)}<li><span>{x.que}</span><b class={x.peso < 0 ? "resta" : ""}>{x.peso > 0 ? "+" : ""}{x.peso.toLocaleString("es")}</b></li>{/each}</ul>
      </details>
      {#if m.frases.length}
        <details>
          <summary>Qué frases contestan más</summary>
          <ul class="cuenta frases">{#each m.frases as f (f.texto)}<li><span>{f.texto}</span><b>{f.contestaron} de {f.veces}</b></li>{/each}</ul>
        </details>
      {/if}
    {:else}<p class="nota" role="status">Cargando…</p>{/if}
  {/if}
</Ventana>

<style>
  .nota,
  .aviso,
  .error {
    margin-bottom: var(--e-3);
    font-size: 13px;
    color: var(--tenue);
    text-wrap: pretty;
  }
  .error {
    color: var(--peligro);
  }
  .aviso {
    padding: var(--e-2) var(--e-3);
    border-left: 2px solid var(--aviso);
    background: color-mix(in srgb, var(--aviso) 12%, transparent);
    color: var(--tinta);
  }
  h3 {
    margin: var(--e-5) 0 var(--e-2);
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
  }
  h3:first-child {
    margin-top: 0;
  }
  h3::first-letter {
    text-transform: uppercase;
  }
  ul {
    display: grid;
    gap: var(--e-2);
  }
  .cita,
  .toque {
    display: grid;
    grid-template-columns: 92px 1fr auto auto;
    align-items: center;
    gap: var(--e-1) var(--e-3);
    padding: var(--e-2) var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
    background: var(--sup-0);
  }
  .cita {
    grid-template-columns: 64px 1fr auto;
  }
  time {
    color: var(--tenue);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .cita:not(.pasada) time {
    color: var(--tinta);
    font-size: 15px;
    font-weight: 600;
  }
  .quien {
    min-width: 0;
    min-height: 40px;
    padding: 0;
    text-align: left;
  }
  .quien b,
  .quien span {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .quien span {
    color: var(--tenue);
    font-size: 13px;
  }
  .quien:hover b {
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .ganas {
    min-width: 36px;
    padding: 2px var(--e-2);
    border-radius: var(--radio-sm);
    background: var(--sup-2);
    text-align: center;
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .hace {
    display: flex;
    flex-wrap: wrap;
    gap: var(--e-1);
  }
  .toque .hace {
    grid-column: 1 / -1;
  }
  .toque:has(.quien:first-child) {
    grid-template-columns: 1fr auto;
  }
  .toque:has(.quien:first-child) .hace {
    grid-column: auto;
  }
  .enlace {
    min-height: 36px;
    padding: 0 var(--e-3);
    border-radius: var(--radio-sm);
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
  }
  .enlace:hover:not(:disabled) {
    background: var(--sup-2);
    color: var(--tinta);
  }
  .enlace:disabled {
    opacity: 0.5;
  }
  .diria {
    grid-column: 1 / -1;
    display: grid;
    justify-items: start;
    gap: var(--e-1);
  }
  .diria p:not(.nota) {
    max-width: 62ch;
    padding: var(--e-2) var(--e-3);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    white-space: pre-wrap;
  }
  .cuenta {
    gap: 0;
  }
  .cuenta li {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: var(--e-4);
    padding: var(--e-2) 0;
    border-bottom: 1px solid var(--borde);
  }
  .cuenta b {
    flex-shrink: 0;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  .cuenta .resta {
    color: var(--peligro);
  }
  .frases span {
    white-space: pre-line;
    font-size: 13px;
  }
  .rango {
    display: flex;
    gap: var(--e-1);
    margin-bottom: var(--e-4);
  }
  .rango button {
    min-height: 36px;
    padding: 0 var(--e-3);
    border-radius: var(--radio-sm);
    color: var(--tenue);
    font-weight: 600;
  }
  .rango button[aria-pressed="true"] {
    background: var(--sup-2);
    color: var(--tinta);
  }
  .grande {
    max-width: 46ch;
    font-size: 18px;
    line-height: 1.4;
    text-wrap: balance;
  }
  .grande b {
    font-size: 24px;
    font-variant-numeric: tabular-nums;
  }
  .tira {
    position: relative;
    display: flex;
    gap: 2px;
    height: 12px;
    margin: var(--e-4) 0 var(--e-2);
  }
  .tira i:not(.meta) {
    flex-basis: 0;
    min-width: 2px;
    border-radius: var(--radio-sm);
  }
  .si {
    background: var(--ok);
  }
  .casi {
    background: var(--aviso);
  }
  .no {
    background: var(--borde);
  }
  .meta {
    position: absolute;
    inset-block: -4px;
    width: 2px;
    background: var(--tinta);
  }
  .punto {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: var(--e-2);
    border-radius: 50%;
  }
  details {
    margin-top: var(--e-2);
  }
  summary {
    min-height: 40px;
    line-height: 40px;
    cursor: pointer;
    font-weight: 600;
  }
  @media (max-width: 720px) {
    .toque {
      grid-template-columns: 1fr auto;
    }
    .toque time {
      grid-column: 1 / -1;
    }
    .cita {
      grid-template-columns: 56px 1fr;
    }
    .cita .hace {
      grid-column: 1 / -1;
    }
    .enlace {
      min-height: 44px;
    }
  }
</style>
