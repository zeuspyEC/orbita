<script lang="ts">
  import type { Conexion, Flujos, Hecha, Regla } from "./api";
  import { pedir } from "./api";
  import { fechaCorta, nombreTema } from "./texto";
  import Frases from "./Frases.svelte";
  import Listas from "./Listas.svelte";
  import Varios from "./Varios.svelte";
  import Voz from "./Voz.svelte";

  interface Props {
    conexiones: Conexion[];
    fallo: (e: unknown) => void;
    /** Cambió si responde sola: hay que volver a contar. */
    listo: () => void;
    abrir: (conversacion: number) => void;
  }
  let { conexiones, fallo, listo, abrir }: Props = $props();

  type Parte = "general" | "reglas" | "grupos" | "probar" | "hecho" | "varios";
  const PARTES: [Parte, string][] = [
    ["general", "Cómo trabaja"],
    ["reglas", "Qué contesta"],
    ["grupos", "Grupos de clientes"],
    ["probar", "Probar"],
    ["hecho", "Qué hizo"],
    ["varios", "Escribir a varios"],
  ];
  const MODOS = [
    ["apagado", "Apagada", "No contesta a nadie, salvo a los clientes que tú enciendas uno por uno."],
    ["observando", "Observando", "No envía nada: solo anota qué habría contestado, para que lo revises."],
    ["respondiendo", "Respondiendo", "Contesta a quien escriba desde ahora. Donde no sepa qué decir, se calla y te llama."],
  ] as const;
  const CUANDO: Record<Regla["cuando"], string> = {
    tema: "Cuando pregunta por",
    primero: "Al primer saludo",
    fuera: "Fuera de horario",
    silencio: "Si no contesta",
    retomar: "Retomar con calma",
  };
  const DIAS = ["L", "M", "X", "J", "V", "S", "D"];
  const NOMBRES = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"];

  let dialogo: HTMLDialogElement;
  let todo = $state.raw<Flujos | null>(null);
  let a = $state<Flujos["ajustes"] | null>(null);
  let parte = $state<Parte>("general");
  let regla = $state<Regla | null>(null);
  let quitando = $state(false);
  let error = $state("");
  let guardado = $state(false);
  let ocupado = $state(false);

  let texto = $state("");
  let primero = $state(true);
  let ensayo = $state.raw<{ omitida: string | null; ayuda: string | null; entrega: boolean; texto: string; adjunto: string | null; mensajes: string[]; puntos: number | null; peros: string[] | null; interes: number } | null>(null);

  const apagados = $derived(conexiones.filter((c) => c.canal === "whatsapp" && !c.envia));

  async function hacer(f: () => Promise<unknown>) {
    if (ocupado) return;
    ocupado = true;
    error = "";
    guardado = false;
    try {
      await f();
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    } finally {
      ocupado = false;
    }
  }

  function poner(x: Flujos) {
    todo = x;
    a = { ...x.ajustes, dias: [...x.ajustes.dias] };
  }

  const cargar = () => hacer(async () => poner(await pedir<Flujos>("flujos")));

  export function mostrar(p: Parte = "general") {
    ir(p);
    if (!dialogo.open) dialogo.showModal();
    cargar();
  }

  function ir(p: Parte) {
    parte = p;
    regla = null;
    quitando = false;
    error = "";
    guardado = false;
  }

  const guardar = (modo?: string) =>
    hacer(async () => {
      // La zona es la de esta PC: el servidor necesita saber qué hora es para el negocio.
      poner(await pedir<Flujos>("flujos", { ...a!, modo: modo ?? a!.modo, zona: -new Date().getTimezoneOffset() }));
      guardado = !modo;
      listo();
    });

  const empezar = () =>
    hacer(async () => {
      const x = await pedir<Flujos>("flujos/empezar", {});
      todo = x;
    });

  const guardarRegla = (r: Regla) =>
    hacer(async () => {
      const x = await pedir<Flujos>("flujos/reglas", { ...r, id: r.id || null, temas: [...r.temas], horas: ["silencio", "retomar"].includes(r.cuando) ? (r.horas ?? null) : null });
      todo = x;
      regla = null;
    });

  const quitarRegla = (id: number) =>
    hacer(async () => {
      todo = await pedir<Flujos>(`flujos/reglas/${id}/quitar`, {});
      regla = null;
      quitando = false;
    });

  let mandado = $state(false);
  const probar = (mandar = false) =>
    hacer(async () => {
      mandado = false;
      ensayo = await pedir("flujos/ensayar", { texto, primero, mandar });
      mandado = mandar;
    });

  const hora = (m: number) => `${String(Math.floor(m / 60) % 24).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
  const minutos = (t: string) => Number(t.slice(0, 2)) * 60 + Number(t.slice(3, 5));
  const espera = (h: number | null) => (!h ? "" : h % 24 ? `${h} horas` : h === 24 ? "1 día" : `${h / 24} días`);

  function resumen(r: Regla) {
    if (r.cuando === "tema") return r.temas.map(nombreTema).join(", ");
    return r.horas ? `${CUANDO[r.cuando]} en ${espera(r.horas)}` : CUANDO[r.cuando];
  }
  const hizo = (h: Hecha) => (h.resultado === "enviada" && h.toque ? "Escribió primero" : h.resultado === "enviada" && h.rescate ? "Retomó porque nadie intervino" : h.resultado === "enviada" ? "Contestó" : h.resultado === "observada" ? "Habría contestado" : "No contestó");
</script>

<dialog bind:this={dialogo} aria-labelledby="titulo-flujos" onclick={(e) => e.target === dialogo && dialogo.close()}>
  <div class="todo">
    <header>
      <h2 id="titulo-flujos">{regla ? (regla.id ? "Cambiar respuesta" : "Nueva respuesta") : "Respuestas automáticas"}</h2>
    </header>
    {#if !regla}
      <div class="partes" role="group" aria-label="Secciones">
        {#each PARTES as [p, t] (p)}<button
            aria-pressed={parte === p}
            onclick={() => ir(p)}
            {@attach parte === p && ((e) => e.scrollIntoView({ block: "nearest", inline: "center" }))}>{t}</button>{/each}
      </div>
    {/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <!-- svelte-ignore a11y_no_noninteractive_tabindex (para desplazarse con el teclado) -->
    <div class="cuerpo" tabindex="0" role="region" aria-label="Respuestas automáticas">
      {#if !todo || !a}
        {#if error}<button class="boton suave" onclick={cargar}>Volver a cargar</button>{:else}<p role="status">Cargando…</p>{/if}
      {:else if regla}
        <form
          id="regla"
          onsubmit={(e) => {
            e.preventDefault();
            guardarRegla(regla!);
          }}
        >
          <label>Nombre<input bind:value={regla.nombre} required maxlength="60" /></label>
          <label>
            Cuándo se usa
            <select bind:value={regla.cuando}>
              {#each Object.entries(CUANDO) as [v, t] (v)}<option value={v}>{t}</option>{/each}
            </select>
          </label>
          {#if regla.cuando === "tema"}
            <fieldset>
              <legend>Temas</legend>
              <div class="temas">
                {#each todo.temas as t (t)}
                  <label class="chip"><input type="checkbox" value={t} bind:group={regla.temas} />{nombreTema(t)}</label>
                {/each}
              </div>
            </fieldset>
          {:else if regla.cuando === "silencio" || regla.cuando === "retomar"}
            <label>Horas sin respuesta<input type="number" min="1" max="720" required bind:value={regla.horas} /></label>
            <p class="nota">
              {regla.cuando === "silencio"
                ? "Para quien venía hablando con Órbita y se quedó callado. Se usa una vez; si tampoco contesta, sigue la siguiente."
                : "Para quien venía hablando contigo, o quedó en avisar. Se le escribe a los días, sin presionar."}
            </p>
          {/if}
          <label>
            Qué dice
            <textarea bind:value={regla.texto} rows="6" maxlength="900"></textarea>
          </label>
          <p class="nota">
            {regla.cuando === "tema" ? "Vacío: usa lo que guardaste en «Tus respuestas» para ese tema. " : ""}Puedes escribir varias versiones separadas por una línea con tres guiones (---): las va alternando para no
            repetirse. {'{vehiculo}'} se cambia por el que miraba.
          </p>
          <label>
            Con qué lo acompaña
            <select bind:value={regla.adjunto}>
              <option value={null}>Nada</option>
              <option value="catalogo">El catálogo general en PDF</option>
              {#if regla.cuando === "tema"}<option value="ficha">Los datos y la foto del vehículo que nombra</option>{/if}
            </select>
          </label>
          {#if regla.cuando === "tema"}
            <label class="si"><input type="checkbox" bind:checked={regla.avisa} />Después me deja la conversación a mí</label>
          {/if}
          <label class="si"><input type="checkbox" bind:checked={regla.activa} />Encendida</label>
        </form>
      {:else if parte === "general"}
        {#if !todo.reglas.length}
          <div class="aviso">
            <p><b>Primero, qué va a contestar.</b> Te dejo unas respuestas de partida que puedes cambiar a tu gusto.</p>
            <button class="boton" disabled={ocupado} onclick={empezar}>Crear respuestas</button>
          </div>
        {/if}
        <div class="modos" role="radiogroup" aria-label="Con todos los clientes">
          {#each MODOS as [m, t, d] (m)}
            <button role="radio" aria-checked={a.modo === m} disabled={ocupado || (m !== "apagado" && !todo.reglas.length)} onclick={() => guardar(m)}><b>{t}</b><span>{d}</span></button>
          {/each}
        </div>
        {#if apagados.length && a.modo === "respondiendo"}
          <p class="aviso" role="status">
            <b>Todavía no sale nada:</b> responder está apagado en {apagados.map((c) => c.nombre).join(", ")}. Se enciende desde cualquier conversación de ese número.
          </p>
        {/if}
        <Voz {fallo} />
        <form
          class="dos"
          id="ajustes"
          onsubmit={(e) => {
            e.preventDefault();
            guardar();
          }}
        >
          <h3 class="ancho">Negociación y horario</h3>
          <fieldset class="ancho">
            <legend>Días que atiendes</legend>
            <div class="temas">
              {#each DIAS as d, i (i)}
                <button type="button" class="dia" title={NOMBRES[i]} aria-label={NOMBRES[i]} aria-pressed={a.dias.includes(i + 1)} onclick={() => (a!.dias = a!.dias.includes(i + 1) ? a!.dias.filter((x) => x !== i + 1) : [...a!.dias, i + 1])}>{d}</button>
              {/each}
            </div>
          </fieldset>
          <label>Atiendes desde<input type="time" required value={hora(a.citas_desde)} onchange={(e) => (a!.citas_desde = minutos(e.currentTarget.value))} /></label>
          <label>Hasta<input type="time" required value={hora(a.citas_hasta)} onchange={(e) => (a!.citas_hasta = minutos(e.currentTarget.value) || 1440)} /></label>
          <label class="si ancho"><input type="checkbox" bind:checked={a.citas_solas} />Confirma sola las visitas que caen en ese horario</label>
          <label class="si ancho"><input type="checkbox" bind:checked={a.fuera_horario} />Responder fuera de horario</label>
          <p class="nota ancho">{a.fuera_horario ? "De noche contesta precio, disponibilidad, sector, fotos, estado y papeles. No negocia ni confirma visitas." : "Fuera de ese horario no contesta a nadie hasta que abras."}</p>
          <label class="ancho">Lo que dice fuera de horario<textarea rows="2" maxlength="500" required bind:value={a.respaldo_noche}></textarea></label>
          <label>Si insisten en el último precio, te espera (minutos)<input type="number" min="5" max="120" required bind:value={a.espera_precio} /></label>
          <label>Confirma cada vehículo antes de enviarlo (segundos)<input type="number" min="1" max="30" required bind:value={a.comprobacion} /></label>
          <label class="ancho">Lo que dice si no alcanzas a contestar por el precio<textarea rows="2" maxlength="500" required bind:value={a.respaldo_precio}></textarea></label>
          <p class="nota ancho">{"{horario}"} se cambia por: {a.horario}.</p>
          <h3 class="ancho">Cómo contesta</h3>
          <label>Espera por si sigue escribiendo (segundos)<input type="number" min="5" max="300" required bind:value={a.espera} /></label>
          <label>Si escribes tú, te cede el chat (minutos)<input type="number" min="0" max="10080" required bind:value={a.pausa} /></label>
          <label>Si nadie interviene, retoma en (minutos; 0, nunca)<input type="number" min="0" max="1440" required bind:value={a.rescate} /></label>
          <label>Meta de citas, de cada 100 que siguen escribiendo<input type="number" min="1" max="100" required bind:value={a.meta} /></label>
          <label>Escribe ella primero desde<input type="time" required value={hora(a.iniciativa_desde)} onchange={(e) => (a!.iniciativa_desde = minutos(e.currentTarget.value))} /></label>
          <label>Hasta<input type="time" required value={hora(a.iniciativa_hasta)} onchange={(e) => (a!.iniciativa_hasta = minutos(e.currentTarget.value) || 1440)} /></label>
          <label class="ancho">Máximo de respuestas al día por cliente<input type="number" min="1" max="50" required bind:value={a.tope} /></label>
          <label class="ancho">Cuando preguntan por uno que ya no está<textarea rows="3" maxlength="500" required bind:value={a.reservado}></textarea></label>
          <label class="ancho">Cuando no se sabe cuál quieren<textarea rows="3" maxlength="500" required bind:value={a.disponibles}></textarea></label>
          <p class="nota ancho">Los mensajes salen de uno en uno, con segundos entre uno y otro. Justo antes de cada uno comprueba que siga encendida y que no hayas contestado tú. Si dejas un chat y el cliente pide un dato, lo ayuda; una rebaja o su carro te esperan.</p>
        </form>
      {:else if parte === "reglas"}
        <p class="nota">Solo contesta lo que está aquí, con los datos de tus vehículos. Lo demás te lo deja a ti.</p>
        <ul class="reglas">
          {#each todo.reglas as r (r.id)}
            <li class={{ apagada: !r.activa }}>
              <button class="cabeza" onclick={() => (regla = { ...r, temas: [...r.temas] })}>
                <b>{r.nombre}</b>
                <span>{resumen(r)}</span>
                {#if r.texto}<span class="dice">{r.texto.split("\n---")[0]}</span>{/if}
                <small>
                  {[!r.activa && "Apagada", r.adjunto === "catalogo" && "Manda el catálogo", r.adjunto === "ficha" && "Manda datos y foto", r.avisa && "Luego te la deja a ti"].filter(Boolean).join(" · ")}
                </small>
              </button>
            </li>
          {/each}
        </ul>
        <div class="pie">
          {#if !todo.reglas.length}<button class="boton suave" disabled={ocupado} onclick={empezar}>Crear las de partida</button>{/if}
          <button class="boton suave" onclick={() => (regla = { id: 0, nombre: "", cuando: "tema", temas: [], texto: "", adjunto: null, horas: null, avisa: false, activa: true })}>Nueva respuesta</button>
        </div>
        <Frases {fallo} />
      {:else if parte === "probar"}
        <form
          id="probar"
          onsubmit={(e) => {
            e.preventDefault();
            probar();
          }}
        >
          <label>Lo que escribiría un cliente<textarea rows="3" maxlength="2000" required bind:value={texto} placeholder="Hola, ¿sigue disponible el Sail?"></textarea></label>
          <label class="si"><input type="checkbox" bind:checked={primero} />Es la primera vez que escribe</label>
        </form>
        {#if ensayo}
          <div class="ensayo" role="status">
            {#each ensayo.mensajes as t, i (i)}<p class="globo">{t}</p>{/each}
            {#if ensayo.adjunto}<p class="globo">{ensayo.adjunto}</p>{/if}
            {#if ensayo.omitida}<p><b>No contestaría nada.</b> {ensayo.omitida}.</p>{/if}
            {#if ensayo.puntos !== null}<p>Suena natural: {ensayo.puntos} de 100{ensayo.peros?.length ? ` (${ensayo.peros.join("; ").toLowerCase()})` : ""}. Ganas de comprar: {ensayo.interes} de 100.</p>{/if}
            {#if ensayo.ayuda}<p>{ensayo.entrega ? "Después te dejaría la conversación a ti" : "Te llamaría para que contestes"}: {ensayo.ayuda}.</p>{/if}
          </div>
        {/if}
        <p class="nota" role="status">
          {mandado ? "Va en camino a tu chat de prueba, con sus fotos y archivos." : "«¿Qué contestaría?» no envía nada. «Mandármelo» te lo envía a tu chat de prueba, que eliges en la ficha de ese chat."}
        </p>
      {:else if parte === "hecho"}
        {#if !todo.hechas.length}<p class="nota">Todavía nada. Aquí verás cada mensaje que leyó, qué contestó y por qué.</p>{/if}
        <ul class="reglas">
          {#each todo.hechas as h (h.id)}
            <li>
              <button class="cabeza" onclick={() => (dialogo.close(), abrir(h.conversacion))}>
                <b>{h.cliente ?? "Cliente sin nombre"} <time>{fechaCorta(h.fecha)}</time></b>
                {#if h.escribio}<span>«{h.escribio}»</span>{/if}
                {#if h.texto && h.resultado !== "omitida"}<span class="dice">{h.texto}</span>{/if}
                <small>{[hizo(h), h.adjunto, h.regla, h.motivo, h.puntos !== null && h.resultado !== "omitida" && `natural ${h.puntos}`].filter(Boolean).join(" · ")}</small>
              </button>
            </li>
          {/each}
        </ul>
      {:else if parte === "grupos"}
        <Listas {fallo} />
      {:else}
        <Varios {conexiones} {fallo} />
      {/if}
    </div>
    <footer class="al-pie">
      {#if regla}
        {#if quitando}
          <span role="alert">¿Quitarla?</span>
          <button type="button" class="boton suave" onclick={() => (quitando = false)}>No</button>
          <button type="button" class="boton peligro" disabled={ocupado} onclick={() => quitarRegla(regla!.id)}>Sí, quitar</button>
        {:else}
          {#if regla.id}<button type="button" class="boton terciario" onclick={() => (quitando = true)}>Quitar</button>{/if}
          <button class="boton suave" onclick={() => ir("reglas")}>Volver</button>
          <button class="boton" form="regla" disabled={ocupado}>Guardar</button>
        {/if}
      {:else}
        {#if guardado}<span role="status">Guardado</span>{/if}
        <button class="boton suave" onclick={() => dialogo.close()}>Cerrar</button>
        {#if a && todo}
          {#if parte === "general"}<button class={["boton", { suave: !todo.reglas.length }]} form="ajustes" disabled={ocupado}>Guardar</button>
          {:else if parte === "probar"}<button class="boton suave" type="button" disabled={ocupado || !texto.trim()} onclick={() => probar(true)}>Mandármelo</button><button class="boton" form="probar" disabled={ocupado || !texto.trim()}>¿Qué contestaría?</button>{/if}
        {/if}
      {/if}
    </footer>
  </div>
</dialog>

<style>
  dialog {
    width: min(780px, 100vw);
    max-width: none;
    height: min(880px, 100dvh);
    max-height: none;
    margin: auto;
    padding: 0;
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow: 0 24px 70px rgb(0 0 0 / 0.5);
  }
  .todo {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--e-3);
    padding: var(--e-4) var(--e-5) var(--e-3);
  }
  h2 {
    font: 600 18px/1.25 var(--fuente);
    letter-spacing: -0.01em;
  }
  .partes {
    display: flex;
    flex-shrink: 0;
    gap: var(--e-1);
    overflow-x: auto;
    padding: 0 var(--e-4);
    border-bottom: 1px solid var(--borde);
    scrollbar-width: none;
  }
  .partes button {
    flex-shrink: 0;
    min-height: 40px;
    padding: 0 var(--e-3);
    border-bottom: 2px solid transparent;
    color: var(--tenue);
    font-weight: 600;
    white-space: nowrap;
  }
  .partes button[aria-pressed="true"] {
    border-color: var(--accion);
    color: var(--tinta);
  }
  .cuerpo {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: var(--e-4) var(--e-5) var(--e-5);
    scrollbar-width: thin;
  }
  .cuerpo:focus-visible {
    outline-offset: -3px;
  }
  .cuerpo :global {
    form {
      display: grid;
      gap: var(--e-4);
    }
    .dos {
      grid-template-columns: 1fr 1fr;
    }
    .ancho {
      grid-column: 1 / -1;
    }
    label,
    legend {
      display: grid;
      align-content: end;
      gap: var(--e-2);
      color: var(--tenue);
      font-size: 13px;
      font-weight: 600;
    }
    h3 {
      margin: var(--e-3) 0 0;
      font-size: 1rem;
    }
    legend {
      margin-bottom: var(--e-2);
    }
    fieldset {
      min-width: 0;
      margin: 0;
      padding: 0;
      border: 0;
    }
    input:not([type="checkbox"]),
    select,
    textarea {
      width: 100%;
      min-width: 0;
      min-height: 44px;
      padding: var(--e-3) var(--e-4);
      border: 0;
      border-radius: var(--radio-md);
      background: var(--sup-2);
      color: var(--tinta);
      font: inherit;
      font-size: 15px;
      font-weight: 400;
      resize: vertical;
    }
    option {
      background: var(--sup-1);
      color: var(--tinta);
    }
    ::placeholder {
      color: var(--tenue);
      opacity: 1;
    }
    :is(input, select, textarea):focus {
      outline: 2px solid var(--accion);
      outline-offset: 0;
    }
    input[type="checkbox"] {
      flex-shrink: 0;
      width: 20px;
      height: 20px;
      accent-color: var(--accion);
    }
    .si {
      display: flex;
      align-items: center;
      gap: var(--e-3);
      min-height: 40px;
      color: var(--tinta);
      font-size: 15px;
      font-weight: 400;
    }
    .temas {
      display: flex;
      flex-wrap: wrap;
      gap: var(--e-2);
    }
    .chip {
      display: flex;
      align-items: center;
      gap: var(--e-2);
      min-height: 40px;
      padding: 0 var(--e-4);
      border-radius: var(--radio-md);
      background: var(--sup-2);
      color: var(--tinta);
      font-weight: 400;
      cursor: pointer;
    }
    .dia {
      width: 36px;
      height: 36px;
      padding: 0;
      border-radius: var(--radio-md);
      background: var(--sup-2);
      color: var(--tenue);
      font-weight: 600;
    }
    .dia[aria-pressed="true"] {
      background: var(--accion);
      color: var(--sobre-accion);
    }
    input[type="time"] {
      width: 96px;
      padding-inline: var(--e-2);
    }
    .pie {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: flex-end;
      gap: var(--e-3);
      margin-top: var(--e-1);
    }
    .nota {
      color: var(--tenue);
      font-size: 13px;
      text-wrap: pretty;
    }
    .aviso {
      display: grid;
      justify-items: start;
      gap: var(--e-3);
      margin-bottom: var(--e-4);
      padding: var(--e-4) var(--e-4);
      border-radius: var(--radio-lg);
      background: var(--sup-2);
      font-size: 15px;
      text-wrap: pretty;
    }
  }
  p.aviso {
    display: block;
  }
  .modos {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--e-3);
    margin-bottom: var(--e-5);
  }
  .modos button {
    display: grid;
    align-content: start;
    gap: var(--e-2);
    padding: var(--e-4) var(--e-4);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    color: var(--tenue);
    text-align: left;
    font-size: 13px;
    line-height: 1.4;
  }
  .modos button[aria-checked="true"] {
    background: color-mix(in srgb, var(--accion) 14%, var(--sup-2));
    color: var(--tinta);
  }
  .modos b::before {
    content: "";
    display: inline-block;
    width: 10px;
    height: 10px;
    margin-right: var(--e-2);
    border-radius: 50%;
    box-shadow: inset 0 0 0 2px var(--tenue);
  }
  .modos button[aria-checked="true"] b::before {
    background: var(--accion);
    box-shadow: none;
  }
  .modos button:disabled {
    opacity: 0.6;
  }
  .modos b {
    color: var(--tinta);
    font: 600 15px/1.3 var(--fuente);
  }
  .reglas {
    display: grid;
    gap: var(--e-2);
    margin: var(--e-3) 0;
  }
  .reglas li {
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    overflow-wrap: anywhere;
  }
  .reglas .apagada {
    opacity: 0.65;
  }
  .cabeza {
    display: grid;
    gap: var(--e-1);
    width: 100%;
    padding: var(--e-3) var(--e-4);
    border-radius: var(--radio-lg);
    color: var(--tenue);
    text-align: left;
    font-size: 13px;
  }
  .cabeza b {
    display: flex;
    justify-content: space-between;
    gap: var(--e-3);
    color: var(--tinta);
    font: 600 15px/1.35 var(--fuente);
  }
  .cabeza time {
    flex-shrink: 0;
    color: var(--tenue);
    font: 400 13px/1.6 inherit;
  }
  .cabeza .dice {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    color: var(--tinta);
    white-space: pre-wrap;
  }
  .cabeza small:empty {
    display: none;
  }
  .ensayo {
    display: grid;
    justify-items: end;
    gap: var(--e-2);
    margin: var(--e-4) 0;
  }
  .ensayo p:not(.globo) {
    justify-self: start;
    font-size: 15px;
  }
  .globo {
    max-width: min(520px, 90%);
    padding: var(--e-3) var(--e-4);
    border-radius: var(--radio-lg) var(--radio-lg) var(--radio-sm) var(--radio-lg);
    box-shadow: inset 0 0 0 1.5px var(--whatsapp);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .error {
    padding: var(--e-3) var(--e-5) 0;
    color: var(--peligro);
  }
  @media (max-width: 719px) {
    dialog {
      height: 100dvh;
      border: 0;
      border-radius: 0;
    }
    header,
    .partes,
    .cuerpo {
      padding-inline: var(--e-4);
    }
    .modos {
      grid-template-columns: 1fr;
    }
  }
</style>
