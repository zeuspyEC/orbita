<!-- El cielo de Órbita: gas en remolino con la luz de cada canal alrededor de un solo sol. Se dibuja en la tarjeta
     gráfica; sin ella queda el fondo fijo de `--nebulosa`. -->
<script lang="ts" module>
  import { camara, LEJOS, mirar, radioDe } from "./camara";

  const VERTICE = "attribute vec2 p;void main(){gl_Position=vec4(p,0.,1.);}";
  const COLOR = `precision highp float;
uniform vec2 sol;
uniform vec3 golpe;  // edad del último destello, fuerza y canal
uniform vec4 camara; // seno y coseno del cabeceo, seno y coseno del giro
uniform vec3 campo;  // el color del fondo según el tema
uniform float t, radio, astro;
const float LEJOS = ${LEJOS.toFixed(2)};

// Solo enteros pequeños: con decimales, cada gráfica redondea distinto y el gas sale con cortes.
float mezcla(float x) { return mod((34. * x + 1.) * x, 289.); }
float azar(vec2 p) { p = mod(floor(p), 289.); return fract(mezcla(mezcla(p.x) + p.y) / 41.); }
float ruido(vec2 p) {
  vec2 i = floor(p), f = fract(p);
  f = f * f * f * (f * (f * 6. - 15.) + 10.);
  return mix(mix(azar(i), azar(i + vec2(1, 0)), f.x), mix(azar(i + vec2(0, 1)), azar(i + 1.), f.x), f.y);
}
const mat2 GIRO = mat2(.8, .6, -.6, .8);
float nube(vec2 p) {
  float v = 0., a = .5;
  for (int i = 0; i < 4; i++) { v += a * ruido(p); p = GIRO * p * 2.03 + 7.1; a *= .5; }
  return v / .94;
}
float hilos(vec2 p) {
  float v = 0., a = .6;
  for (int i = 0; i < 4; i++) { float n = 1. - abs(2. * ruido(p) - 1.); v += a * n * n * n; p = GIRO * p * 2.1 + 3.7; a *= .5; }
  return v;
}
vec3 canal(float n) {
  return n < .5 ? vec3(.02, 1., .42) : n < 1.5 ? vec3(.05, .22, 1.) : n < 2.5 ? vec3(1., .07, .42) : n < 3.5 ? vec3(.01, .90, 1.) : vec3(.10, .58, 1.);
}
float estrellas(vec2 g, float corte) {
  vec2 e = fract(g) - .5;
  float a = azar(floor(g) + 3.1);
  vec2 d = vec2(azar(g + 9.), azar(g + 21.)) - .5;
  return step(corte, a) * smoothstep(.11, 0., length(e - d * .7)) * (.6 + .4 * sin(t * (1. + a * 3.) + a * 90.));
}
void main() {
  vec2 s = (gl_FragCoord.xy - sol) / radio;
  // El rayo de este punto de la pantalla, hasta el disco inclinado.
  vec3 v = vec3(s, LEJOS);
  vec3 n = vec3(camara.z * 1., -camara.x * camara.w, camara.y * camara.w);
  float toca = LEJOS * n.z / max(dot(v, n), .12);
  vec3 c3 = v * toca - vec3(0., 0., LEJOS);
  float y1 = c3.y * camara.y + c3.z * camara.x;
  float z1 = -c3.y * camara.x + c3.z * camara.y;
  vec2 p = vec2(c3.x * camara.w - z1 * camara.z, y1);
  float r = length(p);

  float frente = golpe.x * 1.1;
  float onda = golpe.y * exp(-pow((r - frente) * 9., 2.)) * exp(-golpe.x * .9);
  p *= 1. - onda * .14;
  // Cuanto más cerca del sol, más se enrosca.
  float ang = atan(p.y, p.x) + 2.5 * log(r + .12) - t * .035;
  vec2 q = vec2(cos(ang), sin(ang)) * r;
  // El gas se deforma con su propio movimiento.
  vec2 w = vec2(nube(q * 2.6 + t * .05), nube(q * 2.6 + 5.2 - t * .04));
  vec2 k = vec2(nube(q * 3.4 + 2.8 * w + vec2(1.7, 9.2) + t * .07), nube(q * 3.4 + 2.8 * w + vec2(8.3, 2.8) - t * .06));
  float gas = nube(q * 3.2 + 2.6 * k);
  float hilo = hilos(q * 2.6 + 2.1 * k + w);

  // Cinco brazos, uno por canal, con vacío negro entre ellos.
  float b = ang + (k.x - .5) * 1.5 + (w.y - .5) * .9;
  float cual = mod(b * .7957747, 5.); // 5 brazos en una vuelta
  vec3 tono = mix(canal(floor(cual)), canal(mod(floor(cual) + 1., 5.)), smoothstep(.25, .75, fract(cual)));
  float brazo = mix(.5 + .5 * cos(b * 5.), 1., exp(-r * 3.));
  brazo = mix(.02, 1., brazo * brazo);
  float borde = exp(-r * r * 1.05);
  vec3 calor = mix(vec3(1., .52, .16), tono, smoothstep(.12, .62, r + (k.y - .5) * .3));

  vec3 c = vec3(0.); // negro puro: en una pantalla AMOLED, apagado
  float denso = gas * smoothstep(.34, .9, gas);
  c += calor * denso * brazo * borde * 1.7;
  // Los pliegues brillan como tubos de neón: blanco en el centro, color alrededor.
  c += calor * pow(hilo, 3.) * brazo * borde * 1.7 + vec3(1.) * pow(hilo, 9.) * brazo * borde * 1.3;
  // Vetas de polvo oscuro.
  c *= 1. - .72 * smoothstep(.50, .74, nube(q * 5. + 3. * k.yx + 11.)) * smoothstep(.1, .3, r);
  // Cúmulos que giran con el disco, y estrellas lejanas que no.
  c += mix(tono, vec3(1.), .7) * (estrellas(q * 34., .86) + estrellas(q * 61., .90) * .7) * brazo * borde * 1.3;
  c += vec3(.8, .86, 1.) * estrellas(s * 23. + camara.zx * 3., .93) * .6;
  c += (canal(golpe.z) * 1.6 + .4) * onda * (.35 + hilo);

  // De noche el gas es luz sobre el fondo; de día, tinta de color en agua.
  float dia = step(.5, campo.g);
  float carga = max(c.r, max(c.g, c.b));
  vec3 papel = campo * campo;
  vec3 tinta = papel * mix(vec3(1.), c / max(carga, .001) * .9 + .1, 1. - exp(-carga * 3.2));

  // El sol: la única luz cálida, con superficie y corona.
  float d = length(s), l = d / astro;
  float rayos = nube(vec2(abs(atan(s.y, s.x)) * 2.2 + 10., l * 1.4 - t * .35));
  c += vec3(1., .50, .13) * exp(-max(l - 1., 0.) * 1.35) * (.12 + rayos * rayos * 1.9) * .8;
  c += vec3(1., .42, .10) * .012 / (d * d + .05);
  // El color final se compone antes del sol, que tapa lo que tiene detrás.
  c = c * (2.51 * c + .03) / (c * (2.43 * c + .59) + .14);
  c = pow(c, vec3(.80));
  c = mix(1. - (1. - c) * (1. - campo), mix(sqrt(tinta), vec3(1., .80, .42), .75 * exp(-max(l - 1., 0.) * 1.5)), dia);
  if (l < 1.) {
    float z = sqrt(1. - l * l);
    vec2 g = s / astro / (.55 + z) * 2.1 + vec2(t * .05, 0.);
    float f = nube(g * 2. + 1.8 * vec2(nube(g * 2.4 + t * .09), nube(g * 2.4 + 8. - t * .07)));
    vec3 cara = mix(vec3(1., .40, .06), vec3(1., .80, .36), smoothstep(.28, .62, f));
    cara = mix(cara, vec3(1., .86, .52), smoothstep(.3, 1., z) * .5);
    cara *= .42 + .5 * z;
    cara *= 1.38;
    cara = cara * (2.51 * cara + .03) / (cara * (2.43 * cara + .59) + .14);
    c = mix(c, pow(cara, vec3(.80)), smoothstep(1., .97, l));
  }
  gl_FragColor = vec4(c + (azar(gl_FragCoord.xy) - .5) / 140. * step(.004, c.r + c.g + c.b), 1.);
}`;
  const CANAL = { whatsapp: 0, facebook: 1, instagram: 2, tiktok: 3, messenger: 4 };
