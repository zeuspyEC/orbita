UPDATE toques SET clase = 'llego' WHERE clase = 'novedades';
ALTER TABLE toques DROP CONSTRAINT toques_clase_check;
ALTER TABLE toques ADD CONSTRAINT toques_clase_check CHECK (clase IN ('recordar', 'no_vino', 'despues', 'llego', 'silencio', 'retomar', 'apertura'));
