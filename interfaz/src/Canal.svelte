<script lang="ts" module>
  import type { Canal } from "./api";

  export const CANALES: Record<Canal, { nombre: string; color: string; trazo: string }> = {
    whatsapp: {
      nombre: "WhatsApp",
      color: "#158a4e",
      trazo: "M12 3.500a8.500 8.500 0 0 0-7.300 12.800L3.500 20.500l4.300-1.100A8.500 8.500 0 1 0 12 3.500zM9 8.300c-.8.500-.9 1.700-.2 3 1 1.900 2.700 3.400 4.500 3.900 1.100.300 2-.2 2.200-1.100l-2-1.100-.9.900c-1-.5-1.800-1.300-2.300-2.300l.8-.9z",
    },
    facebook: {
      nombre: "Facebook",
      color: "#1c5fe0",
      trazo: "M10.800 20.500v-11c0-3.200 1.700-5 4.700-5h1M7.300 11.800h8",
    },
    messenger: {
      nombre: "Messenger",
      color: "#0b7fc4",
      trazo: "M12 3.500c-5 0-8.700 3.600-8.700 8.200 0 2.500 1.100 4.600 2.900 6.100v3l2.800-1.500c.9.300 1.900.400 3 .400 5 0 8.700-3.500 8.700-8s-3.700-8.200-8.700-8.200zM7 13.800l3.500-3.700 2.600 2.200L17 9.800",
    },
    instagram: {
      nombre: "Instagram",
      color: "#c92a72",
      trazo: "M8 3.800h8A4.200 4.200 0 0 1 20.200 8v8a4.200 4.200 0 0 1-4.200 4.200H8A4.200 4.200 0 0 1 3.800 16V8A4.200 4.200 0 0 1 8 3.800zM12 8.300a3.700 3.700 0 1 0 0 7.400 3.700 3.700 0 0 0 0-7.400zM16.600 7.300h.01",
    },
    tiktok: {
      nombre: "TikTok",
      color: "#0b0c12",
      trazo: "M13.300 3.800v11.400a3.300 3.300 0 1 1-3.300-3.300M13.300 3.800c.3 2.700 2 4.400 4.700 4.600",
    },
  };
</script>

<script lang="ts">
  let { de, lado, apagado = false }: { de: Canal; lado: number; apagado?: boolean } = $props();
  const id = $props.id();
</script>

<svg
  class={{ apagado }}
  width={lado}
  height={lado}
  viewBox="-6 -6 36 36"
  style:--color={CANALES[de].color}
  aria-hidden="true">{#if de === "instagram"}<defs
      ><radialGradient {id} cx="0.28" cy="1.05" r="1.15"
        ><stop offset="0" stop-color="#f7a134" /><stop offset="0.42" stop-color="#e2374f" /><stop offset="0.72" stop-color="#b92f8f" /><stop
          offset="1"
          stop-color="#5a45c8"
        /></radialGradient
      ></defs
    >{/if}<circle cx="12" cy="12" r="18" style:fill={de === "instagram" && !apagado ? `url(#${id})` : undefined} />{#if de === "tiktok" && !apagado}<path
      class="cian"
      d={CANALES[de].trazo}
    /><path class="rojo" d={CANALES[de].trazo} />{/if}<path d={CANALES[de].trazo} /></svg
>

<style>
  svg {
    flex-shrink: 0;
    display: block;
  }
  circle {
    fill: var(--color);
    stroke: none;
  }
  path {
    fill: none;
    stroke: #ffffff;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .cian {
    stroke: #2de0e6;
    translate: -1.1px -0.8px;
  }
  .rojo {
    stroke: #ff2f5c;
    translate: 1.1px 0.8px;
  }
  .apagado circle {
    fill: var(--sup-2);
    stroke: var(--borde);
    stroke-width: 1.5;
    stroke-dasharray: 4 3.500;
  }
  .apagado path {
    stroke: var(--tenue);
  }
</style>
