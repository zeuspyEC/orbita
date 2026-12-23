-- El chat donde el dueño prueba, en su propio teléfono, lo que Órbita le diría a un cliente. Uno por empresa: así una prueba
-- nunca le llega a un cliente.
ALTER TABLE conversaciones ADD COLUMN de_prueba boolean NOT NULL DEFAULT false;
CREATE UNIQUE INDEX conversaciones_de_prueba ON conversaciones (empresa_id) WHERE de_prueba;
