DELETE FROM toques WHERE clase IN ('cerrado', 'negociado');
ALTER TABLE toques DROP CONSTRAINT toques_clase_check;
ALTER TABLE toques ADD CONSTRAINT toques_clase_check CHECK (clase IN ('vispera', 'recordar', 'no_vino', 'paso', 'despues', 'llego', 'novedades', 'silencio', 'retomar', 'apertura'));
ALTER TABLE vehiculos DROP COLUMN salio_en;
ALTER TABLE vehiculos DROP COLUMN se_dice_vendido;
DROP TABLE dias_especiales;
