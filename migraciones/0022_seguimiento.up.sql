-- S-01: todo lo que se escribe sin que el cliente acabe de escribir, en un solo lugar (docs/SEGUIMIENTO.md).

-- El turno: desde cuándo puede salir lo siguiente por iniciativa propia en ese número. Uno solo para aperturas,
-- seguimientos y recordatorios: así nunca se le escribe a dos personas a la vez.
ALTER TABLE conexiones ADD iniciativa_en timestamptz NOT NULL DEFAULT now();
ALTER TABLE campanas DROP siguiente_en;

ALTER TABLE conversaciones
  -- El dueño dijo «más tarde» o «no le escribas»: lo segundo vale hasta que el cliente vuelva a escribir.
  ADD seguir_desde  timestamptz,
  ADD no_seguir_en  timestamptz;

-- Desde cuándo está cada vehículo: lo nuevo se le avisa a quien lo buscaba. Los que ya estaban no son novedad.
ALTER TABLE vehiculos ADD llego_en timestamptz;
UPDATE vehiculos SET llego_en = 'epoch';
ALTER TABLE vehiculos ALTER llego_en SET DEFAULT now(), ALTER llego_en SET NOT NULL;

-- Cada vez que Órbita escribió primero: por qué, con qué frase y si de verdad salió o solo se anotó.
CREATE TABLE toques (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  clase            text NOT NULL CHECK (clase IN ('recordar', 'no_vino', 'despues', 'llego', 'silencio', 'retomar', 'apertura')),
  regla_id         bigint REFERENCES reglas ON DELETE SET NULL,
  vehiculo_id      bigint,
  gancho           text,
  texto            text,
  adjunto          text,
  puntos           integer CHECK (puntos BETWEEN 0 AND 100),
  enviado          boolean NOT NULL,
  -- Por qué no salió, si no salió.
  motivo           text,
  creado_en        timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id),
  FOREIGN KEY (empresa_id, vehiculo_id) REFERENCES vehiculos (empresa_id, id)
);
CREATE INDEX toques_conversacion ON toques (conversacion_id, creado_en);
CREATE INDEX toques_recientes ON toques (empresa_id, id DESC);
