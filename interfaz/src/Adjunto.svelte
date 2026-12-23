<script lang="ts">
  import { type Mensaje, pedir } from "./api";
  import Icono from "./Icono.svelte";
  import { tipoVisible } from "./texto";

  let { m, alCargar, fallo }: { m: Mensaje; alCargar: () => void; fallo: (e: unknown) => void } = $props();

  const a = $derived(m.archivo!);
  const ruta = $derived(`/api/mensajes/${m.id}/archivo`);
  const que = $derived(a.nombre ?? tipoVisible(m.tipo) ?? "Archivo");
  const peso = $derived(
    !a.bytes
      ? ""
      : a.bytes < 1048576
        ? ` · ${Math.max(1, Math.round(a.bytes / 1024))} KB`
        : ` · ${(a.bytes / 1048576).toLocaleString("es", { maximumFractionDigits: 1 })} MB`,
  );
  // El sitio se reserva antes de cargar: si no, lo que se está leyendo más abajo salta.
  const lados = $derived.by(() => {
    const [w, h] = a.ancho && a.alto ? [a.ancho, a.alto] : [240, 240];
    const tope = m.tipo === "sticker" ? 140 : 320;
    return { ancho: Math.max(72, w * Math.min(tope / w, 380 / h, 1)), forma: w / Math.min(h, w * 4) };
  });
  let roto = $state(false);
  let error = $state("");
  let pedido = $state(false);

  async function descargar() {
    pedido = true;
    error = "";
    try {
      await pedir(`mensajes/${m.id}/descargar`, {});
      roto = false;
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    }
  }
  // Si volvió con un motivo, el pedido terminó: se puede repetir.
  $effect(() => {
    if (a.motivo) pedido = false;
  });
</script>

{#if a.estado === "disponible" && !roto}
  {#if m.tipo === "imagen" || m.tipo === "sticker"}
    <a class="foto" href={ruta} target="_blank" rel="noopener">
      <img class={{ sticker: m.tipo === "sticker" }} style:width="{lados.ancho}px" style:aspect-ratio={lados.forma} src={ruta} alt={m.texto ?? `${que}. Abrir en grande`} onload={alCargar} onerror={() => (roto = true)} />
    </a>
  {:else if m.tipo === "audio"}
    <div>
      <audio controls preload="metadata" src={ruta} onerror={() => (roto = true)}></audio>
      {#if a.oyendo}<span role="status">Escuchando…</span>
      {:else if a.oido && a.claro}<p class="oido">{a.oido}</p>
      {:else if a.oido}<p class="oido"><small>Puede tener errores. Parece decir:</small> {a.oido}</p>
      {:else if a.oido === "" || a.sinOir}<span>{a.sinOir ?? "No se oye que hable"}</span>{/if}
    </div>
  {:else if m.tipo === "video"}
    <!-- svelte-ignore a11y_media_has_caption (lo manda el cliente: no trae subtítulos) -->
    <video style:width="{lados.ancho}px" style:aspect-ratio={lados.forma} controls preload="metadata" src={ruta} onloadedmetadata={alCargar} onerror={() => (roto = true)}></video>
  {:else if m.tipo === "ubicacion"}
    <a class="documento lugar" href={ruta} target="_blank" rel="noopener"><Icono n="lugar" lado={26} /><b>Ubicación</b><span>Ver en el mapa</span></a>
  {:else}
    <a class="documento" href={ruta} download={a.nombre ?? "archivo"}><b>{que}</b><span>Guardar{peso}</span></a>
  {/if}
{:else}
  <div>
    <em>{que}</em>
    {#if error || a.motivo}<span role="status">{error || a.motivo}</span>{/if}
    {#if !error && !a.motivo && (pedido || a.pedido)}
      <span role="status">Descargando…</span>
    {:else if a.estado !== "no_recuperable"}
      <button class="boton suave" onclick={descargar}>{a.motivo ? "Volver a pedirlo" : `Descargar${peso}`}</button>
    {/if}
  </div>
{/if}

<style>
  .foto {
    display: block;
    border-radius: var(--radio-lg);
  }
  img,
  video {
    display: block;
    max-width: 100%;
    border-radius: var(--radio-lg);
    outline: 1px solid light-dark(rgb(0 0 0 / 0.1), rgb(255 255 255 / 0.1));
    outline-offset: -1px;
  }
  img {
    object-fit: cover;
  }
  .sticker {
    outline: 0;
  }
  audio {
    width: min(300px, 62cqw);
    height: 44px;
  }
  .oido {
    max-width: 34rem;
    font-size: 15px;
    white-space: normal;
  }
  .oido small {
    display: block;
    font-size: 12px;
  }
  .documento,
  div {
    display: grid;
    gap: var(--e-2);
    justify-items: start;
    overflow-wrap: anywhere;
  }
  .documento {
    color: inherit;
  }
  .lugar {
    grid-template-columns: auto 1fr;
    column-gap: var(--e-3);
    row-gap: 0;
    align-items: center;
    min-height: 44px;
  }
  .lugar :global(svg) {
    grid-row: 1 / 3;
  }
  span {
    font-size: 13px;
  }
  .boton {
    min-height: 40px;
    padding: 0 var(--e-4);
    font-size: 13px;
  }
</style>
