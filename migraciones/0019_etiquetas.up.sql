-- Etiquetas de WhatsApp Business, en las dos direcciones. `etiquetas` y `etiquetas_chats` son lo último que se leyó del
-- teléfono (el conector las reemplaza en cada ronda); `etiquetas_pedidos` es lo que Órbita quiere cambiar allá.
CREATE TABLE etiquetas (
  id           bigint GENERATED ALWAYS AS IDENTITY UNIQUE,
  empresa_id   bigint NOT NULL,
  conexion_id  bigint NOT NULL,
  id_externo   text NOT NULL CHECK (id_externo <> ''),
  nombre       text NOT NULL,
  color        integer,
  propia       boolean NOT NULL,
  PRIMARY KEY (conexion_id, id_externo),
  FOREIGN KEY (empresa_id, conexion_id) REFERENCES conexiones (empresa_id, id) ON DELETE CASCADE
);

CREATE TABLE etiquetas_chats (
  id           bigint GENERATED ALWAYS AS IDENTITY UNIQUE,
  conexion_id  bigint NOT NULL,
  etiqueta     text NOT NULL,
  chat         text NOT NULL CHECK (chat <> ''),
  PRIMARY KEY (conexion_id, etiqueta, chat),
  FOREIGN KEY (conexion_id, etiqueta) REFERENCES etiquetas (conexion_id, id_externo) ON DELETE CASCADE
);

CREATE TABLE etiquetas_pedidos (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id   bigint NOT NULL,
  conexion_id  bigint NOT NULL,
  accion       text NOT NULL CHECK (accion IN ('crear', 'poner', 'quitar')),
  nombre       text NOT NULL CHECK (nombre <> '' AND length(nombre) <= 60),
  color        integer,
  chat         text,
  pedido_en    timestamptz NOT NULL DEFAULT now(),
  hecho_en     timestamptz,
  error        text,
  CHECK ((accion = 'crear') = (chat IS NULL)),
  FOREIGN KEY (empresa_id, conexion_id) REFERENCES conexiones (empresa_id, id) ON DELETE CASCADE
);
CREATE INDEX etiquetas_pedidos_pendientes ON etiquetas_pedidos (conexion_id, id) WHERE hecho_en IS NULL;
