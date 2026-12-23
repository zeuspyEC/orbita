-- Lo que se dice en una nota de voz, escrito por el reconocedor de esta PC.
ALTER TABLE archivos
  ADD oido text,
  -- De 0 a 100. Con poca, no se contesta solo: la oye una persona.
  ADD certeza smallint CHECK (certeza BETWEEN 0 AND 100),
  -- Cuándo se puso a la espera de escucharla: mientras tanto no se contesta.
  ADD oido_en timestamptz,
  ADD oido_falla text,
  ADD CHECK (oido IS NULL OR certeza IS NOT NULL);
