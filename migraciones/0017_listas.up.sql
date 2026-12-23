-- Grupos de clientes (listas; los grupos de WhatsApp son otra cosa), cada uno con su propio interruptor, y la prioridad de cada conversación.
-- Qué hace Órbita con un cliente: lo elegido en su chat manda; si no, lo de su grupo; si no, el ajuste general.
CREATE TABLE listas (
  id          bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  empresa_id  bigint NOT NULL REFERENCES empresas,
  nombre      text NOT NULL CHECK (btrim(nombre) <> '' AND length(nombre) <= 60),
  -- ignorar: Órbita no le escribe ni lo cuenta; avisar: solo anota lo que diría; responder: contesta sola;
  -- retomar: contesta y además el dueño puede preparar mensajes para despertar a los que se quedaron callados.
  modo        text NOT NULL DEFAULT 'avisar' CHECK (modo IN ('ignorar', 'avisar', 'responder', 'retomar')),
  creado_en   timestamptz NOT NULL DEFAULT now(),
  UNIQUE (empresa_id, nombre),
  UNIQUE (empresa_id, id)
);
ALTER TABLE conversaciones
  ADD lista_id bigint,
  ADD prioridad smallint CHECK (prioridad BETWEEN 1 AND 3),
  ADD FOREIGN KEY (empresa_id, lista_id) REFERENCES listas (empresa_id, id) ON DELETE SET NULL (lista_id);
CREATE INDEX conversaciones_lista ON conversaciones (lista_id) WHERE lista_id IS NOT NULL;

-- El modo que vale para un chat: 'apagado', 'observando' o 'respondiendo'. Con general NULL dice solo lo elegido para
-- el chat o su grupo (NULL si ninguno eligió).
CREATE FUNCTION modo_chat(automatico boolean, lista bigint, general text) RETURNS text LANGUAGE sql STABLE AS $$
  SELECT CASE WHEN automatico THEN 'respondiendo' WHEN NOT automatico THEN 'apagado'
              ELSE coalesce((SELECT CASE g.modo WHEN 'ignorar' THEN 'apagado' WHEN 'avisar' THEN 'observando' ELSE 'respondiendo' END
                             FROM listas g WHERE g.id = lista), general) END
$$;
