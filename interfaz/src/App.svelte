<script lang="ts">
  import { type Persona, SinSesion, pedir } from "./api";
  import Entrar from "./Entrar.svelte";
  import Principal from "./Principal.svelte";
  import { olvidarBorradores } from "./Redactar.svelte";

  let persona = $state.raw<Persona | null>(null);
  let fase = $state<"cargando" | "lista" | "error">("cargando");
  let aviso = $state("");
  let estreno = $state(false);

  async function comprobar() {
    fase = "cargando";
    try {
      persona = await pedir<Persona>("yo");
      fase = "lista";
    } catch (e) {
      if (!(e instanceof SinSesion)) return void (fase = "error");
      try {
        estreno = (await pedir<{ estreno: boolean }>("estreno")).estreno;
        fase = "lista";
      } catch {
        fase = "error";
      }
    }
  }
  comprobar();

  function termino(motivo: string) {
    persona = null;
    olvidarBorradores();
    aviso = motivo;
    // Que el botón «atrás» no muestre la conversación de quien salió.
    history.replaceState(null, "");
  }
</script>

{#if fase === "error"}
  <main class="vacio">
    <p role="alert">No hay conexión con el servidor de Órbita.</p>
    <button class="boton" onclick={comprobar}>Reintentar</button>
  </main>
{:else if fase === "lista"}
  {#if persona}
    <Principal {persona} {termino} />
  {:else}
    <Entrar {aviso} {estreno} entro={() => ((aviso = ""), comprobar())} />
  {/if}
{/if}
