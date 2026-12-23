-- Falla si ya hay algo de Facebook: deshacer no puede borrar datos.
ALTER TABLE conexiones DROP CONSTRAINT conexiones_canal_check,
  ADD CONSTRAINT conexiones_canal_check CHECK (canal IN ('whatsapp', 'messenger', 'instagram', 'tiktok'));
ALTER TABLE identidades DROP CONSTRAINT identidades_canal_check,
  ADD CONSTRAINT identidades_canal_check CHECK (canal IN ('whatsapp', 'messenger', 'instagram', 'tiktok'));
