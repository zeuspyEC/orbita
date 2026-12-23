-- Le llegaron dos o más vehículos que ese cliente todavía no ha visto.
ALTER TABLE toques DROP CONSTRAINT toques_clase_check;
ALTER TABLE toques ADD CONSTRAINT toques_clase_check CHECK (clase IN ('recordar', 'no_vino', 'despues', 'llego', 'novedades', 'silencio', 'retomar', 'apertura'));
