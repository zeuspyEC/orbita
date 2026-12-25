<!-- Quién es el cliente que tengo al frente: qué quiere, cuánto tiene, qué tantas ganas y qué sigue. Se lee de un vistazo. -->
<script lang="ts">
  import { type Conversacion, type QuienEs, SinSesion, pedir } from "./api";
  import { dinero, horaDe, visitaDe } from "./texto";

  let { conversacion: c, fallo }: { conversacion: Conversacion; fallo: (e: unknown) => void } = $props();
  let q = $state.raw<QuienEs | null>(null);
  let falla = $state(false);

  async function cargar(id: number) {
    try {
      const x = await pedir<QuienEs>(`conversaciones/${id}/cliente`);
      if (id === c.id) [q, falla] = [x, false];
    } catch (e) {
      falla = true;
      if (e instanceof SinSesion) fallo(e);
    }
  }
  let de = 0;
  $effect(() => {
    // Con cada mensaje nuevo puede cambiar lo que se sabe de él.
    void c.fecha;
    if (de !== c.id) [de, q] = [c.id, null];
    cargar(c.id);
  });

  async function yaNo(id: number) {
    try {
      await pedir(`pedidos/${id}/quitar`, {});
      cargar(c.id);
    } catch (e) {
      fallo(e);
    }
  }
  const rato = (s: number) => (s < 90 ? "enseguida" : s < 3600 ? `en ${Math.round(s / 60)} min` : `en ${Math.round(s / 3600)} h`);
  const fecha = new Intl.DateTimeFormat("es", { weekday: "short", day: "numeric", month: "short" });
  const hace = (f: number) => {
    const m = Math.round((Date.now() - f) / 60_000);
    return m < 1 ? "ahora" : m < 60 ? `hace ${m} min` : m < 1440 ? `hace ${Math.round(m / 60)} h` : `hace ${Math.round(m / 1440)} días`;
  };
  const cuanto = $derived(!q?.dinero ? "" : q.dinero.min && q.dinero.max ? `${dinero(q.dinero.min)} a ${dinero(q.dinero.max)}` : q.dinero.max ? `hasta ${dinero(q.dinero.max)}` : q.dinero.min ? `desde ${dinero(q.dinero.min)}` : "");
</script>

{#if q}
  <div class="cliente">
    <div class="quien">
      <h3>{q.nombre ?? q.perfil ?? "Sin nombre todavía"}</h3>
      {#if q.nombre && q.perfil && q.nombre !== q.perfil}<p>En su WhatsApp: {q.perfil}</p>{/if}
    </div>
    <div class="ganas" title={q.porque.join(". ")}>
      <b>{q.ganas}</b><span>{q.temple}</span>
      <i style:--parte="{q.ganas}%"></i>
      {#if q.porque.length}<ul>{#each q.porque.slice(0, 4) as p (p)}<li>{p}</li>{/each}</ul>{/if}
    </div>
    {#each q.ojo as o (o)}<p class="ojo">{o}</p>{/each}
    <dl>
      {#if q.vehiculos.length}
        <dt>Le interesa</dt>
        {#each q.vehiculos as v (v.id)}<dd class={{ no: v.estado !== "disponible" }}>{v.nombre}{v.precio ? ` · ${dinero(v.precio)}` : ""}{v.estado !== "disponible" ? " · ya no está" : ""}</dd>{/each}
      {/if}
      {#if q.pedidos.length}
        <dt>Busca y no hay</dt>
        {#each q.pedidos as p (p.id)}<dd class="pedido">{p.busca}<button onclick={() => yaNo(p.id)} aria-label="Ya no busca {p.busca}" title="Ya no lo busca">×</button></dd>{/each}
      {/if}
      {#if cuanto || q.ofrecio}
        <dt>Dinero</dt>
        <dd>{[cuanto && `Tiene ${cuanto}`, q.ofrecio && `ofreció ${dinero(q.ofrecio)}`].filter(Boolean).join(", ")}</dd>
      {/if}
      {#if q.vive}<dt>Vive en</dt><dd>{q.vive.donde}{q.vive.lejos && q.vive.tarda ? ` · en bus ${q.vive.tarda}` : ''}</dd>{/if}
      {#if q.daCambio}<dt>Parte de pago</dt><dd>Ofrece el suyo</dd>{/if}
      {#if c.cita}<dt>Visita</dt><dd>{visitaDe(c.cita)}</dd>{/if}
      <dt>Cómo responde</dt>
      <dd>{[q.tarda !== null && `Contesta ${rato(q.tarda)}`, q.ultimo && `escribió ${hace(q.ultimo)}`].filter(Boolean).join(", ") || "Todavía no ha escrito"}</dd>
      <dt>Lo que sigue</dt>
      <dd>{q.sigue ? `${q.sigue.para < Date.now() ? "Ahora" : `${fecha.format(q.sigue.para)}, ${horaDe(q.sigue.para)}`}: ${q.sigue.por.charAt(0).toLowerCase()}${q.sigue.por.slice(1)}` : (q.detenido ?? "Nada pendiente")}</dd>
    </dl>
  </div>
{:else if !falla}
  <div class="cliente" aria-hidden="true"><i class="hueco"></i><i class="hueco corto"></i><i class="hueco"></i></div>
{/if}

<style>
  .cliente {
    display: grid;
    align-content: start;
    gap: var(--e-4);
    padding: var(--e-4);
    overflow-y: auto;
    font-size: 14px;
  }
  h3 {
    font: 600 17px/1.3 var(--fuente);
    letter-spacing: -0.01em;
    text-wrap: balance;
  }
  .quien p {
    margin-top: 2px;
    font-size: 13px;
    color: var(--tenue);
    overflow-wrap: anywhere;
  }
  .ganas {
    display: grid;
    grid-template-columns: auto 1fr;
    align-items: baseline;
    column-gap: var(--e-2);
  }
  .ganas b {
    font: 600 30px/1 var(--fuente);
    font-variant-numeric: tabular-nums;
  }
  .ganas i {
    grid-column: 1 / -1;
    height: 4px;
    margin: var(--e-2) 0;
    border-radius: 2px;
    background: linear-gradient(90deg, var(--ganas) var(--parte), var(--borde) var(--parte));
  }
  .ganas ul {
    grid-column: 1 / -1;
    display: grid;
    gap: 2px;
    padding: 0;
    list-style: none;
    font-size: 13px;
    color: var(--tenue);
  }
  .ojo {
    padding: var(--e-2) var(--e-3);
    border-radius: var(--radio-md);
    background: color-mix(in srgb, var(--aviso) 16%, transparent);
    text-wrap: pretty;
  }
  dl {
    display: grid;
    gap: 2px;
  }
  dt {
    margin-top: var(--e-3);
    font-size: 12px;
    color: var(--tenue);
  }
  dd {
    margin: 0;
    line-height: 1.4;
    text-wrap: pretty;
    font-variant-numeric: tabular-nums;
  }
  .no {
    color: var(--tenue);
  }
  .pedido {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .pedido button {
    width: 32px;
    height: 32px;
    border-radius: 50%;
    font-size: 18px;
    color: var(--tenue);
  }
  .pedido button:hover {
    background: var(--sup-2);
    color: var(--tinta);
  }
  .hueco {
    height: 18px;
    border-radius: var(--radio-sm);
    background: var(--sup-2);
  }
  .corto {
    width: 60%;
  }
</style>
