<!-- Qué aprende Órbita sola, qué necesita que le contesten y cómo le fue. -->
<script lang="ts">
  import { type Cerebro, type DiaMedido, pedir } from "./api";
  import { horaDe } from "./texto";

  let { fallo, abrir }: { fallo: (e: unknown) => void; abrir: (conversacion: number) => void } = $props();
  let x = $state.raw<Cerebro | null>(null);
  let pedidos = $state.raw<{ que: string; cuantos: number; quienes: { conversacion: number; busca: string }[] }[]>([]);
  let error = $state("");
  let ocupado = $state(false);
  let respuestas = $state<Record<number, string>>({});

  async function hacer(f: () => Promise<unknown>) {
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
  const cargar = () => hacer(async () => void ([x, pedidos] = await Promise.all([pedir<Cerebro>("cerebro"), pedir<typeof pedidos>("pedidos")])));
  $effect(() => void cargar());

  const contestar = (e: SubmitEvent, id: number) => {
    e.preventDefault();
    const respuesta = (respuestas[id] ?? "").trim();
    if (!respuesta) return;
    hacer(async () => {
      await pedir(`cerebro/preguntas/${id}`, { respuesta });
      delete respuestas[id];
      x = await pedir<Cerebro>("cerebro");
    });
  };
  const olvidar = (id: number) =>
    hacer(async () => {
      await pedir(`cerebro/saberes/${id}/olvidar`, {});
      x = await pedir<Cerebro>("cerebro");
    });

  const CLASES: Record<string, string> = {
    no_entendio: "No entendió",
    no_contesto_eso: "Tenía qué decir y calló",
    insiste: "Se lo volvieron a preguntar",
    reclama: "Reclamó",
    demora: "Tardó",
    corregida: "La completaste tú",
    muchos: "Muchos mensajes",
  };
  const dia = new Intl.DateTimeFormat("es", { weekday: "short", day: "numeric" });
  const de100 = (a: number, b: number) => (b ? Math.round((100 * a) / b) : 0);
  const segundos = (s: number | null) => (s === null ? "—" : s < 90 ? `${s} s` : `${Math.round(s / 60)} min`);
  const renglon = (d: DiaMedido) => [d.clientes, `${de100(d.orbita.respuestas, d.piden)} %`, segundos(d.orbita.espera), `${de100(d.orbita.siguieron, d.orbita.respuestas)} %`, d.no_entendio, d.sin_respuesta, d.citas, d.vinieron];
</script>

{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if x}
  {#if x.preguntas.length}
    <h3>Necesita que le contestes</h3>
    <p class="nota">Lo que escribas se lo dice al cliente y lo recuerda para la próxima vez.</p>
    <ul>
      {#each x.preguntas as p (p.id)}
        <li>
          <button class="quien" onclick={() => abrir(p.conversacion)}><b>{p.cliente ?? "Un cliente"}</b>{p.vehiculo ? ` · ${p.vehiculo}` : ""}</button>
          <p>{p.texto}</p>
          <form onsubmit={(e) => contestar(e, p.id)}>
            <input bind:value={respuestas[p.id]} maxlength="300" aria-label="Respuesta" placeholder="Por ejemplo: no, es de uso particular" />
            <button class="boton chico" disabled={ocupado || !(respuestas[p.id] ?? "").trim()}>Contestar</button>
          </form>
        </li>
      {/each}
    </ul>
  {/if}

  {#each x.notas as n (n)}<p class="ojo">{n}</p>{/each}

  <h3>Cómo le va</h3>
  <div class="tabla">
    <table>
      <thead><tr><th scope="col">Día</th><th scope="col">Clientes</th><th scope="col">Contestó sola</th><th scope="col">Tarda</th><th scope="col">Siguieron</th><th scope="col">No entendió</th><th scope="col">Sin respuesta</th><th scope="col">Visitas</th><th scope="col">Vinieron</th></tr></thead>
      <tbody>
        <tr class="hoy"><th scope="row">Hoy</th>{#each renglon(x.hoy) as v, i (i)}<td>{v}</td>{/each}</tr>
        {#each x.dias as d (d.fecha)}<tr><th scope="row">{dia.format(d.fecha)}</th>{#each renglon(d.datos) as v, i (i)}<td>{v}</td>{/each}</tr>{/each}
      </tbody>
    </table>
  </div>
  <p class="nota">Conoce {x.frases} frases de tus clientes. {x.propia ? "Ya entiende con lo que aprendió de tus chats, en esta PC." : "Esta noche empieza a aprender de tus chats, en esta PC."}</p>

  {#if pedidos.length}
    <h3>Lo que te piden y no tienes</h3>
    <ul class="corta">
      {#each pedidos as p (p.que)}
        <li><b>{p.que}</b> · {p.cuantos === 1 ? "1 cliente" : `${p.cuantos} clientes`}
          <span>{#each p.quienes.slice(0, 6) as q (q.conversacion)}<button class="enlace" onclick={() => abrir(q.conversacion)}>{q.busca}</button>{/each}</span></li>
      {/each}
    </ul>
  {/if}

  {#if x.saberes.length}
    <h3>Lo que ya le enseñaste</h3>
    <ul class="corta">
      {#each x.saberes as s (s.id)}
        <li><b>{s.vehiculo ?? "Para todos"}</b> · {s.pregunta} <span>{s.respuesta} <button class="enlace" disabled={ocupado} onclick={() => olvidar(s.id)}>Olvidar</button></span></li>
      {/each}
    </ul>
  {/if}

  {#if x.recientes.length}
    <h3>Por mejorar, esta semana</h3>
    <ul class="corta">
      {#each x.recientes as f, i (i)}
        <li><button class="enlace" onclick={() => abrir(f.conversacion)}>{f.cliente ?? "Un cliente"}</button> · {CLASES[f.clase] ?? f.clase} · {horaDe(f.fecha)}<span>{f.dijo?.replaceAll("\n", " / ")}</span></li>
      {/each}
    </ul>
  {/if}
{:else if !error}
  <p class="nota" role="status">Cargando…</p>
{/if}

<style>
  h3 {
    margin: var(--e-5) 0 var(--e-2);
    font: 600 16px/1.3 var(--fuente);
  }
  ul {
    display: grid;
    gap: var(--e-3);
    padding: 0;
    list-style: none;
  }
  li {
    padding: var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
  }
  .corta {
    gap: 0;
  }
  .corta li {
    padding: var(--e-2) 0;
    border: 0;
    border-bottom: 1px solid var(--borde);
    border-radius: 0;
  }
  .corta span {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--e-3);
    color: var(--tenue);
    text-wrap: pretty;
  }
  .quien {
    text-align: left;
  }
  form {
    display: flex;
    gap: var(--e-2);
    margin-top: var(--e-2);
  }
  input {
    flex: 1;
    min-width: 0;
    min-height: 44px;
    padding: 0 var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
    background: var(--sup-0);
    color: var(--tinta);
  }
  .ojo {
    margin-top: var(--e-3);
    padding: var(--e-3);
    border-radius: var(--radio-md);
    background: color-mix(in srgb, var(--aviso) 16%, transparent);
  }
  .nota {
    margin: var(--e-2) 0;
    font-size: 14px;
    color: var(--tenue);
  }
  .tabla {
    overflow-x: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: 14px;
    font-variant-numeric: tabular-nums;
  }
  th,
  td {
    padding: var(--e-2);
    border-bottom: 1px solid var(--borde);
    text-align: right;
    white-space: nowrap;
  }
  th {
    font-weight: 500;
    color: var(--tenue);
  }
  th:first-child {
    text-align: left;
  }
  .hoy td {
    font-weight: 600;
  }
  .enlace {
    min-height: 28px;
    text-align: left;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
</style>
