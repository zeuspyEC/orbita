-- El cerebro: lo que Órbita aprende sola de cada conversación, dónde falló y qué le falta saber.

-- Algo que el catálogo no trae y ya contestó una persona. Sin vehículo, vale para todos.
CREATE TABLE saberes (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id   bigint NOT NULL REFERENCES empresas,
  vehiculo_id  bigint,
  pregunta     text NOT NULL CHECK (length(pregunta) BETWEEN 1 AND 300),
  respuesta    text NOT NULL CHECK (length(respuesta) BETWEEN 1 AND 500),
  origen       text NOT NULL CHECK (origen IN ('chat', 'dueno')),
  activo       boolean NOT NULL DEFAULT true,
  usos         integer NOT NULL DEFAULT 0,
  creado_en    timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (empresa_id, vehiculo_id) REFERENCES vehiculos (empresa_id, id) ON DELETE CASCADE
);
CREATE INDEX saberes_empresa ON saberes (empresa_id) WHERE activo;

-- Lo que preguntó un cliente y no se sabe: lo contesta el dueño, aquí o en el mismo chat.
CREATE TABLE preguntas (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  mensaje_id       bigint NOT NULL UNIQUE REFERENCES mensajes,
  vehiculo_id      bigint,
  texto            text NOT NULL,
  creada_en        timestamptz NOT NULL DEFAULT now(),
  -- El mensaje con que se le preguntó al dueño por WhatsApp: si lo contesta citándolo, se sabe a cuál.
  aviso            text,
  respondida_en    timestamptz,
  respuesta        text,
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id),
  FOREIGN KEY (empresa_id, vehiculo_id) REFERENCES vehiculos (empresa_id, id) ON DELETE CASCADE
);
CREATE INDEX preguntas_abiertas ON preguntas (empresa_id, id) WHERE respondida_en IS NULL;

-- Cómo escriben los clientes una palabra: «corza» es «corsa».
CREATE TABLE palabras (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  dicho       text NOT NULL CHECK (length(dicho) BETWEEN 2 AND 40),
  es          text NOT NULL CHECK (length(es) BETWEEN 2 AND 60),
  origen      text NOT NULL CHECK (origen IN ('sola', 'dueno')),
  activa      boolean NOT NULL DEFAULT true,
  creada_en   timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, dicho)
);

-- Dónde falló una respuesta, para corregirla. Una vez por mensaje y por clase de fallo.
CREATE TABLE fallos (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  mensaje_id       bigint NOT NULL REFERENCES mensajes,
  clase            text NOT NULL CHECK (clase IN ('no_entendio', 'no_contesto_eso', 'insiste', 'reclama', 'demora', 'corregida', 'muchos')),
  dijo             text,
  hizo             text,
  creado_en        timestamptz NOT NULL DEFAULT now(),
  arreglado_en     timestamptz,
  -- Qué se aprendió con él.
  como             text,
  UNIQUE (mensaje_id, clase),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id)
);
CREATE INDEX fallos_recientes ON fallos (empresa_id, creado_en DESC);

-- Hasta qué mensaje se repasó.
ALTER TABLE flujos ADD COLUMN repasado bigint NOT NULL DEFAULT 0;

-- Algo que le conviene saber al dueño (quiere rebaja, insiste), sin que Órbita deje de encargarse.
ALTER TABLE decisiones ADD COLUMN aviso text;

-- La visita se recuerda dos veces: la noche anterior y el mismo día. `acordada_en`: cuándo quedaron por última vez.
ALTER TABLE citas ADD COLUMN vispera_en timestamptz, ADD COLUMN acordada_en timestamptz NOT NULL DEFAULT now();
UPDATE citas SET acordada_en = creada_en;
ALTER TABLE toques DROP CONSTRAINT toques_clase_check;
ALTER TABLE toques ADD CONSTRAINT toques_clase_check CHECK (clase IN ('vispera', 'recordar', 'no_vino', 'paso', 'despues', 'llego', 'novedades', 'silencio', 'retomar', 'apertura'));

-- Solo buscaba crédito: se aparta, y a las semanas se le vuelve a escribir.
ALTER TABLE contactos DROP CONSTRAINT contactos_ignorado_check;
ALTER TABLE contactos ADD CONSTRAINT contactos_ignorado_check CHECK (ignorado IN
  ('problema', 'ya_compro', 'no_es_cliente', 'otro', 'hizo_negocio', 'comision', 'hizo_cambio', 'no_responder', 'solo_credito'));
ALTER TABLE contactos ADD COLUMN ignorado_en timestamptz;
