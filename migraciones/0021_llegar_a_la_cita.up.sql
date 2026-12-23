-- A-05: iniciar conversaciones con contexto, naturalidad medida, retomar cuando nadie interviene, agenda de citas y
-- aprender de cada resultado. La medida de todo es la cita.

ALTER TABLE flujos
  -- Minutos que se espera a una persona antes de que Órbita retome a un cliente que insiste. 0: nunca.
  ADD rescate          integer NOT NULL DEFAULT 10 CHECK (rescate BETWEEN 0 AND 1440),
  -- Confirmar sola una visita que cae dentro del horario. De fábrica la confirma una persona.
  ADD citas_solas      boolean NOT NULL DEFAULT false,
  -- De cada 100 clientes que siguieron escribiendo, cuántos se quiere que lleguen a una cita.
  ADD meta             integer NOT NULL DEFAULT 83 CHECK (meta BETWEEN 1 AND 100),
  -- Responder se puede a toda hora; escribir por iniciativa propia, solo entre estas (minutos del día).
  ADD iniciativa_desde integer NOT NULL DEFAULT 510 CHECK (iniciativa_desde BETWEEN 0 AND 1439),
  ADD iniciativa_hasta integer NOT NULL DEFAULT 1200 CHECK (iniciativa_hasta BETWEEN 1 AND 1440),
  -- WhatsApp avisó que limitó el número: hasta entonces no se escribe por iniciativa propia.
  ADD frenado_hasta    timestamptz,
  ADD CHECK (iniciativa_desde < iniciativa_hasta);

ALTER TABLE conversaciones
  -- La última vez que Órbita sostuvo la conversación porque nadie intervino.
  ADD sostenida_en timestamptz,
  -- Qué tantas ganas de comprar se le notan (0 a 100), por qué, y cuándo se midió.
  ADD interes      integer CHECK (interes BETWEEN 0 AND 100),
  ADD interes_por  text[] NOT NULL DEFAULT '{}',
  ADD interes_en   timestamptz,
  -- La primera vez que dijo que venía: es el resultado del que se aprende.
  ADD propuso_en   timestamptz;

ALTER TABLE decisiones
  -- Qué tan natural sonaba, y por qué perdió puntos.
  ADD puntos  integer CHECK (puntos BETWEEN 0 AND 100),
  ADD peros   text[] NOT NULL DEFAULT '{}',
  ADD rescate boolean NOT NULL DEFAULT false,
  -- Qué versión de la frase se usó: así se aprende cuál consigue más respuestas.
  ADD gancho  text;
CREATE INDEX decisiones_gancho ON decisiones (empresa_id, gancho) WHERE gancho IS NOT NULL;

-- «Propia»: cada cliente lleva su mensaje, revisado antes de enviar.
ALTER TABLE campanas
  ADD propia      boolean NOT NULL DEFAULT false,
  -- Por qué se detuvo sola, y desde cuándo se vuelve a contar después de que el dueño la revisó.
  ADD freno       text,
  ADD revisada_en timestamptz;
ALTER TABLE campana_destinos
  ADD texto       text CHECK (btrim(texto) <> ''),
  -- La nota del dueño sobre ese cliente. Nunca se le envía.
  ADD contexto    text,
  ADD vehiculos   bigint[] NOT NULL DEFAULT '{}',
  ADD gancho      text,
  ADD puntos      integer CHECK (puntos BETWEEN 0 AND 100),
  ADD sigue       boolean;

-- Lo que Órbita dice por iniciativa propia, como lo escribió el dueño. Lo que no está aquí sale con el texto de fábrica.
CREATE TABLE frases (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  clave       text NOT NULL CHECK (clave <> ''),
  texto       text NOT NULL CHECK (btrim(texto) <> ''),
  UNIQUE (empresa_id, clave)
);

CREATE TABLE citas (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  vehiculo_id      bigint,
  para             timestamptz NOT NULL,
  estado           text NOT NULL DEFAULT 'por_confirmar'
                   CHECK (estado IN ('por_confirmar', 'confirmada', 'cumplida', 'no_vino', 'cancelada')),
  creada_en        timestamptz NOT NULL DEFAULT now(),
  recordada_en     timestamptz,
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id),
  FOREIGN KEY (empresa_id, vehiculo_id) REFERENCES vehiculos (empresa_id, id)
);
-- Un cliente tiene una sola visita por delante: si cambia de día, cambia la misma.
CREATE UNIQUE INDEX citas_vigente ON citas (conversacion_id) WHERE estado IN ('por_confirmar', 'confirmada');
CREATE INDEX citas_agenda ON citas (empresa_id, para);

-- Lo aprendido de los resultados. Uno nuevo solo reemplaza al vigente si acierta más con clientes que no vio.
CREATE TABLE modelos (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  clase       text NOT NULL CHECK (clase IN ('contesta', 'cita')),
  -- JSON: cuánto pesa cada rasgo.
  pesos       text NOT NULL,
  acierto     double precision NOT NULL,
  casos       integer NOT NULL,
  vigente     boolean NOT NULL,
  creado_en   timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX modelos_vigente ON modelos (empresa_id, clase) WHERE vigente;

-- Frases que Órbita no supo contestar y el tema que se deduce de cómo las contestó una persona.
CREATE TABLE sugerencias (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  mensaje_id       bigint NOT NULL UNIQUE,
  frase            text NOT NULL CHECK (btrim(frase) <> ''),
  tema             text NOT NULL,
  -- Con qué contestó la persona, para que el dueño juzgue.
  respuesta        text,
  estado           text NOT NULL DEFAULT 'nueva' CHECK (estado IN ('nueva', 'aceptada', 'descartada')),
  creada_en        timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id),
  FOREIGN KEY (empresa_id, mensaje_id) REFERENCES mensajes (empresa_id, id) ON DELETE CASCADE
);
CREATE INDEX sugerencias_nuevas ON sugerencias (empresa_id, id DESC) WHERE estado = 'nueva';
