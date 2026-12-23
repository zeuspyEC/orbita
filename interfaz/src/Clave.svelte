<script lang="ts">
  import { pedir } from "./api";

  let dialogo: HTMLDialogElement;
  let actual = $state("");
  let nueva = $state("");
  let repetida = $state("");
  let error = $state("");
  let hecho = $state(false);
  let enviando = $state(false);

  export function mostrar() {
    actual = nueva = repetida = error = "";
    hecho = false;
    dialogo.showModal();
  }

  async function cambiar(e: SubmitEvent) {
    e.preventDefault();
    if (enviando) return;
    error = "";
    if (nueva !== repetida) {
      error = "Las dos contraseñas nuevas no coinciden";
      return;
    }
    enviando = true;
    try {
      await pedir("clave", { actual, nueva });
      actual = nueva = repetida = "";
      hecho = true;
    } catch (x) {
      error = (x as Error).message;
    } finally {
      enviando = false;
    }
  }
</script>

<dialog bind:this={dialogo} aria-labelledby="titulo-clave" onclick={(e) => e.target === dialogo && !enviando && dialogo.close()}>
  {#if hecho}
    <form method="dialog">
      <h2 id="titulo-clave">Contraseña cambiada</h2>
      <p>Desde ahora entras con la nueva. Las demás sesiones abiertas se cerraron.</p>
      <button class="boton">Listo</button>
    </form>
  {:else}
    <form onsubmit={cambiar}>
      <h2 id="titulo-clave">Cambiar la contraseña</h2>
      <label>
        Contraseña actual
        <input type="password" autocomplete="current-password" required maxlength="256" bind:value={actual} />
      </label>
      <label>
        Nueva
        <input type="password" autocomplete="new-password" required minlength="10" maxlength="256" aria-describedby="regla-clave" bind:value={nueva} />
      </label>
      <label>
        Repite la nueva
        <input type="password" autocomplete="new-password" required minlength="10" maxlength="256" bind:value={repetida} />
      </label>
      <p class="aviso" id="regla-clave">Al menos 10 letras o números. Si la olvidas, se cambia desde la consola de esta PC.</p>
      {#if error}<p class="error" role="alert">{error}</p>{/if}
      <div class="botones">
        <button type="button" class="boton suave" disabled={enviando} onclick={() => dialogo.close()}>Cancelar</button>
        <button class="boton" disabled={enviando}>{enviando ? "Un momento…" : "Cambiar"}</button>
      </div>
    </form>
  {/if}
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
    text-wrap: balance;
  }
  label {
    display: grid;
    gap: var(--e-2);
    font-weight: 600;
  }
  input {
    height: 46px;
    padding: 0 var(--e-4);
    border: 1.5px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    font-size: 15px;
    transition: border-color 0.2s;
  }
  input:focus {
    border-color: var(--canal);
  }
  .aviso {
    color: var(--tenue);
    text-wrap: pretty;
  }
  .error {
    color: var(--peligro);
  }
  .botones {
    display: flex;
    justify-content: flex-end;
    gap: var(--e-3);
  }
</style>
