-- A-03: responder solo, con reglas del negocio. Apagado de fábrica; antes de enviar se puede dejar observando.
CREATE TABLE flujos (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id   bigint NOT NULL UNIQUE REFERENCES empresas,
  modo         text NOT NULL DEFAULT 'apagado' CHECK (modo IN ('apagado', 'observando', 'respondiendo')),
  -- Horario del negocio: minutos del día, días (1 es lunes) y diferencia con la hora universal.
  desde        integer NOT NULL CHECK (desde BETWEEN 0 AND 1439),
  hasta        integer NOT NULL CHECK (hasta BETWEEN 1 AND 1440),
  dias         integer[] NOT NULL,
  zona         integer NOT NULL CHECK (zona BETWEEN -900 AND 900),
  -- Segundos que se espera por si el cliente sigue escribiendo.
  espera       integer NOT NULL CHECK (espera BETWEEN 5 AND 300),
  -- Minutos sin meterse después de que escribe una persona del negocio.
  pausa        integer NOT NULL CHECK (pausa BETWEEN 0 AND 10080),
  -- Respuestas automáticas por cliente al día.
  tope         integer NOT NULL CHECK (tope BETWEEN 1 AND 50),
  reservado    text NOT NULL,
  disponibles  text NOT NULL,
  -- Con todos se contesta lo que llegue desde que se encendió, y se retoma lo hablado desde la primera vez.
  encendido_en timestamptz,
  estrenado_en timestamptz
);

CREATE TABLE reglas (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  nombre      text NOT NULL CHECK (btrim(nombre) <> ''),
  cuando      text NOT NULL CHECK (cuando IN ('tema', 'primero', 'fuera', 'silencio', 'retomar')),
  temas       text[] NOT NULL DEFAULT '{}',
  -- Vacío: se usan las respuestas guardadas de ese tema.
  texto       text,
  adjunto     text CHECK (adjunto IN ('catalogo', 'ficha')),
  -- Solo para «silencio» y «retomar»: horas sin que el cliente conteste.
  horas       integer CHECK (horas BETWEEN 1 AND 720),
  -- Después de contestar, entrega la conversación a una persona: quiere venir, o es momento de cerrar.
  avisa       boolean NOT NULL DEFAULT false,
  activa      boolean NOT NULL DEFAULT true,
  UNIQUE (empresa_id, id),
  CHECK ((cuando IN ('silencio', 'retomar')) = (horas IS NOT NULL)),
  CHECK ((cuando = 'tema') = (cardinality(temas) > 0))
);

ALTER TABLE vehiculos ADD matricula text;
ALTER TABLE mensajes ADD automatico boolean NOT NULL DEFAULT false;
-- Responder solo, con este cliente: nulo, como diga el ajuste general; si no, lo que eligió una persona.
ALTER TABLE conversaciones
  ADD automatico     boolean,
  -- Llegó a donde hace falta una persona: Órbita ya no contesta hasta que se lo pidan.
  ADD entregada      boolean NOT NULL DEFAULT false,
  -- La lleva una persona o el cliente quedó en avisar: si se enfría, se retoma a los días y no a las horas.
  ADD calma          boolean NOT NULL DEFAULT false,
  -- Por qué necesita a una persona. Vale hasta que alguien del negocio le escribe o pide que Órbita siga.
  ADD ayuda          text,
  ADD ayuda_en       timestamptz,
  -- Desde aquí Órbita vuelve a encargarse, aunque alguien acabe de escribir.
  ADD retomada_en    timestamptz;
CREATE INDEX conversaciones_ayuda ON conversaciones (empresa_id) WHERE ayuda IS NOT NULL;
-- Lista negra: se conserva con todo su historial, pero no cuenta, no avisa y Órbita no le escribe.
-- Nulo: no se ignora. Si no, por qué.
ALTER TABLE contactos ADD ignorado text CHECK (ignorado IN ('problema', 'ya_compro', 'no_es_cliente', 'otro'));
-- Quien no contestó a ningún seguimiento.
ALTER TABLE contactos DROP CONSTRAINT contactos_etapa_check;
ALTER TABLE contactos ADD CONSTRAINT contactos_etapa_check
  CHECK (etapa IN ('interesado', 'negociando', 'vendido', 'descartado', 'sin_respuesta'));

-- Qué se decidió con cada mensaje y por qué. Una sola decisión por mensaje: un corte no la repite.
CREATE TABLE decisiones (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  mensaje_id       bigint NOT NULL UNIQUE,
  regla_id         bigint REFERENCES reglas ON DELETE SET NULL,
  resultado        text NOT NULL CHECK (resultado IN ('enviada', 'observada', 'omitida')),
  motivo           text,
  texto            text,
  adjunto          text,
  creada_en        timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id),
  FOREIGN KEY (empresa_id, mensaje_id) REFERENCES mensajes (empresa_id, id) ON DELETE CASCADE
);
CREATE INDEX decisiones_recientes ON decisiones (empresa_id, id DESC);
CREATE INDEX decisiones_conversacion ON decisiones (conversacion_id, creada_en);

-- A-04: escribir a varios, de uno en uno y despacio. Nace en pausa: la empieza una persona.
CREATE TABLE campanas (
  id            bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id    bigint NOT NULL REFERENCES empresas,
  conexion_id   bigint NOT NULL,
  nombre        text NOT NULL CHECK (btrim(nombre) <> ''),
  texto         text NOT NULL CHECK (btrim(texto) <> ''),
  catalogo      boolean NOT NULL,
  -- Después, Órbita responde y hace el seguimiento de cada uno.
  sigue         boolean NOT NULL,
  por_dia       integer NOT NULL CHECK (por_dia BETWEEN 1 AND 100),
  estado        text NOT NULL DEFAULT 'pausada' CHECK (estado IN ('pausada', 'enviando', 'terminada')),
  siguiente_en  timestamptz NOT NULL DEFAULT now(),
  creada_en     timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, id),
  FOREIGN KEY (empresa_id, conexion_id) REFERENCES conexiones (empresa_id, id)
);
CREATE TABLE campana_destinos (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  campana_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  estado           text NOT NULL DEFAULT 'espera' CHECK (estado IN ('espera', 'enviado', 'omitido')),
  motivo           text,
  hecho_en         timestamptz,
  mensajes         bigint[] NOT NULL DEFAULT '{}',
  UNIQUE (campana_id, conversacion_id),
  FOREIGN KEY (empresa_id, campana_id) REFERENCES campanas (empresa_id, id) ON DELETE CASCADE,
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id)
);
CREATE INDEX campana_destinos_conversacion ON campana_destinos (conversacion_id);
