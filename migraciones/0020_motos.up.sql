-- Motos aparte (pedido del dueño, 21-dic): «catálogo» a secas son los carros; las motos solo si las piden. Lo decide la
-- misma regla de AutoPublicador al leer su catálogo (carrocería de moto o placa de moto).
ALTER TABLE vehiculos ADD moto boolean NOT NULL DEFAULT false;
