ALTER TABLE contactos DROP COLUMN ignorado_en;
UPDATE contactos SET ignorado = 'otro' WHERE ignorado = 'solo_credito';
ALTER TABLE contactos DROP CONSTRAINT contactos_ignorado_check;
ALTER TABLE contactos ADD CONSTRAINT contactos_ignorado_check CHECK (ignorado IN
  ('problema', 'ya_compro', 'no_es_cliente', 'otro', 'hizo_negocio', 'comision', 'hizo_cambio', 'no_responder'));
UPDATE toques SET clase = 'recordar' WHERE clase = 'vispera';
ALTER TABLE toques DROP CONSTRAINT toques_clase_check;
ALTER TABLE toques ADD CONSTRAINT toques_clase_check CHECK (clase IN ('recordar', 'no_vino', 'paso', 'despues', 'llego', 'novedades', 'silencio', 'retomar', 'apertura'));
ALTER TABLE citas DROP COLUMN vispera_en, DROP COLUMN acordada_en;
ALTER TABLE decisiones DROP COLUMN aviso;
ALTER TABLE flujos DROP COLUMN repasado;
DROP TABLE fallos;
DROP TABLE palabras;
DROP TABLE preguntas;
DROP TABLE saberes;
