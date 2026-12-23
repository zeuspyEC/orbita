-- W-06: entrar a WhatsApp desde la pantalla, con QR o con código.
-- El número de la cuenta vinculada. Impide mezclar en una conexión los clientes de otro teléfono.
ALTER TABLE conexiones ADD cuenta text;
CREATE UNIQUE INDEX conexiones_cuenta ON conexiones (empresa_id, canal, cuenta) WHERE cuenta IS NOT NULL;

-- El intento en curso de cada conexión. Sus códigos sirven segundos: no van a las copias de seguridad y se borran al terminar.
CREATE TABLE vinculaciones (
  conexion_id  bigint PRIMARY KEY,
  empresa_id   bigint NOT NULL,
  intento      bigint GENERATED ALWAYS AS IDENTITY UNIQUE,
  -- Si se pidió con código, el teléfono que lo va a escribir.
  telefono     text,
  etapa        text NOT NULL DEFAULT 'pedida' CHECK (etapa IN ('pedida', 'en_curso', 'vinculada', 'fallida')),
  qr           text,
  qr_vence     timestamptz,
  codigo       text,
  codigo_vence timestamptz,
  motivo       text,
  FOREIGN KEY (empresa_id, conexion_id) REFERENCES conexiones (empresa_id, id) ON DELETE CASCADE,
  CHECK (etapa = 'en_curso' OR (qr IS NULL AND codigo IS NULL)),
  CHECK ((etapa = 'fallida') = (motivo IS NOT NULL))
);
