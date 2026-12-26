-- A quien quedó en venir y no se supo de él se le ofrece otro día, una vez.
ALTER TABLE toques DROP CONSTRAINT toques_clase_check;
ALTER TABLE toques ADD CONSTRAINT toques_clase_check CHECK (clase IN ('vispera', 'recordar', 'cerrado', 'negociado', 'no_vino', 'paso', 'segunda', 'despues', 'llego', 'novedades', 'silencio', 'retomar', 'apertura'));
