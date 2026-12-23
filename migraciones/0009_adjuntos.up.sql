-- W-07: fotos, audios, videos y documentos. Lo que hace falta para bajarlos del canal y descifrarlos.
ALTER TABLE archivos
  ADD ruta_canal    text,
  ADD clave         bytea,
  ADD huella_canal  bytea,
  -- Para reservar su sitio antes de que cargue: si no, lo que se está leyendo se mueve.
  ADD ancho         integer CHECK (ancho > 0),
  ADD alto          integer CHECK (alto > 0),
  ADD pedido_en     timestamptz,
  ADD intentos      integer NOT NULL DEFAULT 0,
  ADD proximo_en    timestamptz NOT NULL DEFAULT now();
-- Un mensaje lleva un archivo. Así repetir un lote no lo anota dos veces.
DROP INDEX archivos_mensaje;
CREATE UNIQUE INDEX archivos_mensaje ON archivos (mensaje_id);
CREATE INDEX archivos_por_bajar ON archivos (proximo_en) WHERE estado = 'pendiente';
