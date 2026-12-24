<!-- El dinero de cada venta: quién reservó o abonó, cuánto le falta y qué espera que tú digas. Aquí solo se mira: los pagos los confirmas en tu chat. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { type Trato, pedir } from "./api";
  import { dinero, fechaCorta } from "./texto";

  let { fallo, ir }: { fallo: (e: unknown) => void; ir: (conversacion: number) => void } = $props();

  let v = $state.raw<Trato[]>([]);
  let abierto = $state<number | null>(null);
  onMount(async () => {
    try {
      v = await pedir<Trato[]>("tratos");
    } catch (e) {
      fallo(e);
    }
  });

  const plata = (centavos: number) =>
    centavos % 100 ? `$${(centavos / 100).toLocaleString("es", { minimumFractionDigits: 2, useGrouping: "always" })}` : dinero(centavos / 100);
  const pila = (t: Trato) => t.cliente.split(" ")[0];
  function cuenta(t: Trato) {
    const papeles = t.papelesIncluidos ? "papeles incluidos" : t.papelesPagados ? "papeles pagados" : t.saldo === 0 ? "faltan los papeles" : "";
    const contrato = t.contrato === "compra" ? "contrato de compra firmado" : t.saldo === 0 ? "falta el contrato de la compra total" : t.contrato === "reserva" ? "contrato de reserva firmado" : "";
    const saldo = t.saldo === null ? "falta decir en cuánto quedaron" : t.saldo === 0 ? "vehículo pagado" : `faltan ${plata(t.saldo)}`;
    return [t.precio !== null && `Precio ${dinero(t.precio)}`, t.recibido > 0 && `lleva ${plata(t.recibido)}`, saldo, papeles, contrato, t.enArreglo && "en arreglo"].filter(Boolean).join(" · ");
  }
  /** Lo que se escribe en tu chat para confirmarlo, con su nombre y su monto. */
  const ejemplo = (t: Trato) => (t.enRevision > 0 ? `${pila(t)} depositó los ${plata(t.enRevision).slice(1)}` : `${pila(t)} depositó 200`);
</script>

{#if v.length}
  <section aria-labelledby="titulo-tratos">
    <h3 id="titulo-tratos">Reservas y pagos</h3>
    <ul>
      {#each v as t (t.id)}
        <li class={{ espera: t.porVerificar > 0 }}>
          <button class="que" onclick={() => ir(t.conversacion)}>
            <b>{t.cliente} · {t.vehiculo}</b>
            <span>{t.prueba ? "Prueba tuya · " : ""}{t.dicho} · {cuenta(t)}</span>
          </button>
          <button class="enlace" aria-expanded={abierto === t.id} onclick={() => (abierto = abierto === t.id ? null : t.id)}>Historial</button>
          {#if t.porVerificar > 0}
            <p class="dilo">
              {t.enRevision > 0 ? `Mandó ${plata(t.enRevision)}.` : "Mandó un comprobante que no se pudo leer."} Si ya te llegó, escribe en tu chat «{ejemplo(t)}»; si no, «el
              comprobante de {pila(t)} no sirve».
            </p>
          {/if}
          {#if abierto === t.id}
            <ol>
              {#each t.historial as h, i (i)}
                <li>
                  <time>{fechaCorta(h.fecha)}</time>
                  <span>{[h.dicho, h.centavos !== null && plata(h.centavos), h.medio, h.quien].filter(Boolean).join(" · ")}{#if h.nota}<small>{h.nota}</small>{/if}</span>
                  {#if h.comprobante !== null}<a href="/api/mensajes/{h.comprobante}/archivo" target="_blank" rel="noopener">Comprobante</a>{/if}
                </li>
              {/each}
            </ol>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/if}

<style>
  section {
    margin-bottom: var(--e-5);
  }
  h3 {
    margin-bottom: var(--e-2);
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
  }
  ul {
    display: grid;
    gap: var(--e-2);
  }
  ul > li {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: var(--e-1) var(--e-3);
    padding: var(--e-2) var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
    background: var(--sup-0);
  }
  .espera {
    border-color: color-mix(in srgb, var(--aviso) 45%, var(--borde));
    background: color-mix(in srgb, var(--aviso) 9%, transparent);
  }
  .que {
    min-width: 0;
    min-height: 40px;
    padding: 0;
    text-align: left;
  }
  .que b,
  .que span {
    display: block;
    text-wrap: pretty;
  }
  .que span,
  small,
  time {
    color: var(--tenue);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }
  .enlace {
    min-height: 40px;
  }
  .dilo,
  ol {
    grid-column: 1 / -1;
    font-size: 13px;
    text-wrap: pretty;
  }
  .dilo {
    padding-bottom: var(--e-1);
  }
  ol {
    display: grid;
    gap: var(--e-2);
    padding-top: var(--e-2);
    border-top: 1px solid var(--borde);
  }
  ol li {
    display: grid;
    grid-template-columns: 64px 1fr auto;
    align-items: baseline;
    gap: var(--e-3);
  }
  small {
    display: block;
    overflow-wrap: anywhere;
  }
  a {
    padding: var(--e-2) 0;
  }
</style>
