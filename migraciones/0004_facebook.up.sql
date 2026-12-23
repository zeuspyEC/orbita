-- Facebook: publicaciones y comentarios. Sus mensajes privados llegan por Messenger, que es otro canal.
ALTER TABLE conexiones DROP CONSTRAINT conexiones_canal_check,
  ADD CONSTRAINT conexiones_canal_check CHECK (canal IN ('whatsapp', 'facebook', 'messenger', 'instagram', 'tiktok'));
ALTER TABLE identidades DROP CONSTRAINT identidades_canal_check,
  ADD CONSTRAINT identidades_canal_check CHECK (canal IN ('whatsapp', 'facebook', 'messenger', 'instagram', 'tiktok'));
