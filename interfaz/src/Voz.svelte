<script lang="ts">
  import { onMount } from "svelte";
  import { pedir, type Voz } from "./api";

  let { fallo }: { fallo: (e: unknown) => void } = $props();

  let v = $state.raw<Voz | null>(null);
  let error = $state("");
  const mb = (n: number) => Math.round(n / 1048576).toLocaleString("es");

  async function hacer(cuerpo?: object) {
    try {
      v = await pedir<Voz>("voz", cuerpo);
      error = "";
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    }
  }
  onMount(() => {
    hacer();
    const reloj = setInterval(() => (v?.bajando || (v?.lista && v.faltan)) && hacer(), 2000);
    return () => clearInterval(reloj);
  });
</script>

{#if v?.sePuede || error}
  <section aria-labelledby="titulo-voz">
    <h3 id="titulo-voz">Notas de voz</h3>
    {#if v?.lista}
      <p>Órbita las escucha y escribe lo que dicen. Si se entiende bien, contesta a eso; si no, te llama.</p>
      <p class="nota" role="status">{v.oidas.toLocaleString("es")} escuchadas{v.faltan ? ` · faltan ${v.faltan.toLocaleString("es")}` : ""}. El audio no sale de esta PC.</p>
    {:else if v?.bajando}
      <p role="status">Descargando: {mb(v.bytes)} de {mb(v.total)} MB</p>
      <progress max={v.total} value={v.bytes} aria-label="Descarga"></progress>
    {:else if v}
      <p>Órbita puede escucharlas en esta PC, sin mandar el audio a nadie. Se descargan {mb(v.total)} MB una sola vez. Mientras tanto, cuando llega un audio te llama a ti.</p>
      <button type="button" class="boton suave" onclick={() => hacer({})}>{v.bytes ? "Seguir la descarga" : "Descargar"}</button>
    {/if}
    {#if error || v?.error}<p class="error" role="alert">{error || v?.error}</p>{/if}
  </section>
{/if}

<style>
  section {
    display: grid;
    gap: var(--e-2);
    justify-items: start;
    margin-bottom: var(--e-4);
    padding: var(--e-4);
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
  }
  h3 {
    font: 600 15px/1.3 var(--fuente);
  }
  p {
    font-size: 13px;
    text-wrap: pretty;
  }
  .nota {
    color: var(--tenue);
  }
  progress {
    width: 100%;
  }
</style>
