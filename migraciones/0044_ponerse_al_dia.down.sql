DROP INDEX avisos_respuesta;
DROP INDEX avisos_por_atender;
ALTER TABLE avisos DROP COLUMN respuesta_id, DROP COLUMN atendido_en, DROP COLUMN mandar, DROP COLUMN necesita, DROP COLUMN para_ti;
