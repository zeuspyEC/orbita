DROP INDEX mensajes_escritos_aqui;
ALTER TABLE mensajes DROP enviado_por, DROP motivo_fallo;
ALTER TABLE conexiones DROP envia;
