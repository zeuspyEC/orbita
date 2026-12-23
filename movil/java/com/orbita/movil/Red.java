package com.orbita.movil;

import android.content.Context;
import android.webkit.CookieManager;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/** Habla con la Órbita de la PC con la misma sesión que se abrió en la pantalla: la contraseña no se guarda en el teléfono. */
final class Red {
    private static String base;

    private Red() {}

    /** La sesión se terminó o todavía no se entra. */
    static final class SinSesion extends IOException {
        private static final long serialVersionUID = 1;

        SinSesion() {
            super("Entra a Órbita");
        }
    }

    /** La dirección de la PC en la red privada. Se pone al construir la aplicación: no está en el código. */
    static synchronized String base(Context c) {
        if (base == null) {
            try (InputStream in = c.getAssets().open("config.json")) {
                base = new JSONObject(new String(leer(in), "UTF-8")).getString("url").replaceAll("/+$", "");
            } catch (IOException | JSONException e) {
                base = "http://127.0.0.1";
            }
        }
        return base;
    }

    static byte[] leer(InputStream in) throws IOException {
        ByteArrayOutputStream out = new ByteArrayOutputStream();
        byte[] b = new byte[32768];
        for (int n; (n = in.read(b)) > 0; ) out.write(b, 0, n);
        return out.toByteArray();
    }

    /** Copia la sesión de la pantalla: así el vigía no carga un navegador entero solo para leerla. Al salir, se borra. */
    static void recordar(Context c) {
        c.getSharedPreferences("sesion", Context.MODE_PRIVATE).edit().putString("galletas", CookieManager.getInstance().getCookie(base(c))).apply();
    }

    static String galletas(Context c) {
        return c.getSharedPreferences("sesion", Context.MODE_PRIVATE).getString("galletas", null);
    }

    /** Lo que se está pidiendo, para poder cortarlo desde afuera si la conexión se quedó muda. */
    interface Hilo {
        void abierto(HttpURLConnection h);
    }

    /** `cuerpo` nulo: solo pregunta. `segundos`: lo que se espera por la respuesta. */
    static String pedir(Context c, String ruta, byte[] cuerpo, int segundos, Hilo hilo) throws IOException {
        String galletas = galletas(c);
        if (galletas == null || galletas.isEmpty()) throw new SinSesion();
        HttpURLConnection h = (HttpURLConnection) new URL(base(c) + ruta).openConnection();
        if (hilo != null) hilo.abierto(h);
        try {
            h.setConnectTimeout(12_000);
            h.setReadTimeout(segundos * 1000);
            h.setUseCaches(false);
            h.setRequestProperty("Cookie", galletas);
            h.setRequestProperty("Accept", "application/json");
            if (cuerpo != null) {
                h.setRequestMethod("POST");
                h.setDoOutput(true);
                h.setRequestProperty("Content-Type", "application/octet-stream");
                h.setFixedLengthStreamingMode(cuerpo.length);
                try (OutputStream out = h.getOutputStream()) {
                    out.write(cuerpo);
                }
            }
            int r = h.getResponseCode();
            if (r == 401) throw new SinSesion();
            if (r >= 400) {
                String motivo = "La PC contestó " + r;
                try (InputStream in = h.getErrorStream()) {
                    if (in != null) motivo = new JSONObject(new String(leer(in), "UTF-8")).optString("error", motivo);
                } catch (JSONException e) {
                    // No es una respuesta de Órbita: vale el número.
                }
                throw new IOException(motivo);
            }
            try (InputStream in = h.getInputStream()) {
                return new String(leer(in), "UTF-8");
            }
        } finally {
            h.disconnect();
        }
    }
}
