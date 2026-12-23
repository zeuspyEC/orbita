-- Mensajes temporales de cada chat, en segundos: nulo si no se sabe, 0 si están apagados. Órbita los apaga para no perder lo hablado.
ALTER TABLE conversaciones ADD COLUMN temporal_s integer, ADD COLUMN temporal_en timestamptz;
