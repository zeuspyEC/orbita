DROP FUNCTION en_blanco(text);
DELETE FROM modelos WHERE clase = 'jugadas';
ALTER TABLE modelos DROP CONSTRAINT modelos_clase_check, ADD CONSTRAINT modelos_clase_check CHECK (clase IN ('contesta', 'cita'));
