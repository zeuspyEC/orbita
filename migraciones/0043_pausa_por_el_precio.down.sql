ALTER TABLE catalogos DROP COLUMN comprobado_en;
ALTER TABLE mensajes DROP COLUMN si_cae, DROP COLUMN ofrece;
DROP TABLE rebaja_pasos;
DROP TABLE rebajas;
ALTER TABLE conversaciones DROP COLUMN pausa_precio_de;
ALTER TABLE conversaciones DROP COLUMN pausa_precio_en;
ALTER TABLE flujos DROP COLUMN comprobacion, DROP COLUMN respaldo_noche, DROP COLUMN fuera_horario, DROP COLUMN respaldo_precio, DROP COLUMN espera_precio;
