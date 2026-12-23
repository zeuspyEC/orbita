-- A-02: cómo responde el negocio a cada tema. Se proponen a quien atiende; nunca se envían solas.
CREATE TABLE respuestas (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  tema        text NOT NULL CHECK (tema <> ''),
  texto       text NOT NULL CHECK (btrim(texto) <> ''),
  creada_en   timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, id),
  UNIQUE (empresa_id, tema, texto)
);
