-- Base de casos: frases reales de clientes y el tema que piden. Enseña al motor las formas de decir algo que sus reglas
-- no reconocen (faltas, frases a medias, modismos). El tema es una intención o «persona»: ese caso lo atiende alguien
-- del negocio. Lo que el motor no entiende no se adivina: pasa a una persona y queda en las decisiones para revisarlo.
CREATE TABLE casos (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  frase       text NOT NULL CHECK (btrim(frase) <> '' AND length(frase) <= 300),
  tema        text NOT NULL CHECK (tema ~ '^[a-z]{2,20}$'),
  -- De dónde salió: un chat real, el dueño, o una prueba.
  origen      text NOT NULL DEFAULT 'dueno' CHECK (origen IN ('chat', 'dueno', 'prueba')),
  usos        integer NOT NULL DEFAULT 0 CHECK (usos >= 0),
  usado_en    timestamptz,
  creado_en   timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, frase)
);
CREATE INDEX casos_tema ON casos (empresa_id, tema);
