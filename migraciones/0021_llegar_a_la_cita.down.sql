DROP TABLE sugerencias;
DROP TABLE modelos;
DROP TABLE citas;
DROP TABLE frases;
ALTER TABLE campana_destinos DROP texto, DROP contexto, DROP vehiculos, DROP gancho, DROP puntos, DROP sigue;
ALTER TABLE campanas DROP propia, DROP freno, DROP revisada_en;
ALTER TABLE decisiones DROP puntos, DROP peros, DROP rescate, DROP gancho;
ALTER TABLE conversaciones DROP sostenida_en, DROP interes, DROP interes_por, DROP interes_en, DROP propuso_en;
ALTER TABLE flujos DROP rescate, DROP citas_solas, DROP meta, DROP iniciativa_desde, DROP iniciativa_hasta, DROP frenado_hasta;
