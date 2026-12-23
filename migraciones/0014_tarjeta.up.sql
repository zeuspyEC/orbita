-- La foto con precio que el catálogo conectado ya prepara para publicar. Solo se guarda si su precio es el de ahora.
ALTER TABLE vehiculos ADD tarjeta text CHECK (tarjeta IS NULL OR length(tarjeta) <= 300);
