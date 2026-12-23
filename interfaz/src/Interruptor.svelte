<script lang="ts">
  import { type Conexion, type Contadores, type Flujos, type Modo, pedir } from "./api";
  import Icono from "./Icono.svelte";

  interface Props {
    contadores: Contadores | null;
    conexiones: Conexion[];
    /** Solo el dueño lo cambia. */
    decide: boolean;
    ajustar: () => void;
    fallo: (e: unknown) => void;
    listo: () => void;
  }
  let { contadores, conexiones, decide, ajustar, fallo, listo }: Props = $props();

  const ESTADOS: Record<Modo, string> = { apagado: "Apagado", observando: "Observa", respondiendo: "Encendido" };
  let dialogo = $state<HTMLDialogElement>();
  let ocupado = $state(false);
  let error = $state("");
  const encendido = $derived(contadores?.modo === "respondiendo");
  const apagados = $derived(conexiones.filter((c) => c.canal === "whatsapp" && !c.envia));

  async function poner(modo: Modo) {
    if (ocupado) return;
    ocupado = true;
    error = "";
    try {
      const f = await pedir<Flujos>("flujos");
      // Sin saber qué contestar no hay nada que encender.
      if (modo === "respondiendo" && !f.reglas.length) {
        dialogo?.close();
        return ajustar();
      }
      if (modo === "respondiendo") for (const c of apagados) await pedir(`conexiones/${c.id}/responder`, { permitir: true });
      await pedir("flujos", { ...f.ajustes, modo, zona: -new Date().getTimezoneOffset() });
      dialogo?.close();
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    } finally {
      ocupado = false;
      listo();
    }
  }
</script>

<div class="solas">
  {#if decide}
    <button
      class={["palanca", { encendido }]}
      role="switch"
      aria-checked={encendido}
      aria-label="Respuestas automáticas"
      title="{encendido ? 'Responder encendido · Apagar' : 'Responder apagado · Encender'}{contadores?.modo === 'observando' ? ' (ahora solo observa)' : ''}"
      disabled={!contadores || ocupado}
      onclick={() => (encendido ? poner("apagado") : ((error = ""), dialogo?.showModal()))}><i></i>{contadores ? ESTADOS[contadores.modo] : "…"}</button
    >
    <button class="icono" onclick={ajustar} aria-label="Ajustar las respuestas automáticas" title="Qué contesta y cuándo"><Icono n="ajustes" /></button>
  {/if}
  {#if contadores?.ayuda}<span class="ayuda" title="{contadores.ayuda} te {contadores.ayuda === 1 ? 'necesita' : 'necesitan'}">{contadores.ayuda}<span class="oculto">{contadores.ayuda === 1 ? " te necesita" : " te necesitan"}</span></span>{/if}
</div>
{#if error && !dialogo?.open}<p class="error" role="alert">{error}</p>{/if}

{#if decide}
  <dialog bind:this={dialogo} aria-labelledby="titulo-solas">
    <h2 id="titulo-solas">¿Que Órbita conteste sola?</h2>
    <p>Desde ahora contestará por tu WhatsApp a <b>todos los que escriban</b>, con tus respuestas y tu catálogo. Cuando no sepa qué decir, o el cliente quiera venir o negociar, se calla y te avisa.</p>
    <p>También hará los seguimientos que tengas encendidos. Puedes apagarla con un cliente desde su conversación.</p>
    {#if apagados.length}<p>Además se encenderá «Responder desde Órbita» en <b>{apagados.map((c) => c.nombre).join(", ")}</b>. WhatsApp no ofrece esta conexión de manera oficial y podría limitar el número si se abusa.</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <div class="pie">
      <button class="boton suave" onclick={() => dialogo?.close()}>Ahora no</button>
      <button class="boton" disabled={ocupado} onclick={() => poner("respondiendo")}>{ocupado ? "Encendiendo…" : "Encender"}</button>
    </div>
  </dialog>
{/if}

<style>
  .solas {
    position: relative;
    display: flex;
    flex-shrink: 0;
    align-items: center;
  }
  .palanca {
    display: flex;
    align-items: center;
    gap: var(--e-2);
    min-height: 36px;
    padding: 0 var(--e-2);
    border-radius: var(--radio-md);
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
  }
  .palanca:hover {
    background: var(--sup-2);
  }
  .palanca i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    box-shadow: inset 0 0 0 2px var(--tenue);
  }
  .palanca.encendido {
    color: var(--tinta);
  }
  .palanca.encendido i {
    background: var(--ok);
    box-shadow: none;
  }
  .icono {
    width: 36px;
    height: 36px;
    color: var(--tenue);
  }
  .ayuda {
    min-width: 20px;
    padding: 0 6px;
    border-radius: var(--radio-md);
    background: var(--aviso);
    color: var(--sobre-aviso);
    font: 700 12px/20px var(--fuente);
    text-align: center;
  }
  .oculto {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .error {
    margin: 0 var(--e-4) var(--e-2);
    color: var(--peligro);
    font-size: 13px;
  }
  dialog {
    max-width: min(460px, calc(100vw - 32px));
    margin: auto;
    padding: var(--e-5);
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow: 0 24px 70px rgb(0 0 0 / 0.5);
  }
  h2 {
    margin-bottom: var(--e-3);
    font: 600 18px/1.25 var(--fuente);
    letter-spacing: -0.01em;
  }
  dialog p {
    margin: 0 0 var(--e-3);
    text-wrap: pretty;
  }
  .pie {
    display: flex;
    justify-content: flex-end;
    gap: var(--e-3);
    margin-top: var(--e-4);
  }
</style>
