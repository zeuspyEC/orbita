<script module lang="ts">
  /** Lo que se estaba escribiendo a cada cliente. Solo en memoria: al salir no queda nada. */
  const borradores = new Map<number, { texto: string; clave: string }>();
  export const olvidarBorradores = () => borradores.clear();

  const nuevaClave = () => Array.from(crypto.getRandomValues(new Uint8Array(16)), (b) => b.toString(16).padStart(2, "0")).join("");
</script>

<script lang="ts">
  import { type Conversacion, type Respuesta, type Subido, pedir, subir } from "./api";
  import Icono from "./Icono.svelte";
  import { nombreDe } from "./texto";

  interface Props {
    conversacion: Conversacion;
    /** Puede encender o apagar el responder de este número. */
    decide: boolean;
    fallo: (e: unknown) => void;
    /** Algo cambió: hay que volver a leer la conversación. */
    listo: () => void;
  }
  let { conversacion: c, decide, fallo, listo }: Props = $props();

  // Cada conversación crea su propia caja.
  // svelte-ignore state_referenced_locally
  const guardado = borradores.get(c.id);
  let texto = $state(guardado?.texto ?? "");
  /** La misma hasta que el servidor confirme: si se repite el pedido, no sale dos veces. */
  let clave = guardado?.clave ?? nuevaClave();
  let ocupado = $state(false);
  let error = $state("");
  let aviso = $state<HTMLDialogElement>();
  let caja = $state<HTMLTextAreaElement>();
  const MAXIMO = 4096;

  export const escribir = () => caja?.focus();

  /** Pone una propuesta en la caja para revisarla. Lo que ya estaba escrito no se pierde. */
  export function proponer(t: string) {
    texto = (texto.trim() ? `${texto.trimEnd()}\n${t}` : t).slice(0, MAXIMO);
    anotar();
    caja?.focus();
  }

  function anotar() {
    if (texto.trim()) borradores.set(c.id, { texto, clave });
    else borradores.delete(c.id);
  }

  async function hacer(f: () => Promise<unknown>) {
    if (ocupado) return;
    ocupado = true;
    error = "";
    try {
      await f();
      listo();
    } catch (e) {
      error = (e as Error).message;
      fallo(e);
    } finally {
      ocupado = false;
    }
  }

  /** Algo del catálogo que se va a mandar; se pregunta antes. */
  let adjunto = $state<{ que: string; texto: string; catalogo?: true; ubicacion?: true; vehiculo?: number; subido?: Subido } | null>(null);
  export const adjuntar = (a: NonNullable<typeof adjunto>) => (adjunto = a);

  const enviarAdjunto = () =>
    hacer(async () => {
      const { que: _, ...a } = adjunto!;
      await pedir(`conversaciones/${c.id}/mensajes`, { clave: claveAdjunto, ...a });
      claveAdjunto = nuevaClave();
      // El texto de la caja salió como pie del archivo.
      if (a.subido && a.texto && texto.trim() === a.texto) {
        texto = "";
        clave = nuevaClave();
        anotar();
      }
      adjunto = null;
    });

  let elegir = $state<HTMLInputElement>();
  const QUE = { foto: "la foto", audio: "el audio", video: "el video", documento: "el documento" } as const;
  /** Lo sube y pregunta antes de enviarlo. Lo escrito en la caja va de pie, salvo en un audio, que no lo admite. */
  const adjuntarArchivo = (a: File | undefined) =>
    a &&
    hacer(async () => {
      const s = await subir(a);
      const pie = s.tipo === "audio" ? "" : texto.trim();
      adjunto = { que: `${QUE[s.tipo]} «${s.nombre}»${pie ? " con lo que escribiste" : ""}`, texto: pie, subido: s };
    });
  let claveAdjunto = nuevaClave();

  const enviar = () =>
    texto.trim() &&
    hacer(async () => {
      const id = c.id;
      const enviado = texto;
      await pedir(`conversaciones/${id}/mensajes`, { clave, texto: enviado });
      clave = nuevaClave();
      // Lo que se siguió escribiendo mientras tanto se queda.
      texto = texto.startsWith(enviado) ? texto.slice(enviado.length).trimStart() : texto;
      anotar();
    });

  // ───── Respuestas rápidas: «/» y unas letras del tema o del texto ─────
  let rapidas = $state.raw<Respuesta[] | null>(null);
  let elegida = $state(0);
  const sinTildes = (t: string) => t.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();
  const buscada = $derived(/^\/\S*$/.test(texto) ? sinTildes(texto.slice(1)) : null);
  const halladas = $derived(
    buscada === null || !rapidas ? [] : rapidas.filter((r) => sinTildes(`${r.tema} ${r.texto}`).includes(buscada)).slice(0, 6),
  );
  $effect(() => {
    if (buscada !== null && rapidas === null) {
      rapidas = [];
      pedir<{ respuestas: Respuesta[] }>("respuestas").then(
        (r) => (rapidas = r.respuestas),
        () => (rapidas = []),
      );
    }
  });
  $effect(() => {
    void buscada;
    elegida = 0;
  });
  function usarRapida(r: Respuesta) {
    texto = (r.texto.split(/\n---\n/)[0] ?? r.texto).replaceAll("{nombre}", c.nombre?.split(" ")[0] ?? "").replace(/ ,/g, ",").trim();
    anotar();
    caja?.focus();
  }

  const permitir = (si: boolean) => hacer(() => pedir(`conexiones/${c.conexion}/responder`, { permitir: si }));

  function tecla(e: KeyboardEvent) {
    if (halladas.length) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        elegida = (elegida + (e.key === "ArrowDown" ? 1 : halladas.length - 1)) % halladas.length;
        return;
      }
      if ((e.key === "Enter" || e.key === "Tab") && !e.shiftKey && !e.isComposing) {
        e.preventDefault();
        const r = halladas[elegida];
        if (r) usarRapida(r);
        return;
      }
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopPropagation();
        texto = "";
        return;
      }
    }
    // Con un teclado de idioma a medio componer, Intro elige la palabra.
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing && matchMedia("(hover: hover)").matches) {
      e.preventDefault();
      enviar();
    }
  }
  const CATALOGO = { que: "el catálogo general en PDF", texto: "", catalogo: true } as const;
  const LUGAR = { que: "la ubicación del negocio en el mapa", texto: "", ubicacion: true } as const;
