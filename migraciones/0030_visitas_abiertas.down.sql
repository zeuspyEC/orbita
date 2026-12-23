ALTER TABLE citas DROP COLUMN sin_hora, DROP COLUMN otros;
DELETE FROM toques WHERE clase = 'paso';
ALTER TABLE toques DROP CONSTRAINT toques_clase_check;
ALTER TABLE toques ADD CONSTRAINT toques_clase_check CHECK (clase IN ('recordar', 'no_vino', 'despues', 'llego', 'novedades', 'silencio', 'retomar', 'apertura'));
