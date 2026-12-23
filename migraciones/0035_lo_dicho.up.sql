-- Lo que dice el dueño en un chat también enseña: «recién la vendí». Desde ahí no se ofrece, aunque el catálogo todavía no lo sepa.
ALTER TABLE vehiculos ADD COLUMN dicho_vendido_en timestamptz;

-- Los mensajes de una persona del negocio que ya se leyeron para aprender de ellos.
CREATE TABLE lo_dicho (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  mensaje_id  bigint NOT NULL UNIQUE REFERENCES mensajes ON DELETE CASCADE,
  leido_en    timestamptz NOT NULL DEFAULT now()
);
