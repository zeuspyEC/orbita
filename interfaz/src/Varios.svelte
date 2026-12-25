<script lang="ts">
  import { onMount } from "svelte";
  import { type Campana, type Candidato, type Conexion, ETAPAS, pedir } from "./api";

  let { conexiones, fallo }: { conexiones: Conexion[]; fallo: (e: unknown) => void } = $props();

  const RETOMAR =
    "¡Hola {nombre}! ¿Qué tal, cómo has estado? ¿Sigues interesado en {vehiculo}? Cuéntame y vemos cómo te ayudo.\n---\nBuenas {nombre}, ¿cómo te va? Me acordé de ti. ¿Pudiste resolver lo de {vehiculo} o seguimos buscando?";
  const GRUPOS = [
    ["callados", "Se quedaron callados"],
    ["sin_respuesta", "No respondieron al seguimiento"],
    ["interes", "Interesados o negociando"],
    ["nuestros", "Ya nos compraron"],
    ["todos", "Todos los que no han comprado"],
  ] as const;

  const numeros = $derived(conexiones.filter((c) => c.canal === "whatsapp"));
  let hechas = $state.raw<Campana[] | null>(null);
  let candidatos = $state.raw<Candidato[]>([]);
  let nueva = $state(false);
  let grupo = $state<(typeof GRUPOS)[number][0]>("callados");
  let elegidos = $state<number[]>([]);
  let conexion = $state<number>();
  let nombre = $state("");
  let texto = $state(RETOMAR);
  let catalogo = $state(false);
  let sigue = $state(true);
  let porDia = $state(30);
  let error = $state("");
  let ocupado = $state(false);
  let empezando = $state<number | null>(null);

  const vistos = $derived(
    candidatos.filter(
      (c) =>
        c.conexion === conexion &&
        // A quien ya nos compró no se le pregunta si todavía busca: se elige aparte, para ofrecerle otro.
        c.nuestro === (grupo === "nuestros") &&
        (grupo === "todos" ||
          grupo === "nuestros" ||
          (grupo === "callados" && c.callado && c.escribio && c.dias >= 1) ||
          (grupo === "sin_respuesta" && c.etapa === "sin_respuesta") ||
          (grupo === "interes" && (c.etapa === "interesado" || c.etapa === "negociando"))),
    ),
  );
  const cuantos = $derived(elegidos.length);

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

  const cargar = () => hacer(async () => void (hechas = await pedir<Campana[]>("campanas")));
  onMount(() => {
    cargar();
    const reloj = setInterval(() => !nueva && !ocupado && cargar(), 15_000);
    return () => clearInterval(reloj);
  });

  const empezarNueva = () =>
    hacer(async () => {
      candidatos = await pedir<Candidato[]>("campanas/candidatos");
      conexion ??= numeros[0]?.id;
      elegidos = [];
      nombre = `Envío del ${new Date().toLocaleDateString("es", { day: "numeric", month: "long" })}`;
      nueva = true;
    });

  const crear = () =>
    hacer(async () => {
      hechas = await pedir<Campana[]>("campanas", {
        conexion,
        nombre,
        texto,
        catalogo,
        sigue,
        porDia,
        clientes: [...elegidos],
        telefonos: "",
        pais: "593",
      });
      nueva = false;
    });

  const mover = (c: Campana, enviar: boolean) =>
    hacer(async () => {
      hechas = await pedir<Campana[]>(`campanas/${c.id}`, { enviar });
      empezando = null;
    });

  const ESTADOS = { pausada: "En pausa", enviando: "Enviando", terminada: "Terminado" };
  const dias = (d: number) => (d < 1 ? "hoy" : d === 1 ? "hace 1 día" : `hace ${d} días`);
</script>

