-- Negociación y horario: todo lo decide el dueño en Ajustes. Aquí solo están los valores de fábrica.
ALTER TABLE flujos
  -- Insiste en el último precio: Órbita se calla en ese chat y espera al dueño. Si nadie contesta en este tiempo, le contesta ella.
  ADD COLUMN espera_precio integer NOT NULL DEFAULT 10 CHECK (espera_precio BETWEEN 5 AND 120),
  -- Lo que se le dice entonces, palabra por palabra.
  ADD COLUMN respaldo_precio text NOT NULL DEFAULT 'Amigo, no le puedo dar esa respuesta. Tiene que venir al patio, los negocios son presenciales'
    CHECK (respaldo_precio <> ''),
  -- De noche también se contesta, pero solo información: ni se cierra un negocio ni se promete una visita.
  ADD COLUMN fuera_horario boolean NOT NULL DEFAULT true,
  ADD COLUMN respaldo_noche text NOT NULL DEFAULT 'Atendemos {horario}. Escríbeme en la mañana y lo coordinamos.' CHECK (respaldo_noche <> ''),
  -- Segundos que se espera al catálogo para confirmar que un vehículo sigue disponible, justo antes de mandarlo.
  ADD COLUMN comprobacion integer NOT NULL DEFAULT 5 CHECK (comprobacion BETWEEN 1 AND 30);
ALTER TABLE conversaciones ADD COLUMN pausa_precio_en timestamptz;
-- De qué vehículo hablaban: si deja de estar disponible, no se le dice que venga a verlo.
ALTER TABLE conversaciones ADD COLUMN pausa_precio_de bigint;
-- En cuánto se le dejó cada uno: una sola rebaja por cliente y por placa, sin caducidad y sin depender de lo que se vea del chat. El cliente es
-- el contacto de esa conversación: si escribe desde otro número suyo, también cuenta. Va por placa: si el vehículo sale del catálogo y vuelve, sigue siendo el mismo.
CREATE TABLE rebajas (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id bigint NOT NULL,
  conversacion_id bigint NOT NULL,
  placa text NOT NULL CHECK (placa <> ''),
  monto bigint NOT NULL CHECK (monto > 0),
  -- La puso Órbita, o la escribió una persona en el chat.
  de text NOT NULL DEFAULT 'orbita' CHECK (de IN ('orbita', 'persona')),
  creada_en timestamptz NOT NULL DEFAULT now(),
  UNIQUE (conversacion_id, placa),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id)
);
-- Cada precio que se le ofreció, paso a paso: el publicado entonces, cuánto se le bajó, en cuánto quedó y a qué mensaje suyo se contestó.
CREATE TABLE rebaja_pasos (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id bigint NOT NULL,
  conversacion_id bigint NOT NULL,
  placa text NOT NULL,
  precio bigint,
  monto bigint NOT NULL CHECK (monto > 0),
  descuento bigint GENERATED ALWAYS AS (precio - monto) STORED,
  de text NOT NULL CHECK (de IN ('orbita', 'persona')),
  mensaje_id bigint,
  creada_en timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id)
);
-- Qué vehículos ofrece ese mensaje, y qué se dice en su lugar si al ir a mandarlo alguno ya no está seguro.
ALTER TABLE mensajes ADD COLUMN ofrece bigint[], ADD COLUMN si_cae text;
-- La última vez que el catálogo dijo cómo está, aunque no hubiera cambios.
ALTER TABLE catalogos ADD COLUMN comprobado_en timestamptz;
