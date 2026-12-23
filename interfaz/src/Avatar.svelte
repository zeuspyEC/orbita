<script lang="ts">
  import { type Conversacion, esperaRespuesta } from "./api";
  import Canal from "./Canal.svelte";
  import { reloj } from "./reloj.svelte";
  import { iniciales } from "./texto";

  let { de: c, lado = 46 }: { de: Conversacion; lado?: number } = $props();

  const HORA = 3_600_000;
  const horas = $derived(esperaRespuesta(c) && c.fecha !== null ? Math.max(0, reloj.ahora - c.fecha) / HORA : null);
  /** Crece rápido al principio, que es cuando más importa, y se cierra al llegar a un día. */
  const arco = $derived(horas === null ? 0 : Math.min(100, 8 + 92 * Math.sqrt(horas / 24)));
  const espera = $derived(horas === null ? undefined : `Espera hace ${horas < 1 ? `${Math.max(1, Math.round(horas * 60))} min` : horas < 48 ? `${Math.round(horas)} h` : `${Math.round(horas / 24)} días`}`);
  const nivel = $derived(horas === null ? "" : horas < 1 ? "reciente" : horas < 24 ? "tarde" : "mucho");
</script>

<!-- Su órbita: se va cerrando con el tiempo que lleva esperando. -->
<span class={["avatar", `tono${c.id % 6}`, nivel]} style:--lado="{lado}px" title={espera} aria-hidden="true">
  {iniciales(c)}
  {#if horas !== null}
    <svg viewBox="0 0 48 48">
      <circle cx="24" cy="24" r="22" pathLength="100" stroke-dasharray="{arco} 100" />
    </svg>
  {/if}
  <i><Canal de={c.canal} lado={Math.round(lado * 0.4)} /></i>
</span>

<style>
  .avatar {
    position: relative;
    flex-shrink: 0;
    display: grid;
    place-items: center;
    width: var(--lado);
    height: var(--lado);
    border: calc(var(--lado) * 0.1) solid transparent;
    border-radius: 50%;
    background: var(--tono) padding-box;
    color: var(--letra);
    font: 600 calc(var(--lado) * 0.32) / 1 var(--fuente);
  }
  .tono0 { --tono: light-dark(#d3f5e2, color-mix(in srgb, #25f48a 15%, #000)); --letra: light-dark(#0b5130, #25f48a); }
  .tono1 { --tono: light-dark(#ffe6bd, color-mix(in srgb, #ffb03a 15%, #000)); --letra: light-dark(#694000, #ffb03a); }
  .tono2 { --tono: light-dark(#ffd9e6, color-mix(in srgb, #ff5c9f 15%, #000)); --letra: light-dark(#8a1c4d, #ff5c9f); }
  .tono3 { --tono: light-dark(#e4e6ea, color-mix(in srgb, #e6e8ee 15%, #000)); --letra: light-dark(#33363d, #e6e8ee); }
  .tono4 { --tono: light-dark(#d6e6ff, color-mix(in srgb, #5ba5ff 15%, #000)); --letra: light-dark(#174b9c, #5ba5ff); }
  .tono5 { --tono: light-dark(#cdf3f5, color-mix(in srgb, #1ff0f5 15%, #000)); --letra: light-dark(#0a5560, #1ff0f5); }
  svg {
    position: absolute;
    inset: calc(var(--lado) * -0.1);
    rotate: -90deg;
  }
  circle {
    fill: none;
    stroke: var(--arco);
    stroke-width: 3;
    stroke-linecap: round;
    transition: stroke-dasharray 180ms cubic-bezier(0.2, 0.8, 0.2, 1);
  }
  i {
    position: absolute;
    right: calc(var(--lado) * -0.13);
    bottom: calc(var(--lado) * -0.13);
    border-radius: 50%;
    box-shadow: 0 0 0 2px var(--sup-1);
  }
  i :global(svg) {
    width: calc(var(--lado) * 0.4);
    height: calc(var(--lado) * 0.4);
  }
  .reciente { --arco: var(--ok); }
  .tarde { --arco: var(--aviso); }
  .mucho { --arco: var(--peligro); }
</style>
