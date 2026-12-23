<!-- Los días que no son como los demás. Ese día Órbita no agenda a nadie, y a quien ya tenía visita le avisa y le propone otro. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { type DiaEspecial, type Dias, pedir } from "./api";

  let { fallo }: { fallo: (e: unknown) => void } = $props();

  const DIA = 86_400_000;
  let x = $state.raw<Dias | null>(null);
  let abierto = $state(false);
  let ocupado = $state(false);
  let error = $state("");
  let f = $state({ fecha: "", atiende: false, desde: "", hasta: "", motivo: "" });

  async function hacer(pide: () => Promise<Dias>) {
    ocupado = true;
    error = "";
    try {
      x = await pide();
      abierto = false;
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    } finally {
      ocupado = false;
    }
  }
  onMount(() => void hacer(() => pedir<Dias>("dias")));

  const hora = (m: number) => `${String(Math.floor(m / 60) % 24).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
  const minutos = (t: string) => Number(t.slice(0, 2)) * 60 + Number(t.slice(3, 5));
  const fecha = (dia: number) => new Date(dia * DIA).toISOString().slice(0, 10);
  // Los días se cuentan donde está el negocio: aquí solo se escriben.
  const larga = new Intl.DateTimeFormat("es", { weekday: "long", day: "numeric", month: "long", timeZone: "UTC" });
  const cual = (dia: number) => (dia === x?.hoy ? "Hoy" : dia === x!.hoy + 1 ? "Mañana" : larga.format(new Date(dia * DIA)));
  const como = (d: DiaEspecial) => (!d.atiende ? "No atiendes" : d.desde === null && d.hasta === null ? "Sí atiendes" : `Atiendes de ${hora(d.desde ?? x!.abre)} a ${hora(d.hasta ?? x!.cierra)}`);

  function abrir(dia: number) {
    const d = x!.dias.find((z) => z.dia === dia);
    f = { fecha: fecha(dia), atiende: d?.atiende ?? false, desde: hora(d?.desde ?? x!.abre), hasta: hora(d?.hasta ?? x!.cierra), motivo: d?.motivo ?? "" };
    abierto = true;
  }
  const guardar = (e: SubmitEvent) => {
    e.preventDefault();
    const otra = (t: string, siempre: number) => (f.atiende && minutos(t) !== siempre ? minutos(t) : null);
    hacer(() =>
      pedir<Dias>("dias", { dia: Date.parse(f.fecha) / DIA, atiende: f.atiende, desde: otra(f.desde, x!.abre), hasta: otra(f.hasta, x!.cierra), motivo: f.atiende ? null : f.motivo.trim() || null }),
    );
  };
</script>

{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if x}
  <section aria-label="Días distintos">
    {#each x.dias as d (d.dia)}
      <div class={["dia", { cerrado: !d.atiende }]}>
        <button class="que" onclick={() => abrir(d.dia)}><b>{cual(d.dia)}</b><span>{como(d)}{d.motivo ? ` · ${d.motivo}` : ""}</span></button>
        <button class="boton terciario chico" disabled={ocupado} aria-label="Quitar {cual(d.dia)}" onclick={() => hacer(() => pedir<Dias>(`dias/${d.dia}/quitar`, {}))}>Quitar</button>
      </div>
    {/each}
    {#if abierto}
      <form onsubmit={guardar}>
        <label>Día<input type="date" required min={fecha(x.hoy)} max={fecha(x.hoy + 365)} bind:value={f.fecha} /></label>
        <div class="modo" role="group" aria-label="Ese día">
          <button type="button" aria-pressed={!f.atiende} onclick={() => (f.atiende = false)}>No atiendo</button>
          <button type="button" aria-pressed={f.atiende} onclick={() => (f.atiende = true)}>Atiendo de</button>
        </div>
        {#if f.atiende}
          <label>Abre<input type="time" required bind:value={f.desde} /></label>
          <label>Cierra<input type="time" required bind:value={f.hasta} /></label>
        {:else}
          <label class="ancho">Por qué, como se lo dirías a un cliente<input maxlength="200" bind:value={f.motivo} placeholder="Tenemos un programa en el patio" /></label>
          <p class="nota ancho">Ese día no agenda a nadie. A quien ya tenía visita le avisa y le propone otro día.</p>
        {/if}
        <div class="pie ancho">
          <button type="button" class="boton terciario" onclick={() => (abierto = false)}>Cancelar</button>
          <button class="boton" disabled={ocupado}>Guardar</button>
        </div>
      </form>
    {:else}
      <div class="abre">
        {#if !x.dias.some((d) => d.dia === x!.hoy)}<button class="boton suave chico" onclick={() => abrir(x!.hoy)}>Hoy no atiendo</button>{/if}
        <button class="boton terciario chico" onclick={() => abrir(x!.hoy + 1)}>Cambiar otro día</button>
      </div>
    {/if}
  </section>
{/if}

<style>
  section {
    display: grid;
    gap: var(--e-2);
    margin-bottom: var(--e-4);
  }
  .dia {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: center;
    gap: var(--e-3);
    padding: var(--e-1) var(--e-3);
    border: 1px solid var(--borde);
    border-radius: var(--radio-md);
  }
  .dia.cerrado {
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
  .que b::first-letter {
    text-transform: uppercase;
  }
  .que span,
  .nota {
    color: var(--tenue);
    font-size: 13px;
  }
  .error {
    margin-bottom: var(--e-3);
    color: var(--peligro);
    font-size: 13px;
  }
  .abre {
    display: flex;
    flex-wrap: wrap;
    gap: var(--e-2);
  }
  form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-items: end;
    gap: var(--e-3);
    padding: var(--e-4);
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-1);
  }
  label {
    display: grid;
    gap: var(--e-1);
    color: var(--tenue);
    font-size: 13px;
  }
  input {
    width: 100%;
    min-width: 0;
    min-height: 44px;
    padding: var(--e-2) var(--e-3);
    border: 0;
    border-radius: var(--radio-md);
    background: var(--sup-2);
    color: var(--tinta);
    color-scheme: inherit;
    font-size: 15px;
  }
  input:focus {
    outline: 2px solid var(--canal);
    outline-offset: 0;
  }
  .ancho {
    grid-column: 1 / -1;
  }
  .modo {
    display: flex;
    gap: var(--e-1);
  }
  .modo button {
    flex: 1;
    min-height: 44px;
    padding: 0 var(--e-3);
    border-radius: var(--radio-md);
    background: var(--sup-2);
    color: var(--tenue);
    font-size: 13px;
    font-weight: 600;
  }
  .modo button[aria-pressed="true"] {
    background: var(--accion);
    color: var(--sobre-accion);
  }
  .pie {
    display: flex;
    justify-content: flex-end;
    gap: var(--e-2);
  }
  @media (max-width: 480px) {
    form {
      grid-template-columns: 1fr;
    }
  }
</style>
