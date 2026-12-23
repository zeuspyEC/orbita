-- C-01: lo que sabe el negocio de cada cliente. Lo escribe siempre una persona.
ALTER TABLE contactos
  ADD etapa text CHECK (etapa IN ('interesado', 'negociando', 'vendido', 'descartado')),
  ADD busca text,
  ADD presupuesto bigint CHECK (presupuesto > 0),
  ADD notas text,
  ADD etiquetas text[] NOT NULL DEFAULT '{}',
  -- Qué día volver a escribirle y para qué.
  ADD seguir_el date,
  ADD seguir_motivo text,
  -- Sube con cada cambio: quien guarda sobre una ficha vieja se entera en vez de pisarla.
  ADD ficha_version integer NOT NULL DEFAULT 0;
CREATE INDEX contactos_seguir ON contactos (empresa_id, seguir_el) WHERE seguir_el IS NOT NULL;
