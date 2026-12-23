package com.orbita.movil;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.app.DownloadManager;
import android.content.ActivityNotFoundException;
import android.content.ComponentName;
import android.content.Intent;
import android.content.SharedPreferences;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Environment;
import android.os.PowerManager;
import android.provider.Settings;
import android.webkit.CookieManager;
import android.webkit.MimeTypeMap;
import android.webkit.URLUtil;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.Toast;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.io.InputStream;
import java.util.ArrayList;
import java.util.Locale;

/** La pantalla de Órbita, que corre en la PC. Recibe las capturas que se le comparten y abre el chat del aviso que se toca. */
public class Principal extends Activity {
    private static final int ELEGIR = 1;
    private WebView web;
    private ValueCallback<Uri[]> elige;
    /** Lo que hay que decirle a la página cuando termine de abrir y haya sesión. */
    private long chat = 0;
    private JSONArray capturas = null;
    private boolean conSesion = false;
    private boolean aLaVista = false;

    @Override
    protected void onCreate(Bundle guardado) {
        super.onCreate(guardado);
        web = new WebView(this);
        web.setBackgroundColor(Color.parseColor("#0C0D0F"));
        setContentView(web);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setAllowFileAccess(false);
        s.setMediaPlaybackRequiresUserGesture(false);
        // La página sabe que está dentro de la aplicación y qué versión es: así ofrece la nueva cuando la haya.
        s.setUserAgentString(s.getUserAgentString() + " OrbitaMovil/" + version());
        CookieManager.getInstance().setAcceptCookie(true);
        web.setWebViewClient(new Cliente());
        web.setWebChromeClient(new Cromo());
        web.setDownloadListener((url, agente, disposicion, tipo, largo) -> bajar(url, disposicion, tipo));
        web.loadUrl(Red.base(this) + "/");
        // Aunque la PC no conteste ahora: el vigía avisa cuando vuelva.
        if (Red.galletas(this) != null) Vigia.encender(this);
        recibir(getIntent());
    }

    @SuppressWarnings("deprecation")
    private long version() {
        try {
            return getPackageManager().getPackageInfo(getPackageName(), 0).versionCode;
        } catch (PackageManager.NameNotFoundException e) {
            return 0;
        }
    }

    @Override
    protected void onNewIntent(Intent i) {
        super.onNewIntent(i);
        setIntent(i);
        recibir(i);
    }

    @Override
    protected void onResume() {
        super.onResume();
        aLaVista = true;
        web.onResume();
        entregar();
        if (conSesion) permisos();
    }

    @Override
    protected void onPause() {
        super.onPause();
        aLaVista = false;
        web.removeCallbacks(entrega);
        web.onPause();
        // Si cerró la sesión o entró con otra, el vigía se entera al salir de la pantalla.
        if (conSesion) sesion();
    }

    private void sesion() {
        CookieManager.getInstance().flush();
        Red.recordar(this);
        Vigia.encender(this);
    }

