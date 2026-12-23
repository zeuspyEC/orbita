-- Lo atendieron en persona, y cuándo: ya conoce el negocio, así que no se le habla como a un contacto nuevo.
ALTER TABLE conversaciones ADD COLUMN patio_en timestamptz;
