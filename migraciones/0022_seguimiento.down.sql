DROP TABLE toques;
ALTER TABLE vehiculos DROP llego_en;
ALTER TABLE conversaciones DROP seguir_desde, DROP no_seguir_en;
ALTER TABLE campanas ADD siguiente_en timestamptz NOT NULL DEFAULT now();
ALTER TABLE conexiones DROP iniciativa_en;
