DROP INDEX contactos_seguir;
ALTER TABLE contactos
  DROP etapa, DROP busca, DROP presupuesto, DROP notas, DROP etiquetas, DROP seguir_el, DROP seguir_motivo, DROP ficha_version;
