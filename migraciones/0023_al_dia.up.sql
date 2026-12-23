-- S-02: ponerse al día con quienes ya esperaban respuesta, de uno en uno y solo los que el dueño eligió.
ALTER TABLE conversaciones
  -- Cuándo lo pidió, y el mensaje que vio al pedirlo: si el cliente vuelve a escribir, ya no es lo que aprobó.
  ADD al_dia_en       timestamptz,
  ADD al_dia_mensaje  bigint,
  -- Por qué no se le contestó, si no se pudo.
  ADD al_dia_motivo   text;
CREATE INDEX conversaciones_al_dia ON conversaciones (conexion_id, al_dia_en) WHERE al_dia_en IS NOT NULL;
