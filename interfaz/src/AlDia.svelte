<!-- Los que ya esperaban respuesta: qué les diría Órbita, a quiénes sí, y salen de uno en uno. Abrir esto no envía nada. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { type Atrasado, type Conexion, pedir } from "./api";
  import { fechaCorta } from "./texto";

  let { conexiones, fallo, ir }: { conexiones: Conexion[]; fallo: (e: unknown) => void; ir: (conversacion: number) => void } = $props();

  let v = $state.raw<Atrasado[] | null>(null);
  let elegidos = $state<number[]>([]);
  let confirmando = $state(false);
  let ocupado = $state(false);
  let error = $state("");

  const pueden = $derived((v ?? []).filter((x) => !x.impide && !x.enFila));
  const fila = $derived((v ?? []).filter((x) => x.enFila));
  const tuyos = $derived((v ?? []).filter((x) => x.impide && !x.enFila));
  const van = $derived(pueden.filter((x) => elegidos.includes(x.conversacion)));
  const envia = $derived(conexiones.some((c) => c.canal === "whatsapp" && c.envia));
  const demora = $derived(Math.round((van.length - 1) * 6.5));

  async function hacer(f: () => Promise<Atrasado[]>) {
    if (ocupado) return;
    ocupado = true;
    error = "";
    try {
      v = await f();
      elegidos = elegidos.filter((id) => v!.some((x) => x.conversacion === id && !x.enFila && !x.impide));
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    } finally {
      ocupado = false;
    }
  }
  const cargar = () => hacer(() => pedir<Atrasado[]>("al-dia"));
  onMount(() => {
    cargar();
    const reloj = setInterval(() => fila.length && !confirmando && cargar(), 30_000);
    return () => clearInterval(reloj);
  });

  const empezar = () =>
    hacer(async () => {
      const r = await pedir<Atrasado[]>("al-dia", { contestar: van.map((x) => [x.conversacion, x.mensaje]) });
      elegidos = [];
      confirmando = false;
      return r;
    });
  const parar = () => hacer(() => pedir<Atrasado[]>("al-dia", { contestar: [] }));
  const quien = (x: Atrasado) => x.cliente ?? (x.telefono ? `+${x.telefono}` : "Cliente sin nombre");
</script>

{#snippet dijo(x: Atrasado)}
  <button class="quien" onclick={() => ir(x.conversacion)}><b>{quien(x)}</b><span>{fechaCorta(x.desde)} · «{x.dijo || "Una foto o un audio"}»</span></button>
{/snippet}

<p class="nota">Clientes que te escribieron y siguen sin respuesta. Mira qué les diría Órbita, elige a quiénes y salen de uno en uno, con varios minutos entre cada persona. Después sigue esa conversación. Abrir esto no envía nada.</p>
{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if !v}<p class="nota" role="status">{error ? "" : "Preparando lo que diría a cada uno…"}</p>
{:else}
  {#if fila.length}
    <div class="enfila" role="status"><span><b>Faltan {fila.length}.</b> Salen de uno en uno, en tu horario para escribir primero.</span><button class="boton suave chico" disabled={ocupado} onclick={parar}>Parar</button></div>
  {/if}
  {#if pueden.length}
    <div class="barra">
      <label class="si"><input type="checkbox" checked={van.length === pueden.length} onchange={(e) => (elegidos = e.currentTarget.checked ? pueden.map((x) => x.conversacion) : [])} />Todos ({pueden.length})</label>
      {#if confirmando}
        <span role="alert">Se le escribirá a {van.length}{van.length > 1 ? `, en unos ${demora} minutos` : ""}. ¿Empezar?</span>
        <button class="boton suave" onclick={() => (confirmando = false)}>No</button>
        <button class="boton" disabled={ocupado} onclick={empezar}>Sí, empezar</button>
      {:else}
        <button class="boton" disabled={ocupado || !van.length || !envia} onclick={() => (confirmando = true)}>Contestarles a {van.length}</button>
      {/if}
    </div>
    <ul>
      {#each pueden as x (x.conversacion)}
        <li>
          <input type="checkbox" value={x.conversacion} bind:group={elegidos} aria-label="Contestarle a {quien(x)}" />
          <div>
            {@render dijo(x)}
            {#each x.mensajes as t, i (i)}<p class="globo">{t}</p>{/each}
            <p class="nota" title={x.sigue.falla.length ? `No sabría contestar: ${x.sigue.falla.join(" · ")}` : undefined}>
              {x.adjunto ? `Con: ${x.adjunto}. ` : ""}Sabe seguir {x.sigue.sabe} de {x.sigue.de} respuestas probables{x.sigue.lista ? "" : ": mejor tú"}.
            </p>
          </div>
        </li>
      {/each}
    </ul>
  {:else if !fila.length}<p class="nota">No hay nadie a quien Órbita le pueda contestar ahora.</p>{/if}
  {#if tuyos.length}
    <h3>Estos te tocan a ti ({tuyos.length})</h3>
    <ul>
      {#each tuyos as x (x.conversacion)}<li class="tuyo"><div>{@render dijo(x)}<p class="nota">{x.quedo ?? x.impide}</p></div></li>{/each}
    </ul>
  {/if}
{/if}

<style>
  .nota {
    margin-bottom: var(--e-3);
    color: var(--tenue);
    font-size: 13px;
    text-wrap: pretty;
  }
  .error {
    color: var(--peligro);
  }
  h3 {
    margin: var(--e-5) 0 var(--e-2);
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
  }
  .barra,
  .enfila {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--e-2);
    margin-bottom: var(--e-3);
    font-size: 13px;
  }
  .enfila {
    justify-content: space-between;
    padding: var(--e-2) var(--e-3);
    border-left: 2px solid var(--ok);
    background: color-mix(in srgb, var(--ok) 12%, transparent);
  }
  .si {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--e-2);
    min-height: 40px;
    font-size: 15px;
    white-space: nowrap;
  }
  input {
    flex-shrink: 0;
    width: 20px;
    height: 20px;
  }
  ul {
    display: grid;
    gap: var(--e-2);
  }
  li {
    display: flex;
    gap: var(--e-3);
    padding: var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
  }
  li > input {
    margin: 10px 0;
  }
  li div {
    display: grid;
    flex: 1;
    justify-items: start;
    gap: var(--e-1);
    min-width: 0;
  }
  li .nota {
    margin: 0;
  }
  .quien {
    width: 100%;
    min-height: 40px;
    padding: 0;
    color: inherit;
    text-align: left;
  }
  .quien span {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    color: var(--tenue);
    font-size: 13px;
    overflow-wrap: anywhere;
  }
  .globo {
    max-width: min(62ch, 100%);
    padding: var(--e-2) var(--e-3);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
</style>
