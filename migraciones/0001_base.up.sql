-- D-01: modelo común a todos los canales.
-- Cada tabla lleva empresa_id y las referencias lo incluyen: la base impide enlazar datos de dos empresas.

CREATE TABLE empresas (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  nombre      text NOT NULL CHECK (btrim(nombre) <> ''),
  activa      boolean NOT NULL DEFAULT true,
  creada_en   timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE usuarios (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  nombre      text NOT NULL,
  correo      text NOT NULL,
  clave_hash  text NOT NULL,
  rol         text NOT NULL CHECK (rol IN ('dueno', 'vendedor')),
  activo      boolean NOT NULL DEFAULT true,
  creado_en   timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, id)
);
CREATE UNIQUE INDEX usuarios_correo ON usuarios (lower(correo));

-- Las credenciales del canal no van aquí: viven en el almacén propio de cada conexión.
CREATE TABLE conexiones (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  canal       text NOT NULL CHECK (canal IN ('whatsapp', 'messenger', 'instagram', 'tiktok')),
  nombre      text NOT NULL,
  estado      text NOT NULL DEFAULT 'desconectada'
              CHECK (estado IN ('desconectada', 'vinculando', 'conectada', 'requiere_intervencion')),
  motivo      text,
  creada_en   timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, id)
);

CREATE TABLE contactos (
  id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id     bigint NOT NULL REFERENCES empresas,
  nombre         text,
  -- De dónde salió el nombre: uno puesto a mano no lo pisa uno automático.
  nombre_origen  text CHECK (nombre_origen IN ('manual', 'agenda', 'chat', 'perfil')),
  creado_en      timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, id),
  CHECK ((nombre IS NULL) = (nombre_origen IS NULL))
);

-- Un contacto puede tener varias identidades (teléfono, LID, usuario de otra red).
-- Unir contactos es cambiar el dueño de una identidad, nunca comparar nombres.
CREATE TABLE identidades (
  id           bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id   bigint NOT NULL,
  contacto_id  bigint NOT NULL,
  canal        text NOT NULL CHECK (canal IN ('whatsapp', 'messenger', 'instagram', 'tiktok')),
  tipo         text NOT NULL,
  valor        text NOT NULL CHECK (valor <> ''),
  -- Hay identificadores que solo valen dentro de una página: ahí se guarda cuál. Vacío si es global.
  ambito       text NOT NULL DEFAULT '',
  creada_en    timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, canal, tipo, ambito, valor),
  FOREIGN KEY (empresa_id, contacto_id) REFERENCES contactos (empresa_id, id)
);
CREATE INDEX identidades_contacto ON identidades (empresa_id, contacto_id);

CREATE TABLE conversaciones (
  id                 bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id         bigint NOT NULL,
  conexion_id        bigint NOT NULL,
  id_externo         text NOT NULL CHECK (id_externo <> ''),
  tipo               text NOT NULL CHECK (tipo IN ('individual', 'grupo')),
  contacto_id        bigint,
  estado             text NOT NULL DEFAULT 'esperando'
                     CHECK (estado IN ('esperando', 'atendiendo', 'resuelta')),
  responsable_id     bigint,
  ultimo_mensaje_en  timestamptz,
  creada_en          timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, id),
  UNIQUE (conexion_id, id_externo),
  FOREIGN KEY (empresa_id, conexion_id) REFERENCES conexiones (empresa_id, id),
  FOREIGN KEY (empresa_id, contacto_id) REFERENCES contactos (empresa_id, id),
  FOREIGN KEY (empresa_id, responsable_id) REFERENCES usuarios (empresa_id, id)
);
CREATE INDEX conversaciones_bandeja
  ON conversaciones (empresa_id, estado, ultimo_mensaje_en DESC NULLS LAST, id DESC);

CREATE TABLE mensajes (
  id               bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id       bigint NOT NULL,
  conversacion_id  bigint NOT NULL,
  -- NULL si la fuente no lo trae (un chat exportado). Nunca se inventa.
  id_externo       text CHECK (id_externo <> ''),
  -- En grupos, quién lo escribió.
  autor_externo    text NOT NULL DEFAULT '',
  propio           boolean NOT NULL,
  origen           text NOT NULL CHECK (origen IN ('en_vivo', 'historial', 'por_pedido', 'importado', 'migrado')),
  tipo             text NOT NULL,
  texto            text,
  -- Fecha original del canal. NULL si no la informó.
  enviado_en       timestamptz,
  recibido_en      timestamptz NOT NULL DEFAULT now(),
  estado_entrega   text CHECK (estado_entrega IN ('pendiente', 'enviado', 'entregado', 'leido', 'fallido')),
  editado_en       timestamptz,
  eliminado_en     timestamptz,
  -- Huella para no duplicar lo que llega sin identificador.
  huella           bytea,
  UNIQUE (empresa_id, id),
  FOREIGN KEY (empresa_id, conversacion_id) REFERENCES conversaciones (empresa_id, id),
  CHECK (id_externo IS NOT NULL OR huella IS NOT NULL)
);
CREATE UNIQUE INDEX mensajes_unicos
  ON mensajes (conversacion_id, id_externo, autor_externo, propio) WHERE id_externo IS NOT NULL;
