<script lang="ts">
  import { onMount } from "svelte";
  import { type ListaClientes, MODOS_LISTA, pedir } from "./api";

  let { fallo }: { fallo: (e: unknown) => void } = $props();

  const RETOMAR =
    "¡Hola {nombre}! ¿Qué tal, cómo has estado? ¿Sigues buscando vehículo? Cuéntame y vemos cómo te ayudo.\n---\nBuenas {nombre}, ¿cómo te va? Me acordé de ti. ¿Seguimos buscando tu vehículo?";

  let listas = $state.raw<ListaClientes[] | null>(null);
  let nombre = $state("");
  let modo = $state<ListaClientes["modo"]>("avisar");
  let error = $state("");
  let aviso = $state("");
  let ocupado = $state(false);
  /** La que prepara un mensaje para retomar. */
  let retomando = $state<number | null>(null);
  let texto = $state(RETOMAR);
  let dias = $state(7);

  /** Las etiquetas de WhatsApp Business, como las tiene el teléfono. */
  interface Etiqueta { conexion: number; nombre: string; color: number | null; chats: number; motivo: string | null }
  let etiquetas = $state.raw<Etiqueta[]>([]);
  /** Colores de las etiquetas de WhatsApp Business, por su número. */
  const COLORES = ["#ff9485", "#64c4ff", "#ffd429", "#dfaef0", "#99b6c1", "#55ccb3", "#ff9dff", "#d3a91d", "#6d7cce", "#d7e752", "#00d0e2", "#ffc5c7", "#93ceac", "#f74848", "#00a0f2", "#83e422", "#ffaf04", "#b5ebff", "#9ba6ff", "#9368cf"];

  async function cargar() {
    try {
      const [l, e] = await Promise.all([pedir<{ listas: ListaClientes[] }>("listas"), pedir<{ etiquetas: Etiqueta[] }>("etiquetas").catch(() => ({ etiquetas: [] }))]);
      etiquetas = e.etiquetas;
      listas = l.listas;
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    }
  }
  onMount(cargar);

  async function hacer(f: () => Promise<unknown>, hecho = "") {
    if (ocupado) return;
    ocupado = true;
    error = "";
    aviso = "";
    try {
      await f();
      aviso = hecho;
      await cargar();
    } catch (e) {
      error = (e as Error).message;
    } finally {
      ocupado = false;
    }
  }
  const crear = () =>
    hacer(async () => {
      await pedir("listas", { nombre, modo });
      nombre = "";
    }, "Grupo creado. Mete clientes desde cada conversación.");
  const cambiar = (l: ListaClientes, m: ListaClientes["modo"]) => hacer(() => pedir("listas", { id: l.id, nombre: l.nombre, modo: m }));
  const borrar = (l: ListaClientes) =>
    confirm(`¿Borrar «${l.nombre}»? Sus ${l.miembros} clientes vuelven a lo general.`) && hacer(() => pedir(`listas/${l.id}/quitar`, {}), "Grupo borrado.");
  const crearEtiquetas = () =>
    hacer(async () => {
      const r = await pedir<{ pedidas: number }>("etiquetas/crear", {});
      aviso = r.pedidas
        ? `Pedidas ${r.pedidas} etiquetas: aparecen en tu WhatsApp Business en menos de un minuto, mientras esté conectado.`
        : "Ya están todas en tu WhatsApp Business.";
    }).then(() => {});
  const preparar = (l: ListaClientes) =>
    hacer(async () => {
      const r = await pedir<{ preparadas: { clientes: number }[] }>(`listas/${l.id}/retomar`, { texto, dias });
      retomando = null;
      aviso = `Listo: ${r.preparadas.reduce((n, p) => n + p.clientes, 0)} clientes en «Escribir a varios», en pausa. Revísalo y empiézalo tú.`;
    }).then(() => {});
</script>

<p class="nota">
  Cada grupo tiene su propio interruptor. Lo que elijas en una conversación manda sobre su grupo, y el grupo sobre el ajuste
  general.
