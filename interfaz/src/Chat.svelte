<script lang="ts">
  import { onMount, tick } from "svelte";
  import { prefersReducedMotion } from "svelte/motion";
  import { fade, fly } from "svelte/transition";
  import Adjunto from "./Adjunto.svelte";
  import { alVer } from "./alVer";
  import Avatar from "./Avatar.svelte";
  import { type Conversacion, type EstadoCita, IGNORADOS, type ListaClientes, MODOS_LISTA, type Mensaje, type Modo, PRIORIDADES, type Pide, type Sugerido, pedir } from "./api";
  import Cliente from "./Cliente.svelte";
  import Ficha from "./Ficha.svelte";
  import Icono from "./Icono.svelte";
  import type { Lista } from "./lista.svelte";
  import Redactar from "./Redactar.svelte";
  import { autorDe, cuandoSeguir, dia, visitaDe, dinero, enPalabras, horaDe, nombreDe, tipoVisible, trozos } from "./texto";

  interface Props {
    conversacion: Conversacion;
    lista: Lista<Mensaje>;
    fallo: (id: number, e: unknown) => void;
    actualizar: (c: Conversacion) => void;
    /** Vuelve a pedir la conversación abierta. */
    releer: (id: number) => void;
    decide: boolean;
    /** Si Órbita responde sola, en general. */
    modo: Modo;
  }
  let { conversacion: c, lista, fallo, actualizar, releer, decide, modo }: Props = $props();

  let panel = $state<HTMLElement>();
  let alFinal = $state(true);
  let hayNuevos = $state(false);
  /** Al abrir, los últimos mensajes suben uno tras otro. */
  let abriendo = $state(true);
  $effect(() => {
    if (!lista.cargada) return;
    const reloj = setTimeout(() => (abriendo = false), 550);
    return () => clearTimeout(reloj);
  });

  const ENTREGA: Record<string, string> = {
    pendiente: "Pendiente",
    enviado: "Enviado",
    entregado: "Entregado",
    leido: "Leído",
    fallido: "No se envió",
  };

  type Accion = "tomar" | "resolver" | "devolver";
  /** Lo que corresponde según el estado; la primera es la principal. */
  const acciones = $derived.by((): [Accion, string][] => {
    if (c.tipo === "grupo") return [];
    if (c.estado === "resuelta") return [["tomar", "Reabrir"]];
    if (c.estado === "esperando") return [["tomar", "Atender"], ["resolver", "Resolver"]];
    const resto: [Accion, string][] = [["resolver", "Resolver"], ["devolver", "Devolver a espera"]];
    return c.mia ? resto : [["tomar", "Atender yo"], ...resto];
  });
  const situacion = $derived.by(() => {
    if (c.tipo === "grupo") return "";
    if (c.estado === "esperando") return "En espera";
    const quien = c.mia ? "ti" : c.responsable;
    if (c.estado === "resuelta") return quien ? `Resuelta por ${quien}` : "Resuelta";
    if (c.mia) return "La atiendes tú";
    return quien ? `La atiende ${quien}` : "En atención";
  });
  const pide = $derived(
    c.tipo === "individual" && lista.resto.pide ? enPalabras(lista.resto.pide as Pide) : [],
  );
  const propuestas = $derived(c.tipo === "individual" ? ((lista.resto.pide as Pide | null)?.propuestas ?? []) : []);
  const vehiculos = $derived(c.tipo === "individual" ? ((lista.resto.vehiculos as Sugerido[] | undefined) ?? []) : []);
  let copiada = $state("");

  /** Si desde aquí no se puede responder, se copia para pegarla en el teléfono o en WhatsApp Web. */
  async function usar(t: string) {
    if (c.envia) return redactar?.proponer(t);
    try {
      await navigator.clipboard.writeText(t);
      copiada = t;
    } catch {
      errorAccion = "El navegador no dejó copiar la respuesta";
    }
  }

  let enviando = $state(false);
  let errorAccion = $state("");

  /** Con el teclado: solo si ahora corresponde. */
  export function atajo(accion: Accion) {
    if (!enviando && acciones.some(([a]) => a === accion)) hacer(accion);
  }

  async function hacer(accion: Accion) {
    // Mientras responde se puede abrir otra: lo que pase es de esta.
    const id = c.id;
    enviando = true;
    errorAccion = "";
    try {
      actualizar(await pedir<Conversacion>(`conversaciones/${id}/${accion}`, { desde: c.estado }));
    } catch (e) {
      errorAccion = (e as Error).message;
      fallo(id, e);
    } finally {
      enviando = false;
    }
  }

  type Solo = "general" | "encendido" | "apagado";
  const solo = $derived<Solo>(c.automaticoPropio === null ? "general" : c.automaticoPropio ? "encendido" : "apagado");

  async function cambiar(ruta: string, cuerpo: object) {
    const id = c.id;
    enviando = true;
    errorAccion = "";
    try {
      await pedir(`conversaciones/${id}/${ruta}`, cuerpo);
    } catch (e) {
      errorAccion = (e as Error).message;
      fallo(id, e);
    } finally {
      enviando = false;
      releer(id);
    }
  }
  const conOrbita = (m: Solo) => cambiar("automatico", { modo: m });
  /** Sin elegir nada en el chat vale lo de su grupo y, si no tiene, lo general. */
  const heredado = $derived(
    c.listaModo
      ? `como su grupo «${c.listaNombre}»: ${MODOS_LISTA.find((x) => x[0] === c.listaModo)?.[1].toLowerCase()}`
      : `como el general: ${modo === "respondiendo" ? "encendidas" : modo === "observando" ? "observando" : "apagadas"}`,
  );
  const heredaResponder = $derived(c.listaModo ? c.listaModo === "responder" || c.listaModo === "retomar" : modo === "respondiendo");
  /** Donde está apagada, «que siga» tiene que encenderla. */
  const seguirSola = () => conOrbita(solo === "general" && heredaResponder ? "general" : "encendido");

  /** Los grupos de clientes, para elegir el de este (solo el dueño). */
  let listas = $state.raw<ListaClientes[]>([]);
  onMount(() => {
    if (decide) pedir<{ listas: ListaClientes[] }>("listas").then((r) => (listas = r.listas), () => {});
  });
  async function meter(v: string) {
    const id = c.id;
    enviando = true;
    errorAccion = "";
    try {
      await pedir("listas/miembros", { lista: v ? Number(v) : null, conversaciones: [id] });
    } catch (e) {
      errorAccion = (e as Error).message;
      fallo(id, e);
    } finally {
      enviando = false;
      releer(id);
    }
  }

  let ajustando = $state(false);
  const contestaAqui = $derived(c.automatico && c.envia);
  let redactar = $state<Redactar>();
  export const escribir = () => redactar?.escribir();

  let laFicha = $state<Ficha>();
  export const ficha = () => laFicha?.mostrar();
  /** Con sitio de sobra, quién es el cliente va siempre a la vista. */
  let ancho = $state(0);
  const alLado = $derived(ancho >= 940 && c.tipo === "individual");

  function listo() {
    alFinal = true;
    refrescar();
    releer(c.id);
  }

  async function reintentar(m: Mensaje) {
    const id = c.id;
    enviando = true;
    errorAccion = "";
    try {
      await pedir(`mensajes/${m.id}/reintentar`, {});
      listo();
    } catch (e) {
      errorAccion = (e as Error).message;
      fallo(id, e);
    } finally {
      enviando = false;
    }
  }

  /** Del más antiguo al más nuevo, con lo que cambia respecto al anterior. */
  const filas = $derived.by(() => {
    const orden = lista.items.toReversed();
    // Dos o más fotos seguidas, sin texto y ya en esta PC, van en un solo globo.
    const suelta = (m: Mensaje | undefined) => m?.tipo === "imagen" && !m.texto && !m.eliminado && m.entrega !== "fallido" && m.archivo?.estado === "disponible";
    const juntas = (a: Mensaje | undefined, b: Mensaje | undefined) => suelta(a) && suelta(b) && a!.propio === b!.propio && a!.autor === b!.autor && dia(a!.fecha) === dia(b!.fecha);
    return orden.flatMap((m, i) => {
      const antes = orden[i - 1];
      const titulo = dia(m.fecha);
      const otroDia = antes ? dia(antes.fecha) !== titulo : !lista.siguiente;
      const otroAutor = otroDia || !antes || antes.autor !== m.autor || antes.propio !== m.propio;
      if (juntas(antes, m)) return [];
      let hasta = i;
      while (juntas(orden[hasta], orden[hasta + 1])) hasta++;
      const album = hasta > i ? orden.slice(i, hasta + 1) : null;
      // La hora y la entrega que se ven son las de la última.
      return [{ m: album ? { ...orden[hasta]!, id: m.id } : m, titulo: otroDia ? titulo : null, otroAutor, clase: tipoVisible(m.tipo), album }];
    });
  });

  function bajar(suave = false) {
    hayNuevos = false;
    panel?.scrollTo({ top: panel.scrollHeight, behavior: suave && !prefersReducedMotion.current ? "smooth" : "instant" });
  }

  export async function refrescar() {
    const seguir = alFinal;
    await lista.refrescar();
    await tick();
    if (seguir) bajar();
    else if (lista.nuevos.size) hayNuevos = true;
  }
  refrescar();
  // Si ya se había abierto antes, los mensajes están desde el primer instante.
  onMount(() => bajar());
  $effect(() => lista.insistir());

  async function antiguos() {
    if (!panel) return;
    let desdeAbajo: number | undefined;
    await lista.mas(() => (desdeAbajo = panel && panel.scrollHeight - panel.scrollTop));
    await tick();
    if (!panel || desdeAbajo === undefined) return;
    // Lo que se estaba leyendo queda en el mismo sitio.
    panel.scrollTop = panel.scrollHeight - desdeAbajo;
  }

  /** Confirmar o cancelar la visita. Al confirmar, se le escribe al cliente. */
  async function visita(estado: EstadoCita, avisar: boolean) {
    enviando = true;
    errorAccion = "";
    try {
      await pedir(`citas/${c.cita!.id}`, { estado, avisar });
      releer(c.id);
      lista.refrescar();
    } catch (e) {
      errorAccion = (e as Error).message;
      fallo(c.id, e);
    } finally {
      enviando = false;
    }
  }

  function alMover() {
    if (!panel) return;
    alFinal = panel.scrollHeight - panel.scrollTop - panel.clientHeight < 80;
    if (alFinal) hayNuevos = false;
  }