</script>

<script lang="ts">
  import type { Canal } from "./api";
  import { CUADRO, alDespertar, despertar as despertarCielo, despierto } from "./descanso";

  interface Props {
    /** Al cambiar, sale una onda desde el sol con el color del canal. */
    destello?: { canal: Canal; n: number } | null;
    /** Deja de moverse cuando algo la tapa: no gasta batería. */
    quieta?: boolean;
  }
  let { destello = null, quieta = false }: Props = $props();

  /** Un lienzo que perdió la tarjeta no se recupera siempre: se pone otro. */
  let lienzos = $state(0);
  let perdidas: number[] = [];
  let golpe = { en: -99, canal: 0 };
  let cambio = 0;
  let despertar = () => {};
  $effect(() => {
    if (destello) {
      golpe = { en: performance.now() / 1000, canal: CANAL[destello.canal] };
      // Llegó un mensaje: vale la pena verlo aunque nadie haya tocado nada.
      despertarCielo(5_000);
    }
    void quieta;
    cambio = performance.now() / 1000;
    despertar();
  });

  function dibujar(lienzo: HTMLCanvasElement) {
    const gl = lienzo.getContext("webgl", { alpha: false, antialias: false, failIfMajorPerformanceCaveat: true });
    if (!gl) return;
    const programa = gl.createProgram();
    for (const [tipo, texto] of [[gl.VERTEX_SHADER, VERTICE], [gl.FRAGMENT_SHADER, COLOR]] as const) {
      const s = gl.createShader(tipo);
      if (!s) return;
      gl.shaderSource(s, texto);
      gl.compileShader(s);
      gl.attachShader(programa, s);
    }
    gl.linkProgram(programa);
    if (!gl.getProgramParameter(programa, gl.LINK_STATUS)) return;
    gl.useProgram(programa);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.bindAttribLocation(programa, 0, "p");
    gl.vertexAttribPointer(gl.getAttribLocation(programa, "p"), 2, gl.FLOAT, false, 0, 0);
    const u = (n: string) => gl.getUniformLocation(programa, n);
    const uCampo = u("campo");
    const [uSol, uGolpe, uCamara, uT, uRadio, uAstro] = [u("sol"), u("golpe"), u("camara"), u("t"), u("radio"), u("astro")];

    const sinMovimiento = matchMedia("(prefers-reduced-motion: reduce)");
    // Su propio reloj: al volver de un descanso sigue donde estaba, sin saltos.
    let tiempo = 40;
    let escala = 0.75;
    let cuadro = 0;
    let antes = 0;
    let lentos = 0;
    let [x, y, radio, astro, proporcion] = [0.5, 0.5, 400, 60, 0.8];

    // El teléfono le quita la tarjeta a la página cuando pasa al fondo, y a veces ni avisa. Se esconde enseguida, para que no
    // tape todo de blanco, y al volver se dibuja otro. Si se pierde sin parar, queda el fondo fijo.
    let perdido = false;
    const perder = () => {
      if (!perdido) {
        perdido = true;
        cancelAnimationFrame(cuadro);
        delete lienzo.dataset.lista;
        lienzo.style.display = "none";
        despertar = () => {};
      }
      if (document.hidden) return;
      perdidas = [...perdidas.filter((p) => performance.now() - p < 60_000), performance.now()];
      if (perdidas.length <= 4) setTimeout(() => lienzos++, 150);
    };
    const volver = () => {
      if (!document.hidden && (perdido || gl.isContextLost())) perder();
    };
    const pintar = (ms: number) => {
      cuadro = 0;
      if (gl.isContextLost()) return perder();
      const ahora = ms / 1000;
      const edad = ahora - golpe.en;
      const sigue = !sinMovimiento.matches && despierto() && (!quieta || edad < 3 || ahora - cambio < 2.5);
      if (sigue && ms - antes < CUADRO) return pedir();
      // Si la tarjeta no llega, menos detalle antes que tirones.
      if (sigue && antes && ms - antes > 55 && ms - antes < 400 && ++lentos > 12 && escala > 0.25) {
        escala *= 0.75;
        lentos = 0;
      }
      tiempo += Math.min(0.1, (ms - antes) / 1000);
      antes = ms;
      const { clientWidth: an, clientHeight: al } = lienzo;
      const [w, h] = [Math.max(1, Math.round(an * escala)), Math.max(1, Math.round(al * escala))];
      if (lienzo.width !== w || lienzo.height !== h) {
        lienzo.width = w;
        lienzo.height = h;
        gl.viewport(0, 0, w, h);
      }
      const sol = document.querySelector<HTMLElement>("[data-sol]");
      const escena = sol?.parentElement?.getBoundingClientRect();
      if (sol && escena?.width && an && al) {
        x = (escena.x + escena.width / 2) / an;
        y = 1 - (escena.y + escena.height / 2) / al;
        radio = radioDe(escena.width, escena.height);
        astro = sol.offsetWidth / 2;
        proporcion = escena.height / escena.width;
      }
      mirar(ms, proporcion, quieta);
      const [rojo = 0, verde = 0, azul = 0] = (getComputedStyle(lienzo).backgroundColor.match(/[\d.]+/g) ?? []).map(Number);
      gl.uniform3f(uCampo, rojo / 255, verde / 255, azul / 255);
      gl.uniform2f(uSol, x * w, y * h);
      gl.uniform1f(uRadio, radio * escala * camara.cerca);
      gl.uniform1f(uAstro, astro / radio);
      gl.uniform4f(uCamara, Math.sin(camara.cabeceo), Math.cos(camara.cabeceo), Math.sin(camara.giro), Math.cos(camara.giro));
      gl.uniform3f(uGolpe, Math.min(edad, 20), edad < 5 && !sinMovimiento.matches ? 1 : 0, golpe.canal);
      gl.uniform1f(uT, tiempo);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      lienzo.dataset.lista = String(escala);
      if (sigue) pedir();
    };
    const pedir = () => {
      cuadro ||= requestAnimationFrame(pintar);
    };
    despertar = pedir;
    const tamano = new ResizeObserver(pedir);
    tamano.observe(lienzo);
    // Al cambiar de tema, también si está en pausa.
    const tema = new MutationObserver(pedir);
    tema.observe(document.documentElement, { attributeFilter: ["data-tema"] });
    const dejar = alDespertar(pedir);
    lienzo.addEventListener("webglcontextlost", perder);
    document.addEventListener("visibilitychange", volver);
    addEventListener("pageshow", volver);
    pedir();
    return () => {
      cancelAnimationFrame(cuadro);
      despertar = () => {};
      tamano.disconnect();
      tema.disconnect();
      dejar();
      lienzo.removeEventListener("webglcontextlost", perder);
      document.removeEventListener("visibilitychange", volver);
      removeEventListener("pageshow", volver);
      gl.getExtension("WEBGL_lose_context")?.loseContext();
    };
  }
</script>

{#key lienzos}<canvas {@attach dibujar} aria-hidden="true"></canvas>{/key}

<style>
  canvas {
    position: absolute;
    inset: 0;
    z-index: -1;
    background-color: var(--sup-0);
    width: 100%;
    height: 100%;
    opacity: 0;
    transition: opacity 1.2s;
  }
  canvas:global([data-lista]) {
    opacity: 1;
  }
</style>