</p>
{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if aviso}<p class="ok" role="status">{aviso}</p>{/if}
{#if !listas}
  <p role="status">Cargando…</p>
{:else}
  {#if !listas.length}<p class="nota">Aún no hay grupos. Crea el primero aquí abajo.</p>{/if}
  <ul class="listas">
    {#each listas as l (l.id)}
      <li>
        <div class="fila">
          <b>{l.nombre}</b>
          <span class="nota">{l.miembros} {l.miembros === 1 ? "cliente" : "clientes"}{l.dormidos ? ` · ${l.dormidos} sin escribir hace una semana o más` : ""}</span>
        </div>
        <div class="fila">
          <label>
            Órbita con ellos
            <select value={l.modo} disabled={ocupado} onchange={(e) => cambiar(l, e.currentTarget.value as ListaClientes["modo"])}>
              {#each MODOS_LISTA as [m, t] (m)}<option value={m}>{t}</option>{/each}
            </select>
          </label>
          {#if l.modo === "retomar"}
            <button class="boton suave" disabled={ocupado || !l.dormidos} onclick={() => (retomando = retomando === l.id ? null : l.id)}>Retomar dormidos</button>
          {/if}
          <button class="boton suave" disabled={ocupado} onclick={() => borrar(l)}>Borrar</button>
        </div>
        <p class="nota">{MODOS_LISTA.find((x) => x[0] === l.modo)?.[2]}</p>
        {#if retomando === l.id}
          <form
            onsubmit={(e) => {
              e.preventDefault();
              preparar(l);
            }}
          >
            <label>Quienes llevan sin escribir (días)<input type="number" min="1" max="365" required bind:value={dias} /></label>
            <label>Qué les dice<textarea bind:value={texto} rows="5" maxlength="2000" required></textarea></label>
            <p class="nota">No sale nada todavía: queda en «Escribir a varios», en pausa, para que lo revises y lo empieces tú.</p>
            <button class="boton" disabled={ocupado}>Preparar</button>
          </form>
        {/if}
      </li>
    {/each}
  </ul>
  <form
    class="nuevo"
    onsubmit={(e) => {
      e.preventDefault();
      crear();
    }}
  >
    <label>Nuevo grupo<input bind:value={nombre} required maxlength="60" placeholder="Por ejemplo: Familia, Proveedores, Para retomar" /></label>
    <label>
      Órbita con ellos
      <select bind:value={modo}>
        {#each MODOS_LISTA as [m, t] (m)}<option value={m}>{t}</option>{/each}
      </select>
    </label>
    <button class={["boton", { suave: retomando !== null }]} disabled={ocupado}>Crear</button>
  </form>
{/if}

<h3>Etiquetas de WhatsApp</h3>
<p class="nota">
  Van en las dos direcciones. Cada motivo para ignorar tiene la suya: si la pones en el chat desde tu teléfono, Órbita deja de
  escribirle; si la quitas, vuelve. Si lo ignoras aquí, la etiqueta aparece en el teléfono.
</p>
{#if etiquetas.length}
  <ul class="etiquetas">
    {#each etiquetas as t (t.conexion + t.nombre)}
      <li>
        <span class="punto" style:background={t.color === null ? "var(--tenue)" : COLORES[t.color % COLORES.length]}></span>
        <b>{t.nombre}</b>
        <span class="nota">{t.chats} {t.chats === 1 ? "chat" : "chats"}{t.motivo ? " · ignora" : ""}</span>
      </li>
    {/each}
  </ul>
{:else}
  <p class="nota">Todavía no llegan las del teléfono (se leen cada 30 segundos mientras WhatsApp está conectado).</p>
{/if}
<button class="boton suave" disabled={ocupado} onclick={crearEtiquetas}>Crear las de los motivos en WhatsApp</button>

<style>
  .etiquetas {
    list-style: none;
    padding: 0;
    margin: 0 0 0.75rem;
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem;
  }
  .etiquetas li {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
    padding: 0.25rem 0.75rem;
  }
  .punto {
    width: 0.7rem;
    height: 0.7rem;
    border-radius: 50%;
    flex: none;
  }
  .listas {
    list-style: none;
    padding: 0;
    margin: 0 0 1rem;
    display: grid;
    gap: 0.75rem;
  }
  .listas li {
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    padding: 0.75rem;
  }
  .fila {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem 1rem;
    align-items: center;
  }
  .nuevo {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem 1rem;
    align-items: end;
  }
  .ok {
    color: var(--ok);
  }
  .nota {
    color: var(--tenue);
    font-size: 13px;
    text-wrap: pretty;
  }
  .error {
    color: var(--peligro);
  }
  label {
    display: grid;
    gap: 0.25rem;
  }
</style>
