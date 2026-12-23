DROP INDEX archivos_por_bajar;
DROP INDEX archivos_mensaje;
CREATE INDEX archivos_mensaje ON archivos (empresa_id, mensaje_id);
ALTER TABLE archivos DROP ruta_canal, DROP clave, DROP huella_canal, DROP ancho, DROP alto, DROP pedido_en, DROP intentos, DROP proximo_en;
