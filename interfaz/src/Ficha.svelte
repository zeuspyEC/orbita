<script lang="ts">
  import { type Conversacion, ETAPAS, type Ficha, IGNORADOS, type Ignorado, pedir } from "./api";
  import Cliente from "./Cliente.svelte";
  import { visitaDe, enDias, nombreDe } from "./texto";

  interface Props {
    conversacion: Conversacion;
    fallo: (e: unknown) => void;
    listo: () => void;
  }
  let { conversacion: c, fallo, listo }: Props = $props();

  let dialogo: HTMLDialogElement;
  let f = $state<Ficha | null>(null);
  let guardada = "";
  let etiqueta = $state("");
  let error = $state("");
  let guardando = $state(false);
  /** La visita que se anota aquí, como la escribe el navegador: «2026-12-24T10:00». */
  let visita = $state("");
  let confirmarsela = $state(false);
  /** Quiso cerrar con cambios: se pregunta antes de perderlos. */
  let duda = $state(false);

  const cambiada = () => f !== null && (JSON.stringify(f) !== guardada || etiqueta.trim() !== "" || visita !== "");

  function poner(x: Ficha) {
    f = x;
    guardada = JSON.stringify(x);
    etiqueta = "";
  }

  async function cargar() {
    error = "";
    duda = ignorando = false;
    try {
      poner(await pedir<Ficha>(`conversaciones/${c.id}/ficha`));
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    }
  }

  export function mostrar() {
    f = null;
    visita = "";
    confirmarsela = false;
    dialogo.showModal();
    cargar();
  }

  function cerrar() {
    if (cambiada()) duda = true;
    else dialogo.close();
  }

  function sumar() {
    const t = etiqueta.trim();
    if (!f || !t) return;
    if (!f.etiquetas.some((x) => x.toLowerCase() === t.toLowerCase())) f.etiquetas.push(t);
    etiqueta = "";
  }

  async function dePrueba(es: boolean) {
    guardando = true;
    error = "";
    try {
      await pedir(`conversaciones/${c.id}/prueba`, { es });
      listo();
    } catch (x) {
      error = (x as Error).message;
      fallo(x);
    } finally {
      guardando = false;
    }
  }
  let ignorando = $state(false);
  async function ignorar(motivo: Ignorado | null) {
    if (guardando) return;
    guardando = true;
    error = "";
    try {
      await pedir(`conversaciones/${c.id}/ignorar`, { motivo });
      ignorando = false;
      listo();
      dialogo.close();
    } catch (x) {
      error = (x as Error).message;
      fallo(x);
    } finally {
      guardando = false;
    }
  }

  /** Ya se conocen en persona: Órbita le pasa solo lo del vehículo que le interesó y mañana le pregunta. */
  async function patio() {
    if (guardando) return;
    guardando = true;
    error = "";
    try {
      await pedir(`conversaciones/${c.id}/patio`, {});
      listo();
      dialogo.close();
    } catch (x) {
      error = (x as Error).message;
      fallo(x);
    } finally {
      guardando = false;
    }
  }

  async function guardar(e: SubmitEvent) {
    e.preventDefault();
    if (!f || guardando) return;
    sumar();
    guardando = true;
    error = "";
    try {
      // Un número vacío llega del campo como «undefined» y el servidor espera nulo.
      poner(await pedir<Ficha>(`conversaciones/${c.id}/ficha`, { ...f, presupuesto: f.presupuesto || null, seguirEl: f.seguirEl || null }));
      if (visita) {
        await pedir("citas", { conversacion: c.id, para: new Date(visita).getTime(), vehiculo: null, avisar: confirmarsela });
        visita = "";
      }
      listo();
      dialogo.close();
    } catch (x) {
      error = (x as Error).message;
      duda = false;
      fallo(x);
    } finally {
      guardando = false;
    }
  }
</script>

<dialog
  bind:this={dialogo}
  aria-labelledby="titulo-ficha"
  style:--canal="var(--{c.canal})"
  onclick={(e) => e.target === dialogo && cerrar()}
  oncancel={(e) => {
    e.preventDefault();
    cerrar();
  }}
