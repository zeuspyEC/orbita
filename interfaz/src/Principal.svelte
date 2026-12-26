<script module lang="ts">
  declare global {
    interface Window {
      __orbita?: { abrir: (conversacion: number) => void; capturas: (leidas: Leida[]) => void };
    }
  }
</script>

<script lang="ts">
  import { onMount } from "svelte";
  import { flip } from "svelte/animate";
  import { prefersReducedMotion } from "svelte/motion";
  import { fly } from "svelte/transition";
  import { alVer } from "./alVer";
  import { type Canal, type Conexion, type Contadores, type Conversacion, type Leida, type Mensaje, IGNORADOS, NoExiste, type Persona, SinSesion, type Vista, ETAPAS, esperaRespuesta, pedir } from "./api";
  import Atajos from "./Atajos.svelte";
  import Avance from "./Avance.svelte";
  import Clave from "./Clave.svelte";
  import Avatar from "./Avatar.svelte";
  import Catalogo from "./Catalogo.svelte";
  import Chat from "./Chat.svelte";
  import Icono from "./Icono.svelte";
  import Iniciar from "./Iniciar.svelte";
  import Interruptor from "./Interruptor.svelte";
  import { Lista } from "./lista.svelte";
  import Flujos from "./Flujos.svelte";
  import Galaxia from "./Galaxia.svelte";
  import Numeros from "./Numeros.svelte";
  import Radar from "./Radar.svelte";
  import Respuestas from "./Respuestas.svelte";
  import { TEMAS, type Tema, cambiarTemaDesde, temaGuardado } from "./tema";
  import * as avisos from "./avisos.svelte";
  import { cuandoSeguir, diaYHora, fechaCorta, nombreDe, tipoVisible } from "./texto";
  import { escuchar } from "./vivo";

  let { persona, termino }: { persona: Persona; termino: (motivo: string) => void } = $props();

  const VISTAS: [Exclude<Vista, "contestadas" | "ignoradas" | "listos">, string, string][] = [
    ["atendiendo", "Atendiendo", "Nadie está siendo atendido ahora."],
    ["esperando", "Esperando", "Nadie espera tu respuesta: vas al día."],
    ["resueltas", "Resueltos", "Todavía no hay conversaciones resueltas."],
    ["grupos", "Grupos", "No hay grupos."],
    ["seguir", "Seguir", "Nadie por seguir hoy. Anota el día en la ficha del cliente."],
  ];
  /** «Esperando» separa a quién le toca escribir, y los ignorados se guardan junto a lo resuelto. */
  const PARTES: { [v in Vista]?: [Vista, string][] } = {
    esperando: [
      ["esperando", "Te toca"],
      ["contestadas", "Ya respondiste"],
      ["listos", "Con ganas"],
    ],
    resueltas: [
      ["resueltas", "Resueltos"],
      ["ignoradas", "Ignorados"],
    ],
  };
  const ESTADOS = { esperando: "Esperando", atendiendo: "Atendiendo", resuelta: "Resuelto" };

  // Lo ya visto se muestra al instante y se actualiza por detrás. Solo en memoria: al salir no queda nada.
  const esperando = new Lista<Conversacion>("conversaciones?vista=esperando", "conversaciones", fallo);
  const vistas = new Map([["vista=esperando", esperando]]);
  const chats = new Map<number, Lista<Mensaje>>();

  let vista = $state<Vista>("esperando");
  const bandeja = $derived(vista === "contestadas" || vista === "listos" ? "esperando" : vista === "ignoradas" ? "resueltas" : vista);
  let busqueda = $state("");
  let buscada = $state("");
  let contadores = $state.raw<Contadores | null>(null);
  let conectado = $state(true);
  let tema = $state<Tema>(temaGuardado());
  /** La que quedó abierta en el historial del navegador. Puede ser de una versión anterior y venir sin los datos nuevos: se pide otra vez. */
  const guardada: Partial<Conversacion> | undefined = history.state?.conversacion;
  const entera = (c: unknown): c is Conversacion => Array.isArray((c as Conversacion | null)?.interesPor);
  let elegida = $state.raw<Conversacion | null>(entera(guardada) ? guardada : null);
  let lista = $state.raw(crear());
  let chat = $state<Chat>();
  let errorBarra = $state("");
  let avisoChat = $state("");

  let senal = $state.raw<{ canal: Canal; n: number } | null>(null);
  /** En el teléfono el mapa no cabe junto a la lista: se abre al tocar la marca. */
  let mapa = $state(false);
  let conexiones = $state.raw<Conexion[]>([]);
  let sinNumeros = $state(false);
  const caidas = $derived(conexiones.filter((c) => c.estado !== "conectada"));
  let verAvisos = $state(false);
  /** La aplicación del teléfono: qué versión hay en la PC y en cuál se está viendo esto (0: en un navegador). */
  let aplicacion = $state(0);
  const INSTALADA = Number(navigator.userAgent.match(/OrbitaMovil\/(\d+)/)?.[1] ?? 0);
  /** Del más urgente al menos: se enseña uno y los demás se abren. */
  const avisosAhora = $derived.by(() => {
    type Aviso = { texto: string; detalle?: string; grave?: boolean; boton?: string; hacer?: () => void };
    const v: Aviso[] = [];
    if (errorBarra) v.push({ texto: errorBarra, grave: true });
    if (hayNueva) v.push({ texto: "Órbita se actualizó", boton: "Recargar", hacer: () => location.reload() });
    if (avisoChat) v.push({ texto: avisoChat });
    if (aplicacion > INSTALADA) {
      v.push({
        texto: INSTALADA ? "Hay una versión nueva de la aplicación" : "Instala Órbita en este teléfono",
        ...(!INSTALADA && { detalle: "Vibra cuando un cliente te necesita, según lo urgente que sea, y lee las capturas que le compartas." }),
        boton: INSTALADA ? "Actualizar" : "Instalar",
        hacer: () => (location.href = "/api/aplicacion/Orbita.apk"),
      });
    }
    if (!conectado) v.push({ texto: "Sin conexión. Reintentando…" });
    if (sinNumeros && persona.rol === "dueno") v.push({ texto: "Conecta tu primer WhatsApp", boton: "Conectar", hacer: () => numeros?.mostrar() });
    if (contadores?.pendientes)
      v.push({ texto: contadores.pendientes === 1 ? "1 cliente necesita algo de ti" : `${contadores.pendientes} clientes necesitan algo de ti`, boton: "Ponerme al día", hacer: () => avance?.mostrar("aldia") });
    if (contadores?.sinPdf && persona.rol === "dueno") v.push({ texto: "Falta el catálogo en PDF: abre AutoPublicador", detalle: "AutoPublicador arma el PDF al abrir la app en tu teléfono. Mientras tanto, a quien lo pide Órbita le pregunta qué busca." });
    for (const c of caidas) {
      const entra = c.canal === "whatsapp" && c.estado === "requiere_intervencion" && persona.rol === "dueno";
      v.push({
        texto: `${caidas.length > 1 || conexiones.length > 1 ? `${c.nombre}: ` : ""}Sin conexión: los mensajes no entran`,
        detalle: `${c.nombre}. ${c.motivo ? `${c.motivo}. ` : ""}Los mensajes nuevos no están entrando.`,
        ...(entra && { boton: "Entrar", hacer: () => numeros?.mostrar(c.id) }),
      });
    }
    return v;
  });

  function fallo(e: unknown) {
    if (e instanceof SinSesion) termino(e.message);
  }

  /** Lo mismo, para la conversación abierta: si ya no se puede ver, se cierra. */
  function falloChat(id: number, e: unknown) {
    if (e instanceof NoExiste) {
      chats.delete(id);
      // Sale también de las listas en el mismo momento que el aviso, sin esperar a que se vuelvan a pedir.
      for (const l of vistas.values()) if (l.items.some((c) => c.id === id)) l.items = l.items.filter((c) => c.id !== id);
      if (elegida?.id !== id) return;
      elegida = null;
      history.replaceState(null, "");
      avisoChat = "Esa conversación ahora la atiende otra persona.";
    } else fallo(e);
  }

  function actualizar(c: Conversacion) {
    if (elegida?.id !== c.id) return;
    elegida = c;
    history.replaceState({ conversacion: c }, "");
  }

  async function releer(id: number) {
    try {
      actualizar(await pedir<Conversacion>(`conversaciones/${id}`));
    } catch (e) {
      falloChat(id, e);
    }
  }

  function crear() {
    const que = buscada ? `buscar=${encodeURIComponent(buscada)}` : `vista=${vista}`;
    const l = vistas.get(que) ?? new Lista<Conversacion>(`conversaciones?${que}`, "conversaciones", fallo);
    if (!buscada) vistas.set(que, l);
    l.refrescar();
    return l;
  }

  function mensajesDe(id: number) {
    const l = chats.get(id) ?? new Lista<Mensaje>(`conversaciones/${id}/mensajes`, "mensajes", (e) => falloChat(id, e));
    // La recién abierta pasa al final; se olvidan las que llevan más tiempo sin abrirse.
    chats.delete(id);
    chats.set(id, l);
    if (chats.size > 40) chats.delete(chats.keys().next().value!);
    return l;
  }

  const abierta = $derived(elegida?.id);
  const mensajes = $derived(abierta === undefined ? null : mensajesDe(abierta));

  async function verConexiones() {
    try {
      conexiones = (await pedir<{ conexiones: Conexion[] }>("conexiones")).conexiones;
      sinNumeros = !conexiones.length;
    } catch (e) {
      fallo(e);
    }
  }

  function ver(v: Vista) {
    vista = v;
    mapa = false;
    busqueda = buscada = "";
    lista = crear();
  }

  /** Órbita se actualizó con la página abierta: se recarga sola si no hay nada a medias; si no, se avisa. */
  let hayNueva = $state(false);
  async function verVersion() {
    const mia = document.querySelector<HTMLScriptElement>('script[src*="/assets/index"]')?.getAttribute("src");
    if (!mia) return;
    const nueva = await fetch("/", { cache: "no-store" }).then((r) => r.text(), () => mia);
    if (!/\/assets\/index[^"]+\.js/.test(nueva) || nueva.includes(mia)) return;
    hayNueva = true;
    const aMedias = [...document.querySelectorAll<HTMLTextAreaElement>("textarea, input[type=search]")].some((e) => e.value.trim());
    if (!aMedias && !document.querySelector("dialog[open]")) location.reload();
  }

  let reloj: ReturnType<typeof setTimeout>;
  function buscar() {
    clearTimeout(reloj);
    reloj = setTimeout(() => {
      if (busqueda.trim() === buscada) return;
      buscada = busqueda.trim();
      lista = crear();
    }, 250);
  }

  async function contar() {
    try {
      contadores = await pedir<Contadores>("contadores");
      avisos.recordar(contadores.seguir, () => ver("seguir"));
    } catch (e) {
      fallo(e);
    }
  }

  function abrir(c: Conversacion) {
    // En el teléfono, «atrás» vuelve a la lista; al saltar de una a otra no se acumulan pasos.
    if (elegida) history.replaceState({ conversacion: c }, "");
    else history.pushState({ conversacion: c }, "");
    elegida = c;
    avisoChat = "";
  }

  async function abrirPorId(id: number) {
    try {
      abrir(await pedir<Conversacion>(`conversaciones/${id}`));
    } catch (e) {
      falloChat(id, e);
    }
  }

  function cambiarTema(e: MouseEvent) {
    tema = TEMAS[(TEMAS.indexOf(tema) + 1) % TEMAS.length]!;
    cambiarTemaDesde(tema, e.currentTarget as Element);
  }

  let ayuda = $state<Atajos>();
  let clave = $state<Clave>();
  let atajos = $state(localStorage.getItem("atajos") !== "no");
  $effect(() => localStorage.setItem("atajos", atajos ? "si" : "no"));
  let respuestas = $state<Respuestas>();
  let numeros = $state<Numeros>();
  let catalogo = $state<Catalogo>();
  let flujos = $state<Flujos>();
  let avance = $state<Avance>();
  let iniciar = $state<Iniciar>();
  let cajaBuscar = $state<HTMLInputElement>();

  function tecla(e: KeyboardEvent) {
    if (!atajos || e.ctrlKey || e.metaKey || e.altKey || document.querySelector("dialog[open]")) return;
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) {
      if (e.key === "Escape") e.target.blur();
      return;
    }
    const saltar = (n: number) => {
      const i = lista.items.findIndex((c) => c.id === elegida?.id);
      const c = lista.items[i < 0 ? 0 : i + n];
      if (!c) return;
      abrir(c);
      document.querySelector(`[data-id="${c.id}"]`)?.scrollIntoView({ block: "nearest" });
    };
    const k = e.key.toLowerCase();
    if (k === "/") cajaBuscar?.focus();
    else if (k === "?") ayuda?.mostrar();
    else if (k === "j") saltar(1);
    else if (k === "k") saltar(-1);
    else if (k === "a") chat?.atajo("tomar");
    else if (k === "r") chat?.atajo("resolver");
    else if (k === "e") chat?.escribir();
    else if (k === "f" && elegida?.tipo === "individual") chat?.ficha();
    else if (k === "escape" && elegida) history.back();
    else if (VISTAS[Number(k) - 1]) ver(VISTAS[Number(k) - 1]![0]);
    else return;
    e.preventDefault();
  }

  let version = $state("");
  /** Qué versión está instalada: se pregunta al abrir el menú, que casi nunca se abre. */
  async function verInstalada(e: ToggleEvent) {
    if (e.newState !== "open" || version) return;
    version = (await pedir<{ version?: string }>("salud").catch(() => null))?.version ?? "";
  }

  async function salir() {
    try {
      await pedir("salir", {});
    } catch (e) {
      if (!(e instanceof SinSesion)) {
        errorBarra = `No se pudo cerrar la sesión: ${(e as Error).message}`;
        return;
      }
    }
    termino("");
  }

  $effect(() => lista.insistir(contar));

  onMount(() => {
    contar();
    verConexiones();
    // Un conector que se cae de golpe no avisa: se pregunta cada tanto.
    const ronda = setInterval(verConexiones, 20_000);
    // Al recargar la página, la conversación abierta sale del historial del navegador y puede estar atrasada.
    if (elegida) releer(elegida.id);
    else if (typeof guardada?.id === "number") {
      history.replaceState(null, "");
      abrirPorId(guardada.id);
    }
    if (/Android/.test(navigator.userAgent)) pedir<{ version: number | null }>("aplicacion").then((r) => (aplicacion = r.version ?? 0), fallo);
    // Lo que la aplicación del teléfono le pide a la página: abrir el chat de un aviso, o seguir con unas capturas.
    window.__orbita = {
      abrir(id) {
        for (const d of document.querySelectorAll<HTMLDialogElement>("dialog[open]")) d.close();
        abrirPorId(id);
      },
      async capturas(leidas) {
        if (!conexiones.length) await verConexiones();
        iniciar?.recibir(leidas);
      },
    };
    // El primer aviso se atiende ya; los que lleguen en los 300 ms siguientes (una importación), juntos.
    let pausa: ReturnType<typeof setTimeout> | undefined;
    const cambiadas = new Set<number | null>();
    function atender() {
      contar();
      const llegadas = [...cambiadas];
      avisos.llegaron(llegadas.filter((x) => x !== null), abrir, () => ver("esperando"));
      lista.refrescar();
      if (!elegida) {
        esperando.refrescar().then(() => {
          const c = esperando.items.find((x) => llegadas.includes(x.id));
          if (c) senal = { canal: c.canal, n: (senal?.n ?? 0) + 1 };
        });
      }
      if (elegida && (cambiadas.has(elegida.id) || cambiadas.has(null))) {
        chat?.refrescar();
        releer(elegida.id);
      }
      cambiadas.clear();
      pausa = setTimeout(() => {
        pausa = undefined;
        if (cambiadas.size) atender();
      }, 300);
    }
    const apagar = escuchar({
      conectado: (si) => {
        conectado = si;
        if (si) verVersion();
      },
      sinSesion: () => termino("Tu sesión terminó"),
      conexion: () => {
        verConexiones();
        if (elegida) releer(elegida.id);
      },
      cambio: (id) => {
        if (id === null) {
          // Pudo cambiar cualquier cosa, también qué puede ver esta persona.
          for (const k of chats.keys()) if (k !== elegida?.id) chats.delete(k);
          for (const [k, l] of vistas) if (l !== lista && l !== esperando) vistas.delete(k);
          verConexiones();
        }
        cambiadas.add(id);
        if (!pausa) atender();
      },
    });
    const atras = (e: PopStateEvent) => (elegida = entera(e.state?.conversacion) ? e.state.conversacion : null);
    addEventListener("popstate", atras);
    // Al volver a la aplicación en el teléfono, la página puede llevar horas abierta.
    const volver = () => !document.hidden && verVersion();
    document.addEventListener("visibilitychange", volver);
    return () => {
      delete window.__orbita;
      apagar();
      clearTimeout(pausa);
      clearTimeout(reloj);
      clearInterval(ronda);
      removeEventListener("popstate", atras);
      document.removeEventListener("visibilitychange", volver);
    };
  });
</script>

<svelte:window onkeydown={tecla} />

<main class={["todo", { abierta: elegida, mapa }]}>
  <Galaxia destello={senal} quieta={!!elegida} />
  <!-- Siempre presente: en el teléfono, la lista se oculta al abrir una conversación. -->
  <h1 class="oculto">Órbita</h1>
  <button
    class="marca"
    title="Ver tus canales y quién espera"
    onclick={() => (elegida ? history.back() : (mapa = !mapa))}
    aria-label="órbita: ver tus canales y quién espera"
  >
    <img src="/icono.svg" alt="" width="42" height="42" /><b>órbita</b>
  </button>

  <nav aria-label="Conversaciones" style:--n={buscada ? -2 : VISTAS.findIndex((x) => x[0] === bandeja)}>
    {#each VISTAS as [v, titulo] (v)}
      <button aria-current={!buscada && bandeja === v ? "true" : undefined} onclick={() => ver(v)}>
        <Icono n={v} lado={23} />
        {titulo}
        {#key contadores?.[v]}
          <span in:fly={{ y: 10, duration: prefersReducedMotion.current ? 0 : 160 }}>
            {contadores ? contadores[v].toLocaleString("es") : "–"}
          </span>
        {/key}
      </button>
    {/each}
  </nav>

  <div class="barra">
    {#if persona.rol === "dueno"}
      <button class="icono" onclick={() => iniciar?.mostrar()} aria-label="Iniciar conversaciones" title="Iniciar conversaciones">
        <Icono n="nuevo" />
      </button>
      <button class="icono" onclick={() => avance?.mostrar()} aria-label="Citas y avance" title="Citas y avance">
        <Icono n="avance" />
      </button>
    {/if}
    <button class="icono" onclick={() => catalogo?.mostrar()} aria-label="Tus vehículos" title="Tus vehículos">
      <Icono n="catalogo" />
    </button>
    <button class="icono" popovertarget="mas-opciones" aria-label="Más opciones" title="Más opciones"><Icono n="opciones" lado={26} /></button>
    <div class="opciones" id="mas-opciones" popover role="group" aria-label="Más opciones" ontoggle={verInstalada}>
      {#if persona.rol === "dueno"}
        {@render opcion("numeros", "Tus números de WhatsApp", () => numeros?.mostrar())}
        {@render opcion("respuestas", "Tus respuestas", () => respuestas?.mostrar())}
      {/if}
      <!-- En la aplicación avisa el propio teléfono. -->
      {#if !INSTALADA}
        <button
          aria-pressed={avisos.encendidos()}
          onclick={async () => (errorBarra = await avisos.cambiar())}
          aria-label="Avisarme cuando alguien escriba"
        >
          <Icono n={avisos.encendidos() ? "avisos" : "callado"} /><span>Avisarme cuando alguien escriba<small>{avisos.encendidos() ? "Encendido" : "Apagado"}</small></span>
        </button>
      {/if}
      <button onclick={cambiarTema} aria-label="Tema: {tema}. Cambiar"><Icono n={tema} /><span>Tema: {tema}</span></button>
      {@render opcion("teclado", "Atajos de teclado", () => ayuda?.mostrar(), "atajos")}
      {@render opcion("llave", "Cambiar la contraseña", () => clave?.mostrar())}
      {@render opcion("salir", "Cerrar sesión", salir, "", persona.nombre)}
      {#if version}<p>Órbita {version}</p>{/if}
    </div>
  </div>
  {#snippet opcion(n: "numeros" | "respuestas" | "teclado" | "llave" | "salir", titulo: string, hacer: () => void, clase = "", detalle = "")}
    <button class={clase} popovertarget="mas-opciones" popovertargetaction="hide" onclick={hacer} aria-label={titulo}>
      <Icono {n} /><span>{titulo}{#if detalle}<small>{detalle}</small>{/if}</span>
    </button>
  {/snippet}

  <aside class="hoja">
    <div class="arriba">
    <div class="buscar">
      <Icono n="buscar" />
      <input
        type="search"
        placeholder="Buscar"
        title="Nombre, teléfono, etiqueta o lo que busca"
        aria-label="Buscar por nombre, teléfono, etiqueta o lo que busca"
        maxlength="100"
        bind:this={cajaBuscar}
        bind:value={busqueda}
        oninput={buscar}
      />
    </div>
    <Interruptor {contadores} {conexiones} decide={persona.rol === "dueno"} ajustar={() => flujos?.mostrar()} {fallo} listo={() => (contar(), verConexiones(), elegida && releer(elegida.id))} />
    </div>

    {#if PARTES[bandeja] && !buscada}
      <div class="turnos" role="group" aria-label="Separar por">
        {#each PARTES[bandeja] as [v, titulo] (v)}
          <button aria-pressed={vista === v} onclick={() => ver(v)}>{titulo} <b>{contadores?.[v].toLocaleString("es") ?? "–"}</b></button>
        {/each}
      </div>
    {/if}

    {#if avisosAhora.length}
      <div class="cortes">
        {#each verAvisos ? avisosAhora : avisosAhora.slice(0, 1) as a (a.texto)}
          <p class="corte" role={a.grave ? "alert" : "status"} title={a.detalle ?? a.texto}>
            <span>{a.texto}</span>
            {#if a.hacer}<button onclick={a.hacer}>{a.boton}</button>{/if}
          </p>
        {/each}
        {#if avisosAhora.length > 1}<button class="todos" aria-expanded={verAvisos} onclick={() => (verAvisos = !verAvisos)}>{verAvisos ? "Ver uno" : `${avisosAhora.length} avisos`}</button>{/if}
      </div>
    {/if}

    <div class="lista">
      {#if lista.error}
        <div class="vacio">
          <p role="alert">{lista.error}</p>
          <button class="boton" onclick={() => lista.refrescar()}>Reintentar</button>
        </div>
      {:else if !lista.cargada}
        <div class="esqueleto" role="status" aria-label="Cargando conversaciones">
          {#each { length: 8 }, i (i)}<i style:--i={i}></i>{/each}
        </div>
      {:else if !lista.items.length}
        <p class="vacio">
          {buscada
            ? `Nadie coincide con «${buscada}».`
            : vista === "contestadas"
              ? "Aquí quedan los clientes a los que ya respondiste y no han vuelto a escribir."
              : vista === "listos"
                ? "Aquí aparecen los clientes a los que se les notan ganas de comprar."
                : vista === "ignoradas"
                ? "No ignoras a nadie. Se hace desde la ficha de un cliente."
                : VISTAS.find((x) => x[0] === vista)?.[2]}
        </p>
      {/if}
      {#key lista}
        <ul>
          {#each lista.items as c, i (c.id)}
            <li animate:flip={{ duration: prefersReducedMotion.current ? 0 : 180 }} style:--i={Math.min(i, 14)}>
              <button class="fila" style:--canal="var(--{c.canal})" data-id={c.id} aria-current={c.id === elegida?.id ? "true" : undefined} onclick={() => abrir(c)}>
                <Avatar de={c} />
                <span class="nombre">{#if c.prioridad}<span class={["bandera", `p${c.prioridad}`]} title={`Prioridad ${["alta", "media", "baja"][c.prioridad - 1]}`}><span class="oculto">Prioridad {["alta", "media", "baja"][c.prioridad - 1]}.</span></span>{/if}{nombreDe(c)}</span>
                <span class="cuando">
                  {#if c.interes !== null && !c.ignorado}<span class={["ganas", { poco: c.interes < 35, medio: c.interes >= 35 && c.interes < 65 }]} title="Interés, {c.interes} de 100{c.interesPor.length ? `: ${c.interesPor.join(', ').toLowerCase()}` : ''}">{#if c.interes >= 65}<Icono n="ganas" lado={15} />{/if}<i aria-hidden="true">{#each [0, 35, 65] as desde (desde)}<b class={{ si: c.interes >= desde }}></b>{/each}</i><span class="oculto">Interés {c.interes >= 65 ? "alto" : c.interes >= 35 ? "medio" : "bajo"}.</span></span>{/if}
                  {#if c.fecha !== null}<time datetime={new Date(c.fecha).toISOString()}>{fechaCorta(c.fecha)}</time>{/if}
                </span>
                <span class={["resumen", { espera: esperaRespuesta(c), junto: c.quiere && !c.ignorado }]}>
                  {#if esperaRespuesta(c)}<span class="oculto">Espera respuesta.</span>{/if}
                  {#if c.ultimo}
                    {c.ultimo.fallido ? "No se envió: " : c.ultimo.propio ? "Tú: " : ""}{c.ultimo.texto ?? tipoVisible(c.ultimo.tipo) ?? ""}
                  {/if}
                </span>
                {#if c.quiere && !c.ignorado}<span class="quiere" title="Le interesa: {c.quiere}"><span class="oculto">Le interesa: </span>{c.quiere}</span>{/if}
                {#if c.pausaHasta && !c.ignorado}<span class="quien ayuda pausada"><i></i>En pausa por el precio: si no contestas, Órbita le escribe a las {new Date(c.pausaHasta).toLocaleTimeString("es", { hour: "2-digit", minute: "2-digit" })}</span>
                {:else if c.ayuda && !c.ignorado}<span class="quien ayuda"><i></i>{c.entregada ? "Te toca a ti" : "Necesita tu ayuda"}: {c.ayuda}</span>{/if}
                {#if buscada || c.responsable || c.etapa || c.marca || c.seguirEl || c.ignorado || c.cita}
                  <span class="quien">
                    {[
                      c.cita && !c.ignorado && `${c.cita.estado === "confirmada" ? "Viene" : "Quiere venir"} ${diaYHora(c.cita.para)}`,
                      c.seguirEl && cuandoSeguir(c.seguirEl) + (c.seguirMotivo ? `: ${c.seguirMotivo}` : ""),
                      c.ignorado && `Ignorado: ${IGNORADOS.find((x) => x[0] === c.ignorado)?.[1].toLowerCase()}`,
                      c.marca ?? ETAPAS.find((x) => x[0] === c.etapa)?.[1],
                      buscada && !c.ignorado && ESTADOS[c.estado],
                      c.responsable,
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                  </span>
                {/if}
              </button>
            </li>
          {/each}
        </ul>
      {/key}
      {#if lista.siguiente && !lista.error}
        {#key lista.siguiente}<div class="mas" {@attach alVer(() => lista.mas())}>Cargando más…</div>{/key}
      {/if}
    </div>
  </aside>

  <div class={["chat", "hoja", { cielo: !elegida }]}>
    {#if elegida && mensajes}
      {#key elegida.id}<Chat bind:this={chat} conversacion={elegida} lista={mensajes} fallo={falloChat} {actualizar} {releer} decide={persona.rol === "dueno"} modo={contadores?.modo ?? "apagado"} />{/key}
    {:else}
      <Radar conversaciones={esperando.items} {conexiones} {senal} total={contadores?.esperando ?? null} {abrir} />
    {/if}
  </div>
</main>
<Atajos bind:this={ayuda} bind:activos={atajos} />
<Clave bind:this={clave} />
<Catalogo bind:this={catalogo} decide={persona.rol === "dueno"} {fallo} listo={() => chat?.refrescar()} />
{#if persona.rol === "dueno"}<Iniciar bind:this={iniciar} {conexiones} {fallo} abrir={abrirPorId} releer={verConexiones} /><Avance bind:this={avance} {conexiones} {fallo} abrir={abrirPorId} /><Flujos bind:this={flujos} {conexiones} {fallo} listo={contar} abrir={abrirPorId} /><Numeros bind:this={numeros} {conexiones} releer={verConexiones} {fallo} /><Respuestas bind:this={respuestas} {fallo} listo={() => chat?.refrescar()} />{/if}

<style>
  .todo {
    display: grid;
    grid-template: auto 1fr auto / 88px clamp(310px, 29vw, 420px) 1fr;
    height: 100%;
    padding: var(--e-3) var(--e-3) var(--e-3) 0;
    column-gap: var(--e-3);
    position: relative;
    isolation: isolate;
    background:
      var(--nebulosa),
      var(--sup-0);
  }
  .hoja {
    grid-row: 1 / -1;
    min-width: 0;
    min-height: 0;
    overflow: clip;
    border-radius: var(--radio-lg);
  }
  .marca,
  nav,
  .barra {
    grid-column: 1;
  }
  aside {
    grid-column: 2;
  }
  .chat {
    grid-column: 3;
  }
  .marca {
    display: grid;
    justify-items: center;
    padding: var(--e-2) 0 var(--e-4);
    margin-right: -10px;
    color: var(--sobre-campo);
  }
  .marca b {
    display: none;
    font: 600 24px/1 var(--fuente);
    letter-spacing: -0.01em;
  }
  .marca img {
    transition: rotate 180ms var(--curva);
  }
  .marca:hover img {
    rotate: -12deg;
  }
  nav {
    --alto: 78px;
    position: relative;
    display: grid;
    align-content: start;
    grid-auto-rows: var(--alto);
    margin: 0 -2px 0 var(--e-2);
  }
  /* Una sola marca que viaja de una bandeja a otra. */
  nav::before {
    content: "";
    position: absolute;
    inset: 3px 0 auto;
    height: calc(var(--alto) - 6px);
    border-radius: var(--radio-lg);
    background: light-dark(rgb(20 24 31 / 0.1), rgb(255 255 255 / 0.13));
    translate: 0 calc(var(--n) * var(--alto));
    transition: translate 180ms var(--curva);
  }
  nav button {
    position: relative;
    display: grid;
    justify-items: center;
    align-content: center;
    gap: var(--e-1);
    min-width: 0;
    padding: 0;
    border-radius: var(--radio-lg);
    font-size: 12px;
    color: var(--sobre-campo-tenue);
    transition: color 0.2s;
  }
  nav button:hover,
  nav button[aria-current] {
    color: var(--sobre-campo);
  }
  nav button[aria-current] {
    font-weight: 600;
  }
  nav button:focus-visible,
  .barra :focus-visible {
    outline-color: var(--aviso);
  }
  nav button :global(svg) {
    transition: translate 180ms var(--curva);
  }
  nav button:hover :global(svg) {
    translate: 0 -2px;
  }
  nav span {
    position: absolute;
    top: 8px;
    left: calc(50% + 5px);
    min-width: 20px;
    padding: 0 var(--e-2);
    border-radius: var(--radio-md);
    background: light-dark(var(--accion), var(--sup-2));
    color: light-dark(var(--sobre-accion), var(--tinta));
    font: 700 12px/19px var(--fuente);
    font-variant-numeric: tabular-nums;
  }
  nav button[aria-current] span {
    background: var(--accion);
    color: var(--sobre-accion);
  }
  .barra {
    display: grid;
    justify-items: center;
    gap: 2px;
    margin-right: -10px;
  }
  .barra .icono {
    color: var(--sobre-campo-tenue);
  }
  .barra .icono:hover {
    background: light-dark(rgb(20 24 31 / 0.1), rgb(255 255 255 / 0.13));
    color: var(--sobre-campo);
  }

  .opciones {
    position: fixed;
    inset: auto auto 10px 88px;
    width: min(310px, calc(100vw - 24px));
    max-height: calc(100dvh - 20px);
    overflow-y: auto;
    padding: var(--e-2);
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow: 0 16px 48px rgb(0 0 0 / 0.45);
  }
  .opciones button {
    display: flex;
    align-items: center;
    gap: var(--e-3);
    width: 100%;
    min-height: 44px;
    padding: var(--e-2) var(--e-3);
    border-radius: var(--radio-md);
    text-align: left;
    color: var(--tinta);
  }
  .opciones button:hover {
    background: var(--sup-2);
  }
  .opciones :global(svg) {
    flex-shrink: 0;
    color: var(--tenue);
  }
  .opciones small {
    display: block;
    color: var(--tenue);
    font-size: 12px;
  }
  .opciones p {
    margin: var(--e-1) var(--e-3) 0;
    color: var(--tenue);
    font-size: 12px;
  }

  /* Los paneles son cristal: las estrellas pasan por debajo sin estorbar al leer. */
  aside {
    display: flex;
    flex-direction: column;
    background: color-mix(in srgb, var(--sup-1) 88%, transparent);
    border: 1px solid var(--borde);
  }
  .chat {
    background: color-mix(in srgb, var(--sup-0) 88%, transparent);
  }
  /* Leyendo, el cielo acompaña sin distraer. */
  .todo.abierta :global(canvas[data-lista]) {
    opacity: 0.3;
    filter: blur(2px);
  }
  /* Sin conversación abierta, el cielo se ve entero. */
  .chat.cielo {
    background: none;
  }
  .arriba {
    display: flex;
    align-items: center;
    gap: var(--e-2);
    margin: var(--e-2) var(--e-3) var(--e-1);
  }
  .buscar {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--e-3);
    padding: 0 var(--e-3);
    border-radius: var(--radio-md);
    background: var(--sup-2);
    color: var(--tenue);
    transition: box-shadow 0.2s;
  }
  .buscar:focus-within {
    box-shadow: 0 0 0 2px var(--accion);
  }
  .buscar input {
    flex: 1;
    min-width: 0;
    height: 36px;
    border: 0;
    outline: 0;
    background: none;
    color: var(--tinta);
    font-size: 15px;
  }
  .buscar input::placeholder {
    color: var(--tenue);
    opacity: 1;
    font-size: 15px;
  }
  .turnos {
    display: flex;
    gap: var(--e-4);
    overflow-x: auto;
    scrollbar-width: none;
    margin: 0 var(--e-4);
  }
  .turnos button {
    flex-shrink: 0;
    min-height: 36px;
    padding: 0;
    border-bottom: 2px solid transparent;
    font-size: 13px;
    color: var(--tenue);
    white-space: nowrap;
  }
  .turnos button[aria-pressed="true"] {
    border-color: var(--accion);
    color: var(--tinta);
    font-weight: 600;
  }
  .turnos b {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .cortes {
    margin: var(--e-1) var(--e-3);
    border-left: 2px solid var(--aviso);
    border-radius: 0 var(--radio-sm) var(--radio-sm) 0;
    background: color-mix(in srgb, var(--aviso) 12%, transparent);
    font-size: 13px;
  }
  .corte {
    display: flex;
    align-items: center;
    gap: var(--e-2);
    min-height: 40px;
    padding: 0 var(--e-3);
  }
  .corte span {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .cortes button {
    min-height: 32px;
    padding: 0 var(--e-3);
    color: inherit;
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
  }
  .lista {
    flex: 1;
    min-height: 0;
    padding: 0 var(--e-2) var(--e-2);
    overflow-y: auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: var(--borde) transparent;
  }
  li {
    animation: entrar 160ms var(--curva) backwards;
  }
  .fila {
    position: relative;
    display: grid;
    grid-template-columns: auto 1fr auto;
    column-gap: var(--e-3);
    align-items: baseline;
    width: 100%;
    padding: var(--e-3) var(--e-3);
    border-radius: var(--radio-lg);
    text-align: left;
    transition: background 0.15s;
  }
  .fila:hover {
    background: var(--sup-2);
  }
  .fila[aria-current] {
    background: var(--sup-2);
  }
  .fila[aria-current]::before {
    content: "";
    position: absolute;
    inset: var(--e-3) auto var(--e-3) 0;
    width: 2px;
    background: var(--canal);
  }
  .fila:focus-visible {
    outline-offset: -2px;
  }
  .fila :global(.avatar) {
    grid-row: 1 / span 4;
    align-self: center;
    transition: scale 180ms var(--curva);
  }
  .fila:hover :global(.avatar) {
    scale: 1.06;
  }
  .bandera {
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-right: var(--e-2);
    border-radius: 50%;
    vertical-align: 2px;
  }
  .bandera.p1 {
    background: var(--peligro);
  }
  .bandera.p2 {
    background: var(--aviso);
  }
  .bandera.p3 {
    background: var(--tenue);
  }
  .nombre {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font: 600 15px/1.45 var(--fuente);
  }
  time {
    font-size: 12px;
    color: var(--tenue);
    font-variant-numeric: tabular-nums;
  }
  .resumen,
  .quien {
    grid-column: 2 / -1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
    color: var(--tenue);
  }
  .espera {
    color: var(--tinta);
  }
  .quien {
    font-size: 12px;
  }
  .cuando {
    display: flex;
    align-items: center;
    gap: var(--e-1);
  }
  .ganas {
    display: flex;
    align-items: center;
    gap: 3px;
    color: var(--ganas);
  }
  .ganas.medio {
    color: var(--aviso);
  }
  .ganas.poco {
    color: var(--tenue);
  }
  .ganas i {
    display: flex;
    align-items: end;
    gap: 2px;
  }
  .ganas b {
    width: 3px;
    height: 5px;
    border-radius: 1px;
    background: var(--borde);
  }
  .ganas b:nth-child(2) {
    height: 8px;
  }
  .ganas b:nth-child(3) {
    height: 11px;
  }
  .ganas b.si {
    background: currentColor;
  }
  .resumen.junto {
    grid-column: 2;
  }
  .quiere {
    justify-self: end;
    max-width: 128px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 0 var(--e-2);
    border: 1px solid var(--borde);
    border-radius: 999px;
    font-size: 11.5px;
    line-height: 18px;
    color: var(--tinta);
  }
  .ayuda {
    color: var(--tinta);
  }
  .ayuda i {
    display: inline-block;
    width: 6px;
    height: 6px;
    margin-right: var(--e-2);
    border-radius: 50%;
    background: var(--aviso);
    vertical-align: 2px;
  }
  .oculto {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .mas {
    padding: var(--e-4);
    text-align: center;
    font-size: 13px;
    color: var(--tenue);
  }
  .esqueleto i {
    display: block;
    height: 52px;
    margin: var(--e-3);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    animation: late 0.9s calc(var(--i) * 90ms) ease-in-out infinite alternate;
  }
  @keyframes late {
    to {
      opacity: 0.35;
    }
  }
  @keyframes entrar {
    from {
      opacity: 0;
      translate: 0 4px;
    }
  }
  .chat:not(.cielo) {
    animation: entrar 180ms var(--curva);
  }

  @media (max-width: 959px) {
    .todo {
      grid-template-columns: 76px 290px 1fr;
      column-gap: var(--e-2);
    }
    nav button {
      font-size: 12px;
    }
  }
  @media (max-width: 719px) {
    .todo {
      grid-template: auto 1fr auto / 1fr auto;
      padding: 0;
      column-gap: 0;
    }
    .hoja {
      grid-area: 2 / 1 / 3 / -1;
      border-radius: var(--radio-lg);
    }
    .marca {
      display: flex;
      align-items: center;
      gap: var(--e-3);
      margin: 0;
      padding: var(--e-3) var(--e-4);
    }
    .marca b {
      display: block;
    }
    .barra {
      grid-area: 1 / 2;
      display: flex;
      align-items: center;
      margin: 0;
      padding-right: var(--e-3);
    }
    .opciones .atajos {
      display: none;
    }
    .barra .icono {
      width: 44px;
      height: 44px;
    }
    .opciones {
      inset: 60px 10px auto auto;
      max-height: calc(100dvh - 80px);
    }
    nav {
      --alto: 64px;
      grid-area: 3 / 1 / 4 / -1;
      grid-template-columns: repeat(5, 1fr);
      margin: 0;
      padding: var(--e-1) var(--e-2) max(4px, env(safe-area-inset-bottom));
    }
    nav::before {
      inset: 6px auto auto 8px;
      width: calc((100% - 16px) / 5);
      height: 60px;
      translate: calc(var(--n) * 100%) 0;
    }
    .todo.mapa:not(.abierta) aside {
      display: none;
    }
    .todo.mapa .chat {
      display: block !important;
    }
    .todo.abierta .hoja {
      grid-area: 1 / 1 / -1 / -1;
      border-radius: 0;
      animation: deslizar 180ms var(--curva);
    }
    .todo.abierta > :not(.chat, .oculto),
    .todo:not(.abierta) .chat {
      display: none;
    }
  }
  @media (max-width: 389px) {
    .marca b {
      display: none;
    }
  }
  @keyframes deslizar {
    from {
      translate: 40px 0;
      opacity: 0;
    }
  }
</style>
