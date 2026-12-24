-- Lo que el vendedor escribe a mano en la ficha y el nombre no dice: motor, puertas, tracción y carrocería (dueño, 23-dic: «se supone que se
-- debe sincronizar completamente y solito»). Órbita solo leía el nombre: a «busco un 4x4» le faltaban los que lo son.
ALTER TABLE vehiculos ADD COLUMN rasgos text CHECK (length(rasgos) <= 120);