{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if nueva}
  <form
    onsubmit={(e) => {
      e.preventDefault();
      crear();
    }}
  >
    {#if numeros.length > 1}
      <label>
        Sale por
        <select bind:value={conexion} onchange={() => (elegidos = [])}>{#each numeros as n (n.id)}<option value={n.id}>{n.nombre}</option>{/each}</select>
      </label>
    {/if}
    <label>
      Cuáles
      <select bind:value={grupo} onchange={() => (elegidos = [])}>{#each GRUPOS as [g, t] (g)}<option value={g}>{t}</option>{/each}</select>
    </label>
    {#if vistos.length}
      <label class="si">
        <input type="checkbox" checked={elegidos.length === vistos.length} onchange={(e) => (elegidos = e.currentTarget.checked ? vistos.map((c) => c.id) : [])} />
        Todos ({vistos.length})
      </label>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (para desplazarse con el teclado) -->
      <div class="gente" tabindex="0" role="group" aria-label="Clientes">
        {#each vistos as c (c.id)}
          <label class="si">
            <input type="checkbox" value={c.id} bind:group={elegidos} />
            <span>{c.nombre ?? (c.telefono ? `+${c.telefono}` : "Sin nombre")} <small>{[ETAPAS.find((x) => x[0] === c.etapa)?.[1], dias(c.dias)].filter(Boolean).join(" · ")}</small></span>
          </label>
        {/each}
      </div>
    {:else}<p class="nota">No hay nadie en ese grupo.</p>{/if}
    <label>Mensaje<textarea rows="7" maxlength="2000" required bind:value={texto}></textarea></label>
    <p class="nota">
      {"{saludo}"} es «Muy buenos días», «Muy buenas tardes» o «Muy buenas noches» según la hora de envío; {"{nombre}"} y {"{vehiculo}"} se completan con lo que se sabe de cada uno. Termina con una pregunta: así contestan más. Separa versiones con una línea de tres guiones (---).
    </p>
    <label class="si"><input type="checkbox" bind:checked={catalogo} />Mandar también el catálogo en PDF</label>
    <label class="si"><input type="checkbox" bind:checked={sigue} />Que Órbita siga la conversación y haga el seguimiento</label>
    <label>Cuántos al día, como mucho<input type="number" min="1" max="100" required bind:value={porDia} /></label>
    <label>Nombre del envío<input maxlength="80" required bind:value={nombre} /></label>
    <div class="pie">
      <button type="button" class="boton suave" onclick={() => (nueva = false)}>Cancelar</button>
      <button class="boton" disabled={ocupado || !cuantos}>Preparar para {cuantos}</button>
    </div>
  </form>
{:else}
  <p class="nota">Para retomar a clientes que se enfriaron. Sale de uno en uno, con minutos de por medio y en tu horario. A quien ya está hablando contigo no se le escribe. Para números nuevos, usa «Iniciar conversaciones», en la barra de la izquierda.</p>
  <ul>
    {#each (hechas ?? []).filter((c) => !c.propia) as c (c.id)}
      <li>
        <b>{c.nombre}</b>
        <span>{c.freno ?? ESTADOS[c.estado]} · {c.enviados} de {c.total} enviados · {c.contestaron} contestaron{c.omitidos ? ` · ${c.omitidos} saltados` : ""}</span>
        <progress max={c.total} value={c.enviados + c.omitidos} aria-label="Avance"></progress>
        {#if !c.envia && c.estado !== "terminada"}<span>Responder está apagado en ese número: enciéndelo desde una conversación.</span>{/if}
        {#if c.estado !== "terminada"}
          <div class="pie">
            {#if c.estado === "enviando"}
              <button class="boton suave" disabled={ocupado} onclick={() => mover(c, false)}>Pausar</button>
            {:else if empezando === c.id}
              <span role="alert">Se escribirá a {c.total - c.enviados - c.omitidos} por tu WhatsApp. ¿Empezar?</span>
              <button class="boton suave" onclick={() => (empezando = null)}>No</button>
              <button class="boton" disabled={ocupado} onclick={() => mover(c, true)}>Sí, empezar</button>
            {:else}
              <button class="boton suave" disabled={ocupado || !c.envia} onclick={() => (empezando = c.id)}>Empezar</button>
            {/if}
          </div>
        {/if}
      </li>
    {/each}
  </ul>
  <div class="pie"><button class={["boton", { suave: empezando !== null }]} disabled={ocupado || !numeros.length} onclick={empezarNueva}>Preparar un envío</button></div>
{/if}

<style>
  .error {
    margin-bottom: var(--e-3);
    color: var(--peligro);
  }
  .gente {
    max-height: 240px;
    overflow-y: auto;
    padding: var(--e-1) var(--e-4);
    border-radius: var(--radio-md);
    background: var(--sup-2);
    scrollbar-width: thin;
  }
  small {
    color: var(--tenue);
    font-size: 13px;
  }
  ul {
    display: grid;
    gap: var(--e-2);
    margin: var(--e-4) 0;
  }
  li {
    display: grid;
    gap: var(--e-2);
    padding: var(--e-4) var(--e-4);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    font-size: 13px;
  }
  li b {
    font: 600 15px/1.35 var(--fuente);
  }
  li .suave {
    background: var(--sup-1) !important;
  }
  progress {
    width: 100%;
    height: 6px;
    accent-color: var(--whatsapp);
  }
</style>
