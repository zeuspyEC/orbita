-- El cerebro cuenta cada madrugada qué mantiene conversando al cliente y qué lo enfría, y guarda el resultado junto a lo demás que aprende (dueño, 24-dic: «debe ser
-- capaz de lograrlo y mejorar, para evitar que el cliente ya no esté interesado»).
ALTER TABLE modelos DROP CONSTRAINT modelos_clase_check, ADD CONSTRAINT modelos_clase_check CHECK (clase IN ('contesta', 'cita', 'jugadas'));
-- Al no contestar una llamada, el teléfono del dueño mandaba solo un mensaje en blanco. Órbita lo tomaba por una persona atendiendo y se quedaba callada (24-dic).
CREATE FUNCTION en_blanco(t text) RETURNS boolean LANGUAGE sql IMMUTABLE PARALLEL SAFE AS
$$ SELECT btrim(coalesce(t, ''), E' \n\t\u200e\u200f\u200b\u2060') = '' $$;
