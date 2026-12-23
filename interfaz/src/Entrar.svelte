<script lang="ts">
  import Canal from "./Canal.svelte";
  import Galaxia from "./Galaxia.svelte";
  import { camara, proyectar, radioDe } from "./camara";
  import { orbitar } from "./orbitar";
  import { SinSesion, pedir } from "./api";

  let { aviso, estreno, entro }: { aviso: string; estreno: boolean; entro: () => void } = $props();
  let empresa = $state("");
  let nombre = $state("");
  let correo = $state("");
  let clave = $state("");
  let error = $state("");
  let enviando = $state(false);

  async function enviar(e: SubmitEvent) {
    e.preventDefault();
    enviando = true;
    error = "";
    try {
      if (estreno) await pedir("estreno", { empresa, nombre, correo, clave });
      else await pedir("entrar", { correo, clave });
      entro();
    } catch (x) {
      error = x instanceof SinSesion ? "El correo o la contraseña no son correctos" : (x as Error).message;
      if (!estreno) clave = "";
    } finally {
      enviando = false;
    }
  }

  const CUERPOS = ["whatsapp", "facebook", "instagram", "tiktok", "messenger"] as const;
  /** Los canales recorren el disco en la misma perspectiva que la galaxia. */
  function mover(nodo: HTMLElement, t: number) {
    const u = radioDe(nodo.clientWidth, nodo.clientHeight);
    nodo.querySelectorAll("span").forEach((s, i) => {
      const a = i * 2.5 + 0.4 - t * (0.26 - i * 0.035);
      const r = 0.42 + i * 0.135;
      const p = proyectar(Math.cos(a) * r, Math.sin(a) * r, 0);
      s.style.transform = `translate(${p.x * u}px, ${p.y * u}px) scale(${p.escala ** 1.6})`;
      s.style.zIndex = p.fondo < 0 ? "2" : "0";
      const d = Math.hypot(p.x, p.y) || 1;
      s.style.setProperty("--lx", `${50 - (p.x / d) * 42}%`);
      s.style.setProperty("--ly", `${50 - (p.y / d) * 42}%`);
    });
    // La tarjeta también está en la escena: gira un poco con la mirada.
    if (tarjeta) tarjeta.style.transform = `perspective(1100px) rotateY(${camara.giro * 16}deg) rotateX(${(0.9 - camara.cabeceo) * 9}deg)`;
  }
  let tarjeta: HTMLFormElement;
</script>

