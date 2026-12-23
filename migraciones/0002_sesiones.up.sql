-- S-01: sesiones de la interfaz. Solo se guarda la huella: quien lea la base no puede entrar con ella.
CREATE TABLE sesiones (
  huella      bytea PRIMARY KEY CHECK (octet_length(huella) = 32),
  empresa_id  bigint NOT NULL,
  usuario_id  bigint NOT NULL,
  creada_en   timestamptz NOT NULL DEFAULT now(),
  vence_en    timestamptz NOT NULL,
  FOREIGN KEY (empresa_id, usuario_id) REFERENCES usuarios (empresa_id, id) ON DELETE CASCADE
);
CREATE INDEX sesiones_usuario ON sesiones (empresa_id, usuario_id);
