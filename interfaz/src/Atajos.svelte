<script lang="ts">
  let { activos = $bindable() }: { activos: boolean } = $props();
  let dialogo: HTMLDialogElement;

  const LISTA: [string[], string][] = [
    [["/"], "Buscar"],
    [["J", "K"], "Conversación siguiente o anterior"],
    [["A"], "Atender o reabrir"],
    [["R"], "Resolver"],
    [["E"], "Escribir una respuesta"],
    [["F"], "Abrir la ficha del cliente"],
    [["1", "2", "3", "4", "5"], "Cambiar de bandeja"],
    [["Esc"], "Cerrar la conversación"],
    [["?"], "Ver esta ayuda"],
  ];

  export const mostrar = () => dialogo.showModal();
</script>

<dialog bind:this={dialogo} aria-labelledby="titulo-atajos" onclick={(e) => e.target === dialogo && dialogo.close()}>
  <form method="dialog">
    <h2 id="titulo-atajos">Atajos de teclado</h2>
    <dl>
      {#each LISTA as [teclas, que] (que)}
        <div>
          <dt>{#each teclas as t (t)}<kbd>{t}</kbd>{/each}</dt>
          <dd>{que}</dd>
        </div>
      {/each}
    </dl>
    <label><input type="checkbox" bind:checked={activos} />Usar atajos</label>
    <button class="boton">Listo</button>
  </form>
</dialog>

<style>
  dialog {
    width: min(430px, calc(100vw - 32px));
    padding: 0;
    border: 0;
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow:
      0 0 0 1px var(--borde),
      0 0 90px -20px var(--canal);
    opacity: 0;
    translate: 0 18px;
    transition:
      opacity 0.2s,
      translate 180ms cubic-bezier(0.2, 0.9, 0.2, 1),
      display 0.2s allow-discrete,
      overlay 0.2s allow-discrete;
  }
  dialog[open] {
    opacity: 1;
    translate: 0;
  }
  @starting-style {
    dialog[open] {
      opacity: 0;
      translate: 0 18px;
    }
  }
  form {
    display: grid;
    gap: var(--e-4);
    padding: var(--e-5);
  }
  h2 {
    font: 600 18px/1.2 var(--fuente);
    letter-spacing: -0.01em;
  }
  dl {
    display: grid;
    gap: var(--e-3);
    margin: 0;
  }
  dl div {
    display: flex;
    align-items: center;
    gap: var(--e-4);
  }
  dt {
    display: flex;
    gap: var(--e-1);
    min-width: 124px;
  }
  dd {
    margin: 0;
  }
  kbd {
    min-width: 27px;
    padding: var(--e-1) var(--e-2);
    border-radius: var(--radio-sm);
    background: var(--sup-2);
    box-shadow: inset 0 -2px 0 var(--borde);
    text-align: center;
    font: 600 13px/1.4 var(--fuente);
  }
  label {
    display: flex;
    align-items: center;
    gap: var(--e-3);
    min-height: 24px;
  }
  input {
    width: 18px;
    height: 18px;
  }
</style>
