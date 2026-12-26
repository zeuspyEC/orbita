-- Lo que AutoPublicador anota de cada uno desde su contrato 15. Nulo: su catálogo no lo dice, y entonces no se sabe.
ALTER TABLE vehiculos
  -- Cada uno como «golpe: rayón en la puerta».
  ADD COLUMN detalles text[],
  ADD COLUMN visita text CHECK (visita IN ('patio', 'cita', 'no')),
  ADD COLUMN prueba_manejo boolean,
  ADD COLUMN solo_contado boolean,
  ADD COLUMN vendido_en timestamptz,
  -- Privado: hasta cuánto acepta bajar el dueño. No se le dice a nadie ni sale en ninguna pantalla.
  ADD COLUMN minimo bigint CHECK (minimo > 0);
-- Las placas vendidas hace menos de 48 horas, según el catálogo.
ALTER TABLE catalogos ADD COLUMN recien_vendidos text[] NOT NULL DEFAULT '{}';
