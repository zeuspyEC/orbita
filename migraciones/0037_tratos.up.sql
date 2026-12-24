-- Reservas, abonos y pagos: un trato por cliente y vehículo (dueño, 23-dic). Órbita lo abre por lo que se habla y lo registra;
-- que un pago llegó lo dice siempre el dueño.
CREATE TABLE tratos (
  id                bigint  GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id        bigint  NOT NULL REFERENCES empresas,
  conversacion_id   bigint  NOT NULL,
  -- Nulo si no está en el catálogo: entonces vale cómo lo nombraron.
  vehiculo_id       bigint,
  nombre            text    NOT NULL CHECK (length(nombre) BETWEEN 1 AND 120),
  estado            text    NOT NULL CHECK (estado IN ('reserva_pedida', 'por_verificar', 'pagado', 'saldo_pendiente', 'papeles_pendientes', 'papeles_pagados', 'entregado', 'cancelado')),
  -- En cuánto quedaron, en dólares. Nulo: nadie lo ha dicho; no se supone.
  precio            integer CHECK (precio > 0),
  -- El traspaso va en el precio: no se cobra aparte y no queda pendiente.
  papeles_incluidos boolean NOT NULL DEFAULT false,
  papeles_pagados   boolean NOT NULL DEFAULT false,
  -- Qué contrato tiene firmado: el de la reserva y, con todo pagado, el de la compra total.
  contrato          text    CHECK (contrato IN ('reserva', 'compra')),
  -- Todavía no se le puede entregar: lo están arreglando.
  en_arreglo        boolean NOT NULL DEFAULT false,
  -- Abierto desde el chat del dueño, probando como si fuera un cliente: no aparta nada de verdad.
  prueba            boolean NOT NULL DEFAULT false,
  -- Por qué se canceló.
  motivo            text    CHECK (length(motivo) BETWEEN 1 AND 300),
  creado_en         timestamptz NOT NULL DEFAULT now(),
  movido_en         timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id),
  FOREIGN KEY (empresa_id, vehiculo_id) REFERENCES vehiculos (empresa_id, id)
);
-- Dos clientes a la vez no apartan el mismo vehículo, aunque escriban en el mismo segundo.
CREATE UNIQUE INDEX tratos_uno_por_vehiculo ON tratos (empresa_id, vehiculo_id) WHERE vehiculo_id IS NOT NULL AND NOT prueba AND estado NOT IN ('entregado', 'cancelado');
CREATE INDEX tratos_conversacion ON tratos (conversacion_id);

-- Cada pago por su lado: el de transferencia, con su comprobante; el de efectivo, sin ninguno.
CREATE TABLE trato_pagos (
  id           bigint  GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id   bigint  NOT NULL REFERENCES empresas,
  trato_id     bigint  NOT NULL REFERENCES tratos,
  concepto     text    NOT NULL DEFAULT 'vehiculo' CHECK (concepto IN ('vehiculo', 'papeles')),
  medio        text    CHECK (medio IN ('transferencia', 'efectivo', 'tarjeta')),
  -- Nulo: el comprobante no se pudo leer.
  centavos     bigint  CHECK (centavos > 0),
  estado       text    NOT NULL CHECK (estado IN ('por_verificar', 'recibido', 'rechazado')),
  -- El mensaje con la foto del comprobante. Se conserva aunque el trato se cancele.
  mensaje_id   bigint  UNIQUE REFERENCES mensajes,
  -- El número que trae: el mismo dos veces es sospechoso.
  numero       text,
  -- El mensaje con que se le contó al dueño: si lo contesta citándolo, se sabe de cuál habla.
  aviso        text,
  creado_en    timestamptz NOT NULL DEFAULT now(),
  revisado_en  timestamptz,
  CHECK ((estado = 'por_verificar') = (revisado_en IS NULL)),
  CHECK (estado <> 'recibido' OR centavos IS NOT NULL)
);
CREATE INDEX trato_pagos_trato ON trato_pagos (trato_id);

-- Todo lo que le pasó: de dónde a dónde, cuándo, cuánto y quién lo movió. Nunca se cambia ni se borra.
CREATE TABLE trato_movimientos (
  id          bigint  GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint  NOT NULL REFERENCES empresas,
  trato_id    bigint  NOT NULL REFERENCES tratos,
  antes       text    NOT NULL,
  estado      text    NOT NULL,
  centavos    bigint,
  quien       text    NOT NULL CHECK (quien IN ('cliente', 'orbita', 'dueno')),
  pago_id     bigint  REFERENCES trato_pagos,
  nota        text    CHECK (length(nota) <= 300),
  creado_en   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX trato_movimientos_trato ON trato_movimientos (trato_id, id);

-- Lo que dice una imagen que mandó un cliente, leída en esta PC. Vacío: se miró y no tiene letras.
ALTER TABLE archivos ADD COLUMN letras text;