<main class="noche">
  <Galaxia />
  <!-- Todo gira alrededor de ti: cada satélite es un canal. -->
  <div class="sistema" aria-hidden="true" {@attach orbitar(mover)}>
    <i data-sol></i>
    {#each CUERPOS as c (c)}<span style:--color="var(--{c})"><Canal de={c} lado={68} /></span>{/each}
  </div>
  <form bind:this={tarjeta} onsubmit={enviar}>
    <h1><img src="/icono.svg" alt="" width="44" height="44" />órbita</h1>
    {#if aviso && !error}<p class="aviso" role="status">{aviso}</p>{/if}
    {#if estreno}
      <p class="aviso">Crea tu cuenta. Todo se queda en esta PC.</p>
      <label>
        Tu negocio
        <input autocomplete="organization" required maxlength="80" bind:value={empresa} />
      </label>
      <label>
        Tu nombre
        <input autocomplete="name" required maxlength="80" bind:value={nombre} />
      </label>
    {/if}
    <label>
      Correo
      <input type="email" autocomplete="username" required maxlength="254" bind:value={correo} />
    </label>
    <label>
      Contraseña
      <input type="password" autocomplete={estreno ? "new-password" : "current-password"} required minlength={estreno ? 10 : undefined} maxlength="256" aria-describedby={estreno ? "regla" : undefined} bind:value={clave} />
    </label>
    {#if estreno}<p class="aviso" id="regla">Al menos 10 letras o números. No hay forma de recuperarla por correo: guárdala.</p>{/if}
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    <button class="boton" disabled={enviando}>{enviando ? "Un momento…" : estreno ? "Crear cuenta" : "Entrar"}</button>
  </form>
</main>

<style>
  main {
    position: relative;
    display: grid;
    align-items: center;
    justify-items: end;
    height: 100%;
    padding: 24px clamp(24px, 11vw, 190px);
    isolation: isolate;
    overflow: hidden auto;
    background: var(--nebulosa), var(--sup-0);
  }
  .sistema {
    position: absolute;
    inset: 0 42% 0 0;
  }
  .sistema i,
  .sistema span {
    position: absolute;
    top: 50%;
    left: 50%;
  }
  .sistema i {
    z-index: 1;
    width: 170px;
    height: 170px;
    translate: -50% -50%;
    background: radial-gradient(circle at 38% 32%, #fff0cf, #ffc45c 42%, #ff8a1f 100%);
    box-shadow:
      0 0 40px rgb(255 176 58 / 0.8),
      0 0 150px rgb(255 138 31 / 0.55);
    animation: hervir 9s ease-in-out infinite;
  }
  .sistema span {
    margin: -34px;
    will-change: transform;
  }
  .sistema span {
    border-radius: 50%;
    box-shadow: 0 0 50px -4px var(--color);
  }
  .sistema span::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: 50%;
    background:
      radial-gradient(circle at var(--lx) var(--ly), rgb(255 226 170 / 0.6), transparent 38%),
      radial-gradient(circle at var(--lx) var(--ly), transparent 50%, rgb(0 0 0 / 0.78) 100%);
  }
  :global(:has(> canvas[data-lista])) .sistema i {
    background: none;
    box-shadow: none;
  }
  form {
    position: relative;
    /* Los canales pasan por detrás: nada tapa los campos ni el botón. */
    z-index: 3;
    display: grid;
    gap: var(--e-4);
    width: min(400px, 100%);
    padding: var(--e-6) var(--e-6) var(--e-6);
    border-radius: var(--radio-lg);
    background: rgb(0 0 0 / 0.74);
    backdrop-filter: blur(22px) saturate(1.5);
    animation: acercar 0.9s var(--curva);
  }
  /* El borde es un tubo de neón con todas las redes, y la luz lo recorre. */
  form::before,
  form::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    padding: 2px;
    background: conic-gradient(from var(--vuelta), var(--whatsapp), var(--tiktok), var(--messenger), var(--facebook), var(--instagram), var(--ambar), var(--whatsapp));
    mask:
      linear-gradient(#000 0 0) content-box exclude,
      linear-gradient(#000 0 0);
    pointer-events: none;
    animation: recorrer 9s linear infinite;
  }
  form::after {
    filter: blur(14px);
    opacity: 0.75;
  }
  @property --vuelta {
    syntax: "<angle>";
    inherits: false;
    initial-value: 0deg;
  }
  @keyframes recorrer {
    to {
      --vuelta: 360deg;
    }
  }
  h1 {
    display: flex;
    align-items: center;
    gap: var(--e-3);
    margin-bottom: var(--e-2);
    font: 600 24px/1 var(--fuente);
    letter-spacing: -0.01em;
  }
  label {
    display: grid;
    gap: var(--e-2);
    font-weight: 600;
  }
  input {
    height: 50px;
    padding: 0 var(--e-4);
    border: 1.5px solid var(--tenue);
    border-radius: var(--radio-lg);
    background: rgb(0 0 0 / 0.6);
    font-size: 15px;
    transition: border-color 0.2s;
  }
  input:focus {
    border-color: var(--canal);
  }
  .boton {
    min-height: 52px;
    margin-top: var(--e-1);
    border-radius: var(--radio-lg);
    font-size: 15px;
  }
  .aviso {
    color: var(--tenue);
  }
  .error {
    color: var(--peligro);
    animation: negar 0.35s;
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
  @keyframes acercar {
    from {
      opacity: 0;
      scale: 0.94;
      translate: 0 24px;
    }
  }
  @keyframes negar {
    25% {
      translate: -7px;
    }
    75% {
      translate: 7px;
    }
  }
  @media (max-width: 799px) {
    main {
      justify-items: center;
    }
    .sistema {
      right: 0;
    }
  }
</style>
