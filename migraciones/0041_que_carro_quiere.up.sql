-- El vehículo del que se viene hablando con cada cliente, para verlo en la lista de chats. Nulo: no se sabe con certeza.
ALTER TABLE conversaciones ADD COLUMN quiere text;
-- Que se midan otra vez las del último mes y medio: así aparece sin esperar a que escriban.
UPDATE conversaciones SET interes_en = NULL WHERE ultimo_mensaje_en > now() - interval '45 days';
