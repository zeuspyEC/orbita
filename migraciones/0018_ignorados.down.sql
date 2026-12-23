UPDATE contactos SET ignorado = 'otro' WHERE ignorado IN ('hizo_negocio', 'comision', 'hizo_cambio', 'no_responder');
ALTER TABLE contactos DROP CONSTRAINT contactos_ignorado_check;
ALTER TABLE contactos ADD CONSTRAINT contactos_ignorado_check CHECK (ignorado IN ('problema', 'ya_compro', 'no_es_cliente', 'otro'));
