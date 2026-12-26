// La lanza `pruebas-interfaz.sh`. Todo lo que se ve aquí es inventado.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { createInterface } from "node:readline";
import puppeteer from "puppeteer-core";

const capturas = process.argv[2];
const U = `http://${process.env.ORBITA_ESCUCHA}`;
const ejecutable = ["target/debug/orbita-servidor.exe", "target/debug/orbita-servidor"].find(existsSync);
const chrome = process.env.CHROME ?? "C:/Program Files/Google/Chrome/Application/chrome.exe";

let servidor;
async function encender() {
  servidor = spawn(ejecutable, ["servir"], { stdio: ["ignore", "pipe", "inherit"] });
  await once(createInterface(servidor.stdout), "line");
}
async function apagar() {
  const fin = once(servidor, "exit");
  servidor.kill();
  await fin;
}

/** Simula mensajes recibidos. Devuelve cuándo se supo que quedó guardado. */
function emisor(conversacion) {
  const p = spawn(process.env.DEMO, ["mensaje", String(conversacion)], { stdio: ["pipe", "pipe", "inherit"] });
  const lineas = createInterface(p.stdout);
  return {
    async recibir(texto) {
      p.stdin.write(`${texto}\n`);
      await once(lineas, "line");
      return performance.now();
    },
    fin: () => p.stdin.end(),
  };
}

const problemas = [];
let hechas = 0;
async function caso(nombre, f) {
  const t = performance.now();
  try {
    await f();
  } catch (e) {
    const p = (await nav.pages()).at(-1);
    await p.screenshot({ path: `${capturas}/fallo.png` });
    const n = await p.evaluate(() => ["globo", "fila", "mas", "vacio"].map((c) => [c, document.querySelectorAll(`.${c}`).length]));
    throw new Error(`«${nombre}»: ${n.join(" · ")} · ${problemas.join(" · ")} (ver ${capturas}/fallo.png)`, { cause: e });
  }
  hechas++;
  console.log(`  bien  ${nombre} (${Math.round(performance.now() - t)} ms)`);
}

