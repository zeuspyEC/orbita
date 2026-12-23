<script lang="ts">
  import { type Conexion, pedir, type Vinculacion } from "./api";

  let { conexiones, releer, fallo }: { conexiones: Conexion[]; releer: () => Promise<void>; fallo: (e: unknown) => void } = $props();

  const ESTADO = {
    conectada: "Conectado",
    vinculando: "Esperando al teléfono",
    desconectada: "Sin conexión",
    requiere_intervencion: "Necesita tu atención",
  };

  let dialogo: HTMLDialogElement;
  let elegida = $state<number | null>(null);
  let modo = $state<"qr" | "codigo">("qr");
  let telefono = $state("");
  let nombre = $state("");
  let v = $state.raw<Vinculacion | null>(null);
  let pedidaEn = 0;
  let sinConector = $state(false);
  let error = $state("");
  let ocupado = $state(false);
  let copiado = $state(false);

  const suya = $derived(conexiones.find((c) => c.id === elegida));
  const enCurso = $derived(v?.etapa === "pedida" || v?.etapa === "en_curso");
  const minutos = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;

  async function hacer(f: () => Promise<void>) {
    if (ocupado) return;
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

  export function mostrar(id?: number) {
    error = "";
    v = null;
    elegida = id ?? null;
    dialogo.showModal();
    hacer(releer);
  }

  const empezar = () =>
    hacer(async () => {
      await pedir(`conexiones/${elegida}/vincular`, { telefono: modo === "codigo" ? telefono : null });
      pedidaEn = Date.now();
      sinConector = copiado = false;
      v = { etapa: "pedida", qr: null, codigo: null, segundos: null, motivo: null };
    });

  const agregar = (e: SubmitEvent) => {
    e.preventDefault();
    hacer(async () => {
      const { id } = await pedir<{ id: number }>("conexiones", { nombre });
      nombre = "";
      await releer();
      elegida = id;
    });
  };

  const quitar = (id: number) =>
    hacer(async () => {
      await pedir(`conexiones/${id}/quitar`, {});
      await releer();
    });

  /** Quien se va a mitad de camino no deja un QR vivo detrás. */
  function dejar() {
    if (enCurso && elegida !== null) pedir(`conexiones/${elegida}/cancelar`, {}).catch(fallo);
    v = null;
  }

  // Los códigos duran segundos: mientras se espera, se pregunta seguido.
  $effect(() => {
    if (!enCurso || elegida === null) return;
    const id = elegida;
    let vivo = true;
    let reloj: ReturnType<typeof setTimeout>;
    const mirar = async () => {
      try {
        const n = (await pedir<{ vinculacion: Vinculacion | null }>(`conexiones/${id}/vincular`)).vinculacion;
        if (!vivo) return;
        error = "";
        if (n) v = n;
        sinConector = n?.etapa === "pedida" && Date.now() - pedidaEn > 8000;
        if (n?.etapa === "vinculada") releer();
      } catch (e) {
        if (!vivo) return;
        error = (e as Error).message;
        fallo(e);
      }
      if (vivo) reloj = setTimeout(mirar, 1000);
    };
    reloj = setTimeout(mirar, 400);
    return () => {
      vivo = false;
      clearTimeout(reloj);
    };
  });

  async function copiar(t: string) {
    try {
      await navigator.clipboard.writeText(t);
      copiado = true;
    } catch {
      error = "El navegador no dejó copiar el código";
    }
  }
</script>

<dialog
  bind:this={dialogo}
  aria-labelledby="titulo-numeros"
  onclick={(e) => e.target === dialogo && dialogo.close()}
  onclose={dejar}
  style:--canal="var(--whatsapp)"
>
  <div class="todo">
    <header>
      <h2 id="titulo-numeros">{suya ? suya.nombre : "Tus números de WhatsApp"}</h2>
    </header>

    {#if !suya}
      <ul>
        {#each conexiones.filter((c) => c.canal === "whatsapp") as c (c.id)}
          <li>
            <div>
              <b>{c.nombre}</b>
              <p class={{ bien: c.estado === "conectada" }}>{ESTADO[c.estado]}{c.motivo && c.estado !== "conectada" ? `. ${c.motivo}` : ""}</p>
            </div>
            {#if c.estado !== "conectada"}
              {#if c.sinUsar}<button class="boton suave" disabled={ocupado} onclick={() => quitar(c.id)}>Quitar</button>{/if}
              <button class="boton" onclick={() => (elegida = c.id)}>Entrar</button>
            {/if}
          </li>
        {/each}
      </ul>
      <form onsubmit={agregar}>
        <label>{conexiones.length ? "Agregar otro número" : "Ponle un nombre a tu número"}<input bind:value={nombre} maxlength="60" placeholder="Ventas, por ejemplo" autocomplete="off" /></label>
        <button class={["boton", { suave: conexiones.length }]} disabled={ocupado || !nombre.trim()}>Agregar</button>
      </form>
    {:else if v?.etapa === "vinculada"}
      <div class="centro" role="status">
        <p class="grande">Listo, ya entraste</p>
        <p>Tus conversaciones están llegando. Las más antiguas pueden tardar unos minutos: deja el teléfono encendido y con internet.</p>
        <button class="boton" onclick={() => dialogo.close()}>Ver mis conversaciones</button>
      </div>
    {:else if enCurso && v}
      <div class="centro">
        {#if sinConector}
          <p role="alert">El programa que conecta con WhatsApp está apagado en la PC. Enciéndelo y esto sigue solo.</p>
        {:else if modo === "codigo"}
          {#if v.codigo}
            <p>En tu teléfono: WhatsApp, Dispositivos vinculados, Vincular un dispositivo, <b>Vincular con el número de teléfono</b>.</p>
            <output aria-label="Código para escribir en el teléfono">{v.codigo.slice(0, 4)}-{v.codigo.slice(4)}</output>
            <button class="boton suave" onclick={() => copiar(v!.codigo!)}>{copiado ? "Copiado" : "Copiar el código"}</button>
            {#if v.segundos !== null}<p class="tenue">Sirve {minutos(v.segundos)} más</p>{/if}
          {:else}
            <p role="status">Pidiendo el código a WhatsApp…</p>
          {/if}
        {:else if v.qr}
          <p>En tu teléfono: WhatsApp, Dispositivos vinculados, <b>Vincular un dispositivo</b>, y apunta aquí.</p>
          <svg viewBox="-4 -4 {v.qr.lado + 8} {v.qr.lado + 8}" role="img" aria-label="Código QR para vincular WhatsApp" shape-rendering="crispEdges">
            <rect x="-4" y="-4" width={v.qr.lado + 8} height={v.qr.lado + 8} fill="#ffffff" /><path d={v.qr.trazo} fill="#000000" />
          </svg>
          <p class="tenue">Se renueva solo. No lo compartas: quien lo escanee entra en Órbita con su WhatsApp.</p>
        {:else}
          <p role="status">Pidiendo el QR a WhatsApp…</p>
        {/if}
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        <button class="boton suave" onclick={dejar}>Cancelar</button>
      </div>
    {:else}
      <div class="centro">
        {#if v?.motivo}<p class="error" role="alert">{v.motivo}</p>{/if}
        <fieldset>
          <legend>¿Cómo quieres entrar?</legend>
          <label class="opcion"><input type="radio" name="modo" value="qr" bind:group={modo} /><b>Con QR</b>Si ves esto en la PC y tienes el teléfono a mano</label>
          <label class="opcion"><input type="radio" name="modo" value="codigo" bind:group={modo} /><b>Con código</b>Si estás en el mismo teléfono de WhatsApp</label>
        </fieldset>
        {#if modo === "codigo"}
          <label class="campo">Número de ese WhatsApp, con el código del país
            <input type="tel" inputmode="tel" autocomplete="tel" maxlength="24" placeholder="593 99 123 4567" bind:value={telefono} /></label>
        {/if}
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        <div class="pie">
          <button class="boton suave" onclick={() => ((elegida = null), (v = null))}>Volver</button>
          <button class="boton" disabled={ocupado || (modo === "codigo" && !telefono.trim())} onclick={empezar}>
            {modo === "qr" ? "Mostrar el QR" : "Pedir el código"}
          </button>
        </div>
      </div>
    {/if}
    {#if !suya && error}<p class="error" role="alert">{error}</p>{/if}
    <footer class="al-pie"><button class="boton suave" onclick={() => dialogo.close()}>Cerrar</button></footer>
  </div>
</dialog>

<style>
  dialog {
    width: min(500px, calc(100vw - 24px));
    max-height: calc(100dvh - 24px);
    margin: auto;
    padding: 0;
    overflow-y: auto;
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow: 0 24px 70px rgb(0 0 0 / 0.5);
  }
  .todo {
    display: grid;
    gap: var(--e-4);
    padding: var(--e-5) var(--e-5) var(--e-5);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--e-3);
  }
  h2 {
    min-width: 0;
    font: 600 18px/1.25 var(--fuente);
    letter-spacing: -0.01em;
    overflow-wrap: anywhere;
  }
  ul {
    display: grid;
    gap: var(--e-2);
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--e-3);
    padding: var(--e-3) var(--e-4);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
  }
  li div {
    flex: 1 1 180px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  li p,
  .tenue {
    font-size: 13px;
    color: var(--tenue);
  }
  li p.bien {
    color: light-dark(var(--tinta), var(--canal));
  }
  form {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--e-3);
  }
  form label {
    flex: 1 1 200px;
  }
  form label,
  .campo {
    display: grid;
    gap: var(--e-2);
    font-size: 13px;
    font-weight: 600;
    text-align: left;
    color: var(--tenue);
  }
  input:not([type="radio"]) {
    width: 100%;
    min-height: 44px;
    padding: var(--e-3) var(--e-4);
    border: 0;
    border-radius: var(--radio-md);
    background: var(--sup-2);
    color: var(--tinta);
    font: inherit;
    font-size: 15px;
    font-weight: 400;
  }
  input:not([type="radio"]):focus {
    outline: 2px solid var(--canal);
  }
  ::placeholder {
    color: var(--tenue);
    opacity: 1;
  }
  .centro {
    display: grid;
    gap: var(--e-4);
    justify-items: center;
    text-align: center;
    text-wrap: pretty;
  }
  .centro > fieldset,
  .campo,
  .pie {
    width: 100%;
  }
  .grande {
    font: 600 24px/1.2 var(--fuente);
    letter-spacing: -0.01em;
  }
  svg {
    width: min(300px, 70vw);
    border-radius: var(--radio-lg);
  }
  output {
    font: 600 clamp(30px, 10vw, 44px) / 1.2 var(--fuente);
    font-variant-numeric: tabular-nums;
    user-select: all;
  }
  fieldset {
    display: grid;
    gap: var(--e-2);
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: var(--e-3);
    padding: 0;
    font-weight: 600;
  }
  .opcion {
    position: relative;
    display: grid;
    padding: var(--e-3) var(--e-4);
    border-radius: var(--radio-lg);
    box-shadow: inset 0 0 0 1.5px var(--borde);
    text-align: left;
    font-size: 13px;
    cursor: pointer;
  }
  .opcion b {
    font-size: 15px;
  }
  .opcion input {
    position: absolute;
    inset: 0;
    margin: 0;
    opacity: 0;
    cursor: pointer;
  }
  .opcion:has(:checked) {
    box-shadow: inset 0 0 0 2px var(--canal);
    background: color-mix(in srgb, var(--canal) 16%, transparent);
  }
  .opcion:has(:focus-visible) {
    outline: 2px solid var(--accion);
    outline-offset: 2px;
  }
  .pie {
    display: flex;
    justify-content: flex-end;
    gap: var(--e-3);
  }
  .error {
    font-size: 13px;
    color: var(--peligro);
  }
</style>
