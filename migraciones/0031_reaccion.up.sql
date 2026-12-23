-- La reacción de una persona del negocio a un mensaje («🤝»): vale como haberlo atendido.
ALTER TABLE mensajes ADD COLUMN reaccion text;
