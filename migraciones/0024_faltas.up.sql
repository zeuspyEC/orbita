-- K-06: cada vez que un cliente pide el catálogo y no hay un PDF que se pueda mandar. Con esto se decide si hace falta
-- que AutoPublicador lo arme con la app cerrada.
CREATE TABLE faltas_catalogo (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  mensaje_id       bigint NOT NULL UNIQUE,
  -- Por qué no se podía: no estaba, tenía precios viejos, no había conexión.
  motivo           text NOT NULL,
  creada_en        timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id),
  FOREIGN KEY (empresa_id, mensaje_id) REFERENCES mensajes (empresa_id, id) ON DELETE CASCADE
);
CREATE INDEX faltas_catalogo_recientes ON faltas_catalogo (empresa_id, creada_en);
