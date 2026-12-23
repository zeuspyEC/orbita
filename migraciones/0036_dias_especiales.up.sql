-- Días que no son como los demás: no se atiende, o se atiende con otro horario («hoy no se atiende, hay un programa», dueño, 23-dic).
CREATE TABLE dias_especiales (
  id         bigint  GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id bigint  NOT NULL REFERENCES empresas,
  -- Días desde el 1 de enero de 1970, donde está el negocio.
  dia        integer NOT NULL,
  atiende    boolean NOT NULL,
  -- Minutos del día. Vacío: el horario de siempre.
  desde      integer CHECK (desde BETWEEN 0 AND 1439),
  hasta      integer CHECK (hasta BETWEEN 1 AND 1440),
  -- Lo que se le dice al cliente.
  motivo     text CHECK (length(motivo) BETWEEN 1 AND 200),
  creado_en  timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, dia),
  CHECK (desde IS NULL OR hasta IS NULL OR desde < hasta)
);

-- Al cliente se le dice «reservado», salvo que el dueño marque que de ese sí se puede decir que se vendió.
ALTER TABLE vehiculos ADD COLUMN se_dice_vendido boolean NOT NULL DEFAULT false;
-- Cuándo dejó de estar disponible: a quien se le estaba hablando de él se le dice que lo acaban de negociar.
ALTER TABLE vehiculos ADD COLUMN salio_en timestamptz;

-- Dos avisos nuevos: ese día no se atiende, y el que miraba lo acaban de negociar.
ALTER TABLE toques DROP CONSTRAINT toques_clase_check;
ALTER TABLE toques ADD CONSTRAINT toques_clase_check CHECK (clase IN ('vispera', 'recordar', 'cerrado', 'negociado', 'no_vino', 'paso', 'despues', 'llego', 'novedades', 'silencio', 'retomar', 'apertura'));
