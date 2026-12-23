<script lang="ts">
  import { type Canal as TipoCanal, type Conexion, type Conversacion, esperaRespuesta } from "./api";
  import Avatar from "./Avatar.svelte";
  import Canal, { CANALES } from "./Canal.svelte";
  import { proyectar, radioDe } from "./camara";
  import { despertar } from "./descanso";
  import { orbitar } from "./orbitar";
  import { nombreDe } from "./texto";

  interface Props {
    conversaciones: Conversacion[];
    conexiones: Conexion[];
    /** Último mensaje que entró: se ve llegar desde su canal. */
    senal: { canal: TipoCanal; n: number } | null;
    total: number | null;
    abrir: (c: Conversacion) => void;
  }
  let { conversaciones, conexiones, senal, total, abrir }: Props = $props();

  const canales = $derived(
    (Object.keys(CANALES) as TipoCanal[]).map((c) => {
      const suyas = conexiones.filter((x) => x.canal === c);
      const encendido = suyas.some((x) => x.estado === "conectada");
      return { c, encendido, estado: encendido ? "Conectado" : suyas.length ? "Sin conexión" : "Por conectar" };
    }),
  );

  let ancho = $state(900);
  let alto = $state(700);
  const chico = $derived(ancho < 640 || alto < 520);
  /** Del que acaba de escribir, junto al sol, al que más lleva esperando. */
  const clientes = $derived(
    conversaciones.filter((c) => esperaRespuesta(c) && c.fecha !== null).slice(0, Math.round(Math.min(20, Math.max(6, (ancho * alto) / (chico ? 14500 : 33000))))),
  );

  // Cambió quién espera, o el tamaño: cada uno va a su sitio aunque el cielo esté descansando.
  $effect(() => {
    void [clientes, ancho, alto];
    despertar(3_000);
  });

  const AUREO = Math.PI * (3 - Math.sqrt(5));
  const DENTRO = 0.64;
  /** Dónde va cada cliente: persigue su sitio, así al cambiar el orden se deslizan en vez de saltar. */
  const sitios = new Map<number, { a: number; r: number }>();

  /** Coloca un nodo en la escena: lo cercano se ve mayor, va delante y recibe la luz del sol. */
  function poner(li: HTMLElement, x: number, y: number, z: number, u: number, talla: number) {
    const p = proyectar(x, y, z);
    li.style.transform = `translate(${(p.x * u).toFixed(2)}px, ${(p.y * u).toFixed(2)}px) scale(${(p.escala * talla).toFixed(3)})`;
    const d = Math.hypot(p.x, p.y) || 1;
    // Mover es gratis; cambiar la luz o el orden obliga a repintar: solo cuando se llega a notar.
    const [capa, lx, ly] = [500 - p.fondo * 200, 50 - (p.x / d) * 42, 50 - (p.y / d) * 42].map((v) => Math.round(v / 4) * 4);
    const luz = `${capa} ${lx} ${ly}`;
    if (li.dataset.luz === luz) return;
    li.dataset.luz = luz;
    li.style.zIndex = String(capa);
    li.style.setProperty("--lx", `${lx}%`);
    li.style.setProperty("--ly", `${ly}%`);
  }

  function mover(nodo: HTMLElement, t: number, paso: number) {
    const [an, al] = [nodo.clientWidth, nodo.clientHeight];
    const u = radioDe(an, al);
    // El disco se estira hasta los bordes sin que nadie se salga.
    const ex = Math.min(1.35, (an * 0.5 - (chico ? 34 : 84)) / u);
    const ey = chico ? Math.min(1.5, (al * 0.5 - 64) / (u * 0.94)) : 0.98;
    const n = clientes.length;
    // Mismo ritmo en cualquier equipo, aunque pinte menos cuadros.
    const v = 1 - Math.exp(-paso * 3.2);
    nodo.querySelectorAll<HTMLElement>("[data-i]").forEach((li) => {
      const i = Number(li.dataset.i);
      const id = Number(li.dataset.id);
      // Espiral de ángulo áureo: reparte sin que dos caras se pisen.
      const a = i * AUREO + 0.6;
      const r = Math.sqrt(DENTRO ** 2 + (1 - DENTRO ** 2) * ((i + 0.5) / n));
      const s = sitios.get(id) ?? { a: a - 2.2, r: 0 };
      s.a += (a - s.a) * v;
      s.r += (r - s.r) * v;
      sitios.set(id, s);
      const g = s.a + t * 0.02;
      poner(li, Math.cos(g) * s.r * ex, Math.sin(g) * s.r * ey, Math.sin(t * 0.6 + i * 1.9) * 0.03, u, Math.min(1, s.r * 2.2));
    });
    nodo.querySelectorAll<HTMLElement>("[data-canal]").forEach((li, i) => {
      const g = (i * Math.PI * 2) / canales.length + 0.75 + t * 0.07;
      const r = chico ? 0.42 : 0.39;
      poner(li, Math.cos(g) * r, Math.sin(g) * r * (chico ? 1.15 : 1.05), 0, u, 1);
    });
  }
</script>

