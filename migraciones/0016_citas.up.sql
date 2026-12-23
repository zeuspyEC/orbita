-- Horario en que se recibe a los clientes en persona (minutos del día, hora local). Órbita puede contestar a toda
-- hora, pero solo ofrece esperar al cliente dentro de este horario. Por defecto 8:30 a 17:30.
ALTER TABLE flujos
  ADD citas_desde integer NOT NULL DEFAULT 510 CHECK (citas_desde BETWEEN 0 AND 1439),
  ADD citas_hasta integer NOT NULL DEFAULT 1050 CHECK (citas_hasta BETWEEN 1 AND 1440),
  ADD CHECK (citas_desde < citas_hasta);
