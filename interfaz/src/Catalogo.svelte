<script lang="ts">
  import { type EstadoVehiculo, type Fuente, type Vehiculo, pedir } from "./api";
  import { dinero, fechaCorta } from "./texto";

  interface Props {
    /** Puede escribir vehículos y conectar otro catálogo. */
    decide: boolean;
    fallo: (e: unknown) => void;
    listo: () => void;
  }
  let { decide, fallo, listo }: Props = $props();

  type Todo = { vehiculos: Vehiculo[]; fuente: Fuente | null };
  type Numero = number | null | undefined;

  const ESTADOS: [EstadoVehiculo, string][] = [
    ["disponible", "Disponible"],
    ["reservado", "Reservado"],
    ["vendido", "Vendido"],
  ];

  let dialogo: HTMLDialogElement;
  let todo = $state.raw<Todo | null>(null);
  let buscado = $state("");
  let verVendidos = $state(false);
  let parte = $state<"lista" | "escribir" | "conectar">("lista");
  let error = $state("");
  let ocupado = $state(false);
  let abierto = $state<number | null>(null);
  let duda = $state<"quitar" | "desconectar" | null>(null);
  let copiado = $state<number | null>(null);

  const vacio = () => ({
    id: null as number | null,
    nombre: "",
    anio: null as Numero,
    precio: null as Numero,
    kilometraje: "",
    color: "",
    transmision: "",
    combustible: "",
    detalle: "",
    estado: "disponible" as EstadoVehiculo,
  });
  let v = $state(vacio());
  let direccion = $state("");
  let clave = $state("");

  const plano = (t: string) => t.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  const vistos = $derived.by(() => {
    const palabras = plano(buscado).split(/\s+/).filter(Boolean);
    return (todo?.vehiculos ?? []).filter((x) => {
      if (x.estado === "vendido" && !verVendidos) return false;
      const t = plano([x.nombre, x.anio, x.color, x.externo, x.transmision, x.combustible, x.rasgos].join(" "));
      return palabras.every((p) => t.includes(p));
    });
  });
  const vendidos = $derived((todo?.vehiculos ?? []).filter((x) => x.estado === "vendido").length);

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

  const cargar = () => hacer(async () => void (todo = await pedir<Todo>("vehiculos")));

  export function mostrar() {
    parte = "lista";
    duda = null;
    dialogo.showModal();
    cargar();
  }

  function ir(a: typeof parte) {
    parte = a;
    error = "";
    duda = null;
  }

  function editar(x: Vehiculo) {
    v = { ...vacio(), ...Object.fromEntries(Object.entries(x).filter(([k, d]) => k in vacio() && d !== null)) };
    ir("escribir");
  }

  function guardar(e: SubmitEvent) {
    e.preventDefault();
    hacer(async () => {
      await pedir("vehiculos", { ...v, anio: v.anio ?? null, precio: v.precio ?? null });
      todo = await pedir<Todo>("vehiculos");
      v = vacio();
      parte = "lista";
      listo();
    });
  }

  const quitar = (x: Vehiculo) =>
    hacer(async () => {
      await pedir(`vehiculos/${x.id}/quitar`, {});
      todo = { ...todo!, vehiculos: todo!.vehiculos.filter((y) => y.id !== x.id) };
      duda = null;
      listo();
    });

  /** Lo dijo en un chat y no era ese, o se cayó la venta. */
  const ofrecer = (x: Vehiculo) =>
    hacer(async () => {
      await pedir(`vehiculos/${x.id}/ofrecer`, { si: true });
      todo = await pedir<Todo>("catalogo");
      listo();
    });

  function conectar(e: SubmitEvent) {
    e.preventDefault();
    hacer(async () => {
      todo = await pedir<Todo>("catalogo/conectar", { direccion, clave });
      clave = "";
      parte = "lista";
      listo();
    });
  }

  const leer = () =>
    hacer(async () => {
      todo = await pedir<Todo>("catalogo/leer", {});
      listo();
    });

  const desconectar = () =>
    hacer(async () => {
      todo = await pedir<Todo>("catalogo/desconectar", {});
      parte = "lista";
      duda = null;
      listo();
    });

  const datos = (x: Vehiculo) =>
    [x.kilometraje && (/^\d+$/.test(x.kilometraje) ? `${Number(x.kilometraje).toLocaleString("es")} km` : x.kilometraje), x.transmision, x.combustible, x.color, x.rasgos]
      .filter(Boolean)
      .join(" · ");

  async function copiar(x: Vehiculo) {
    try {
      await navigator.clipboard.writeText([`${x.nombre}${x.anio ? ` ${x.anio}` : ""} · ${dinero(x.precio)}`, datos(x), x.detalle].filter(Boolean).join("\n"));
      copiado = x.id;
    } catch {
      error = "El navegador no dejó copiar";
    }
  }
