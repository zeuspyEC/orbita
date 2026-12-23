-- W-08: nombre de los grupos, y de quienes escriben en ellos sin ser contactos.
ALTER TABLE conversaciones ADD nombre text CHECK (btrim(nombre) <> '');

CREATE TABLE perfiles (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id   bigint NOT NULL,
  conexion_id  bigint NOT NULL,
  -- Igual que mensajes.autor_externo.
  direccion    text NOT NULL CHECK (direccion <> ''),
  nombre       text NOT NULL CHECK (btrim(nombre) <> ''),
  UNIQUE (conexion_id, direccion),
  FOREIGN KEY (empresa_id, conexion_id) REFERENCES conexiones (empresa_id, id)
);
