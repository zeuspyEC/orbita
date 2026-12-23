<!-- La ventana de todo lo que se abre encima: título, secciones que se deslizan, contenido y las acciones al pie. En el
     teléfono ocupa toda la pantalla y se cierra abajo. -->
<script lang="ts" generics="P extends string">
  import type { Snippet } from "svelte";

  interface Props {
    titulo: string;
    partes?: readonly (readonly [P, string])[];
    parte?: P;
    ancho?: number;
    children: Snippet;
    /** Las acciones de la derecha; «Cerrar» siempre está. */
    pie?: Snippet;
    alCerrar?: () => void;
  }
  let { titulo, partes, parte = $bindable(), ancho = 780, children, pie, alCerrar }: Props = $props();
  const id = $props.id();
  let dialogo: HTMLDialogElement;
  let encabezado: HTMLElement;

  export function mostrar() {
    if (dialogo.open) return;
    dialogo.showModal();
    // Si no, el foco cae en lo primero que se desplaza y queda enmarcado. En el título, un lector de pantalla dice qué se abrió.
    if (!dialogo.querySelector("[autofocus]")) encabezado.focus({ preventScroll: true });
  }
  export function cerrar() {
    dialogo.close();
  }
</script>

<dialog bind:this={dialogo} aria-labelledby={id} style:--ancho="{ancho}px" onclose={alCerrar} onclick={(e) => e.target === dialogo && dialogo.close()}>
  <div class="todo">
    <header>
      <h2 {id} bind:this={encabezado} tabindex="-1">{titulo}</h2>
    </header>
    {#if partes}
      <div class="partes" role="group" aria-label="Secciones">
        {#each partes as [p, t] (p)}<button
            aria-pressed={parte === p}
            onclick={() => (parte = p)}
            {@attach parte === p && ((e) => e.scrollIntoView({ block: "nearest", inline: "center" }))}>{t}</button>{/each}
      </div>
    {/if}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex (para desplazarse con el teclado) -->
    <div class="cuerpo" tabindex="0" role="region" aria-label={titulo}>{@render children()}</div>
    <footer class="al-pie"><button class="boton suave" onclick={cerrar}>Cerrar</button>{@render pie?.()}</footer>
  </div>
</dialog>

<style>
  dialog {
    width: min(var(--ancho), 100vw);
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
    padding: var(--e-4) var(--e-5) var(--e-2);
  }
  h2 {
    font: 600 18px/1.3 var(--fuente);
    letter-spacing: -0.01em;
  }
  .partes {
    display: flex;
    flex-shrink: 0;
    gap: var(--e-1);
    overflow-x: auto;
    padding: 0 var(--e-5);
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
  h2:focus {
    outline: none;
  }
  .cuerpo:focus-visible {
    outline-offset: -3px;
  }
  @media (max-width: 720px) {
    dialog {
      height: 100dvh;
      border: 0;
      border-radius: 0;
    }
    header {
      padding-left: var(--e-4);
    }
    .partes {
      padding: 0 var(--e-2);
    }
    .cuerpo {
      padding: var(--e-3) var(--e-4) var(--e-5);
    }
  }
</style>