</script>

<dialog bind:this={dialogo} aria-labelledby="titulo-catalogo" onclick={(e) => e.target === dialogo && dialogo.close()}>
  <div class="todo">
    <header>
      <h2 id="titulo-catalogo">{parte === "escribir" ? (v.id ? "Cambiar vehículo" : "Nuevo vehículo") : parte === "conectar" ? "Catálogo conectado" : "Tus vehículos"}</h2>
    </header>
    {#if error}<p class="error" role="alert">{error}</p>{/if}

    {#if parte === "lista"}
      <div class="herramientas">
        <input type="search" bind:value={buscado} placeholder="Marca, modelo, año o color" aria-label="Buscar un vehículo" maxlength="100" />
        {#if decide}
          <button class="boton" onclick={() => ((v = vacio()), ir("escribir"))}>Agregar</button>
          <button class="boton suave" onclick={() => ((direccion = todo?.fuente?.direccion ?? ""), ir("conectar"))}>
            {todo?.fuente ? "Conexión" : "Conectar catálogo"}
          </button>
        {/if}
      </div>
      {#if todo?.fuente?.motivo}
        <p class="corte" role="status"><b>El catálogo conectado tiene un problema.</b> {todo.fuente.motivo}. Lo que ves es lo último que se leyó.</p>
      {/if}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex (para desplazarse con el teclado) -->
      <div class="lista" tabindex="0" role="region" aria-label="Vehículos">
        {#if !todo}
          {#if !error}<p role="status">Cargando…</p>{:else}<button class="boton suave" onclick={cargar}>Volver a cargar</button>{/if}
        {:else if !todo.vehiculos.length}
          <p>
            {decide
              ? "Todavía no hay ninguno. Agrégalos aquí o conecta el catálogo que ya usas. Cuando un cliente nombre uno, lo verás en su conversación."
              : "Todavía no hay ninguno."}
          </p>
        {:else if !vistos.length}
          <p>{buscado ? `Ninguno coincide con «${buscado}».` : "Todos están vendidos."}</p>
        {/if}
        <ul>
          {#each vistos as x (x.id)}
            <li class={x.estado}>
              <button class="cabeza" aria-expanded={abierto === x.id} onclick={() => ((abierto = abierto === x.id ? null : x.id), (duda = null))}>
                {#if x.fotos[0]}<img src={x.fotos[0]} alt="" width="96" height="72" loading="lazy" onerror={(e) => (e.currentTarget as Element).remove()} />{/if}
                <span><b>{x.nombre} {x.anio ?? ""}</b>{datos(x)}</span>
                <span class="precio"><b>{dinero(x.precio)}</b>{#if x.estado !== "disponible"}{x.estado === "vendido" ? "Vendido" : "Reservado"}{/if}</span>
              </button>
              {#if abierto === x.id}
                <div class="dentro">
                  {#if x.fotos.length > 1 || x.tarjeta}
                    <!-- svelte-ignore a11y_no_noninteractive_tabindex (para desplazarse con el teclado) -->
                    <div class="fotos" tabindex="0" role="group" aria-label="Fotos de {x.nombre}">
                      {#if x.tarjeta}<img src={x.tarjeta} alt="Foto con precio de {x.nombre}, la primera que recibe el cliente" height="150" loading="lazy" onerror={(e) => (e.currentTarget as Element).remove()} />{/if}
                      {#each x.fotos as f, i (f)}<img src={f} alt="Foto {i + 1} de {x.nombre}" height="150" loading="lazy" onerror={(e) => (e.currentTarget as Element).remove()} />{/each}
                    </div>
                  {/if}
                  {#if x.trato}<p class="trato">{x.trato}</p>{/if}
                  {#if x.detalle}<p>{x.detalle}</p>{/if}
                  {#if x.matricula}<p>{x.matricula}</p>{/if}
                  {#if x.detalles?.length}<p>{x.detalles.map((d) => d.replace(/^otro: /, "")).join(" · ")}</p>{/if}
                  {#if x.visita === "cita" || x.visita === "no" || x.soloContado}<p>{[x.visita === "cita" && "Solo con cita", x.visita === "no" && "Todavía no se puede ver", x.soloContado && "Solo de contado"].filter(Boolean).join(" · ")}</p>{/if}
                  <div class="pie">
                    {#if x.dichoVendido}
                      <span class="nota">Dijiste en un chat que se vendió</span>
                      {#if decide}<button disabled={ocupado} onclick={() => ofrecer(x)}>Volver a ofrecerlo</button>{/if}
                    {/if}
                    {#if x.estado !== "disponible"}<span class="nota">Al cliente se le dice que {x.diceVendido ? "ya se vendió" : "está reservado"}</span>{/if}
                    {#if x.externo}<span class="nota">Se corrige en su catálogo</span>{/if}
                    {#if duda === "quitar"}
                      <span role="alert">¿Dejar de ofrecerlo?</span>
                      <button disabled={ocupado} onclick={() => quitar(x)}>Sí, quitar</button>
                      <button onclick={() => (duda = null)}>No</button>
                    {:else}
                      <button onclick={() => copiar(x)}>{copiado === x.id ? "Copiado" : "Copiar sus datos"}</button>
                      {#if decide && !x.externo}
                        <button onclick={() => editar(x)}>Cambiar</button>
                        <button onclick={() => (duda = "quitar")}>Quitar</button>
                      {/if}
                    {/if}
                  </div>
                </div>
              {/if}
            </li>
          {/each}
        </ul>
        {#if todo?.vehiculos.some((x) => x.estado === "disponible")}
          <a class="pdf" href="/api/catalogo/pdf" target="_blank" rel="noopener">Ver el catálogo en PDF que reciben tus clientes</a>
        {/if}
        {#if vendidos}
          <button class="boton suave mas" onclick={() => (verVendidos = !verVendidos)}>{verVendidos ? "Ocultar vendidos" : `Ver vendidos (${vendidos})`}</button>
        {/if}
      </div>
    {:else if parte === "escribir"}
      <form id="vehiculo" onsubmit={guardar}>
        <label class="ancho">Marca y modelo<input bind:value={v.nombre} required maxlength="120" /></label>
        <label>Año<input type="number" bind:value={v.anio} min="1900" max="2100" /></label>
        <label>Precio ($)<input type="number" bind:value={v.precio} min="1" max="1000000000" step="1" /></label>
        <label>Kilometraje<input bind:value={v.kilometraje} maxlength="40" /></label>
        <label>Color<input bind:value={v.color} maxlength="40" /></label>
        <label>Transmisión<input bind:value={v.transmision} maxlength="40" list="transmisiones" /></label>
        <label>Combustible<input bind:value={v.combustible} maxlength="40" list="combustibles" /></label>
        <label class="ancho">
          Estado
          <select bind:value={v.estado}>{#each ESTADOS as [e, t] (e)}<option value={e}>{t}</option>{/each}</select>
        </label>
        <label class="ancho">A favor, uno por línea<textarea bind:value={v.detalle} rows="4" maxlength="2000"></textarea></label>
        <datalist id="transmisiones"><option value="Manual"></option><option value="Automática"></option></datalist>
        <datalist id="combustibles"><option value="Gasolina"></option><option value="Diésel"></option><option value="Híbrido"></option><option value="Eléctrico"></option></datalist>
      </form>
    {:else}
      <div class="conexion">
        {#if todo?.fuente}
          <p>
            <b>{todo.fuente.direccion}</b><br />
            {todo.fuente.motivo ? `${todo.fuente.motivo}. ` : ""}{todo.fuente.leido ? `Última lectura: ${fechaCorta(todo.fuente.leido)}.` : ""} Se revisa cada 30 segundos mientras Órbita está encendida.
          </p>
          <div class="pie">
            {#if duda === "desconectar"}
              <span role="alert">Sus vehículos dejarán de verse aquí. ¿Desconectar?</span>
              <button class="boton suave" onclick={() => (duda = null)}>No</button>
              <button class="boton peligro" disabled={ocupado} onclick={desconectar}>Sí, desconectar</button>
            {:else}
              <button class="boton suave" onclick={() => (duda = "desconectar")}>Desconectar</button>
              <button class="boton suave" disabled={ocupado} onclick={leer}>{ocupado ? "Leyendo…" : "Leer ahora"}</button>
            {/if}
          </div>
          <h3>Cambiar la clave o la dirección</h3>
        {/if}
        <form id="conexion" onsubmit={conectar}>
          <p class="nota ancho">Órbita lee de ahí. Lo único que cambia es el estado de un vehículo: reservado, vendido o de nuevo a la venta, cuando pasa en un chat o tú se lo escribes. La clave se guarda en esta PC, fuera de la base y de las copias de seguridad.</p>
          <label class="ancho">Dirección<input type="url" bind:value={direccion} required placeholder="https://" maxlength="300" autocomplete="off" /></label>
          <label class="ancho">Clave de acceso<input type="password" bind:value={clave} required maxlength="300" autocomplete="off" /></label>
        </form>
      </div>
    {/if}
    <footer class="al-pie">
      {#if parte === "lista"}
        <button class="boton suave" onclick={() => dialogo.close()}>Cerrar</button>
      {:else}
        <button class="boton suave" onclick={() => ir("lista")}>Volver</button>
        {#if parte === "escribir"}<button class="boton" form="vehiculo" disabled={ocupado || !v.nombre.trim()}>Guardar</button>
        {:else}<button class="boton" form="conexion" disabled={ocupado || !direccion.trim() || !clave.trim()}>{ocupado ? "Comprobando…" : "Comprobar y conectar"}</button>{/if}
      {/if}
    </footer>
  </div>
</dialog>

<style>
  .trato {
    padding: var(--e-2) var(--e-3);
    border-left: 2px solid var(--aviso);
    background: color-mix(in srgb, var(--aviso) 12%, transparent);
  }
  dialog {
    width: min(760px, 100vw);
    max-width: none;
    height: min(860px, 100dvh);
    max-height: none;
    margin: auto;
    padding: 0;
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow: 0 24px 70px rgb(0 0 0 / 0.5);
  }
  .todo {
    display: flex;
    flex-direction: column;
    height: 100%;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: var(--e-4) var(--e-5) var(--e-4);
  }
  h2 {
    font: 600 18px/1.25 var(--fuente);
    letter-spacing: -0.01em;
  }
  h3 {
    margin: var(--e-5) 0 var(--e-3);
    font: 600 15px/1.4 var(--fuente);
  }
  .herramientas {
    display: flex;
    flex-wrap: wrap;
    gap: var(--e-3);
    padding: 0 var(--e-5) var(--e-4);
    border-bottom: 1px solid var(--borde);
  }
  .herramientas input {
    flex: 1 1 220px;
  }
  input,
  select,
  textarea {
    width: 100%;
    min-width: 0;
    min-height: 44px;
    padding: var(--e-3) var(--e-4);
    border: 0;
    border-radius: var(--radio-md);
    background: var(--sup-2);
    color: var(--tinta);
    font: inherit;
    font-size: 15px;
    font-weight: 400;
    resize: vertical;
  }
  input::placeholder {
    color: var(--tenue);
    opacity: 1;
  }
  option {
    background: var(--sup-1);
    color: var(--tinta);
  }
  :is(input, select, textarea):focus {
    outline: 2px solid var(--accion);
    outline-offset: 0;
  }
  .error {
    padding: 0 var(--e-5) var(--e-3);
    color: var(--peligro);
  }
  .corte {
    margin: var(--e-3) var(--e-5) 0;
    padding: var(--e-3) var(--e-4);
    border-radius: var(--radio-lg);
    background: var(--aviso);
    color: var(--sobre-aviso);
    font-size: 13px;
  }
  .lista,
  .conexion {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: var(--e-4) var(--e-5) var(--e-5);
    scrollbar-width: thin;
  }
  .lista:focus-visible {
    outline-offset: -3px;
  }
  .lista > p {
    padding: var(--e-3) 0;
    color: var(--tenue);
    text-wrap: pretty;
  }
  ul {
    display: grid;
    gap: var(--e-2);
  }
  li {
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    overflow-wrap: anywhere;
  }
  .cabeza {
    display: flex;
    align-items: center;
    gap: var(--e-4);
    width: 100%;
    min-height: 60px;
    padding: var(--e-2) var(--e-4) var(--e-2) var(--e-2);
    border-radius: var(--radio-lg);
    color: var(--tinta);
    text-align: left;
    font-size: 13px;
  }
  .cabeza:not(:has(img)) {
    padding-left: var(--e-4);
  }
  .cabeza img {
    flex-shrink: 0;
    border-radius: var(--radio-md);
    object-fit: cover;
  }
  .cabeza span {
    min-width: 0;
  }
  .cabeza b {
    display: block;
    font: 600 15px/1.35 var(--fuente);
  }
  .cabeza .precio {
    flex-shrink: 0;
    margin-left: auto;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .vendido img {
    filter: grayscale(1);
  }
  .dentro {
    display: grid;
    gap: var(--e-3);
    padding: var(--e-1) var(--e-4) var(--e-3);
  }
  .dentro p {
    white-space: pre-wrap;
  }
  .fotos {
    display: flex;
    gap: var(--e-2);
    overflow-x: auto;
    scrollbar-width: thin;
  }
  .fotos img {
    width: auto;
    border-radius: var(--radio-md);
  }
  .pie {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--e-2) var(--e-3);
    font-size: 13px;
  }
  .dentro .pie button {
    min-height: 36px;
    padding: 0 var(--e-2);
    color: var(--tinta);
    font-size: 13px;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .nota {
    color: var(--tenue);
    font-size: 13px;
    text-wrap: pretty;
  }
  .dentro .nota {
    margin-right: auto;
    font-size: 13px;
  }
  .pdf {
    display: block;
    margin-top: var(--e-4);
    padding: var(--e-3);
    color: var(--accion);
    text-align: center;
    font-size: 13px;
  }
  .mas {
    display: block;
    margin: var(--e-4) auto 0;
  }
  form {
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-content: start;
    gap: var(--e-4);
  }
  .todo > form {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: var(--e-1) var(--e-5) var(--e-5);
  }
  .ancho {
    grid-column: 1 / -1;
  }
  label {
    display: grid;
    gap: var(--e-2);
    font-size: 13px;
    font-weight: 600;
    color: var(--tenue);
  }
  @media (max-width: 719px) {
    dialog {
      height: 100dvh;
      border: 0;
      border-radius: 0;
    }
    header,
    .herramientas,
    .lista,
    .conexion,
    .todo > form {
      padding-inline: var(--e-4);
    }
    .cabeza img {
      width: 72px;
      height: 54px;
    }
  }
</style>
