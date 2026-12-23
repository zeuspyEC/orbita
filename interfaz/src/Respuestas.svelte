<script lang="ts">
  import { pedir, type Respuesta } from "./api";
  import { nombreTema } from "./texto";

  let { fallo, listo }: { fallo: (e: unknown) => void; listo: () => void } = $props();

  let dialogo: HTMLDialogElement;
  let caja = $state<HTMLTextAreaElement>();
  let todas = $state.raw<Respuesta[] | null>(null);
  let temas = $state.raw<string[]>([]);
  let id = $state<number | null>(null);
  let tema = $state("");
  let texto = $state("");
  let error = $state("");
  let ocupado = $state(false);
  /** La que se va a quitar: se pregunta antes. */
  let duda = $state<number | null>(null);

  const grupos = $derived(
    temas.map((t) => ({ t, v: (todas ?? []).filter((r) => r.tema === t) })).filter((g) => g.v.length),
  );

  async function hacer(f: () => Promise<void>) {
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

  const cargar = () =>
    hacer(async () => {
      const r = await pedir<{ respuestas: Respuesta[]; temas: string[] }>("respuestas");
      temas = r.temas;
      todas = r.respuestas;
      tema ||= temas[0] ?? "";
    });

  export function mostrar() {
    duda = null;
    dialogo.showModal();
    cargar();
  }

  function limpiar() {
    id = null;
    texto = "";
  }

  function editar(r: Respuesta) {
    ({ id, tema, texto } = r);
    caja?.focus();
  }

  function guardar(e: SubmitEvent) {
    e.preventDefault();
    hacer(async () => {
      const r = await pedir<Respuesta>("respuestas", { id, tema, texto });
      todas = id === null ? [...(todas ?? []), r] : (todas ?? []).map((x) => (x.id === r.id ? r : x));
      limpiar();
      listo();
    });
  }

  const quitar = (r: Respuesta) =>
    hacer(async () => {
      await pedir(`respuestas/${r.id}/quitar`, {});
      todas = (todas ?? []).filter((x) => x.id !== r.id);
      if (id === r.id) limpiar();
      duda = null;
      listo();
    });
</script>

<!-- Al cerrar, lo que se estaba escribiendo sigue ahí para la próxima vez. -->
<dialog bind:this={dialogo} aria-labelledby="titulo-respuestas" onclick={(e) => e.target === dialogo && dialogo.close()}>
  <div class="todo">
    <header>
      <h2 id="titulo-respuestas">Tus respuestas</h2>
    </header>
    <p class="nota">Órbita las propone cuando un cliente pregunta por ese tema. Tú las lees, las cambias y decides: nunca salen solas.</p>

    <form onsubmit={guardar}>
      <label>
        Cuando el cliente pregunta por
        <select bind:value={tema}>
          {#each temas as t (t)}<option value={t}>{nombreTema(t)}</option>{/each}
        </select>
      </label>
      <label>Respondes<textarea bind:this={caja} bind:value={texto} rows="3" maxlength="1000"></textarea></label>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="pie">
        {#if id !== null}<button type="button" class="boton suave" onclick={limpiar}>No cambiarla</button>{/if}
        <button class="boton" disabled={ocupado || !texto.trim() || !tema}>{id === null ? "Agregar" : "Guardar cambio"}</button>
      </div>
    </form>

    <!-- svelte-ignore a11y_no_noninteractive_tabindex (para desplazarse con el teclado) -->
    <div class="lista" tabindex="0" role="region" aria-label="Respuestas guardadas">
      {#if !todas}
        {#if !error}<p role="status">Cargando…</p>{:else}<button class="boton suave" onclick={cargar}>Volver a cargar</button>{/if}
      {:else if !todas.length}
        <p>Todavía no hay ninguna. Escribe la primera arriba.</p>
      {/if}
      {#each grupos as { t, v } (t)}
        <h3>{nombreTema(t)}</h3>
        <ul>
          {#each v as r (r.id)}
            <li class={{ elegida: r.id === id }}>
              <p>{r.texto}</p>
              <div class="pie">
                {#if duda === r.id}
                  <span role="alert">¿Quitarla?</span>
                  <button disabled={ocupado} onclick={() => quitar(r)}>Sí, quitar</button>
                  <button onclick={() => (duda = null)}>No</button>
                {:else}
                  <button onclick={() => editar(r)}>Cambiar</button>
                  <button onclick={() => (duda = r.id)}>Quitar</button>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
      {/each}
    </div>
    <footer class="al-pie"><button class="boton suave" onclick={() => dialogo.close()}>Cerrar</button></footer>
  </div>
</dialog>

<style>
  dialog {
    width: min(620px, 100vw);
    max-width: none;
    height: min(820px, 100dvh);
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
    padding: var(--e-4) var(--e-5) var(--e-2);
  }
  h2 {
    font: 600 18px/1.25 var(--fuente);
    letter-spacing: -0.01em;
  }
  .nota {
    padding: 0 var(--e-5) var(--e-4);
    font-size: 13px;
    color: var(--tenue);
    text-wrap: pretty;
  }
  form {
    display: grid;
    gap: var(--e-3);
    padding: 0 var(--e-5) var(--e-4);
    border-bottom: 1px solid var(--borde);
  }
  label {
    display: grid;
    gap: var(--e-2);
    font-size: 13px;
    font-weight: 600;
    color: var(--tenue);
  }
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
  select:focus,
  textarea:focus {
    outline: 2px solid var(--accion);
    outline-offset: 0;
  }
  .error {
    font-size: 13px;
    color: var(--peligro);
  }
  .pie {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--e-3);
  }
  .lista {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: var(--e-1) var(--e-5) var(--e-5);
    scrollbar-width: thin;
  }
  .lista:focus-visible {
    outline-offset: -3px;
  }
  .lista > p {
    padding-top: var(--e-4);
    color: var(--tenue);
  }
  h3 {
    margin: var(--e-5) 0 var(--e-2);
    font: 600 13px/1.4 var(--fuente);
  }
  ul {
    display: grid;
    gap: var(--e-2);
  }
  li {
    padding: var(--e-3) var(--e-4) var(--e-2);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    overflow-wrap: anywhere;
  }
  li p {
    white-space: pre-wrap;
    font-size: 15px;
  }
  .elegida {
    box-shadow: inset 0 0 0 2px var(--accion);
  }
  li .pie {
    gap: var(--e-1);
    font-size: 13px;
  }
  li button {
    min-height: 36px;
    padding: 0 var(--e-3);
    border-radius: var(--radio-md);
    color: var(--tinta);
    font-size: 13px;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  @media (max-width: 719px) {
    dialog {
      height: 100dvh;
      border: 0;
      border-radius: 0;
    }
    header,
    .nota,
    form,
    .lista {
      padding-inline: var(--e-4);
    }
  }
</style>