</script>

<section aria-label="Conversación con {nombreDe(c)}" style:--canal="var(--{c.canal})" class={{ alLado }} bind:clientWidth={ancho}>
  <header>
    <button class="icono atras" onclick={() => history.back()} aria-label="Volver a la lista"><Icono n="atras" /></button>
    <Avatar de={c} lado={44} />
    <div>
      <h2>{nombreDe(c)}</h2>
      <p title={c.interesPor.length ? c.interesPor.join(". ") : undefined}>
        {[situacion, c.interes !== null && !c.ignorado && `Ganas ${c.interes} de 100`, c.seguirEl && cuandoSeguir(c.seguirEl), c.nombre && c.telefono && `+${c.telefono}`].filter(Boolean).join(" · ")}
      </p>
    </div>
    <div class="acciones">
      {#if c.tipo === "individual"}
        <button class="icono ficha" onclick={ficha} aria-label="Ficha del cliente" title="Ficha del cliente"><Icono n="ficha" lado={23} /></button>
      {/if}
      {#each acciones as [accion, titulo], i (accion)}
        <button class={["boton", { suave: accion !== "tomar", segunda: i > 0 }]} disabled={enviando} onclick={() => hacer(accion)}>{titulo}</button>
      {/each}
      {#if acciones.length > 1}
        <button class="icono mas-acciones" popovertarget="mas-acciones" aria-label="Más acciones" title="Más acciones"><Icono n="opciones" lado={23} /></button>
        <div class="menu" id="mas-acciones" popover>
          {#each acciones.slice(1) as [accion, titulo] (accion)}<button popovertarget="mas-acciones" popovertargetaction="hide" disabled={enviando} onclick={() => hacer(accion)}>{titulo}</button>{/each}
        </div>
      {/if}
    </div>
  </header>
  {#if errorAccion}<p class="error" role="alert">{errorAccion}</p>{/if}
  {#if c.ignorado}
    <div class="sola pide-ayuda" role="status">
      <span><b>Lo ignoras: {IGNORADOS.find((x) => x[0] === c.ignorado)?.[1].toLowerCase()}.</b> No cuenta, no avisa y Órbita no le escribe.</span>
      <button disabled={enviando} onclick={() => cambiar("ignorar", { motivo: null })}>Dejar de ignorarlo</button>
    </div>
  {:else if c.tipo === "individual"}
    {#if c.cita}
      <div class="sola visita" role="status">
        <span><b>{c.cita.estado === "por_confirmar" ? "Quiere venir" : "Viene"} {visitaDe(c.cita)}.</b></span>
        {#if c.cita.estado === "por_confirmar"}<button disabled={enviando} onclick={() => visita("confirmada", true)}>Confirmárselo</button>{/if}
        {#if c.cita.para < Date.now()}<button disabled={enviando} onclick={() => visita("cumplida", false)}>Vino</button><button disabled={enviando} onclick={() => visita("no_vino", false)}>No vino</button>
        {:else}<button disabled={enviando} onclick={() => visita("cancelada", false)}>Cancelar</button>{/if}
      </div>
    {/if}
    <div class={["sola", { "pide-ayuda": c.ayuda, ajustando }]} role={c.ayuda ? "status" : undefined}>
      <button class="resumen" aria-expanded={ajustando} onclick={() => (ajustando = !ajustando)}>
        <i class={{ si: contestaAqui }}></i>{[contestaAqui ? "Órbita contesta aquí" : "Órbita no contesta aquí", c.listaNombre, PRIORIDADES.find((x) => x[0] === c.prioridad)?.[1]].filter(Boolean).join(" · ")}<Icono n="ajustes" />
      </button>
      {#if c.ayuda || c.entregada}
        <span><b>{c.entregada ? "Te toca a ti" : "Necesita tu ayuda"}{c.ayuda ? ":" : "."}</b> {c.ayuda ?? "Órbita ya no contesta aquí."}</span>
        <button disabled={enviando} onclick={seguirSola}>Dejar que Órbita siga</button>
      {:else}
        <label>
          Automáticas
          <select value={solo} disabled={enviando} onchange={(e) => conOrbita(e.currentTarget.value as Solo)}>
            <option value="general">Sin elegir ({heredado})</option>
            <option value="encendido">Encendidas aquí</option>
            <option value="apagado">Apagadas aquí</option>
          </select>
        </label>
      {/if}
      {#if decide}
        <label>
          Grupo
          <select value={c.lista ?? ""} disabled={enviando} onchange={(e) => meter(e.currentTarget.value)}>
            <option value="">Ninguno</option>
            {#each listas as l (l.id)}<option value={l.id}>{l.nombre}</option>{/each}
          </select>
        </label>
      {/if}
      <label>
        Prioridad
        <select
          class={c.prioridad ? `prioridad p${c.prioridad}` : undefined}
          value={c.prioridad ?? ""}
          disabled={enviando}
          onchange={(e) => cambiar("prioridad", { prioridad: e.currentTarget.value ? Number(e.currentTarget.value) : null })}
        >
          <option value="">Sin bandera</option>
          {#each PRIORIDADES as [n, t] (n)}<option value={n}>{t}</option>{/each}
        </select>
      </label>
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_tabindex (para desplazarse con el teclado) -->
  <div class="panel" bind:this={panel} onscroll={alMover} tabindex="0" role="log" aria-label="Mensajes">
    {#if lista.error}
      <div class="vacio">
        <p role="alert">{lista.error}</p>
        <button class="boton" onclick={refrescar}>Reintentar</button>
      </div>
    {:else if !lista.cargada}
      <p class="vacio" role="status">Cargando mensajes…</p>
    {:else if !lista.items.length}
      <p class="vacio">Esta conversación todavía no tiene mensajes.</p>
    {:else if lista.siguiente}
      {#key lista.siguiente}<p class="mas" {@attach alVer(antiguos)}>Cargando mensajes anteriores…</p>{/key}
    {:else}
      <p class="mas">Aquí empieza lo que Órbita tiene de esta conversación.</p>
    {/if}
    <ol class={{ abriendo }}>
      {#each filas as { m, titulo, otroAutor, clase, album }, i (m.id)}
        <li
          class={{ propio: m.propio, aviso: m.tipo === "aviso", otroAutor }}
          style:--i={Math.min(filas.length - 1 - i, 14)}
          in:fly={{ y: 4, duration: lista.nuevos.has(m.id) && !prefersReducedMotion.current ? 180 : 0 }}
        >
          {#if titulo}<h3>{titulo}</h3>{/if}
          <div class="globo">
            {#if c.tipo === "grupo" && otroAutor && !m.propio && m.autor}<b>{m.autorNombre ?? autorDe(m.autor)}</b>{/if}
            {#if m.eliminado}
              <em>Mensaje eliminado</em>
            {:else}
              {#if album}
                <div class="album">
                  {#each album as x (x.id)}<Adjunto m={x} alCargar={() => alFinal && bajar()} fallo={(e) => fallo(c.id, e)} />{/each}
                </div>
              {:else if m.archivo}
                <Adjunto {m} alCargar={() => alFinal && bajar()} fallo={(e) => fallo(c.id, e)} />
              {:else if clase}<em>{clase}</em>{/if}
              {#if m.texto && m.texto !== m.archivo?.nombre}
                <p>
                  {#each trozos(m.texto) as t, i (i)}{#if t.enlace}<a
                        href={t.texto}
                        target="_blank"
                        rel="noopener noreferrer">{t.texto}</a
                      >{:else}{t.texto}{/if}{/each}
                </p>
              {/if}
            {/if}
            {#if m.fecha !== null || m.entrega}
              <small class={{ fallido: m.entrega === "fallido" }}>
                {[m.fecha !== null && horaDe(m.fecha), m.automatico && "Automático", m.propio && m.entrega && ENTREGA[m.entrega]].filter(Boolean).join(" · ")}
              </small>
            {/if}
            {#if m.entrega === "fallido" && m.motivo}
              <p class="motivo">
                {m.motivo}.
                <button class="boton suave" disabled={enviando} onclick={() => reintentar(m)}>Enviar otra vez</button>
              </p>
            {/if}
          </div>
        </li>
      {/each}
    </ol>
  </div>

  <div class="ancla">
    {#if hayNuevos}
      <button class="boton nuevos" transition:fade={{ duration: 120 }} onclick={() => bajar(true)}>
        <Icono n="bajar" />Mensajes nuevos
      </button>
    {/if}
  </div>
  {#if pide.length}
    <ul class="pide" aria-label="El cliente espera respuesta sobre">
      {#each pide as p (p)}<li>{p}</li>{/each}
    </ul>
  {/if}
  {#if vehiculos.length}
    <ul class="vehiculos" aria-label="Vehículos de los que habla">
      {#each vehiculos as v (v.id)}
        <li>
          <button onclick={() => usar(v.ficha)} title={v.ficha}>
            {#if v.fotos[0]}<img src={v.fotos[0]} alt="" width="76" height="57" loading="lazy" onerror={(e) => (e.currentTarget as Element).remove()} />{/if}
            <span><b>{v.nombre}{v.anio && !v.nombre.includes(String(v.anio)) ? ` ${v.anio}` : ""}</b>
              {dinero(v.precio)}{v.estado === "disponible" ? "" : v.estado === "vendido" ? " · Ya se vendió" : " · Reservado"}</span>
            <small>{c.envia ? "Usar sus datos" : copiada === v.ficha ? "Copiado" : "Copiar sus datos"}{v.por === "presupuesto" ? " · Entra en su presupuesto" : ""}</small>
          </button>
          {#if c.envia && v.estado === "disponible" && v.fotos[0]}
            <button class="foto" onclick={() => redactar?.adjuntar({ que: `los datos y una foto de ${v.nombre}`, texto: v.ficha, vehiculo: v.id })} aria-label="Enviarle los datos y una foto de {v.nombre}" title="Enviarle los datos y una foto">
              <Icono n="enviar" />
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
  {#if propuestas.length}
    <ul class="propuestas" aria-label="Respuestas propuestas">
      {#each propuestas as t (t)}
        <li>
          <button onclick={() => usar(t)}>
            <span>{t}</span>
            <small>{c.envia ? "Usar y revisar" : copiada === t ? "Copiada" : "Copiar"}</small>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
  <Redactar bind:this={redactar} conversacion={c} {decide} fallo={(e) => fallo(c.id, e)} {listo} />
  {#if alLado}<aside aria-label="Quién es el cliente"><Cliente conversacion={c} fallo={(e) => fallo(c.id, e)} /></aside>{/if}
  <Ficha bind:this={laFicha} conversacion={c} fallo={(e) => fallo(c.id, e)} listo={() => releer(c.id)} />
</section>

<style>
  section {
    container-type: inline-size;
    position: relative;
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  .alLado {
    padding-right: 296px;
  }
  aside {
    position: absolute;
    inset: 0 0 0 auto;
    display: flex;
    width: 296px;
    border-top: 2px solid var(--canal);
    border-left: 1px solid var(--borde);
    background: var(--sup-1);
  }
  aside :global(.cliente) {
    flex: 1;
  }
  header {
    display: flex;
    align-items: center;
    gap: var(--e-3);
    min-height: 72px;
    padding: var(--e-3) var(--e-4);
    border-top: 2px solid var(--canal);
    border-bottom: 1px solid var(--borde);
    background: var(--sup-1);
    animation: bajar 180ms var(--curva);
  }
  header div {
    min-width: 0;
  }
  h2 {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: 600 18px/1.25 var(--fuente);
    letter-spacing: -0.01em;
  }
  header p {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    color: var(--tenue);
  }
  .atras {
    display: none;
  }
  .acciones {
    display: flex;
    flex-shrink: 0;
    gap: var(--e-2);
    margin-left: auto;
  }
  .acciones .boton {
    padding: 0 var(--e-4);
    font-size: 13px;
    white-space: nowrap;
  }
  .acciones .icono {
    flex-shrink: 0;
    width: 44px;
    height: 44px;
    background: var(--sup-2);
    color: var(--tinta);
  }
  .acciones .mas-acciones {
    display: none;
  }
  .menu {
    position: fixed;
    inset: 72px 10px auto auto;
    min-width: 200px;
    padding: var(--e-1);
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow: 0 16px 48px rgb(0 0 0 / 0.45);
  }
  .menu button {
    width: 100%;
    min-height: 48px;
    padding: 0 var(--e-4);
    border-radius: var(--radio-md);
    text-align: left;
  }
  .error {
    padding: var(--e-2) var(--e-5);
    font-size: 13px;
    color: var(--peligro);
    background: var(--sup-1);
  }
  .sola {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--e-1) var(--e-3);
    padding: var(--e-1) var(--e-4);
    border-bottom: 1px solid var(--borde);
    background: var(--sup-1);
    font-size: 13px;
    color: var(--tenue);
  }
  .sola span {
    flex: 1 1 200px;
  }
  .sola b {
    display: inline;
    color: inherit;
  }
  .sola label {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px var(--e-3);
  }
  .visita {
    border-left: 2px solid var(--ok);
    background: color-mix(in srgb, var(--ok) 12%, transparent);
  }
  .visita button {
    min-height: 32px;
    padding: 0 var(--e-3);
    border-radius: var(--radio-sm);
    background: var(--sup-2);
    font-size: 13px;
    font-weight: 600;
  }
  .sola .prioridad.p1 {
    box-shadow: inset 4px 0 0 var(--peligro);
  }
  .sola .prioridad.p2 {
    box-shadow: inset 4px 0 0 var(--aviso);
  }
  .sola .prioridad.p3 {
    box-shadow: inset 4px 0 0 var(--tenue);
  }
  .sola select {
    min-height: 34px;
    padding: 0 var(--e-2);
    border: 0;
    border-radius: var(--radio-md);
    background: var(--sup-2);
    color: var(--tinta);
    font: inherit;
    font-weight: 600;
  }
  .sola option {
    background: var(--sup-1);
    color: var(--tinta);
  }
  .sola button {
    min-height: 36px;
    padding: 0 var(--e-4);
    border-radius: var(--radio-md);
    background: var(--sup-2);
    color: var(--tinta);
    font-size: 13px;
    font-weight: 600;
  }
  .sola.pide-ayuda {
    border-left: 2px solid var(--aviso);
    background: color-mix(in srgb, var(--aviso) 12%, var(--sup-1));
    color: var(--tinta);
  }
  /* En el teléfono los tres ajustes se resumen en una línea y se abren al tocarla. */
  .sola .resumen {
    display: none;
  }
  /* Varias fotos seguidas, juntas: las diez de un vehículo ocupan lo que una. */
  .album {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--e-1);
    width: min(360px, 66cqw);
  }
  .album :global(img) {
    width: 100% !important;
    aspect-ratio: 1 !important;
    border-radius: var(--radio-sm);
  }
  .panel {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-anchor: none;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: var(--borde) transparent;
    padding: 12px clamp(14px, 5cqw, 72px) 24px;
  }
  .panel:focus-visible {
    outline-offset: -3px;
  }
  .mas {
    padding: var(--e-4);
    text-align: center;
    font-size: 13px;
    color: var(--tenue);
  }
  ol li {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    margin-top: var(--e-1);
  }
  .abriendo .globo {
    animation: subir 180ms var(--curva) backwards;
  }
  ol li.otroAutor {
    margin-top: var(--e-4);
  }
  ol li.propio {
    align-items: flex-end;
  }
  ol li.aviso {
    align-items: center;
  }
  h3 {
    align-self: center;
    margin: var(--e-5) 0 var(--e-4);
    padding: var(--e-1) var(--e-3);
    border-radius: var(--radio-md);
    background: var(--sup-1);
    font: 600 12px/1.5 var(--fuente);
    color: var(--tenue);
  }
  h3::first-letter {
    text-transform: uppercase;
  }
  .globo {
    max-width: min(62ch, 78%);
    padding: var(--e-2) var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-sm) var(--radio-lg) var(--radio-lg) var(--radio-sm);
    background: var(--sup-2);
    overflow-wrap: anywhere;
  }
  .otroAutor .globo {
    border-top-left-radius: var(--radio-lg);
  }
  /* El último de cada tanda apunta a quien habla, como el globo de la marca. */
  li:last-child .globo,
  li:has(+ .otroAutor) .globo {
    border-bottom-left-radius: 2px;
  }
  .propio .globo {
    --tenue: light-dark(#3f464f, #c6c9cf);
    --accion: light-dark(var(--tinta), var(--canal));
    border-color: transparent;
    border-radius: var(--radio-lg) var(--radio-sm) var(--radio-sm) var(--radio-lg);
    background: light-dark(color-mix(in srgb, var(--canal) 26%, #ffffff), color-mix(in srgb, var(--canal) 14%, var(--sup-0)));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--canal) 60%, transparent);
  }
  .propio.otroAutor .globo {
    border-top-right-radius: var(--radio-lg);
  }
  .propio:last-child .globo,
  .propio:has(+ .otroAutor) .globo {
    border-bottom-left-radius: var(--radio-lg);
    border-bottom-right-radius: 2px;
  }
  .aviso .globo {
    background: none;
    text-align: center;
    font-size: 13px;
    color: var(--tenue);
  }
  .globo p {
    white-space: pre-wrap;
  }
  b {
    display: block;
    font-size: 13px;
    color: var(--accion);
  }
  a {
    color: var(--accion);
    text-underline-offset: 2px;
  }
  em,
  small {
    color: var(--tenue);
  }
  small {
    display: block;
    font-size: 12px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .fallido {
    color: var(--peligro);
    font-weight: 600;
  }
  .nuevos {
    position: absolute;
    left: 50%;
    bottom: 14px;
    display: flex;
    align-items: center;
    gap: var(--e-2);
    transform: translateX(-50%);
    border-radius: var(--radio-lg);
    box-shadow: 0 8px 26px rgb(0 0 0 / 0.3);
  }
  .pide {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--e-2);
    padding: var(--e-3) var(--e-4) 0;
    background: var(--sup-1);
    animation: subir 180ms var(--curva);
  }
  .pide::before {
    content: "Pregunta por" / "";
    font-size: 13px;
    color: var(--tenue);
  }
  .pide li {
    padding: var(--e-1) var(--e-3);
    border-radius: var(--radio-lg);
    background: light-dark(color-mix(in srgb, var(--canal) 24%, #ffffff), transparent);
    box-shadow: inset 0 0 0 1.5px var(--canal);
    color: light-dark(var(--tinta), var(--canal));
    font: 600 13px/1.45 var(--fuente);
  }
  /* Una sola fila: en el teléfono no le quita sitio a la conversación. */
  .propuestas {
    display: flex;
    gap: var(--e-3);
    overflow-x: auto;
    scroll-snap-type: x proximity;
    scroll-padding: 18px;
    scrollbar-width: thin;
    scrollbar-color: var(--borde) transparent;
    padding: var(--e-3) var(--e-4) var(--e-1);
    background: var(--sup-1);
    animation: subir 180ms var(--curva);
  }
  .propuestas li {
    flex: 1 0 min(270px, 78cqw);
    scroll-snap-align: start;
  }
  .propuestas button {
    display: flex;
    flex-direction: column;
    justify-content: space-between;
    gap: var(--e-2);
    width: 100%;
    height: 100%;
    padding: var(--e-3) var(--e-4) var(--e-2);
    border-radius: var(--radio-lg) var(--radio-lg) var(--radio-sm) var(--radio-lg);
    background: var(--sup-2);
    color: var(--tinta);
    text-align: left;
    font-size: 13px;
    line-height: 1.4;
    transition: box-shadow 0.2s;
  }
  .propuestas button:hover {
    box-shadow: inset 0 0 0 1.5px var(--canal);
  }
  .propuestas button:focus-visible {
    outline-offset: -2px;
  }
  .propuestas span {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 5;
    line-clamp: 5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .propuestas small {
    font-size: 12px;
    font-weight: 600;
    color: var(--tenue);
  }
  .vehiculos {
    display: flex;
    gap: var(--e-2);
    overflow-x: auto;
    padding: var(--e-3) var(--e-4) 0;
    background: var(--sup-1);
    scrollbar-width: thin;
  }
  .vehiculos li {
    display: flex;
    flex: 0 0 auto;
    gap: var(--e-1);
    max-width: min(360px, 88cqw);
  }
  .vehiculos button {
    display: grid;
    grid-template-columns: auto 1fr;
    align-content: center;
    column-gap: var(--e-3);
    width: 100%;
    min-height: 62px;
    padding: var(--e-2) var(--e-4) var(--e-2) var(--e-2);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    color: var(--tinta);
    text-align: left;
    font-size: 13px;
    transition: box-shadow 0.2s;
  }
  .vehiculos .foto {
    grid-template-columns: 1fr;
    place-items: center;
    flex-shrink: 0;
    width: 46px;
    padding: 0;
    color: var(--tenue);
  }
  .vehiculos button:hover {
    box-shadow: inset 0 0 0 1.5px var(--canal);
  }
  .vehiculos button:focus-visible {
    outline-offset: -2px;
  }
  .vehiculos img {
    grid-row: 1 / 3;
    border-radius: var(--radio-sm);
    object-fit: cover;
  }
  .vehiculos span,
  .vehiculos small {
    grid-column: 2;
    min-width: 0;
  }
  .vehiculos b {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .vehiculos small {
    font-size: 12px;
    font-weight: 600;
    color: var(--tenue);
  }
  .motivo {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--e-2) var(--e-3);
    margin-top: var(--e-2);
    font-size: 13px;
  }
  .motivo .boton {
    min-height: 36px;
    font-size: 13px;
  }
  .ancla {
    position: relative;
  }
  @keyframes subir {
    from {
      opacity: 0;
      translate: 0 4px;
    }
  }
  @keyframes bajar {
    from {
      opacity: 0;
      translate: 0 -4px;
    }
  }
  /* Donde no cabe todo, a la vista queda lo principal y lo demás va en «Más acciones». */
  @container (width < 660px) {
    header {
      min-height: 64px;
      padding: var(--e-2) var(--e-3);
      gap: var(--e-2);
    }
    header > div:not(.acciones) {
      flex: 1;
    }
    /* Los tres ajustes, en una fila con su nombre encima. */
    .sola:not(.visita) {
      flex-wrap: nowrap;
      align-items: end;
      gap: var(--e-2);
      padding: var(--e-1) var(--e-3) var(--e-2);
    }
    .sola.pide-ayuda,
    .sola.ajustando {
      flex-wrap: wrap;
    }
    .sola:not(.ajustando) label {
      display: none !important;
    }
    .sola .resumen {
      flex: 1 1 100%;
      display: flex;
      align-items: center;
      gap: var(--e-2);
      min-width: 0;
      min-height: 40px;
      padding: 0;
      overflow: hidden;
      background: none;
      color: var(--tenue);
      font-weight: 400;
      text-align: left;
      white-space: nowrap;
    }
    .resumen i {
      flex-shrink: 0;
      width: 8px;
      height: 8px;
      border-radius: 50%;
      background: var(--tenue);
    }
    .resumen i.si {
      background: var(--ok);
    }
    .resumen :global(svg) {
      flex-shrink: 0;
      margin-left: auto;
    }
    .acciones {
      gap: var(--e-1);
    }
    .acciones .icono {
      width: 40px;
      background: none;
      color: var(--tenue);
    }
    /* Como en WhatsApp: se toca el nombre y se abre su ficha. */
    header {
      position: relative;
    }
    .acciones .ficha {
      position: absolute;
      inset: 2px 136px 2px 44px;
      width: auto;
      height: auto;
    }
    .acciones .ficha:hover {
      background: none;
    }
    .ficha :global(svg) {
      display: none;
    }
    .sola label {
      flex: 1 1 0;
      min-width: 0;
      display: grid;
      grid-template-columns: minmax(0, 1fr);
      gap: 2px;
      font-size: 12px;
      white-space: nowrap;
    }
    .sola select {
      width: 100%;
      font-size: 13px;
      text-overflow: ellipsis;
    }
    .acciones .segunda {
      display: none;
    }
    .acciones .mas-acciones {
      display: grid;
    }
    .acciones .boton {
      min-height: 40px;
      padding: 0 var(--e-3);
    }
  }
  @media (max-width: 719px) {
    .atras {
      display: grid;
      margin-right: -8px;
    }
  }
</style>