<section aria-label="Clientes que esperan respuesta" bind:clientWidth={ancho} bind:clientHeight={alto}>
  <div class={["campo", { chico }]} {@attach orbitar(mover)}>
    <ul class="canales" aria-label="Canales">
      {#each canales as { c, encendido, estado } (c)}
        <li class={{ encendido }} data-canal={c} style:--color="var(--{c})">
          <div>
            <span class="astro"><Canal de={c} lado={chico ? 36 : 54} /></span>
            {#if senal?.canal === c}{#key senal.n}<i></i>{/key}{/if}
            <p><strong>{CANALES[c].nombre}</strong>{estado}</p>
          </div>
        </li>
      {/each}
    </ul>
    <p class="centro" data-sol>
      <b>{total === null ? "–" : total.toLocaleString("es")}</b>
      en espera
    </p>
    <ul class="clientes">
      {#each clientes as c, i (c.id)}
        <li data-i={i} data-id={c.id}>
          <button onclick={() => abrir(c)} style:--canal="var(--{c.canal})">
            <Avatar de={c} lado={Math.round((chico ? 44 : 58) - (i / clientes.length) * (chico ? 10 : 14))} />
            <span class="nombre">{nombreDe(c)}</span>
          </button>
        </li>
      {/each}
    </ul>
  </div>
</section>

<style>
  section {
    position: relative;
    height: 100%;
    overflow: hidden;
  }
  /* En perspectiva lo cercano ocupa más: el sol va algo por encima del centro. */
  .campo {
    position: absolute;
    inset: 0 0 11%;
  }
  .campo.chico {
    bottom: 4%;
  }
  .centro,
  .canales,
  .clientes,
  li {
    position: absolute;
    top: 50%;
    left: 50%;
  }
  .canales,
  .clientes {
    width: 0;
    height: 0;
  }
  /* Con la galaxia encendida, el sol lo dibuja ella: aquí solo queda la cifra. */
  :global(:has(> canvas[data-lista])) .centro {
    background: none;
    box-shadow: none;
    animation: none;
  }
  li {
    top: 0;
    left: 0;
    display: grid;
    place-content: center;
    width: 0;
    height: 0;
    will-change: transform;
  }
  .centro {
    z-index: 500;
    translate: -50% -50%;
    display: grid;
    place-content: center;
    justify-items: center;
    width: 148px;
    height: 148px;
    font-size: 13px;
    font-weight: 600;
    color: #2b1500;
    background: radial-gradient(circle at 38% 32%, #fff0cf, #ffc45c 42%, #ff8a1f 100%);
    box-shadow:
      0 0 30px rgb(255 176 58 / 0.75),
      0 0 110px rgb(255 138 31 / 0.5);
    animation: hervir 9s ease-in-out infinite;
  }
  .chico .centro {
    width: 92px;
    height: 92px;
    font-size: 12px;
  }
  b {
    font: 600 24px/0.95 var(--fuente);
    letter-spacing: -0.01em;
    font-variant-numeric: tabular-nums;
  }
  .chico b {
    font-size: 24px;
  }
  .canales div {
    position: relative;
    display: grid;
    justify-items: center;
    width: max-content;
  }
  .astro {
    position: relative;
    border-radius: 50%;
    box-shadow: 0 0 34px -4px var(--color);
  }
  /* Volumen: luz del lado del sol y sombra del opuesto. */
  .astro::after,
  button::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: 50%;
    pointer-events: none;
    background:
      radial-gradient(circle at var(--lx) var(--ly), rgb(255 226 170 / 0.6), transparent 38%),
      radial-gradient(circle at var(--lx) var(--ly), transparent 52%, rgb(0 0 0 / 0.72) 100%);
  }
  button::after {
    background:
      radial-gradient(circle at var(--lx) var(--ly), rgb(255 226 170 / 0.4), transparent 34%),
      radial-gradient(circle at var(--lx) var(--ly), transparent 66%, rgb(0 0 0 / 0.5) 108%);
  }
  .canales p {
    display: grid;
    justify-items: center;
    margin-top: var(--e-2);
    padding: 1px var(--e-2) 2px;
    border-radius: var(--radio-md);
    background: color-mix(in srgb, var(--sup-0) 74%, transparent);
    font-size: 12px;
    line-height: 1.3;
    color: var(--tenue);
  }
  .canales strong {
    font: 600 12px/1.3 var(--fuente);
    color: var(--tinta);
  }
  .chico .canales p {
    position: absolute;
    top: 100%;
    opacity: 0;
  }
  /* Destello del canal por el que acaba de entrar un mensaje. */
  .canales i {
    position: absolute;
    top: 0;
    width: 48px;
    height: 48px;
    border-radius: 50%;
    background: var(--color);
    animation: estallar 0.9s var(--curva) both;
  }
  button {
    position: relative;
    display: grid;
    place-items: center;
    padding: 0;
    border-radius: 50%;
    background: var(--sup-0);
    box-shadow: 0 0 26px -3px var(--canal);
    transition:
      scale 0.25s cubic-bezier(0.3, 1.6, 0.5, 1),
      box-shadow 0.25s;
  }
  button:hover,
  button:focus-visible {
    scale: 1.16;
    box-shadow: 0 0 46px 2px var(--canal);
  }
  button:active {
    scale: 0.96;
  }
  li:has(button:hover, button:focus-visible) {
    z-index: 900 !important;
  }
  .nombre {
    position: absolute;
    top: calc(100% + 4px);
    max-width: 116px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 1px var(--e-2);
    border-radius: var(--radio-md);
    background: color-mix(in srgb, var(--sup-0) 74%, transparent);
    font-size: 12px;
    font-weight: 600;
    color: var(--tinta);
  }
  /* No cabe a la vista, pero sigue nombrando al botón. */
  .chico .nombre {
    opacity: 0;
  }
  .chico button:focus-visible .nombre {
    opacity: 1;
  }
  @keyframes hervir {
    0%,
    100% {
      border-radius: 47% 53% 58% 42% / 52% 44% 56% 48%;
    }
    33% {
      border-radius: 58% 42% 45% 55% / 45% 57% 43% 55%;
    }
    66% {
      border-radius: 43% 57% 52% 48% / 58% 47% 53% 42%;
    }
  }
  @keyframes estallar {
    from {
      opacity: 0.9;
    }
    to {
      opacity: 0;
      scale: 3.4;
    }
  }
</style>
