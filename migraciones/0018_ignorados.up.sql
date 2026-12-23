-- Más motivos para dejar de tratar con un cliente: ya cerró un negocio, dejó su carro a comisión, ya hizo un cambio, o el
-- dueño simplemente no quiere responderle. Ignorado: Órbita no le escribe, no avisa y no lo cuenta.
ALTER TABLE contactos DROP CONSTRAINT contactos_ignorado_check;
ALTER TABLE contactos ADD CONSTRAINT contactos_ignorado_check CHECK (ignorado IN
  ('problema', 'ya_compro', 'no_es_cliente', 'otro', 'hizo_negocio', 'comision', 'hizo_cambio', 'no_responder'));
