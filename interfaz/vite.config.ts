import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte()],
  // Las letras van como archivo: la política de seguridad no admite fuentes dentro del CSS.
  build: { assetsInlineLimit: 0 },
  // Para programar con recarga al guardar, con el servidor de Órbita en marcha.
  server: { proxy: { "/api": { target: "http://127.0.0.1:18100", ws: true } } },
});
