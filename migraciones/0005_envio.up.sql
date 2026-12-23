-- W-07: responder a mano. Apagado de fábrica en cada conexión: lo enciende una persona.
ALTER TABLE conexiones ADD envia boolean NOT NULL DEFAULT false;
ALTER TABLE mensajes
  -- Quién lo escribió desde Órbita. NULL si salió del teléfono.
  ADD enviado_por bigint,
  -- Por qué no salió.
  ADD motivo_fallo text,
  ADD FOREIGN KEY (empresa_id, enviado_por) REFERENCES usuarios (empresa_id, id);
CREATE INDEX mensajes_escritos_aqui ON mensajes (empresa_id, recibido_en) WHERE enviado_por IS NOT NULL;
