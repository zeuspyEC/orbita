-- Visitas sin hora («el sábado voy») y con más de un día posible («viernes o sábado»): se le recuerda cada uno de esos días.
ALTER TABLE citas ADD COLUMN sin_hora boolean NOT NULL DEFAULT false, ADD COLUMN otros timestamptz[] NOT NULL DEFAULT '{}';
ALTER TABLE toques DROP CONSTRAINT toques_clase_check;
ALTER TABLE toques ADD CONSTRAINT toques_clase_check CHECK (clase IN ('recordar', 'no_vino', 'paso', 'despues', 'llego', 'novedades', 'silencio', 'retomar', 'apertura'));
