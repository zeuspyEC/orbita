-- K-01: los vehículos que se venden. Unos se escriben aquí; otros se leen del catálogo que ya tenga el negocio.
CREATE TABLE vehiculos (
  id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id     bigint NOT NULL REFERENCES empresas,
  -- Cómo lo llama el catálogo de fuera. NULL si se escribió aquí.
  externo        text CHECK (externo <> ''),
  nombre         text NOT NULL CHECK (btrim(nombre) <> ''),
  anio           integer CHECK (anio BETWEEN 1900 AND 2100),
  precio         bigint CHECK (precio > 0),
  kilometraje    text,
  color          text,
  transmision    text,
  combustible    text,
  detalle        text,
  -- «Retirado» ya no se ofrece, pero no se borra: puede estar en la historia de un cliente.
  estado         text NOT NULL DEFAULT 'disponible'
                 CHECK (estado IN ('disponible', 'reservado', 'vendido', 'retirado')),
  -- Direcciones dentro del catálogo de fuera.
  fotos          text[] NOT NULL DEFAULT '{}',
  actualizado_en timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, id),
  UNIQUE (empresa_id, externo)
);

-- El catálogo de fuera de cada empresa. Su clave no va aquí: las copias de seguridad llevan esta tabla.
CREATE TABLE catalogos (
  id         bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id bigint NOT NULL UNIQUE REFERENCES empresas,
  direccion  text NOT NULL CHECK (direccion <> ''),
  -- La última vez que se leyó bien, y por qué no se pudo después.
  leido_en   timestamptz,
  motivo     text
);
