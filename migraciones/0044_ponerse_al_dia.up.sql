-- Ponerse al día: lo que un cliente necesita y Órbita no pudo darle. Se queda aquí hasta que una persona lo atienda, no hasta que lo vea.
ALTER TABLE avisos
  -- Órbita no contestó y se lo dejó a una persona.
  ADD COLUMN para_ti boolean NOT NULL DEFAULT false,
  -- Qué necesita, en una frase. NULL: todavía no se revisa. Vacío: es solo para saberlo.
  ADD COLUMN necesita text,
  -- Hay que mandarle algo (la matrícula, una foto, un video): escribirle no basta.
  ADD COLUMN mandar boolean NOT NULL DEFAULT false,
  ADD COLUMN atendido_en timestamptz,
  -- Con qué mensaje lo atendió una persona: de ahí se aprende qué había que contestar.
  ADD COLUMN respuesta_id bigint REFERENCES mensajes ON DELETE SET NULL;
CREATE INDEX avisos_por_atender ON avisos (empresa_id, conversacion_id) WHERE necesita <> '' AND atendido_en IS NULL;
CREATE INDEX avisos_respuesta ON avisos (respuesta_id) WHERE respuesta_id IS NOT NULL;