</script>

{#snippet cosa(n: "catalogo" | "lugar", titulo: string, que: NonNullable<typeof adjunto>)}
  <button type="button" popovertarget="adjuntar" popovertargetaction="hide" onclick={() => adjuntar(que)}><Icono {n} />{titulo}</button>
{/snippet}

{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if c.tipo === "grupo"}
  <footer class="nota">En los grupos se responde desde tu teléfono.</footer>
{:else if !c.envia}
  <footer class="nota apagado">
    <span>Responder apagado</span>
    {#if decide}<button class="boton suave" disabled={ocupado} onclick={() => aviso?.showModal()}>Encender</button>{/if}
  </footer>
  <dialog bind:this={aviso} aria-labelledby="encender">
    <h2 id="encender">Responder desde Órbita</h2>
    <p>Podrás escribir a quien ya te escribió, y saldrá por tu WhatsApp. Órbita solo contesta por su cuenta si además enciendes las respuestas automáticas.</p>
    <p>WhatsApp no ofrece esta forma de conexión de manera oficial y podría limitar el número si se abusa. Por eso hay un tope de 20 mensajes por minuto.</p>
    <form method="dialog">
      <button class="boton suave">Ahora no</button>
      <button class="boton" onclick={() => permitir(true)}>Encender</button>
    </form>
  </dialog>
{:else}
  {#if adjunto}
    <div class="adjunto" role="alert">
      <span>¿Enviarle {adjunto.que}?</span>
      <button class="boton suave" onclick={() => (adjunto = null)}>No</button>
      <button class="boton" disabled={ocupado} onclick={enviarAdjunto}>{ocupado ? "Enviando…" : "Sí, enviar"}</button>
    </div>
  {/if}
  <form
    class="redactar"
    onsubmit={(e) => {
      e.preventDefault();
      enviar();
    }}
  >
    <button type="button" class="icono mas" popovertarget="adjuntar" aria-label="Adjuntar" title="Adjuntar"><Icono n="mas" lado={23} /></button>
    <div class="menu" id="adjuntar" popover role="group" aria-label="Adjuntar">
      {@render cosa("catalogo", "El catálogo en PDF", CATALOGO)}
      {@render cosa("lugar", "La ubicación en el mapa", LUGAR)}
      <button type="button" popovertarget="adjuntar" popovertargetaction="hide" disabled={ocupado} onclick={() => elegir?.click()}><Icono n="clip" />Una foto, video, audio o documento</button>
    </div>
    <button type="button" class="icono" onclick={() => adjuntar(CATALOGO)} aria-label="Enviarle el catálogo" title="Enviarle el catálogo en PDF">
      <Icono n="catalogo" lado={23} />
    </button>
    <button type="button" class="icono" onclick={() => adjuntar(LUGAR)} aria-label="Enviarle la ubicación" title="Enviarle la ubicación en el mapa">
      <Icono n="lugar" lado={23} />
    </button>
    <button type="button" class="icono" disabled={ocupado} onclick={() => elegir?.click()} aria-label="Adjuntar una foto, video, audio o documento" title="Adjuntar una foto, video, audio o documento (hasta 16 MB)">
      <Icono n="clip" lado={23} />
    </button>
    <input
      type="file"
      hidden
      bind:this={elegir}
      accept="image/jpeg,image/png,audio/*,video/mp4,application/pdf,.doc,.docx,.xls,.xlsx,.txt"
      onchange={(e) => {
        const i = e.currentTarget;
        adjuntarArchivo(i.files?.[0]);
        i.value = "";
      }}
    />
    {#if halladas.length}
      <ul class="rapidas" role="listbox" id="rapidas" aria-label="Tus respuestas">
        {#each halladas as r, i (r.id)}
          <li role="option" aria-selected={i === elegida}>
            <button type="button" tabindex="-1" onmousedown={(e) => e.preventDefault()} onclick={() => usarRapida(r)}>
              <b>{r.tema}</b>
              <span>{r.texto.split(/\n---\n/)[0]}</span>
            </button>
          </li>
        {/each}
      </ul>
    {/if}
    <textarea
      aria-controls={halladas.length ? "rapidas" : undefined}
      bind:this={caja}
      bind:value={texto}
      oninput={anotar}
      onkeydown={tecla}
      rows="1"
      maxlength={MAXIMO}
      placeholder="Escribe a {nombreDe(c)}"
      title="«/» abre tus respuestas"
      aria-label="Escribe un mensaje"
    ></textarea>
    <button class="boton enviar" disabled={ocupado || !texto.trim()} aria-label="Enviar" title="Enviar (Intro)"><Icono n="enviar" /></button>
  </form>
  {#if decide}
    <p class="apagar">
      Sale por tu WhatsApp. <button disabled={ocupado} onclick={() => permitir(false)}>Apagar responder desde aquí</button>
    </p>
  {/if}
{/if}

<style>
  .error {
    padding: var(--e-3) var(--e-5) 0;
    font-size: 13px;
    color: var(--peligro);
    background: var(--sup-1);
  }
  .nota {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: center;
    gap: var(--e-2) var(--e-4);
    padding: var(--e-3) var(--e-5);
    text-align: center;
    font-size: 13px;
    color: var(--tenue);
    background: var(--sup-1);
  }
  .adjunto {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: flex-end;
    gap: var(--e-3);
    padding: var(--e-3) var(--e-4) 0;
    background: var(--sup-1);
    font-size: 13px;
  }
  .redactar .icono {
    flex-shrink: 0;
    width: 44px;
    height: 46px;
    margin-right: -4px;
    color: var(--tenue);
  }
  .redactar .mas {
    display: none;
  }
  .menu {
    position: fixed;
    inset: auto auto 76px 10px;
    min-width: 250px;
    padding: var(--e-1);
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow: 0 16px 48px rgb(0 0 0 / 0.45);
  }
  .menu button {
    display: flex;
    align-items: center;
    gap: var(--e-3);
    width: 100%;
    min-height: 48px;
    padding: 0 var(--e-3);
    border-radius: var(--radio-md);
    text-align: left;
  }
  .menu button:hover {
    background: var(--sup-2);
  }
  /* En el teléfono, un solo botón para adjuntar: el sitio es para escribir. */
  @media (max-width: 719px) {
    .redactar > .icono {
      display: none;
    }
    .redactar > .mas {
      display: grid;
      margin-left: -8px;
    }
  }
  .redactar {
    position: relative;
    display: flex;
    align-items: flex-end;
    gap: var(--e-3);
    padding: var(--e-3) var(--e-4) var(--e-1);
    background: var(--sup-1);
  }
  textarea {
    flex: 1;
    min-width: 0;
    min-height: 46px;
    max-height: 168px;
    padding: var(--e-3) var(--e-4);
    field-sizing: content;
    resize: none;
    border: 0;
    outline: 0;
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    color: var(--tinta);
    font: inherit;
    font-size: 15px;
    line-height: 24px;
    scrollbar-width: thin;
    transition: box-shadow 0.2s;
  }
  textarea:focus {
    box-shadow: 0 0 0 2px var(--canal);
  }
  textarea::placeholder {
    color: var(--tenue);
    opacity: 1;
  }
  .apagado {
    display: flex;
    align-items: center;
    gap: var(--e-3);
    padding: var(--e-3) var(--e-4);
    background: var(--sup-1);
  }
  .apagado span {
    flex: 1;
    padding: var(--e-3) var(--e-4);
    border-radius: var(--radio-lg);
    background: var(--sup-2);
    text-align: left;
  }
  .enviar {
    display: grid;
    place-items: center;
    flex-shrink: 0;
    width: 48px;
    height: 48px;
    padding: 0;
    background: var(--canal);
    color: var(--sobre-canal);
  }
  .enviar:disabled {
    cursor: default;
    box-shadow: none;
  }
  .enviar :global(svg) {
    transition: translate 180ms var(--curva);
  }
  .enviar:not(:disabled):hover :global(svg) {
    translate: 2px -2px;
  }
  .apagar {
    padding: 2px var(--e-5) var(--e-2);
    font-size: 12px;
    color: var(--tenue);
    background: var(--sup-1);
  }
  .apagar button {
    min-height: 24px;
    padding: 0;
    color: inherit;
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  dialog {
    max-width: min(460px, calc(100vw - 32px));
    margin: auto;
    padding: var(--e-5);
    border: 1px solid var(--borde);
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    color: var(--tinta);
    box-shadow: 0 24px 70px rgb(0 0 0 / 0.5);
  }
  dialog h2 {
    margin-bottom: var(--e-3);
    font: 600 18px/1.25 var(--fuente);
    letter-spacing: -0.01em;
  }
  dialog p {
    margin-bottom: var(--e-3);
    text-wrap: pretty;
  }
  dialog form {
    display: flex;
    justify-content: flex-end;
    gap: var(--e-3);
    margin-top: var(--e-4);
  }
  .rapidas {
    position: absolute;
    right: 12px;
    bottom: calc(100% + 6px);
    left: 12px;
    z-index: 3;
    display: grid;
    gap: 2px;
    max-height: 280px;
    margin: 0;
    padding: var(--e-2);
    overflow-y: auto;
    list-style: none;
    border-radius: var(--radio-lg);
    background: var(--sup-1);
    box-shadow:
      0 0 0 1px var(--borde),
      0 18px 40px -12px rgb(0 0 0 / 0.6);
  }
  .rapidas button {
    display: grid;
    gap: 2px;
    width: 100%;
    padding: var(--e-2) var(--e-3);
    border-radius: var(--radio-md);
    text-align: left;
  }
  .rapidas [aria-selected="true"] button,
  .rapidas button:hover {
    background: var(--sup-2);
  }
  .rapidas b {
    color: var(--canal);
    font-size: 13px;
  }
  .rapidas span {
    display: -webkit-box;
    overflow: hidden;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    text-wrap: pretty;
  }
</style>
