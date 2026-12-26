<!-- Lo que cada cliente necesita y Órbita no le pudo dar. Se queda hasta que alguien lo atiende: entonces se quita solo. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { type Pendiente, pedir } from "./api";
  import { fechaCorta } from "./texto";

  let { fallo, ir }: { fallo: (e: unknown) => void; ir: (conversacion: number) => void } = $props();

  let v = $state.raw<Pendiente[] | null>(null);
  let ocupado = $state(false);
  let error = $state("");

  async function cargar(ruta = "pendientes", cuerpo?: object) {
    if (ocupado) return;
    ocupado = true;
    error = "";
    try {
      v = await pedir<Pendiente[]>(ruta, cuerpo);
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    } finally {
      ocupado = false;
    }
  }
  onMount(() => {
    cargar();
    const reloj = setInterval(cargar, 30_000);
    return () => clearInterval(reloj);
  });
  const quien = (x: Pendiente) => x.cliente ?? (x.telefono ? `+${x.telefono}` : "Cliente sin nombre");
</script>

<h3>Te necesitan{v?.length ? ` (${v.length})` : ""}</h3>
{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if v && !v.length}<p class="nota">Nadie espera nada de ti.</p>{/if}
{#if v?.length}
  <p class="nota">Lo que Órbita no les pudo dar. Cada uno se queda aquí hasta que lo atiendas: al mandárselo, se quita solo.</p>
  <ul class="pendientes">
    {#each v as x (x.conversacion)}
      <li class={{ urgente: x.urgente }}>
        <button class="quien" onclick={() => ir(x.conversacion)}>
          <b>{quien(x)}</b>
          {#each x.necesita as t (t)}<span class="necesita">{t}</span>{/each}
          <span class="dijo">{fechaCorta(x.desde)} · «{x.dijo || "Una foto o un audio"}»</span>
        </button>
        <button class="boton suave chico" disabled={ocupado} onclick={() => cargar(`pendientes/${x.conversacion}/atendido`, {})} aria-label="Ya lo atendí: {quien(x)}">Ya lo atendí</button>
      </li>
    {/each}
  </ul>
{/if}

<style>
  h3 {
    margin: 0 0 var(--e-2);
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
  }
  .nota {
    margin-bottom: var(--e-3);
    color: var(--tenue);
    font-size: 13px;
    text-wrap: pretty;
  }
  .error {
    color: var(--peligro);
  }
  ul {
    display: grid;
    gap: var(--e-2);
    margin-bottom: var(--e-5);
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--e-2) var(--e-3);
    padding: var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
  }
  .urgente {
    border-color: var(--peligro);
  }
  .quien {
    display: grid;
    flex: 1 1 240px;
    gap: var(--e-1);
    min-width: 0;
    min-height: 44px;
    padding: 0;
    color: inherit;
    text-align: left;
    overflow-wrap: anywhere;
  }
  .dijo {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    color: var(--tenue);
    font-size: 13px;
  }
</style>
