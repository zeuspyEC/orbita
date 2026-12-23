<!-- Las frases con que Órbita lleva una conversación hacia la cita, para dejarlas con las palabras del dueño. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { type FraseEditable, pedir } from "./api";

  let { fallo }: { fallo: (e: unknown) => void } = $props();
  let frases = $state.raw<FraseEditable[]>([]);
  let abierta = $state("");
  let texto = $state("");
  let error = $state("");
  let ocupado = $state(false);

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
  onMount(() => void hacer(async () => (frases = await pedir<FraseEditable[]>("frases"))));

  const guardar = (clave: string, t: string) =>
    hacer(async () => {
      frases = await pedir<FraseEditable[]>("frases", { clave, texto: t });
      abierta = "";
    });
  function abrir(f: FraseEditable) {
    abierta = abierta === f.clave ? "" : f.clave;
    texto = f.texto;
  }
  const marcas = (t: string) => [...new Set(t.match(/\{[a-z_]+\}/g) ?? [])];
</script>

<h3>Frases para llegar a la cita</h3>
<p class="nota">Lo que dice para abrir una conversación, poner el día, recordar la visita o retomar. Varias versiones se separan con una línea de tres guiones (---): las va probando y usa más la que más contestan.</p>
{#if error}<p class="error" role="alert">{error}</p>{/if}
<ul class="reglas">
  {#each frases as f (f.clave)}
    <li>
      <button class="cabeza" aria-expanded={abierta === f.clave} onclick={() => abrir(f)}>
        <b>{f.cuando}</b>
        <span class="dice">{f.texto.split("\n---")[0]}</span>
        {#if f.propia}<small>Cambiada por ti</small>{/if}
      </button>
      {#if abierta === f.clave}
        <form
          onsubmit={(e) => {
            e.preventDefault();
            guardar(f.clave, texto);
          }}
        >
          <textarea rows="6" maxlength="1500" bind:value={texto} aria-label={f.cuando}></textarea>
          {#if marcas(f.fabrica).length}<p class="nota">Se llenan solas: {marcas(f.fabrica).join(" ")}</p>{/if}
          <div class="pie">
            {#if f.propia}<button type="button" class="boton suave" disabled={ocupado} onclick={() => guardar(f.clave, "")}>Volver a la original</button>{/if}
            <button class="boton" disabled={ocupado || !texto.trim() || texto === f.texto}>Guardar</button>
          </div>
        </form>
      {/if}
    </li>
  {/each}
</ul>

<style>
  h3 {
    margin: var(--e-6) 0 var(--e-2);
    font: 600 15px/1.3 var(--fuente);
  }
  .error {
    color: var(--peligro);
    font-size: 13px;
  }
  .dice {
    white-space: pre-line;
  }
  form {
    padding: 0 var(--e-4) var(--e-4);
  }
</style>