await encender();
const nav = await puppeteer.launch({ executablePath: chrome, headless: true, args: ["--no-first-run"] });
try {
  const p = await nav.newPage();
  p.setDefaultTimeout(10_000);
  let corte = false;
  p.on("pageerror", (e) => problemas.push(`excepción: ${e.message}`));
  p.on("console", (m) => {
    // Chrome anota toda respuesta 401; aquí se provocan a propósito. Con el servidor apagado, también los cortes.
    const esperado = /status of 401/.test(m.text()) || corte;
    if (["error", "warn"].includes(m.type()) && !esperado) problemas.push(`consola: ${m.text()}`);
  });
  p.on("response", (r) => r.status() >= 400 && r.status() !== 401 && problemas.push(`${r.status()} ${r.url()}`));

  const texto = (s) => p.$eval(s, (e) => e.textContent.trim());
  const cuantos = (s) => p.$$eval(s, (v) => v.length);
  const hasta = (f, ...a) => p.waitForFunction(f, { timeout: 10_000, polling: "raf" }, ...a);
  const pausa = (ms) => new Promise((r) => setTimeout(r, ms));
  const vista = async (t) => {
    await p.waitForSelector("nav button");
    await p.evaluate((x) => [...document.querySelectorAll("nav button")].find((b) => b.textContent.includes(x)).click(), t);
  };
  const abrir = async (nombre) => {
    await hasta((n) => [...document.querySelectorAll(".fila .nombre")].some((e) => e.textContent === n), nombre);
    await p.evaluate((n) => {
      [...document.querySelectorAll(".fila")].find((e) => e.querySelector(".nombre").textContent === n).click();
    }, nombre);
    await hasta((n) => document.querySelector("section h2")?.textContent === n && document.querySelector(".globo"), nombre);
  };
  const entrar = async (correo, clave) => {
    await p.waitForSelector("input[type=email]");
    await p.$eval("input[type=email]", (e) => e.select());
    await p.type("input[type=email]", correo);
    await p.type("input[type=password]", clave);
    await p.click("form button");
  };
  /** Lo que está en «Más opciones». Al elegir, se cierra; el tema y los avisos la dejan abierta. */
  const opcion = async (etiqueta) => {
    if (!(await p.$("#mas-opciones:popover-open"))) await p.click("[aria-label='Más opciones']");
    await p.waitForSelector(`#mas-opciones:popover-open [aria-label^='${etiqueta}']`);
    // Quieto antes de pulsar: mientras se acomodaba, el clic caía en la opción de al lado (GitHub, 25-dic).
    await p.waitForFunction((s) => {
      const y = document.querySelector(s)?.getBoundingClientRect().top;
      const quieto = y !== undefined && y === window.__alto;
      window.__alto = y;
      return quieto && !document.querySelector("#mas-opciones").getAnimations({ subtree: true }).some((a) => a.playState === "running");
    }, { timeout: 10_000, polling: 100 }, `#mas-opciones [aria-label^='${etiqueta}']`);
    await p.click(`#mas-opciones [aria-label^='${etiqueta}']`);
  };
  const abajo = () => p.$eval(".panel", (e) => Math.round(e.scrollHeight - e.scrollTop - e.clientHeight));

  await p.setViewport({ width: 1366, height: 768 });
  await caso("entrar: clave equivocada y correcta", async () => {
    await p.goto(U);
    await entrar("duena@ejemplo", "clave equivocada");
    await p.waitForSelector("form [role=alert]");
    assert.match(await texto("form [role=alert]"), /no son correctos/);
    await p.screenshot({ path: `${capturas}/entrar.png` });
    await entrar("duena@ejemplo", "clave de ejemplo");
    await p.waitForSelector(".fila");
  });

  await caso("si el equipo le quita la gráfica a la página, el cielo vuelve solo", async () => {
    const hay = await p.evaluate(() => !!document.querySelector("canvas[data-lista]"));
    if (!hay) return console.log("        (este Chrome no dibuja el cielo: no se puede probar aquí)");
    await p.evaluate(() => {
      window.viejo = document.querySelector("canvas");
      window.viejo.getContext("webgl").getExtension("WEBGL_lose_context").loseContext();
    });
    await hasta(() => { const c = document.querySelector("canvas"); return c !== window.viejo && c?.dataset.lista && !c.getContext("webgl").isContextLost(); });
  });

  await caso("si Órbita se actualiza con la página abierta, se recarga sola", async () => {
    await p.evaluate(() => {
      window.deAntes = true;
      document.querySelector('script[src*="/assets/index"]').setAttribute("src", "/assets/index-vieja.js");
      document.dispatchEvent(new Event("visibilitychange"));
    });
    await hasta(() => !window.deAntes && document.querySelector(".fila"));
  });

  await caso("el diseño cumple sus reglas: lista arriba, movimientos cortos y colores de la casa", async () => {
    const v = await p.evaluate(() => {
      const aside = document.querySelector("aside").getBoundingClientRect().top;
      const avisos = document.querySelector(".cortes")?.offsetHeight ?? 0;
      const lentas = [];
      for (const e of document.querySelectorAll("aside *, nav, nav *, .barra *")) {
        const s = getComputedStyle(e);
        const ms = (t) => Math.max(...t.split(",").map((x) => parseFloat(x) * (x.includes("ms") ? 1 : 1000)));
        if (ms(s.transitionDuration) > 200 || (s.animationName !== "none" && s.animationIterationCount !== "infinite" && ms(s.animationDuration) > 200)) lentas.push(e.className || e.tagName);
      }
      return {
        antes: document.querySelector(".fila").getBoundingClientRect().top - aside - avisos,
        lentas: [...new Set(lentas.map(String))],
        riel: document.querySelector("nav [aria-current] span").textContent.trim(),
        panel: document.querySelector(".turnos [aria-pressed=true] b")?.textContent.trim(),
      };
    });
    assert.ok(v.antes <= 96, `la primera fila empieza a ${v.antes} px`);
    assert.deepEqual(v.lentas, []);
    if (v.panel) assert.equal(v.riel, v.panel, "el riel y el panel cuentan lo mismo");
  });

  await caso("bajar por la lista carga todo, sin repetidos", async () => {
    await vista("Esperando");
    await hasta(() => /^\d+$/.test(document.querySelector("nav [aria-current] span")?.textContent));
    const total = Number(await texto("nav [aria-current] span"));
    assert.ok(total > 50, "hacen falta varias páginas");
    await hasta((n) => {
      const l = document.querySelector(".lista");
      l.scrollTop = l.scrollHeight;
      return document.querySelectorAll(".fila").length >= n;
    }, total);
    await pausa(300);
    const nombres = await p.$$eval(".fila .nombre", (v) => v.map((e) => e.textContent));
    assert.equal(nombres.length, total);
    assert.equal(new Set(nombres).size, total);
  });

  await caso("llegar al final mientras se actualiza no deja la lista a medias", async () => {
    await p.reload(); // sin nada en memoria
    await p.waitForSelector(".fila");
    await p.setRequestInterception(true);
    const lento = (r) => setTimeout(() => r.continue(), r.url().includes("/api/conversaciones") ? 500 : 0);
    p.on("request", lento);
    await vista("Esperando"); // empieza a actualizar
    await p.$eval(".lista", (e) => (e.scrollTop = e.scrollHeight));
    await hasta(() => document.querySelectorAll(".fila").length > 50);
    p.off("request", lento);
    await pausa(600);
    await p.setRequestInterception(false);
  });

  await caso("las cuatro vistas abren y coinciden con su contador", async () => {
    for (const v of ["Atendiendo", "Resueltos", "Grupos", "Esperando"]) {
      await vista(v);
      await hasta(() => !document.querySelector(".esqueleto") && document.querySelector(".fila"));
      const n = Number(await texto("nav [aria-current] span"));
      const filas = await cuantos(".fila"); // las que ya se habían cargado siguen ahí
      assert.ok(filas >= Math.min(n, 50) && filas <= n, `${v}: ${filas} de ${n}`);
    }
  });

  await caso("Esperando separa a quién le toca escribir, sin perder a nadie", async () => {
    const pulsar = (n) => p.click(`.turnos button:nth-child(${n})`);
    const listo = () => hasta(() => !document.querySelector(".esqueleto") && document.querySelector(".fila"));
    await vista("Esperando");
    await listo();
    assert.equal(await cuantos(".resumen.espera"), await cuantos(".fila"), "a todos les falta respuesta");
    await pulsar(2);
    await hasta(() => document.querySelector(".fila") && !document.querySelector(".resumen.espera"));
    const n = Number(await texto(".turnos button:nth-child(2) b"));
    assert.ok(n > 0 && (await cuantos(".fila")) === Math.min(n, 50));
    assert.equal(await cuantos("nav [aria-current]"), 1, "sigue marcada «Esperando»");
    await p.screenshot({ path: `${capturas}/ya-respondiste.png` });
    await pulsar(1);
    await hasta(() => document.querySelector(".resumen.espera"));
  });

  await caso("buscar sin tildes, por teléfono y sin resultado", async () => {
    const buscar = async (t, n) => {
      await p.$eval("input[type=search]", (e) => e.select());
      await p.type("input[type=search]", t);
      await hasta((x) => !document.querySelector(".esqueleto") && document.querySelectorAll(".fila").length === x, n);
    };
    await buscar("SOFIA nanduti 11", 1);
    assert.equal(await texto(".fila .nombre"), "Sofía Ñandutí 11");
    await buscar("999000001037", 1);
    await buscar("%", 0);
    await buscar("nadie se llama así", 0);
    assert.match(await texto(".lista .vacio"), /Nadie coincide/);
    await vista("Esperando");
    await hasta(() => document.querySelectorAll(".fila").length >= 50);
  });

  await caso("historial: empieza abajo, sube sin saltos y llega al principio", async () => {
    await abrir("Lucía Benítez");
    await pausa(300);
    assert.ok((await abajo()) <= 1, "empieza en el último mensaje");
    const antes = await cuantos(".globo");
    const y = await p.evaluate(() => {
      const panel = document.querySelector(".panel");
      panel.scrollTop = 300;
      const borde = panel.getBoundingClientRect().top;
      window.ancla = [...document.querySelectorAll(".globo")].find((g) => g.getBoundingClientRect().top >= borde);
      return window.ancla.getBoundingClientRect().top;
    });
    await hasta((n) => document.querySelectorAll(".globo").length > n, antes);
    await pausa(100);
    const salto = Math.abs((await p.evaluate(() => window.ancla.getBoundingClientRect().top)) - y);
    assert.ok(salto <= 2, `lo que se leía se movió ${salto} px`);
    await hasta(() => {
      document.querySelector(".panel").scrollTop = 0;
      return document.querySelectorAll(".globo").length === 400;
    });
    await hasta(() => document.querySelector(".panel .mas").textContent.includes("Aquí empieza"));
    const fechas = await p.$$eval(".panel h3", (v) => v.map((e) => e.textContent));
    assert.equal(new Set(fechas).size, fechas.length, "cada día aparece una vez");
    assert.equal(await p.$$eval(".globo", (v) => v.filter((e) => e.textContent.includes("Mensaje eliminado")).length), 1);
  });

  const otro = emisor(await p.evaluate(() => history.state.conversacion.id));
  const ultimoDice = (t) => hasta((x) => [...document.querySelectorAll(".globo")].at(-1).textContent.includes(x), t);
  await caso("foto y audio: se ven, se oyen, y lo que falta se descarga al pedirlo", async () => {
    await p.$eval(".panel", (e) => (e.scrollTop = e.scrollHeight));
    await p.waitForSelector(".panel audio");
    await hasta(() => [...document.querySelectorAll(".panel audio")].some((a) => Math.abs(a.duration - 1) < 0.1));
    await hasta(() => [...document.querySelectorAll(".panel img")].some((i) => i.naturalWidth > 100));
    // Lo que dice la nota de voz se lee, y si se oyó mal se avisa.
    const oidos = await p.$$eval(".panel .oido", (v) => v.map((e) => e.textContent.trim()));
    assert.ok(oidos.some((t) => t === "Buenas, quería saber si la mesa de roble la entregan armada."), oidos.join("|"));
    assert.ok(oidos.length < 2 || oidos.some((t) => t.startsWith("Puede tener errores. Parece decir:")), oidos.join("|"));
    const fotos = await p.$$eval(".panel img", (v) => v.length);
    const boton = () => p.evaluate(() => {
      const b = [...document.querySelectorAll(".panel button")].find((b) => b.textContent.startsWith("Descargar"));
      b?.scrollIntoView({ block: "center" });
      b?.click();
      return b?.textContent;
    });
    assert.equal(await boton(), "Descargar · 30 KB");
    await hasta(() => document.querySelector(".panel").textContent.includes("Descargando…"));
    await once(spawn(process.env.DEMO, ["archivo"], { stdio: "inherit" }), "exit");
    await hasta((n) => document.querySelectorAll(".panel img").length === n + 1, fotos);
    await hasta(() => [...document.querySelectorAll(".panel img")].at(-1).naturalWidth > 100);
    await pausa(300);
    assert.equal(await p.evaluate(() => document.querySelector("main").getBoundingClientRect().top), 0, "la página no se corre");
    await p.screenshot({ path: `${capturas}/adjuntos.png` });
  });

  await caso("mensaje en vivo: aparece solo, rápido y como texto", async () => {
    await p.$eval(".panel", (e) => (e.scrollTop = e.scrollHeight));
    await pausa(100);
    const demoras = [];
    for (let i = 0; i < 5; i++) {
      const t = await otro.recibir(`en vivo ${i}`);
      await ultimoDice(`en vivo ${i}`);
      demoras.push(Math.round(performance.now() - t));
      await pausa(350);
    }
    console.log(`        del guardado a la pantalla: ${demoras.join(", ")} ms`);
    assert.ok(Math.max(...demoras) < 1500);
    assert.ok((await abajo()) <= 1, "sigue abajo");
    await otro.recibir('<img src=x onerror="window.roto=1"><b>hola</b>');
    await ultimoDice("<b>hola</b>");
    assert.equal(await p.evaluate(() => window.roto), undefined);
    assert.equal(await cuantos(".globo p img"), 0);
    assert.equal(await texto(".fila .nombre"), "Lucía Benítez", "sube al primer lugar");
  });

  await caso("avisos: se encienden a mano y solo suenan si nadie mira", async () => {
    await p.evaluate(() => {
      window.avisados = [];
      window.Notification = class {
        static permission = "default";
        static requestPermission = async () => (window.Notification.permission = "granted");
        constructor(titulo, o) {
          window.avisados.push([titulo, o.body, this]);
        }
        close() {}
      };
    });
    const mirando = (si) => p.evaluate((x) => (document.hasFocus = () => x), si);
    const avisados = () => p.evaluate(() => window.avisados.map((a) => a.slice(0, 2)));
    await mirando(false);
    await otro.recibir("antes de encender");
    await ultimoDice("antes de encender");
    await pausa(400);
    assert.deepEqual(await avisados(), []);
    await opcion("Avisarme");
    await p.waitForSelector("[aria-label='Avisarme cuando alguien escriba'][aria-pressed=true]");
    await otro.recibir("¿sigue en pie?");
    await hasta(() => window.avisados.length === 1);
    assert.deepEqual(await avisados(), [["Lucía Benítez", "¿sigue en pie?"]]);
    await mirando(true);
    await otro.recibir("ya la estoy viendo");
    await ultimoDice("ya la estoy viendo");
    await pausa(400);
    assert.equal((await avisados()).length, 1, "mirando no suena");
    await opcion("Avisarme");
    await p.waitForSelector("[aria-label='Avisarme cuando alguien escriba'][aria-pressed=false]");
  });

  await caso("si se está leyendo arriba, avisa en vez de mover", async () => {
    await p.$eval(".panel", (e) => (e.scrollTop = 900));
    await pausa(150);
    await otro.recibir("mientras lees");
    await p.waitForSelector(".nuevos");
    assert.equal(await p.$eval(".panel", (e) => e.scrollTop), 900);
    await p.click(".nuevos");
    await hasta(() => {
      const e = document.querySelector(".panel");
      return e.scrollHeight - e.scrollTop - e.clientHeight < 2 && !document.querySelector(".nuevos");
    });
  });

  await caso("servidor caído: avisa, y al volver recupera lo perdido", async () => {
    corte = true;
    await apagar();
    await p.waitForSelector(".corte");
    await otro.recibir("durante el corte");
    await encender();
    await hasta(() => !document.querySelector(".corte"));
    await ultimoDice("durante el corte");
    corte = false;
  });
  otro.fin();

  await caso("lo ya abierto se ve al instante, aunque el servidor tarde", async () => {
    await abrir("Marcos Duarte");
    await abrir("Lucía Benítez");
    await p.setRequestInterception(true);
    const lento = (r) => setTimeout(() => r.continue(), r.url().includes("/api/") ? 1500 : 0);
    p.on("request", lento);
    const ms = await p.evaluate(async () => {
      const t = performance.now();
      [...document.querySelectorAll(".fila")].find((e) => e.querySelector(".nombre").textContent === "Marcos Duarte").click();
      while (!(document.querySelector("section h2")?.textContent === "Marcos Duarte" && document.querySelector(".globo")))
        await new Promise(requestAnimationFrame);
      return performance.now() - t;
    });
    console.log(`        reabrir una conversación: ${Math.round(ms)} ms`);
    assert.ok(ms < 300);
    assert.ok((await abajo()) <= 1, "empieza en el último mensaje");
    await vista("Grupos");
    await vista("Esperando");
    assert.ok((await cuantos(".fila")) > 0, "la lista no vuelve a quedar en blanco");
    p.off("request", lento);
    await pausa(1600);
    await p.setRequestInterception(false);
  });

  await caso("grupo: con su nombre y el de quienes escriben", async () => {
    await vista("Grupos");
    await abrir("Proveedores de madera");
    const autores = new Set(await p.$$eval(".globo b", (v) => v.map((e) => e.textContent)));
    assert.ok(autores.has("Lucía Benítez"), [...autores].join(", "));
    await vista("Esperando");
  });

  await caso("una petición que falla se repite sola", async () => {
    await p.setRequestInterception(true);
    corte = true;
    const roto = (r) => (r.url().includes("/api/") ? r.abort() : r.continue());
    p.on("request", roto);
    await vista("Resueltos");
    await p.waitForSelector(".lista [role=alert]");
    p.off("request", roto);
    await p.setRequestInterception(false);
    await hasta(() => !document.querySelector(".lista [role=alert]") && document.querySelector(".fila"));
    corte = false;
    await vista("Esperando");
  });

  await caso("WhatsApp desconectado: se dice al momento y se quita al volver", async () => {
    const poner = async (como) => once(spawn(process.env.DEMO, ["conexion", como]), "exit");
    assert.equal(await cuantos(".corte"), 0);
    await poner("caida");
    await p.waitForSelector(".corte", { timeout: 5000 });
    assert.match(await texto(".corte"), /los mensajes no entran/);
    await p.screenshot({ path: `${capturas}/desconectado.png` });
    await poner("conectada");
    await hasta(() => !document.querySelector(".corte"));
  });

  const axe = createRequire(import.meta.url).resolve("axe-core/axe.min.js");
  await caso("cuatro tamaños y tres ambientes: sin desbordes y accesible", async () => {
    await p.setBypassCSP(true); // solo para poder cargar el analizador
    for (const tema of ["claro", "neutro", "oscuro"]) {
      await p.evaluate((t) => localStorage.setItem("tema", t), tema);
      for (const [width, height] of [[390, 844], [810, 1080], [1366, 768], [1920, 1080]]) {
        await p.setViewport({ width, height });
        await p.evaluate(() => history.replaceState(null, ""));
        await p.reload();
        await p.waitForSelector(".fila");
        await p.addScriptTag({ path: axe });
        for (const pantalla of width < 720 ? ["lista", "mapa", "chat"] : ["lista", "chat"]) {
          if (pantalla === "mapa") await p.click(".marca");
          if (pantalla === "chat") await abrir("Lucía Benítez");
          await p.evaluate(() => document.fonts.ready.then(() => {}));
          await pausa(900); // que terminen las entradas: a medio aparecer el contraste es menor
          const sobra = await p.evaluate(() => document.documentElement.scrollWidth - innerWidth);
          assert.ok(sobra <= 0, `${width} ${pantalla}: sobran ${sobra} px`);
          const fallos = await p.evaluate(async () =>
            (await window.axe.run()).violations.map(
              (v) => `${v.id} (${v.impact}): ${v.nodes.slice(0, 3).map((n) => n.target + " " + n.any[0]?.message).join(" | ")}`,
            ),
          );
          assert.deepEqual(fallos, [], `${width} ${tema} ${pantalla}`);
          await p.screenshot({ path: `${capturas}/${pantalla}-${width}-${tema}.png` });
          if (pantalla !== "chat") continue;
          await p.click("[aria-label='Ficha del cliente']");
          await p.waitForSelector("dialog[open] textarea");
          await pausa(450);
          const enFicha = await p.evaluate(async () =>
            (await window.axe.run("dialog[open]")).violations.map((v) => `${v.id}: ${v.nodes.slice(0, 3).map((n) => `${n.target} ${n.any[0]?.message}`).join(" | ")}`),
          );
          assert.deepEqual(enFicha, [], `${width} ${tema} ficha`);
          assert.ok(await p.$eval("dialog[open]", (e) => e.scrollWidth <= e.clientWidth), `${width} ficha: no cabe`);
          await p.screenshot({ path: `${capturas}/ficha-${width}-${tema}.png` });
          await p.keyboard.press("Escape");
          await hasta(() => !document.querySelector("dialog[open]"));
        }
      }
    }
  });

  await caso("el tema elegido sigue tras recargar, y cabe en el teléfono más pequeño", async () => {
    await p.setViewport({ width: 320, height: 568 });
    await p.evaluate(() => history.replaceState(null, ""));
    await p.reload();
    await p.waitForSelector(".fila");
    for (const esperado of ["neutro", "claro", "oscuro"]) {
      await opcion("Tema:");
      await hasta((t) => document.documentElement.dataset.tema === t, esperado);
      await p.evaluate(() => history.replaceState(null, ""));
      await p.reload();
      await p.waitForSelector(".fila");
      assert.equal(await p.evaluate(() => document.documentElement.dataset.tema), esperado);
    }
    if (!(await p.$("#mas-opciones:popover-open"))) await p.click("[aria-label='Más opciones']");
    await p.waitForSelector("#mas-opciones:popover-open");
    const caja = await p.$eval("#mas-opciones", (e) => e.getBoundingClientRect().toJSON());
    assert.ok(caja.left >= 0 && caja.right <= 320 && caja.top >= 0 && caja.bottom <= 568, "el menú cabe entero");
    await p.screenshot({ path: `${capturas}/opciones-320.png` });
    await p.keyboard.press("Escape");
    for (const abierta of [false, true]) {
      if (abierta) await abrir("Lucía Benítez");
      await pausa(900);
      assert.ok((await p.evaluate(() => document.documentElement.scrollWidth - innerWidth)) <= 0);
      await p.screenshot({ path: `${capturas}/pequeno-${abierta ? "chat" : "lista"}.png` });
    }
  });

  await caso("lo guardado en el navegador, viejo o dañado, no rompe la pantalla", async () => {
    await p.setViewport({ width: 1366, height: 768 });
    await abrir("Lucía Benítez");
    const id = await p.evaluate(() => history.state.conversacion.id);
    // Como lo dejó una versión anterior: se vuelve a pedir y se abre.
    await p.evaluate((id) => history.replaceState({ conversacion: { id, canal: "whatsapp", tipo: "individual", estado: "esperando" } }, ""), id);
    await p.reload();
    await hasta(() => document.querySelector("section h2")?.textContent === "Lucía Benítez" && document.querySelector(".globo"));
    for (const roto of ["{", "null", "[]", "[null]", "123"]) {
      await p.evaluate((x) => {
        for (const k of ["pais", "atajos", "avisos", "recordado", "tema"]) localStorage.setItem(k, x);
        history.replaceState({ conversacion: x }, "");
      }, roto);
      await p.reload();
      await p.waitForSelector(".fila");
    }
    await p.evaluate(() => localStorage.clear());
  });

  await caso("teléfono: «atrás» vuelve a la lista", async () => {
    await p.setViewport({ width: 390, height: 844, isMobile: true, hasTouch: true });
    await p.evaluate(() => history.replaceState(null, ""));
    await p.reload();
    await abrir("Lucía Benítez");
    assert.equal(await p.$eval("aside", (e) => getComputedStyle(e).display), "none");
    await p.click(".atras");
    await hasta(() => !document.querySelector("section header") && getComputedStyle(document.querySelector("aside")).display !== "none");
  });

  const boton = async (t) => {
    const b = (x) => [...document.querySelectorAll(".acciones button, .pide-ayuda button")].find((e) => e.textContent === x && !e.disabled);
    await p.waitForFunction(b, { timeout: 10_000 }, t);
    await p.evaluate((x) => [...document.querySelectorAll(".acciones button, .pide-ayuda button")].find((e) => e.textContent === x).click(), t);
  };
  const situacion = (t) => hasta((x) => document.querySelector("section header p")?.textContent.includes(x), t);
  const numeros = () => p.$$eval("nav span", (v) => v.map((e) => Number(e.textContent)));

  await caso("atender, resolver, reabrir por mensaje del cliente y devolver", async () => {
    await p.setViewport({ width: 1366, height: 768 });
    await p.evaluate(() => history.replaceState(null, ""));
    await p.reload();
    await vista("Esperando");
    await abrir("Marcos Duarte");
    const contadores = (esperado) =>
      hasta((x) => [...document.querySelectorAll("nav span")].map((e) => e.textContent).join() === x, esperado.join());
    const [at, es, re, gr, se] = await numeros();
    await boton("Atender");
    await situacion("La atiendes tú");
    await contadores([at + 1, es - 1, re, gr, se]);
    await hasta(() => ![...document.querySelectorAll(".fila .nombre")].some((e) => e.textContent === "Marcos Duarte"));
    await boton("Resolver");
    await situacion("Resuelta por ti");
    await contadores([at, es - 1, re + 1, gr, se]);
    const cliente = emisor(await p.evaluate(() => history.state.conversacion.id));
    await cliente.recibir("Hola de nuevo");
    cliente.fin();
    await situacion("En espera");
    await contadores([at, es, re, gr, se]);
    await boton("Atender");
    await boton("Devolver a espera");
    await situacion("En espera");
    await contadores([at, es, re, gr, se]);
  });

  await caso("ficha: se guarda, avisa si hay cambios sin guardar y aparece en Seguir", async () => {
    const campo = (t) => p.evaluateHandle((x) => [...document.querySelectorAll("dialog[open] label")].find((l) => l.textContent.trim().startsWith(x)).querySelector("input, textarea"), t);
    const pulsar = (t) => hasta((x) => {
      const b = [...document.querySelectorAll("dialog[open] button")].find((b) => b.textContent.trim() === x && !b.disabled);
      b?.click();
      return !!b;
    }, t);
    const cerrada = () => hasta(() => !document.querySelector("dialog[open]"));
    await p.click("[aria-label='Ficha del cliente']");
    await p.waitForSelector("dialog[open] textarea");
    await (await campo("Qué busca")).type("Mesa redonda");
    await (await campo("Presupuesto")).type("4500");
    await (await campo("Etiquetas")).type("Feria");
    await p.keyboard.press("Enter");
    await (await campo("Negociando")).click();
    await pulsar("Mañana");
    await (await campo("Para qué")).type("Confirmar medidas");
    await p.keyboard.press("Escape");
    await hasta(() => document.querySelector("dialog[open]")?.textContent.includes("cambios sin guardar"));
    await pausa(400);
    await p.screenshot({ path: `${capturas}/ficha.png` });
    await pulsar("Guardar");
    await cerrada();
    await hasta(() => document.querySelector("section header p").textContent.includes("Seguir el"));
    const [, , , , antes] = await numeros();

    // Otra pestaña la cambia mientras está abierta: no se pisa.
    await p.click("[aria-label='Ficha del cliente']");
    await p.waitForSelector("dialog[open] textarea");
    assert.equal(await (await campo("Presupuesto")).evaluate((e) => e.value), "4500");
    const hoy = await p.evaluate(async () => {
      const ruta = `/api/conversaciones/${history.state.conversacion.id}/ficha`;
      const f = await (await fetch(ruta)).json();
      const d = new Date();
      f.seguirEl = [d.getFullYear(), d.getMonth() + 1, d.getDate()].map((x) => String(x).padStart(2, "0")).join("-");
      const r = await fetch(ruta, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(f) });
      return r.status;
    });
    assert.equal(hoy, 200);
    await hasta((n) => Number([...document.querySelectorAll("nav span")].at(-1).textContent) === n, antes + 1);
    await (await campo("Notas")).type("No debe perderse");
    corte = true; // el rechazo 409 es a propósito
    const anotados = problemas.length;
    await pulsar("Guardar");
    await hasta(() => document.querySelector("dialog[open] [role=alert]")?.textContent.includes("cambió en otro sitio"));
    assert.equal(await (await campo("Notas")).evaluate((e) => e.value), "No debe perderse");
    problemas.splice(anotados, problemas.length, ...problemas.slice(anotados).filter((x) => !x.startsWith("409")));
    corte = false;
    await pulsar("Cerrar");
    await pulsar("Descartar");
    await cerrada();

    await vista("Seguir");
    await hasta(() => document.querySelector(".fila .quien")?.textContent.includes("Seguir hoy: Confirmar medidas"));
    await p.screenshot({ path: `${capturas}/seguir.png` });
    await p.type("[type=search]", "feria");
    await hasta(() => document.querySelectorAll(".fila").length === 1);
    await p.$eval("[type=search]", (e) => { e.value = ""; e.dispatchEvent(new Event("input", { bubbles: true })); });
    await vista("Esperando");
  });

  await caso("dice qué pide el cliente y lo quita al responder", async () => {
    const cliente = emisor(await p.evaluate(() => history.state.conversacion.id));
    await cliente.recibir("Buenas, cuál es el último precio? tengo $4500");
    await hasta(() => document.querySelectorAll(".pide li").length >= 3);
    const v = await p.$$eval(".pide li", (x) => x.map((e) => e.textContent));
    for (const t of ["Precio", "Rebaja", "Tiene hasta $4.500"]) assert.ok(v.includes(t), `${t}: ${v}`);
    // Con el envío apagado, la propuesta se copia.
    await hasta(() => document.querySelectorAll(".propuestas button").length === 2);
    assert.equal(await texto(".propuestas span"), "La mesa redonda está en $380 con la entrega incluida. Pagando en efectivo lo conversamos.");
    await nav.defaultBrowserContext().overridePermissions(U, ["clipboard-read", "clipboard-sanitized-write"]);
    const globos = await cuantos(".globo");
    await p.click(".propuestas button");
    await hasta(() => document.querySelector(".propuestas small").textContent === "Copiada");
    assert.match(await p.evaluate(() => navigator.clipboard.readText()), /^La mesa redonda/);
    assert.equal(await cuantos(".globo"), globos, "proponer no envía");
    await p.screenshot({ path: `${capturas}/pide.png` });
    cliente.fin();
  });

  await caso("tus respuestas: agregar, cambiar, quitar, y la propuesta cambia al momento", async () => {
    const D = "dialog[open]";
    const pulsar = (t, en = D) => p.evaluate((x, s) => [...document.querySelectorAll(`${s} button`)].find((b) => b.textContent.trim() === x).click(), t, en);
    const propuesta = (t) => hasta((x) => [...document.querySelectorAll(".propuestas span")].some((e) => e.textContent.includes(x)), t);
    await opcion("Tus respuestas");
    await hasta(() => document.querySelectorAll("dialog[open] li").length === 4);
    await p.select(`${D} select`, "negociable");
    await p.type(`${D} textarea`, "El precio es fijo.");
    await pulsar("Agregar");
    await propuesta("El precio es fijo.");
    await p.evaluate(() => [...document.querySelectorAll("dialog[open] li")].find((e) => e.textContent.includes("fijo")).querySelector("button").click());
    assert.equal(await p.$eval(`${D} textarea`, (e) => e.value), "El precio es fijo.");
    await p.type(`${D} textarea`, " Gracias.");
    await pulsar("Guardar cambio");
    await propuesta("El precio es fijo. Gracias.");
    const fallos = await p.evaluate(async () => (await window.axe?.run("dialog[open]"))?.violations.map((v) => `${v.id}: ${v.nodes[0].target}`) ?? "sin analizador");
    if (fallos !== "sin analizador") assert.deepEqual(fallos, []);
    await p.screenshot({ path: `${capturas}/respuestas.png` });
    await p.evaluate(() => [...document.querySelectorAll("dialog[open] li")].find((e) => e.textContent.includes("fijo")).querySelectorAll("button")[1].click());
    await pulsar("Sí, quitar");
    await hasta(() => document.querySelectorAll("dialog[open] li").length === 4 && ![...document.querySelectorAll(".propuestas span")].some((e) => e.textContent.includes("fijo")));
    await pulsar("Cerrar");
    await hasta(() => !document.querySelector("dialog[open]"));
  });

  await caso("vehículos: buscar, agregar, conectar un catálogo y verlos en la conversación", async () => {
    const D = "dialog[open]";
    const pulsar = (t) => p.evaluate((x) => [...document.querySelectorAll("dialog[open] button")].find((b) => b.textContent.trim() === x).click(), t);
    const nombres = () => p.$$eval(`${D} .cabeza b:first-child`, (v) => v.map((e) => e.textContent.trim()));
    const revisar = async () => {
      const f = await p.evaluate(async () => (await window.axe?.run("dialog[open]"))?.violations.map((v) => `${v.id}: ${v.nodes[0].target} ${v.nodes[0].any[0]?.message}`) ?? "sin analizador");
      if (f !== "sin analizador") assert.deepEqual(f, []);
    };
    await p.click("[aria-label='Tus vehículos']");
    await p.waitForSelector(`${D} .cabeza`);
    assert.equal(await cuantos(`${D} li`), 2, "el vendido no estorba");
    await p.type(`${D} [type=search]`, "nebula");
    await hasta(() => document.querySelector("dialog[open] .lista").textContent.includes("Ninguno coincide"));
    await p.click(`${D} .mas`);
    await hasta(() => document.querySelectorAll("dialog[open] li").length === 1);
    await p.$eval(`${D} [type=search]`, (e) => { e.value = ""; e.dispatchEvent(new Event("input", { bubbles: true })); });

    await pulsar("Agregar");
    await p.waitForSelector(`${D} form`);
    const campos = await p.$$(`${D} form input`);
    await campos[0].type("Marca Planeta");
    await campos[1].type("2020");
    await campos[2].type("15000");
    await revisar();
    await p.screenshot({ path: `${capturas}/vehiculo-nuevo.png` });
    await pulsar("Guardar");
    await hasta(() => [...document.querySelectorAll("dialog[open] .cabeza")].some((e) => /Planeta 2020/.test(e.textContent)));

    // Un catálogo de fuera, de mentira.
    const foto = readFileSync("docs/capturas/telefono.webp");
    const fuera = createServer((r, w) => {
      if (r.url.startsWith("/f/")) return w.end(foto);
      if (r.headers["x-clave"] !== "secreta") return w.writeHead(401).end();
      w.end(JSON.stringify({ unidades: [{ placa: "TST1", marca: "MARCA", modelo: "SATURNO", anio: 2021, precio: 18000, fotos: ["/f/1", "/f/2"] }] }));
    });
    await new Promise((r) => fuera.listen(0, "127.0.0.1", r));
    try {
      await pulsar("Conectar catálogo");
      await p.type(`${D} [type=url]`, `http://127.0.0.1:${fuera.address().port}`);
      await p.type(`${D} [type=password]`, "equivocada");
      corte = true; // Chrome anota el rechazo
      await pulsar("Comprobar y conectar");
      await hasta(() => document.querySelector("dialog[open] .error")?.textContent.includes("La clave no es correcta"));
      corte = false;
      problemas.splice(0, problemas.length, ...problemas.filter((x) => !x.startsWith("502 ")));
      await p.$eval(`${D} [type=password]`, (e) => e.select());
      await p.type(`${D} [type=password]`, "secreta");
      await pulsar("Comprobar y conectar");
      await hasta(() => [...document.querySelectorAll("dialog[open] .cabeza")].some((e) => e.textContent.includes("Marca Saturno 2021")));
      await hasta(() => document.querySelector("dialog[open] .cabeza img")?.naturalWidth > 0);
      await p.evaluate(() => [...document.querySelectorAll("dialog[open] .cabeza")].find((e) => e.textContent.includes("Saturno")).click());
      await hasta(() => document.querySelectorAll("dialog[open] .fotos img").length === 2);
      await revisar();
      await p.screenshot({ path: `${capturas}/vehiculos.png` });
      await pulsar("Cerrar");
      await hasta(() => !document.querySelector("dialog[open]"));

      const cliente = emisor(await p.evaluate(() => history.state.conversacion.id));
      await cliente.recibir("Hola, el saturno 2021 sigue disponible?");
      await hasta(() => document.querySelector(".vehiculos li")?.textContent.includes("Marca Saturno 2021"));
      await hasta(() => document.querySelector(".vehiculos img")?.naturalWidth > 0);
      const globos = await cuantos(".globo");
      await p.click(".vehiculos button");
      await hasta(() => document.querySelector(".vehiculos small").textContent.startsWith("Copiado"));
      assert.equal(await p.evaluate(() => navigator.clipboard.readText()), "Marca Saturno 2021 · $18.000");
      assert.equal(await cuantos(".globo"), globos, "no envía nada");
      await p.screenshot({ path: `${capturas}/vehiculo-chat.png` });
      cliente.fin();
    } finally {
      fuera.closeAllConnections();
      await new Promise((r) => fuera.close(r));
    }
  });

  await caso("entrar a WhatsApp: con código, rechazo, cancelar y con QR", async () => {
    const D = "dialog[open]";
    const pulsar = (t) => hasta((x) => {
      const b = [...document.querySelectorAll("dialog[open] button")].find((b) => b.textContent.trim() === x && !b.disabled);
      b?.click();
      return !!b;
    }, t);
    const dice = (t) => hasta((x) => document.querySelector("dialog[open]")?.textContent.includes(x), t);
    const conector = (como) => once(spawn(process.env.DEMO, ["vincular", como], { stdio: "inherit" }), "exit");
    const accesible = async (que) => {
      await pausa(300);
      const f = await p.evaluate(async () => (await window.axe?.run("dialog[open]"))?.violations.map((v) => `${v.id}: ${v.nodes[0].target} ${v.nodes[0].any[0]?.message}`) ?? []);
      assert.deepEqual(f, [], que);
      assert.ok(await p.$eval(D, (e) => e.scrollWidth <= e.clientWidth), `${que}: no cabe`);
      await p.screenshot({ path: `${capturas}/${que}.png` });
    };
    if (!(await p.evaluate(() => "axe" in window))) await p.addScriptTag({ path: axe });
    await opcion("Tus números");
    await p.waitForSelector(`${D} form input`);
    await p.type(`${D} form input`, "Segundo número");
    await pulsar("Agregar");
    await dice("¿Cómo quieres entrar?");
    await p.click(`${D} [value=codigo]`);
    await p.type(`${D} [type=tel]`, "0991234567");
    const anotados = problemas.length;
    corte = true; // el rechazo 400 es a propósito
    await pulsar("Pedir el código");
    await dice("Falta el código del país");
    problemas.splice(anotados, problemas.length, ...problemas.slice(anotados).filter((x) => !x.startsWith("400")));
    corte = false;
    await accesible("entrar-elegir");
    await p.$eval(`${D} [type=tel]`, (e) => { e.value = "+1 555 000 0001"; e.dispatchEvent(new Event("input", { bubbles: true })); });
    let fin = conector("rechaza");
    await pulsar("Pedir el código");
    await dice("ABCD-1234");
    await accesible("entrar-codigo");
    await fin;
    await dice("Rechazo de ejemplo");

    // Cancelar lo quita también del servidor.
    await p.click(`${D} [value=qr]`);
    await pulsar("Mostrar el QR");
    await pulsar("Cancelar");
    await dice("¿Cómo quieres entrar?");
    const id = await p.evaluate(async () => (await (await fetch("/api/conexiones")).json()).conexiones.at(-1).id);
    await hasta(async (i) => (await (await fetch(`/api/conexiones/${i}/vincular`)).json()).vinculacion === null, id);

    fin = conector("acepta");
    await pulsar("Mostrar el QR");
    await p.waitForSelector(`${D} svg path`);
    await accesible("entrar-qr");
    await p.setViewport({ width: 320, height: 568 });
    await accesible("entrar-qr-pequeno");
    await p.setViewport({ width: 1366, height: 768 });
    await fin;
    await dice("Listo, ya entraste");
    await accesible("entrar-listo");
    await pulsar("Ver mis conversaciones");
    await hasta(() => !document.querySelector("dialog[open]"));

    // Sin conector se dice, en vez de esperar para siempre.
    await opcion("Tus números");
    await p.waitForSelector(`${D} li`);
    await p.evaluate(() => [...document.querySelectorAll("dialog[open] li")].find((e) => e.textContent.includes("Segundo")).querySelector("button:last-child").click());
    await pulsar("Mostrar el QR");
    await dice("está apagado en la PC");
    await pulsar("Cerrar");
    await hasta(() => !document.querySelector("dialog[open]"));
    await opcion("Tus números");
    await p.waitForSelector(`${D} li .suave`);
    await p.click(`${D} li .suave`);
    await hasta(() => document.querySelectorAll("dialog[open] li").length === 1);
    await pulsar("Cerrar");
  });

  await caso("responder: apagado de fábrica, se enciende, sale una vez y se ve entregado", async () => {
    const caja = "[aria-label='Escribe un mensaje']";
    const entrega = (t) => hasta((x) => [...document.querySelectorAll(".propio .globo")].at(-1)?.textContent.includes(x), t);
    const pulsar = (t) => p.evaluate((x) => [...document.querySelectorAll("button")].filter((b) => b.textContent.trim() === x).at(-1).click(), t);
    assert.equal(await cuantos(caja), 0);
    await p.click(".nota button");
    await p.waitForSelector("dialog[open]");
    await p.screenshot({ path: `${capturas}/encender.png` });
    await pulsar("Encender");
    await p.waitForSelector(caja);
    const antes = await cuantos(".globo");
    // Una propuesta se pone en la caja, sin enviarse y sin pisar lo escrito.
    await p.type(caja, "Hola.");
    await p.click(".propuestas button");
    assert.equal(await p.$eval(caja, (e) => e.value), "Hola.\nLa mesa redonda está en $380 con la entrega incluida. Pagando en efectivo lo conversamos.");
    assert.equal(await cuantos(".globo"), antes, "usar una propuesta no la envía");
    await p.screenshot({ path: `${capturas}/propuesta.png` });
    await p.$eval(caja, (e) => { e.value = ""; e.dispatchEvent(new Event("input", { bubbles: true })); });
    // «/» abre tus respuestas; Intro pone la elegida en la caja, sin enviarla.
    await p.type(caja, "/mesa");
    await p.waitForSelector(".rapidas [aria-selected=true]");
    await p.screenshot({ path: `${capturas}/rapidas.png` });
    await p.keyboard.press("Enter");
    assert.match(await p.$eval(caja, (e) => e.value), /mesa redonda/);
    assert.equal(await cuantos(".rapidas"), 0);
    assert.equal(await cuantos(".globo"), antes, "elegir una respuesta no la envía");
    await p.$eval(caja, (e) => { e.value = ""; e.dispatchEvent(new Event("input", { bubbles: true })); });
    // Sin conector: queda pendiente y se dice.
    await p.type(caja, "¡Hola! Sigue disponible");
    await p.keyboard.down("Shift");
    await p.keyboard.press("Enter");
    await p.keyboard.up("Shift");
    await p.type(caja, "¿Cuándo vienes?");
    await p.evaluate(() => {
      const b = document.querySelector(".enviar");
      b.click();
      b.click();
    });
    await entrega("Pendiente");
    assert.equal(await cuantos(".globo"), antes + 1, "dos pulsaciones, un mensaje");
    assert.equal(await p.$eval(caja, (e) => e.value), "");
    await situacion("La atiendes tú");
    assert.equal(await cuantos(".pide li"), 0);
    const canal = async (como) => once(spawn(process.env.DEMO, ["canal", como]), "exit");
    await canal("rechaza");
    await entrega("No se envió");
    await p.waitForSelector(".motivo");
    await p.screenshot({ path: `${capturas}/no-salio.png` });
    await pulsar("Enviar otra vez");
    await entrega("Pendiente");
    await canal("acepta");
    await entrega("Enviado");
    // Un archivo de la PC: se reconoce por dentro, se pregunta, y lo escrito va de pie.
    const pdf = `${capturas}/cotización.pdf`;
    writeFileSync(pdf, "%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n");
    await p.type(caja, "Te paso la cotización");
    await (await p.$("input[type=file]")).uploadFile(pdf);
    await hasta(() => /el documento «cotización\.pdf» con lo que escribiste/.test(document.querySelector(".adjunto")?.textContent));
    await p.screenshot({ path: `${capturas}/adjuntar.png` });
    await pulsar("Sí, enviar");
    await hasta(() => !document.querySelector(".adjunto"));
    assert.equal(await p.$eval(caja, (e) => e.value), "", "el pie salió con el archivo");
    await entrega("cotización.pdf");
    await canal("acepta");
    await entrega("Enviado");
    // Un audio no lleva pie: lo escrito se queda en la caja.
    const nota = `${capturas}/nota.ogg`;
    writeFileSync(nota, Buffer.concat([Buffer.from("OggS"), Buffer.alloc(24), Buffer.from("OpusHead"), Buffer.alloc(64)]));
    await p.type(caja, "esto no va con el audio");
    await (await p.$("input[type=file]")).uploadFile(nota);
    await hasta(() => /el audio «nota\.ogg»\?/.test(document.querySelector(".adjunto")?.textContent));
    await pulsar("Sí, enviar");
    await hasta(() => !document.querySelector(".adjunto"));
    assert.equal(await p.$eval(caja, (e) => e.value), "esto no va con el audio");
    await canal("acepta");
    await entrega("Enviado");
    await p.$eval(caja, (e) => { e.value = ""; e.dispatchEvent(new Event("input", { bubbles: true })); });
    // Un borrador espera a que se vuelva a esa conversación.
    await p.type(caja, "a medio escribir");
    await vista("Esperando");
    await abrir("Lucía Benítez");
    assert.equal(await p.$eval(caja, (e) => e.value), "");
    await vista("Atendiendo");
    await abrir("Marcos Duarte");
    assert.equal(await p.$eval(caja, (e) => e.value), "a medio escribir");
    await p.screenshot({ path: `${capturas}/responder.png` });
    await pulsar("Apagar responder desde aquí");
    await p.waitForSelector(".nota button");
    await boton("Devolver a espera");
    await situacion("En espera");
  });

  await caso("dos personas a la vez: quien pierde recibe el aviso y deja de verla", async () => {
    const aparte = await nav.createBrowserContext();
    const q = await aparte.newPage();
    await q.goto(U);
    await q.waitForSelector("input[type=email]");
    await q.type("input[type=email]", "uno@ejemplo");
    await q.type("input[type=password]", "clave de ejemplo");
    await q.click("form button");
    const sel = (n) => [...document.querySelectorAll(".fila")].find((e) => e.querySelector(".nombre").textContent === n);
    // Ya se le respondió: está entre los que esperan al cliente.
    const respondidos = ".turnos button:nth-child(2)";
    await q.waitForSelector(respondidos);
    await q.click(respondidos);
    await q.waitForFunction(sel, { timeout: 10_000 }, "Marcos Duarte");
    await (await q.waitForFunction(sel, {}, "Marcos Duarte")).click();
    await q.waitForSelector(".acciones button");
    await boton("Atender");
    await q.waitForFunction(() => [...document.querySelectorAll(".corte")].some((e) => e.textContent.includes("otra persona")), { timeout: 10_000 });
    assert.equal(await q.$("section header"), null);
    assert.equal(await q.evaluate(sel, "Marcos Duarte").then(Boolean), false);
    await boton("Devolver a espera");
    await q.waitForFunction(sel, { timeout: 10_000 }, "Marcos Duarte");
    await aparte.close();
  });

  const enDialogo = (t) => hasta((x) => {
    const b = [...document.querySelectorAll("dialog[open] button")].find((b) => b.textContent.trim().startsWith(x) && !b.disabled);
    b?.click();
    return !!b;
  }, t);
  const diceDialogo = (t) => hasta((x) => document.querySelector("dialog[open]")?.textContent.includes(x), t);
  const dialogoBien = async (que) => {
    if (!(await p.evaluate(() => "axe" in window))) await p.addScriptTag({ path: axe });
    for (const tema of ["claro", "neutro", "oscuro"]) {
      await p.evaluate((t) => (document.documentElement.dataset.tema = t), tema);
      for (const [width, height] of [[320, 568], [390, 844], [1366, 768]]) {
        await p.setViewport({ width, height });
        await pausa(250);
        const f = await p.evaluate(async () => (await window.axe.run("dialog[open]")).violations.map((v) => `${v.id}: ${v.nodes.slice(0, 3).map((n) => `${n.target} ${n.any[0]?.message}`).join(" | ")}`));
        assert.deepEqual(f, [], `${que} ${width} ${tema}`);
        assert.ok(await p.$eval("dialog[open]", (e) => e.clientWidth > 200), `${que} ${width}: no se ve`);
        assert.ok(await p.$eval("dialog[open]", (e) => e.scrollWidth <= e.clientWidth), `${que} ${width}: no cabe`);
        // Lo que se espera que haga ahora es una sola cosa, y ninguna pestaña se corta.
        const v = await p.evaluate(() => {
          const d = [...document.querySelectorAll("dialog[open]")].at(-1);
          const seVe = (e) => e.checkVisibility();
          return {
            principales: [...d.querySelectorAll(".boton:not(.suave, .terciario, .peligro)")].filter(seVe).map((e) => e.textContent.trim()),
            cortadas: [...d.querySelectorAll(".partes button")].filter((e) => e.scrollWidth > e.clientWidth + 1).length,
          };
        });
        assert.ok(v.principales.length <= 1, `${que} ${width}: varias acciones principales: ${v.principales}`);
        assert.equal(v.cortadas, 0, `${que} ${width}: pestañas cortadas`);
        if (tema === "oscuro") await p.screenshot({ path: `${capturas}/${que}-${width}.png` });
      }
    }
  };
  const canalAcepta = () => once(spawn(process.env.DEMO, ["canal", "acepta"]), "exit");
  const solas = () => p.$eval(".palanca", (e) => e.getAttribute("aria-checked"));
  const conversacionAbierta = () => p.evaluate(() => history.state.conversacion.id);

  await caso("automáticas: nacen apagadas, se prueban sin enviar y piden confirmar al encender", async () => {
    await p.setViewport({ width: 1366, height: 768 });
    // Sin conversación abierta: en el teléfono taparía la lista.
    await p.evaluate(() => history.replaceState(null, ""));
    await p.reload();
    await vista("Esperando");
    await p.waitForSelector(".palanca:not(:disabled)");
    assert.equal(await solas(), "false");
    // Sin saber qué contestar, encender lleva a crearlo.
    await p.click(".palanca");
    await enDialogo("Encender");
    await enDialogo("Crear respuestas");
    await enDialogo("Qué contesta");
    await hasta(() => document.querySelectorAll("dialog[open] .reglas li").length >= 5);
    await dialogoBien("flujos-reglas");
    await enDialogo("Probar");
    await p.type("dialog[open] textarea", "Hola, sigue disponible el Cometa?");
    await enDialogo("¿Qué contestaría?");
    await hasta(() => [...document.querySelectorAll("dialog[open] .ensayo .globo")].some((e) => e.textContent.includes("Cometa")));
    await dialogoBien("flujos-probar");
    await p.$eval("dialog[open] textarea", (e) => { e.value = "me puedes explicar la filosofía de Kant"; e.dispatchEvent(new Event("input", { bubbles: true })); });
    await p.click("dialog[open] .si input"); // ya había escrito antes
    await enDialogo("¿Qué contestaría?");
    // Si no entiende, pregunta: no se queda callada.
    await diceDialogo("No te entendí bien");
    // Le cuenta algo suyo y no pide nada: eso lo ve una persona.
    await p.$eval("dialog[open] textarea", (e) => { e.value = "mi hijo está enfermo"; e.dispatchEvent(new Event("input", { bubbles: true })); });
    await enDialogo("¿Qué contestaría?");
    await diceDialogo("No contestaría nada");
    await enDialogo("Cómo trabaja");
    // Sin el modelo, ofrece descargarlo y dice cuánto pesa; no baja nada solo.
    await hasta(() => document.querySelector("dialog[open] #titulo-voz")?.parentElement.textContent.includes("Se descargan 629 MB"));
    const voz = await p.evaluate(() => fetch("/api/voz").then((r) => r.json()));
    assert.deepEqual([voz.sePuede, voz.lista, voz.bajando, voz.bytes], [true, false, false, 0]);
    await p.waitForSelector("dialog[open] [type=time]");
    await p.evaluate(() => {
      const poner = (e, v) => { e.value = v; e.dispatchEvent(new Event("input", { bubbles: true })); e.dispatchEvent(new Event("change", { bubbles: true })); };
      const [abre, cierra] = document.querySelectorAll("dialog[open] [type=time]");
      poner(abre, "00:00");
      poner(cierra, "00:00");
      document.querySelectorAll("dialog[open] .dia[aria-pressed=false]").forEach((e) => e.click());
      poner(document.querySelector("dialog[open] [type=number]"), "5");
    });
    await enDialogo("Guardar");
    await diceDialogo("Guardado");
    await dialogoBien("flujos-general");
    await enDialogo("Cerrar");
    await hasta(() => !document.querySelector("dialog[open]"));
    await p.click(".palanca");
    await diceDialogo("todos los que escriban");
    await dialogoBien("flujos-encender");
    await enDialogo("Ahora no");
    assert.equal(await solas(), "false", "decir que no, no enciende");
    await p.click(".palanca");
    await enDialogo("Encender");
    await hasta(() => document.querySelector(".palanca").getAttribute("aria-checked") === "true");
  });

  await caso("automáticas: contesta sola una vez, y si no sabe llama y se calla", async () => {
    await abrir("Carla Ortiz");
    const cliente = emisor(await conversacionAbierta());
    const solos = () => p.$$eval(".propio .globo", (v) => v.filter((e) => e.textContent.includes("Automático")).length);
    assert.equal(await solos(), 0);
    await cliente.recibir("Hola, cuánto cuesta el Cometa?");
    await p.waitForFunction(() => [...document.querySelectorAll(".propio .globo")].some((e) => e.textContent.includes("Automático") && e.textContent.includes("Cometa")), { timeout: 30_000 });
    for (let i = 0; i < 4; i++) await canalAcepta();
    await hasta(() => [...document.querySelectorAll(".propio .globo")].at(-1).textContent.includes("Enviado"));
    const n = await solos();
    await pausa(7000);
    assert.equal(await solos(), n, "no vuelve a contestar lo mismo");
    await p.screenshot({ path: `${capturas}/automatica.png` });
    await cliente.recibir("mi hijo está enfermo"); // No pide nada: lo ve una persona.
    await p.waitForFunction(() => document.querySelector(".pide-ayuda")?.textContent.includes("Necesita tu ayuda"), { timeout: 30_000 });
    assert.equal(await solos(), n, "no inventa una respuesta");
    await hasta(() => /1 te necesita/.test(document.querySelector(".solas").textContent));
    await p.screenshot({ path: `${capturas}/ayuda.png` });
    await boton("Dejar que Órbita siga");
    await hasta(() => !document.querySelector(".pide-ayuda"));
    cliente.fin();
  });

  await caso("automáticas: se apagan en un solo chat, y queda escrito qué hizo", async () => {
    await abrir("Iván Rojas");
    await p.select(".sola select", "apagado");
    await hasta(() => document.querySelector(".sola select")?.value === "apagado" && !document.querySelector(".sola select").disabled);
    const cliente = emisor(await conversacionAbierta());
    const antes = await cuantos(".globo");
    await cliente.recibir("Cuánto cuesta el Lucero?");
    await pausa(9000);
    assert.equal(await cuantos(".globo"), antes + 1, "solo está lo que escribió el cliente");
    cliente.fin();
    await p.click("[aria-label='Ajustar las respuestas automáticas']");
    await enDialogo("Qué hizo");
    await hasta(() => document.querySelectorAll("dialog[open] .reglas li").length >= 2);
    assert.match(await texto("dialog[open] .reglas"), /Carla Ortiz/);
    assert.doesNotMatch(await texto("dialog[open] .reglas"), /Iván Rojas/);
    await dialogoBien("flujos-hecho");
    await enDialogo("Cerrar");
    await hasta(() => !document.querySelector("dialog[open]"));
    await p.setViewport({ width: 1366, height: 768 });
    await p.click(".palanca");
    await hasta(() => document.querySelector(".palanca").getAttribute("aria-checked") === "false");
  });

  await caso("ignorar: con su motivo, sale de las listas y se recupera", async () => {
    await abrir("Iván Rojas");
    await p.click("[aria-label='Ficha del cliente']");
    await enDialogo("Ignorar a este cliente");
    await dialogoBien("ignorar");
    await enDialogo("Nos compró a nosotros");
    await hasta(() => document.querySelector(".sola")?.textContent.includes("Lo ignoras: nos compró a nosotros"));
    await p.setViewport({ width: 1366, height: 768 });
    await vista("Esperando");
    await hasta(() => document.querySelector(".fila") && ![...document.querySelectorAll(".fila .nombre")].some((e) => e.textContent === "Iván Rojas"));
    await vista("Resueltos");
    await p.waitForSelector(".turnos button:nth-child(2)");
    await p.click(".turnos button:nth-child(2)");
    await hasta(() => document.querySelectorAll(".fila").length === 1 && document.querySelector(".fila").textContent.includes("Ignorado: nos compró a nosotros"));
    await p.screenshot({ path: `${capturas}/ignorados.png` });
    await abrir("Iván Rojas");
    await boton("Dejar de ignorarlo");
    await hasta(() => document.querySelector(".sola select"));
    await hasta(() => !document.querySelector(".fila"));
    await p.click(".turnos button:nth-child(1)");
  });

  await caso("escribir a varios: se prepara en pausa, pide confirmar y se puede parar", async () => {
    await p.click("[aria-label='Ajustar las respuestas automáticas']");
    await enDialogo("Escribir a varios");
    await enDialogo("Preparar un envío");
    await p.waitForSelector("dialog[open] form");
    await p.select("dialog[open] form select", "todos");
    await hasta(() => document.querySelectorAll("dialog[open] .gente input").length >= 2);
    await p.evaluate(() => [...document.querySelectorAll("dialog[open] .gente input")].slice(0, 2).forEach((e) => e.click()));
    await dialogoBien("varios-clientes");
    await enDialogo("Preparar para 2");
    await hasta(() => /En pausa · 0 de 2/.test(document.querySelector("dialog[open] li")?.textContent));
    await enDialogo("Empezar");
    await diceDialogo("Se escribirá a 2 por tu WhatsApp");
    await dialogoBien("varios");
    await enDialogo("No");
    await hasta(() => /En pausa/.test(document.querySelector("dialog[open] li")?.textContent));
    await enDialogo("Empezar");
    await enDialogo("Sí, empezar");
    await hasta(() => /Enviando/.test(document.querySelector("dialog[open] li")?.textContent));
    await enDialogo("Pausar");
    await hasta(() => /En pausa/.test(document.querySelector("dialog[open] li")?.textContent));
    await enDialogo("Cerrar");
    await hasta(() => !document.querySelector("dialog[open]"));
  });

  const cerrarVentana = async () => {
    await p.setViewport({ width: 1366, height: 768 });
    await enDialogo("Cerrar");
    await hasta(() => !document.querySelector("dialog[open]"));
  };

  await caso("iniciar conversaciones: cada número con lo que se sabe, se revisa y sale de uno en uno", async () => {
    await p.click("[aria-label='Iniciar conversaciones']");
    await p.waitForSelector("dialog[open] .tel");
    await p.type("dialog[open] .tel", "0990000001");
    await p.type("dialog[open] .nom", "Ana");
    await p.type("dialog[open] .ctx", "le interesa el Cometa, NO DECIRLE que es urgente");
    await enDialogo("Otro número");
    // Pegar una lista crea un renglón por persona.
    await p.evaluate(() => {
      const d = new DataTransfer();
      d.setData("text", "0990000002 Beto, busca algo económico\n0990000003");
      [...document.querySelectorAll("dialog[open] .tel")].at(-1).dispatchEvent(new ClipboardEvent("paste", { clipboardData: d, bubbles: true, cancelable: true }));
    });
    await hasta(() => document.querySelectorAll("dialog[open] .filas li").length === 3);
    assert.deepEqual(await p.$$eval("dialog[open] .nom", (v) => v.map((e) => e.value)), ["Ana", "Beto", ""]);
    await dialogoBien("iniciar");
    await enDialogo("Ver los 3 mensajes");
    await hasta(() => document.querySelectorAll("dialog[open] .previas .globos").length === 3);
    const globos = await p.$$eval("dialog[open] .globos", (v) => v.map((o) => [...o.querySelectorAll("textarea")].map((e) => e.value)));
    // Un globo por mensaje: ni espacios en medio ni la pregunta pegada a otra frase.
    assert.ok(globos.every((g) => g.length > 1 && g.every((t) => t && !/\n\s*\n|[.!] ¿/.test(t))), JSON.stringify(globos));
    const mensajes = globos.map((g) => g.join(" "));
    assert.match(mensajes[0], /Ana/);
    assert.match(mensajes[0], /Cometa/);
    assert.match(mensajes[1], /Beto/);
    assert.equal(new Set(mensajes).size, 3, "a cada quien, lo suyo");
    assert.ok(!mensajes.some((t) => /DECIRLE|urgente/.test(t)), "la nota no se envía");
    await dialogoBien("iniciar-revisar");
    // Uno se deja fuera.
    await p.click("dialog[open] .previas > li:last-child [type=checkbox]");
    await enDialogo("Escribirle a 2");
    await diceDialogo("Sale uno por vez");
    await enDialogo("Sí, empezar");
    await diceDialogo("Lo que ya empezaste");
    await hasta(() => /0 de 2|1 de 2/.test(document.querySelector("dialog[open] .curso li")?.textContent));
    await enDialogo("Pausar");
    await hasta(() => /En pausa/.test(document.querySelector("dialog[open] .curso li")?.textContent));
    await cerrarVentana();
  });

  await caso("avance: la visita se confirma, se ve a quién le toca y cómo vamos", async () => {
    await vista("Esperando");
    await abrir("Carla Ortiz");
    const conversacion = await conversacionAbierta();
    await p.click("[aria-label='Ficha del cliente']");
    await p.waitForSelector("dialog[open] [type=datetime-local]");
    await p.$eval("dialog[open] [type=datetime-local]", (e) => {
      const d = new Date(Date.now() + 86_400_000);
      const dos = (n) => String(n).padStart(2, "0");
      e.value = `${d.getFullYear()}-${dos(d.getMonth() + 1)}-${dos(d.getDate())}T10:00`;
      e.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await dialogoBien("ficha-visita");
    await p.setViewport({ width: 1366, height: 768 });
    await enDialogo("Guardar");
    await hasta(() => /Viene mañana a las/.test(document.querySelector(".visita")?.textContent));
    await p.screenshot({ path: `${capturas}/visita.png` });
    // Reservó un vehículo y mandó un comprobante: sale arriba, con lo que falta y cómo confirmarlo, y el vehículo lo dice.
    await once(spawn(process.env.DEMO, ["trato", String(conversacion)], { stdio: "inherit" }), "exit");
    await p.click("[aria-label='Citas y avance']");
    await hasta(() => /Carla Ortiz/.test(document.querySelector("dialog[open] .cita")?.textContent));
    await p.waitForSelector("dialog[open] .espera"); // Los pagos llegan en otra petición, a veces después de las citas.
    const trato = await p.$eval("dialog[open] .espera", (e) => e.textContent.replace(/\s+/g, " "));
    for (const dice of ["Carla Ortiz · Marca Lucero 2012", "Por verificar", "Precio $4.100", "lleva $500", "faltan $3.600", "papeles incluidos", "«Carla depositó los 300»"]) assert(trato.includes(dice), `${dice}: ${trato}`);
    await enDialogo("Historial");
    await hasta(() => document.querySelectorAll("dialog[open] .espera ol li").length >= 4 && /quiero reservarlo/.test(document.querySelector("dialog[open] .espera ol").textContent));
    await dialogoBien("citas");
    // Hoy no se atiende: se dice por qué, queda a la vista y se quita con un toque.
    await enDialogo("Hoy no atiendo");
    await p.type("dialog[open] input[maxlength='200']", "Tenemos un programa en el patio");
    await dialogoBien("dia-cerrado");
    await enDialogo("Guardar");
    await diceDialogo("No atiendes · Tenemos un programa en el patio");
    await dialogoBien("citas-dia-cerrado");
    await enDialogo("Quitar");
    await hasta(() => !document.querySelector("dialog[open] .cerrado") && /Hoy no atiendo/.test(document.querySelector("dialog[open]").textContent));
    await enDialogo("Ponerme al día");
    // Ensaya catorce respuestas por cliente, y aquí el servidor va sin optimizar.
    await p.waitForFunction(() => document.querySelector("dialog[open] li input"), { timeout: 30_000 });
    assert.equal(await p.$$eval("dialog[open] li input", (v) => v.filter((e) => e.checked).length), 0, "nadie viene elegido");
    await p.click("dialog[open] li input");
    await dialogoBien("al-dia");
    await enDialogo("Contestarles a 1");
    await diceDialogo("Se le escribirá a 1");
    await enDialogo("Sí, empezar");
    // Al empezar y al parar vuelve a ensayar a todos: el mismo margen que al abrir.
    const alEmpezar = Date.now();
    await p.waitForFunction(() => document.querySelector("dialog[open]")?.textContent.includes("Faltan 1."), { timeout: 30_000 });
    console.log(`        ensayar a todos otra vez, sin optimizar: ${Date.now() - alEmpezar} ms`);
    await enDialogo("Parar");
    await p.waitForFunction(() => !document.querySelector("dialog[open] .enfila"), { timeout: 30_000 });
    await enDialogo("Lo que sigue");
    await diceDialogo("Sale una persona por vez");
    await hasta(() => !document.querySelector("dialog[open]").textContent.includes("Cargando"));
    await dialogoBien("lo-que-sigue");
    await enDialogo("Cómo vamos");
    await diceDialogo("La meta es 83");
    await dialogoBien("como-vamos");
    await p.setViewport({ width: 1366, height: 768 });
    await enDialogo("Citas");
    await enDialogo("Cancelar");
    await hasta(() => /Cancelada/.test(document.querySelector("dialog[open] .pasada")?.textContent));
    await cerrarVentana();
    await hasta(() => !document.querySelector(".visita"));
    assert.equal(await conversacionAbierta(), conversacion);
  });

  await caso("ponerme al día: dice qué necesita cada cliente y sigue ahí hasta que se atiende", async () => {
    await vista("Esperando");
    await abrir("Carla Ortiz");
    const conversacion = await conversacionAbierta();
    const cliente = emisor(conversacion);
    await cliente.recibir("necesito la copia de la matrícula, por favor");
    // Medio minuto por si sigue escribiendo; la barra lo dice y lleva a la lista.
    await p.waitForFunction(() => /necesita/.test(document.querySelector(".cortes")?.textContent), { timeout: 90_000, polling: 500 });
    await p.evaluate(() => {
      const todos = document.querySelector(".cortes .todos");
      if (![...document.querySelectorAll(".cortes button")].some((b) => b.textContent === "Ponerme al día")) todos?.click();
    });
    await hasta(() => [...document.querySelectorAll(".cortes button")].some((b) => b.textContent === "Ponerme al día"));
    await p.evaluate(() => [...document.querySelectorAll(".cortes button")].find((b) => b.textContent === "Ponerme al día").click());
    // Ya tenía otro pendiente: el nuevo entra en la lista abierta, que se relee cada medio minuto.
    await p.waitForFunction(
      () => [...document.querySelectorAll("dialog[open] .pendientes li")].some((x) => /Carla Ortiz/.test(x.textContent) && /Quiere la copia de la matrícula/.test(x.textContent)),
      { timeout: 90_000, polling: 500 },
    );
    await dialogoBien("ponerme-al-dia");
    await p.setViewport({ width: 1366, height: 768 });
    await p.click("dialog[open] .pendientes [aria-label='Ya lo atendí: Carla Ortiz']");
    await hasta(() => !/Carla Ortiz/.test(document.querySelector("dialog[open] .pendientes")?.textContent ?? ""));
    await cerrarVentana();
    cliente.fin();
  });

  await caso("con ganas: quien está listo para comprar se ve en su lista, con el motivo", async () => {
    await vista("Esperando");
    await abrir("Tomás Ayala 2");
    const cliente = emisor(await conversacionAbierta());
    await cliente.recibir("necesito un carro urgente para trabajar, ya tengo la plata, dónde quedan? puedo ir hoy");
    await hasta(() => /Ganas \d+ de 100/.test(document.querySelector("section header p")?.textContent));
    await p.evaluate(() => [...document.querySelectorAll(".turnos button")].find((b) => b.textContent.includes("Con ganas")).click());
    await hasta(() => [...document.querySelectorAll(".fila")].some((f) => f.querySelector(".nombre").textContent === "Tomás Ayala 2" && /urge/.test(f.querySelector(".ganas")?.title)));
    // A la derecha, junto al nombre: cuánto interés (tres barritas) y de qué carro se habla.
    await cliente.recibir("me interesa el Cometa, tiene fotos?");
    await hasta(() => {
      const f = [...document.querySelectorAll(".fila")].find((f) => f.querySelector(".nombre").textContent === "Tomás Ayala 2");
      return f?.querySelectorAll(".ganas b.si").length === 3 && /Cometa/.test(f.querySelector(".quiere")?.textContent);
    });
    await p.screenshot({ path: `${capturas}/con-ganas.png` });
    cliente.fin();
  });

  await caso("sesión perdida: vuelve a la entrada sin dejar nada a la vista", async () => {
    await p.setViewport({ width: 1366, height: 768 });
    await p.reload();
    await abrir("Carla Ortiz");
    await nav.deleteMatchingCookies({ url: U, name: "orbita" });
    await vista("Grupos");
    await p.waitForSelector("form");
    assert.match(await texto("form [role=status]"), /sesión terminó/);
    assert.equal(await cuantos(".globo, .fila"), 0);
  });

  await caso("un vendedor no ve lo de otro; salir cierra", async () => {
    await entrar("uno@ejemplo", "clave de ejemplo");
    await p.waitForSelector("nav");
    await vista("Resueltos");
    await p.waitForSelector(".quien");
    // «Interesado · Vende Uno»: antes del nombre puede ir en qué va el cliente.
    const quienes = new Set(await p.$$eval(".quien", (v) => v.map((e) => e.textContent.trim().split(" · ").pop())));
    assert.deepEqual([...quienes], ["Vende Uno"]);
    await opcion("Cerrar sesión");
    await p.waitForSelector("form");
    await p.goto(U);
    await p.waitForSelector("form");
    assert.equal(await cuantos(".fila"), 0);
  });

  await caso("contraseña: pide la actual, cierra las otras sesiones y la vieja deja de valer", async () => {
    // Otra sesión abierta de la misma persona, en otro navegador: tiene que quedar fuera.
    const otro = await nav.createBrowserContext();
    const q = await otro.newPage();
    await q.goto(U);
    await q.waitForSelector("input[type=email]");
    await q.type("input[type=email]", "uno@ejemplo");
    await q.type("input[type=password]", "clave de ejemplo");
    await q.click("form button");
    await q.waitForSelector("nav");
    await entrar("uno@ejemplo", "clave de ejemplo");
    await p.waitForSelector("nav");
    const cambiar = async (actual, nueva, repetida = nueva) => {
      await opcion("Cambiar la contraseña");
      await p.waitForSelector("dialog[open] input");
      const [a, b, c] = await p.$$("dialog[open] input[type=password]");
      for (const [e, t] of [[a, actual], [b, nueva], [c, repetida]]) {
        await e.click({ count: 3 });
        await e.type(t);
      }
      await p.click("dialog[open] button:not([type=button])");
    };
    const anotados = problemas.length;
    await cambiar("clave de ejemplo", "otra clave nueva", "otra clave distinta");
    await hasta(() => /no coinciden/.test(document.querySelector("dialog[open] [role=alert]")?.textContent));
    await p.keyboard.press("Escape");
    await cambiar("no es la mía", "otra clave nueva");
    await hasta(() => /actual no es esa/.test(document.querySelector("dialog[open] [role=alert]")?.textContent));
    // El 400 se provocó: Chrome lo anota como respuesta y también en la consola.
    problemas.splice(anotados, problemas.length, ...problemas.slice(anotados).filter((x) => !x.startsWith("400") && !/status of 400/.test(x)));
    await p.keyboard.press("Escape");
    await cambiar("clave de ejemplo", "otra clave nueva");
    await hasta(() => /cambiada/.test(document.querySelector("dialog[open] h2")?.textContent));
    await p.screenshot({ path: `${capturas}/clave.png` });
    await p.click("dialog[open] button");
    // La otra sesión ya no sirve; esta sigue.
    const fuera = await q.evaluate(() => fetch("/api/yo").then((r) => r.status));
    assert.equal(fuera, 401);
    await otro.close();
    await vista("Resueltos");
    await p.waitForSelector(".quien");
    await opcion("Cerrar sesión");
    await entrar("uno@ejemplo", "clave de ejemplo");
    await p.waitForSelector("form [role=alert]");
    await entrar("uno@ejemplo", "otra clave nueva");
    await p.waitForSelector("nav");
    // Se deja como estaba para lo que sigue.
    await cambiar("otra clave nueva", "clave de ejemplo");
    await hasta(() => /cambiada/.test(document.querySelector("dialog[open] h2")?.textContent));
    await p.click("dialog[open] button");
    await opcion("Cerrar sesión");
    await p.waitForSelector("form");
  });

  await caso("primer arranque: crea la cuenta y pide conectar WhatsApp", async () => {
    const puerto = "127.0.0.1:18103";
    const otro = spawn(ejecutable, ["servir"], {
      stdio: ["ignore", "pipe", "inherit"],
      env: { ...process.env, ORBITA_BASE: process.env.ORBITA_BASE_VACIA, ORBITA_ESCUCHA: puerto },
    });
    try {
      await once(createInterface(otro.stdout), "line");
      await p.goto(`http://${puerto}`);
      await p.waitForSelector("[autocomplete=organization]");
      const poner = (a, t) => p.type(`[autocomplete='${a}']`, t);
      await poner("organization", "Negocio inventado");
      await poner("name", "Persona inventada");
      await poner("username", "yo@ejemplo");
      await poner("new-password", "corta");
      await p.click("form button");
      assert.equal(await p.$eval("[type=password]", (e) => e.validity.tooShort), true, "avisa antes de enviar");
      await poner("new-password", " pero ya no");
      await pausa(600);
      await p.screenshot({ path: `${capturas}/estreno.png` });
      await p.click("form button");
      await hasta(() => document.querySelector(".corte")?.textContent.includes("Conecta tu primer WhatsApp"));
      await p.click(".corte button");
      await p.waitForSelector("dialog[open]");
      await pausa(400);
      await p.screenshot({ path: `${capturas}/estreno-numero.png` });
      await nav.deleteMatchingCookies({ url: `http://${puerto}`, name: "orbita" });
      await p.reload();
      await p.waitForSelector("form");
      assert.equal(await cuantos("[autocomplete=organization]"), 0, "solo la primera vez");
    } finally {
      const fin = once(otro, "exit");
      otro.kill();
      await fin;
    }
  });

  assert.deepEqual(problemas, [], "errores del navegador");
  console.log(`${hechas} casos aprobados, sin errores en la consola`);
} finally {
  await nav.close();
  if (servidor.exitCode === null) await apagar();
}