CREATE UNIQUE INDEX mensajes_huella
  ON mensajes (conversacion_id, huella) WHERE id_externo IS NULL;
CREATE INDEX mensajes_orden ON mensajes (conversacion_id, enviado_en DESC NULLS LAST, id DESC);

CREATE TABLE archivos (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL,
  mensaje_id  bigint NOT NULL,
  mime        text,
  nombre      text,
  bytes       bigint CHECK (bytes >= 0),
  sha256      bytea CHECK (octet_length(sha256) = 32),
  ruta        text,
  estado      text NOT NULL DEFAULT 'pendiente'
              CHECK (estado IN ('pendiente', 'disponible', 'no_recuperable')),
  motivo      text,
  FOREIGN KEY (empresa_id, mensaje_id) REFERENCES mensajes (empresa_id, id),
  CHECK (estado <> 'disponible' OR ruta IS NOT NULL)
);
CREATE INDEX archivos_mensaje ON archivos (empresa_id, mensaje_id);
CREATE INDEX archivos_huella ON archivos (empresa_id, sha256);

-- S-04: cola de tareas. La clave impide repetir una operación tras un corte o un reintento.
CREATE TABLE tareas (
  id             bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id     bigint NOT NULL REFERENCES empresas,
  tipo           text NOT NULL,
  clave          text NOT NULL,
  datos          jsonb NOT NULL DEFAULT '{}',
  prioridad      smallint NOT NULL DEFAULT 0,
  estado         text NOT NULL DEFAULT 'pendiente'
                 CHECK (estado IN ('pendiente', 'en_ejecucion', 'completada', 'completada_parcial',
                                   'en_espera', 'requiere_intervencion', 'fallida', 'cancelada')),
  motivo         text,
  avance         integer NOT NULL DEFAULT 0 CHECK (avance >= 0),
  total          integer CHECK (total >= 0),
  intentos       integer NOT NULL DEFAULT 0,
  max_intentos   integer NOT NULL DEFAULT 1 CHECK (max_intentos > 0),
  disponible_en  timestamptz NOT NULL DEFAULT now(),
  vence_en       timestamptz,
  creada_en      timestamptz NOT NULL DEFAULT now(),
  terminada_en   timestamptz,
  UNIQUE (empresa_id, tipo, clave),
  -- Un problema nunca se guarda sin su explicación.
  CHECK (estado NOT IN ('completada_parcial', 'en_espera', 'requiere_intervencion', 'fallida') OR motivo IS NOT NULL),
  CHECK ((estado = 'en_ejecucion') = (vence_en IS NOT NULL)),
  CHECK ((estado IN ('completada', 'completada_parcial', 'fallida', 'cancelada')) = (terminada_en IS NOT NULL))
);
CREATE INDEX tareas_por_tomar ON tareas (prioridad DESC, disponible_en, id) WHERE estado = 'pendiente';

-- Registro de quién hizo qué. Sin textos de clientes. Solo se agrega.
CREATE TABLE auditoria (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  usuario_id  bigint,
  accion      text NOT NULL,
  entidad     text NOT NULL,
  entidad_id  bigint,
  detalle     jsonb NOT NULL DEFAULT '{}',
  ocurrio_en  timestamptz NOT NULL DEFAULT now(),
  FOREIGN KEY (empresa_id, usuario_id) REFERENCES usuarios (empresa_id, id)
);
CREATE INDEX auditoria_fecha ON auditoria (empresa_id, ocurrio_en DESC);
CREATE FUNCTION auditoria_solo_agregar() RETURNS trigger LANGUAGE plpgsql AS
  $$ BEGIN RAISE EXCEPTION 'La auditoría no se modifica'; END $$;
CREATE TRIGGER auditoria_fija BEFORE UPDATE OR DELETE ON auditoria
  FOR EACH ROW EXECUTE FUNCTION auditoria_solo_agregar();
