import { SinSesion, pedir } from "./api";

interface Avisos {
  /** `null`: pudo cambiar cualquier cosa. */
  cambio(conversacion: number | null): void;
  /** Cambió el estado de un número o cuenta. */
  conexion(): void;
  conectado(si: boolean): void;
  sinSesion(): void;
}

/** Tiempo real con reconexión. Devuelve la función que lo apaga. */
export function escuchar(a: Avisos): () => void {
  let apagado = false;
  let s: WebSocket | undefined;
  let reloj: ReturnType<typeof setTimeout>;
  let espera = 1000;
  let primera = true;

  const conectar = () => {
    s = new WebSocket(`${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/api/vivo`);
    s.onopen = () => {
      espera = 1000;
      a.conectado(true);
      // Lo que pasó mientras no había conexión no se avisa: se vuelve a pedir.
      if (!primera) a.cambio(null);
      primera = false;
    };
    s.onmessage = (e) => {
      const d = JSON.parse(e.data);
      if (d.tipo === "conexion") return a.conexion();
      a.cambio(d.tipo === "cambio" ? d.conversacion : null);
    };
    s.onclose = () => {
      if (apagado) return;
      a.conectado(false);
      primera = false;
      reloj = setTimeout(reintentar, espera);
      espera = Math.min(espera * 2, 30_000);
    };
  };
  // El navegador no dice por qué se cerró: se pregunta si la sesión sigue abierta.
  const reintentar = async () => {
    try {
      await pedir("yo");
    } catch (e) {
      if (apagado) return;
      if (e instanceof SinSesion) return a.sinSesion();
      reloj = setTimeout(reintentar, espera);
      espera = Math.min(espera * 2, 30_000);
      return;
    }
    if (!apagado) conectar();
  };

  conectar();
  return () => {
    apagado = true;
    clearTimeout(reloj);
    s?.close();
  };
}