>
  <form onsubmit={guardar}>
    <h2 id="titulo-ficha">Ficha de {nombreDe(c)}</h2>
    {#if f}
      <Cliente conversacion={c} {fallo} />
      <div class="campos">
        <h3>Quién es</h3>
        <label>Nombre<input bind:value={f.nombre} maxlength="120" autocomplete="off" /></label>
        <fieldset>
          <legend>En qué va</legend>
          {#each ETAPAS as [valor, titulo] (valor)}
            <label class="opcion"><input type="radio" name="etapa" value={valor} bind:group={f.etapa} />{titulo}</label>
          {/each}
          <label class="opcion"><input type="radio" name="etapa" value={null} bind:group={f.etapa} />Sin definir</label>
        </fieldset>
        <h3>Qué quiere</h3>
        <label>Qué busca<input bind:value={f.busca} maxlength="300" autocomplete="off" /></label>
        <label>Presupuesto en dólares<input type="number" inputmode="numeric" min="1" max="1000000000" step="1" bind:value={f.presupuesto} /></label>
        <h3>Visita y seguimiento</h3>
        <fieldset>
          <legend class="oculto">Visita</legend>
          {#if c.cita}<p class="nota">{c.cita.estado === "confirmada" ? "Viene" : "Quiere venir"} {visitaDe(c.cita)}. Si pones otra, reemplaza a esta.</p>{/if}
          <button type="button" class="boton suave chico" disabled={guardando} onclick={patio}>Lo atendí hoy en el patio</button>
          <label>Viene el<input type="datetime-local" bind:value={visita} /></label>
          {#if visita}<label class="marcar"><input type="checkbox" bind:checked={confirmarsela} />Escribirle para confirmársela</label>{/if}
        </fieldset>
        <fieldset>
          <legend>Volver a escribirle</legend>
          <div class="dias">
            {#each [["Mañana", 1], ["En 3 días", 3], ["En una semana", 7]] as const as [titulo, n] (n)}
              <button type="button" onclick={() => f && (f.seguirEl = enDias(n))}>{titulo}</button>
            {/each}
            {#if f.seguirEl}<button type="button" onclick={() => f && (f.seguirEl = f.seguirMotivo = null)}>Quitar</button>{/if}
          </div>
          <label>Qué día<input type="date" min="2000-01-01" max="2099-12-31" bind:value={f.seguirEl} /></label>
          {#if f.seguirEl}<label>Para qué<input bind:value={f.seguirMotivo} maxlength="200" autocomplete="off" /></label>{/if}
        </fieldset>
        <h3>Etiquetas y notas</h3>
        <div class="grupo">
          <label>
            Etiquetas
            <input
              bind:value={etiqueta}
              maxlength="30"
              autocomplete="off"
              placeholder="Escribe una y pulsa Enter"
              onkeydown={(e) => {
                if (e.key !== "Enter" || !etiqueta.trim()) return;
                e.preventDefault();
                sumar();
              }}
            />
          </label>
          {#if f.etiquetas.length}
            <ul aria-label="Etiquetas del cliente">
              {#each f.etiquetas as t (t)}
                <li>
                  {t}<button type="button" aria-label="Quitar la etiqueta {t}" onclick={() => f && (f.etiquetas = f.etiquetas.filter((x) => x !== t))}>×</button>
                </li>
              {/each}
            </ul>
          {/if}
        </div>
        <label>Notas<textarea rows="4" maxlength="5000" bind:value={f.notas}></textarea></label>
        <div class="grupo aparte">
          <label class="mio"><input type="checkbox" checked={c.dePrueba} disabled={guardando} onchange={(e) => dePrueba(e.currentTarget.checked)} />Es mi chat de prueba</label>
          {#if c.ignorado}
            <p class="nota">Está en tu lista de ignorados: {IGNORADOS.find((x) => x[0] === c.ignorado)?.[1].toLowerCase()}.</p>
            <div class="dias"><button type="button" disabled={guardando} onclick={() => ignorar(null)}>Dejar de ignorarlo</button></div>
          {:else if ignorando}
            <p class="nota" role="alert">Sus mensajes se seguirán guardando en «Ignorados», pero no contará ni avisará, y Órbita no le escribirá. No se le bloquea en WhatsApp. ¿Por qué lo ignoras?</p>
            <div class="dias">
              {#each IGNORADOS as [m, t] (m)}<button type="button" disabled={guardando} onclick={() => ignorar(m)}>{t}</button>{/each}
              <button type="button" onclick={() => (ignorando = false)}>Cancelar</button>
            </div>
          {:else}
            <div class="dias"><button type="button" onclick={() => (ignorando = true)}>Ignorar a este cliente</button></div>
          {/if}
        </div>
      </div>
    {:else if !error}
      <p role="status">Cargando…</p>
    {/if}

    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <footer>
      {#if duda}
        <p role="alert">Tienes cambios sin guardar.</p>
        <button type="button" class="boton suave" onclick={() => dialogo.close()}>Descartar</button>
      {:else}
        {#if error}<button type="button" class="boton suave" onclick={cargar}>Volver a cargar</button>{/if}
        <button type="button" class="boton suave" onclick={cerrar}>Cerrar</button>
      {/if}
      <button class="boton" disabled={!f || guardando}>Guardar</button>
    </footer>
  </form>
</dialog>

<style>
  .mio {
    display: flex;
    align-items: center;
    gap: var(--e-2);
    min-height: 44px;
  }
  /* Entra desde el borde: la conversación sigue a la vista. */
  dialog {
    width: min(430px, 100vw);
    max-width: none;
    height: 100dvh;
    max-height: none;
    margin: 0 0 0 auto;
    padding: 0;
    border: 0;
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow:
      -1px 0 0 var(--borde),
      0 0 90px -20px var(--canal);
    translate: 60px 0;
    opacity: 0;
    transition:
      opacity 0.2s,
      translate 180ms var(--curva),
      display 0.2s allow-discrete,
      overlay 0.2s allow-discrete;
  }
  dialog[open] {
    translate: 0;
    opacity: 1;
  }
  @starting-style {
    dialog[open] {
      translate: 60px 0;
      opacity: 0;
    }
  }
  form {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  h2 {
    padding: var(--e-5) var(--e-5) var(--e-4);
    font: 600 18px/1.25 var(--fuente);
    letter-spacing: -0.01em;
    overflow-wrap: anywhere;
  }
  .campos {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    display: grid;
    align-content: start;
    gap: var(--e-4);
    padding: var(--e-1) var(--e-5) var(--e-5);
    scrollbar-width: thin;
  }
  h3 {
    margin-top: var(--e-2);
    padding-bottom: var(--e-2);
    border-bottom: 1px solid var(--borde);
    font: 600 15px/1.3 var(--fuente);
  }
  h3:first-child {
    margin-top: 0;
  }
  .aparte {
    margin-top: var(--e-2);
    padding-top: var(--e-4);
    border-top: 1px solid var(--borde);
  }
  .oculto {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  form > p {
    padding: 0 var(--e-5);
  }
  label,
  legend {
    font-size: 13px;
    font-weight: 600;
    color: var(--tenue);
  }
  .campos label:not(.opcion, .marcar) {
    display: grid;
    gap: var(--e-2);
  }
  .marcar {
    display: flex;
    align-items: center;
    gap: var(--e-3);
    min-height: 40px;
    color: var(--tinta);
  }
  input:not([type="radio"], [type="checkbox"]),
  textarea {
    width: 100%;
    min-width: 0;
    min-height: 44px;
    padding: var(--e-3) var(--e-4);
    border: 0;
    border-radius: var(--radio-md);
    background: var(--sup-2);
    color: var(--tinta);
    color-scheme: inherit;
    font: inherit;
    font-size: 15px;
    font-weight: 400;
  }
  textarea {
    resize: vertical;
  }
  ::placeholder {
    color: var(--tenue);
    opacity: 1;
  }
  input:not([type="radio"], [type="checkbox"]):focus,
  textarea:focus {
    outline: 2px solid var(--canal);
    outline-offset: 0;
  }
  fieldset {
    display: flex;
    flex-wrap: wrap;
    gap: var(--e-2);
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: var(--e-2);
    padding: 0;
  }
  fieldset > label:not(.opcion),
  fieldset > .nota,
  .dias {
    width: 100%;
  }
  .opcion {
    position: relative;
    display: grid;
    place-items: center;
    min-height: 40px;
    padding: 0 var(--e-4);
    border-radius: var(--radio-lg);
    box-shadow: inset 0 0 0 1.5px var(--borde);
    color: var(--tinta);
    cursor: pointer;
  }
  .opcion input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }
  .opcion:has(:checked) {
    box-shadow: inset 0 0 0 2px var(--canal);
    background: color-mix(in srgb, var(--canal) 20%, transparent);
  }
  .opcion:has(:focus-visible) {
    outline: 2px solid var(--accion);
    outline-offset: 2px;
  }
  .dias {
    display: flex;
    flex-wrap: wrap;
    gap: var(--e-2);
  }
  .dias button {
    min-height: 36px;
    padding: 0 var(--e-3);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    font-size: 13px;
    font-weight: 600;
  }
  .nota {
    color: var(--tenue);
    font-size: 13px;
    text-wrap: pretty;
  }
  .grupo {
    display: grid;
    gap: var(--e-3);
  }
  ul {
    display: flex;
    flex-wrap: wrap;
    gap: var(--e-2);
  }
  li {
    display: flex;
    align-items: center;
    padding-left: var(--e-3);
    border-radius: var(--radio-lg);
    background: color-mix(in srgb, var(--canal) 18%, var(--sup-0));
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  li button {
    flex-shrink: 0;
    width: 32px;
    height: 32px;
    padding: 0;
    font-size: 18px;
  }
  .error {
    padding-bottom: var(--e-3);
    font-size: 13px;
    color: var(--peligro);
  }
  footer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--e-3);
    padding: var(--e-4) var(--e-5) max(14px, env(safe-area-inset-bottom));
    border-top: 1px solid var(--borde);
  }
  footer p {
    width: 100%;
    font-size: 13px;
  }
</style>
