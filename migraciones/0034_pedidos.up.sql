-- Lo que un cliente busca y no hay: «Corsa de 3 puertas». No se le insiste; se le escribe cuando llegue uno así.
CREATE TABLE pedidos (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  -- Con qué mensaje lo pidió: si después habla de otra cosa, se le sigue atendiendo como a todos.
  mensaje_id       bigint NOT NULL REFERENCES mensajes ON DELETE CASCADE,
  busca            text NOT NULL CHECK (length(busca) BETWEEN 2 AND 160),
  creado_en        timestamptz NOT NULL DEFAULT now(),
  cerrado_en       timestamptz,
  UNIQUE (conversacion_id, busca),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id)
);
CREATE INDEX pedidos_abiertos ON pedidos (empresa_id, conversacion_id) WHERE cerrado_en IS NULL;

-- Lo que le conviene ver al dueño, por prioridad: 3 urgente, 2 importante, 1 para cuando pueda. Lo lee la aplicación del teléfono.
CREATE TABLE avisos (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  mensaje_id       bigint NOT NULL REFERENCES mensajes ON DELETE CASCADE,
  nivel            smallint NOT NULL CHECK (nivel BETWEEN 1 AND 3),
  texto            text NOT NULL,
  creado_en        timestamptz NOT NULL DEFAULT now(),
  visto_en         timestamptz,
  UNIQUE (mensaje_id, texto),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id)
);
CREATE INDEX avisos_nuevos ON avisos (empresa_id, id);

-- El historial que entrega el teléfono reemplaza algún mensaje: lo que se anotó sobre él se va con él.
ALTER TABLE preguntas DROP CONSTRAINT preguntas_mensaje_id_fkey, ADD CONSTRAINT preguntas_mensaje_id_fkey FOREIGN KEY (mensaje_id) REFERENCES mensajes ON DELETE CASCADE;
ALTER TABLE fallos DROP CONSTRAINT fallos_mensaje_id_fkey, ADD CONSTRAINT fallos_mensaje_id_fkey FOREIGN KEY (mensaje_id) REFERENCES mensajes ON DELETE CASCADE;

-- A quien estaba atendiendo una persona, Órbita lo ayuda antes: esperar una hora dejaba solo al cliente (22-dic).
ALTER TABLE flujos ALTER COLUMN pausa SET DEFAULT 10, ALTER COLUMN rescate SET DEFAULT 4;
UPDATE flujos SET pausa = 10 WHERE pausa = 60;
UPDATE flujos SET rescate = 4 WHERE rescate = 10;