    /** Lo que Android tiene que permitir para que los avisos lleguen con la pantalla apagada. De uno en uno y una sola vez. */
    private void permisos() {
        SharedPreferences p = getPreferences(MODE_PRIVATE);
        if (Build.VERSION.SDK_INT >= 33 && !p.getBoolean("avisos", false) && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            p.edit().putBoolean("avisos", true).apply();
            requestPermissions(new String[] {Manifest.permission.POST_NOTIFICATIONS}, 2);
            return;
        }
        if (!p.getBoolean("bateria", false) && !getSystemService(PowerManager.class).isIgnoringBatteryOptimizations(getPackageName())) {
            p.edit().putBoolean("bateria", true).apply();
            if (ir(new Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + getPackageName())))) return;
        }
        if (!p.getBoolean("inicio", false) && "xiaomi redmi poco".contains(Build.MANUFACTURER.toLowerCase(Locale.ROOT))) {
            p.edit().putBoolean("inicio", true).apply();
            Intent i = new Intent().setComponent(new ComponentName("com.miui.securitycenter", "com.miui.permcenter.autostart.AutoStartManagementActivity"));
            new AlertDialog.Builder(this)
                    .setTitle("Un paso más en Xiaomi")
                    .setMessage("Para que los avisos lleguen con la pantalla apagada, enciende «Inicio automático» para Órbita.")
                    .setNegativeButton("Después", null)
                    .setPositiveButton("Abrir", (d, n) -> {
                        if (!ir(i)) ir(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:" + getPackageName())));
                    })
                    .show();
        }
    }

    private boolean ir(Intent i) {
        try {
            startActivity(i);
            return true;
        } catch (ActivityNotFoundException | SecurityException e) {
            return false;
        }
    }

    @SuppressWarnings("deprecation")
    private void recibir(Intent i) {
        if (i == null) return;
        long c = i.getLongExtra("conversacion", 0);
        if (c > 0) {
            chat = c;
            i.removeExtra("conversacion");
            if (aLaVista) entregar();
        }
        ArrayList<Uri> v = new ArrayList<>();
        if (Intent.ACTION_SEND.equals(i.getAction())) {
            Uri u = i.getParcelableExtra(Intent.EXTRA_STREAM);
            if (u != null) v.add(u);
        } else if (Intent.ACTION_SEND_MULTIPLE.equals(i.getAction())) {
            ArrayList<Uri> varias = i.getParcelableArrayListExtra(Intent.EXTRA_STREAM);
            if (varias != null) v.addAll(varias);
        }
        if (v.isEmpty()) return;
        // Ya se tomaron: si Android vuelve a crear la pantalla, no se leen otra vez.
        i.setAction(Intent.ACTION_MAIN);
        decir(v.size() == 1 ? "Leyendo la captura…" : "Leyendo " + v.size() + " capturas…");
        new Thread(() -> leer(v)).start();
    }

    private void leer(ArrayList<Uri> v) {
        JSONArray filas = new JSONArray();
        String falla = null;
        for (Uri u : v) {
            try (InputStream in = getContentResolver().openInputStream(u)) {
                if (in == null) throw new IOException("No se pudo abrir la imagen");
                filas.put(new JSONObject(Red.pedir(this, "/api/capturas", Red.leer(in), 60, null)));
            } catch (Red.SinSesion e) {
                falla = "Entra a Órbita y vuelve a compartir la captura";
                break;
            } catch (IOException | JSONException | SecurityException e) {
                falla = e.getMessage() == null ? "No se pudo leer la captura" : e.getMessage();
            }
        }
        String motivo = falla;
        runOnUiThread(() -> {
            if (motivo != null) decir(motivo);
            if (filas.length() == 0) return;
            capturas = filas;
            if (aLaVista) entregar();
        });
    }

    private final Runnable entrega = this::entregar;

    /** Hasta que la página termine de abrir y haya sesión, se insiste cada segundo; entonces recibe lo pendiente y empieza el vigía. */
    private void entregar() {
        web.removeCallbacks(entrega);
        long c = chat;
        JSONArray v = capturas;
        String js = "(function(){var o=window.__orbita;if(!o)return false;" + (c > 0 ? "o.abrir(" + c + ");" : "") + (v != null ? "o.capturas(" + v + ");" : "") + "return true})()";
        web.evaluateJavascript(js, r -> {
            if (!"true".equals(r)) {
                if (aLaVista) web.postDelayed(entrega, 1000);
                return;
            }
            if (chat == c) chat = 0;
            if (capturas == v) capturas = null;
            if (!conSesion) {
                conSesion = true;
                sesion();
                permisos();
            }
        });
    }

    /** Con la sesión de la pantalla: si se abriera en el navegador, la PC pediría entrar otra vez. */
    private void bajar(String url, String disposicion, String tipo) {
        if (!interna(Uri.parse(url))) {
            fuera(Uri.parse(url));
            return;
        }
        String nombre = URLUtil.guessFileName(url, disposicion, tipo);
        DownloadManager.Request r = new DownloadManager.Request(Uri.parse(url)).setTitle(nombre).setMimeType(tipo).setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED);
        String galletas = CookieManager.getInstance().getCookie(url);
        if (galletas != null) r.addRequestHeader("Cookie", galletas);
        if (Build.VERSION.SDK_INT >= 29) r.setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, nombre);
        getSystemService(DownloadManager.class).enqueue(r);
        decir("Bajando " + nombre + ". Tócalo en los avisos cuando termine");
    }

    private void decir(String t) {
        Toast.makeText(this, t, Toast.LENGTH_LONG).show();
    }

    private boolean interna(Uri u) {
        return String.valueOf(u.getHost()).equalsIgnoreCase(Uri.parse(Red.base(this)).getHost());
    }

    private void fuera(Uri u) {
        if (!ir(new Intent(Intent.ACTION_VIEW, u).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))) decir("No hay con qué abrirlo");
    }

    @Override
    @SuppressWarnings("deprecation")
    public void onBackPressed() {
        if (web.canGoBack()) web.goBack();
        else moveTaskToBack(true);
    }

    @Override
    protected void onActivityResult(int cual, int resultado, Intent datos) {
        if (cual != ELEGIR || elige == null) return;
        ArrayList<Uri> v = new ArrayList<>();
        if (resultado == RESULT_OK && datos != null) {
            if (datos.getClipData() != null) for (int i = 0; i < datos.getClipData().getItemCount(); i++) v.add(datos.getClipData().getItemAt(i).getUri());
            else if (datos.getData() != null) v.add(datos.getData());
        }
        elige.onReceiveValue(v.isEmpty() ? null : v.toArray(new Uri[0]));
        elige = null;
    }

    private class Cliente extends WebViewClient {
        @Override
        public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest p) {
            if (interna(p.getUrl())) return false;
            fuera(p.getUrl());
            return true;
        }

        @Override
        public void onReceivedError(WebView v, WebResourceRequest p, WebResourceError e) {
            if (!p.isForMainFrame()) return;
            String base = Red.base(Principal.this) + "/";
            v.loadDataWithBaseURL(base, "<!doctype html><meta name=viewport content='width=device-width'><meta http-equiv=refresh content='20;url=" + base + "'>"
                    + "<body style='margin:0;box-sizing:border-box;display:grid;place-content:center;justify-items:center;gap:16px;min-height:100vh;padding:24px;background:#0c0d0f;color:#eef0f3;font:17px/1.5 sans-serif;text-align:center'>"
                    + "<b style='font-size:20px'>No llego a tu PC</b><span>Revisa que esté encendida y que Tailscale diga «Conectado» en este teléfono.</span>"
                    + "<a href='" + base + "' style='padding:14px 20px;border-radius:10px;background:#f4f4f2;color:#0c0d0f;text-decoration:none'>Volver a intentar</a>", "text/html", "utf-8", null);
        }
    }

    private class Cromo extends WebChromeClient {
        @Override
        public boolean onShowFileChooser(WebView v, ValueCallback<Uri[]> r, FileChooserParams p) {
            if (elige != null) elige.onReceiveValue(null);
            elige = r;
            // El que arma Android no entiende listas con varios tipos ni extensiones («.docx»).
            ArrayList<String> tipos = new ArrayList<>();
            for (String varios : p.getAcceptTypes()) {
                for (String t : varios.split("[,;\\s]+")) {
                    String tipo = t.startsWith(".") ? MimeTypeMap.getSingleton().getMimeTypeFromExtension(t.substring(1)) : t;
                    if (tipo != null && tipo.indexOf('/') > 0) tipos.add(tipo);
                }
            }
            Intent i = new Intent(Intent.ACTION_GET_CONTENT).addCategory(Intent.CATEGORY_OPENABLE).setType(tipos.size() == 1 ? tipos.get(0) : "*/*");
            if (tipos.size() > 1) i.putExtra(Intent.EXTRA_MIME_TYPES, tipos.toArray(new String[0]));
            i.putExtra(Intent.EXTRA_ALLOW_MULTIPLE, p.getMode() == FileChooserParams.MODE_OPEN_MULTIPLE);
            try {
                startActivityForResult(i, ELEGIR);
            } catch (ActivityNotFoundException e) {
                elige = null;
                return false;
            }
            return true;
        }
    }
}
