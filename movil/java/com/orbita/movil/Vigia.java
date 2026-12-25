package com.orbita.movil;

import android.app.AlarmManager;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.Uri;
import android.os.Bundle;
import android.os.IBinder;
import android.os.PowerManager;
import android.os.SystemClock;
import android.service.notification.StatusBarNotification;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.net.HttpURLConnection;
import java.util.ArrayList;
import java.util.Calendar;
import java.util.List;

/**
 * Pendiente de lo que Órbita necesita del dueño. Le pregunta a la PC, y ella contesta apenas pasa algo o a los cuatro minutos: así llega
 * al instante sin gastar batería preguntando a cada rato. Vibra según la prioridad: 3 urgente, 2 importante, 1 sin ruido.
 */
public class Vigia extends Service {
    private static final int PROPIA = 1;
    private static final String AVISO = "aviso";
    private static final String CORTE = "corte";
    private static final String[] CANALES = {"servicio", "normal", "importante", "urgente"};
    private static final long[] SUAVE = {0, 250, 150, 250};
    private static final long[] FUERTE = {0, 700, 200, 700, 200, 1000};
    /** Segundos que la PC espera por algo nuevo antes de contestar que no hay nada. */
    private static final int ESPERA = 240;
    private static final long MINUTO = 60_000;
    /** Lo de hace más de esto ya no se avisa. */
    private static final long VIEJO = 180 * MINUTO;
    /** Lo urgente que nadie vio vuelve a vibrar, una sola vez. */
    private static final long INSISTE = 4 * MINUTO;
    /** Sin llegar a la PC todo este tiempo, se dice. */
    private static final long SIN_PC = 15 * MINUTO;

    private NotificationManager avisador;
    private PowerManager.WakeLock despierto;
    private ConnectivityManager.NetworkCallback red;
    private volatile Thread hilo;
    private volatile HttpURLConnection abierta;
    private volatile boolean cortada;
    /** Cuándo contestó la PC por última vez. */
    private volatile long contesto;
    private boolean dichoElCorte;
    private String estado = "Pendiente de tus clientes";

    static void encender(Context c) {
        c.startForegroundService(new Intent(c, Vigia.class));
    }

    @Override
    public void onCreate() {
        avisador = getSystemService(NotificationManager.class);
        canal(0, "Órbita está pendiente", NotificationManager.IMPORTANCE_LOW, null);
        canal(1, "Para cuando puedas", NotificationManager.IMPORTANCE_LOW, null);
        canal(2, "Importante", NotificationManager.IMPORTANCE_DEFAULT, SUAVE);
        canal(3, "Urgente: un cliente te necesita ya", NotificationManager.IMPORTANCE_HIGH, FUERTE);
        despierto = getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "orbita:vigia");
        despierto.setReferenceCounted(false);
        red = new ConnectivityManager.NetworkCallback() {
            private Network ultima;

            @Override
            public void onAvailable(Network n) {
                // Cambió de red, o se prendió Tailscale: la conexión de antes ya no sirve.
                if (ultima != null && !ultima.equals(n)) cortar();
                ultima = n;
                despertar();
            }
        };
        getSystemService(ConnectivityManager.class).registerDefaultNetworkCallback(red);
    }

    private void canal(int nivel, String nombre, int importancia, long[] vibra) {
        NotificationChannel c = new NotificationChannel(CANALES[nivel], nombre, importancia);
        c.enableVibration(vibra != null);
        if (vibra != null) c.setVibrationPattern(vibra);
        c.setShowBadge(nivel > 0);
        avisador.createNotificationChannel(c);
    }

    @Override
    @SuppressWarnings("deprecation")
    public int onStartCommand(Intent i, int banderas, int id) {
        startForeground(PROPIA, propia());
        if (Red.galletas(this) == null) {
            // Cerró la sesión: no hay de qué estar pendiente.
            stopForeground(true);
            stopSelf();
            return START_NOT_STICKY;
        }
        if (i != null && i.hasExtra("visto")) visto(i.getLongExtra("visto", 0));
        long ahora = SystemClock.elapsedRealtime();
        if (hilo == null || !hilo.isAlive()) {
            contesto = ahora;
            hilo = new Thread(this::vigilar, "vigia");
            hilo.start();
        } else if (abierta != null && ahora - contesto > ESPERA * 1000L + MINUTO) {
            cortar();
        }
        despertar();
        // Con el teléfono dormido los relojes normales se paran: Android despierta al vigía para que compruebe que sigue conectado.
        PendingIntent repaso = PendingIntent.getForegroundService(this, 0, new Intent(this, Vigia.class), PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
        getSystemService(AlarmManager.class).setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, ahora + 10 * MINUTO, repaso);
        return START_STICKY;
    }

    private void vigilar() {
        SharedPreferences p = getSharedPreferences("vigia", MODE_PRIVATE);
        long falla = 0;
        boolean yaHablo = false;
        while (hilo == Thread.currentThread()) {
            try {
                long ultimo = p.getLong("ultimo", -1);
                boolean primera = ultimo < 0;
                // Con algo a la vista se pregunta más seguido, para quitarlo apenas lo atienda.
                // Después de un corte, primero sin esperar: si no, seguía diciendo «sin conexión» hasta cuatro minutos después de volver.
                int espera = primera || !yaHablo || falla > 0 ? 0 : aLaVista().isEmpty() ? ESPERA : 60;
                JSONArray v = new JSONArray(Red.pedir(this, "/api/avisos?desde=" + Math.max(0, ultimo) + "&espera=" + espera, null, espera + 30, h -> abierta = h));
                abierta = null;
                despierto.acquire(4_000);
                contesto = SystemClock.elapsedRealtime();
                falla = 0;
                yaHablo = true;
                // Siempre: si Android reinició el vigía, ya no recuerda que lo había dicho y el aviso se quedaba puesto.
                avisador.cancel(CORTE, 0);
                dichoElCorte = false;
                for (int i = 0; i < v.length(); i++) {
                    JSONObject a = v.getJSONObject(i);
                    ultimo = Math.max(ultimo, a.getLong("id"));
                    boolean vigente = !a.optBoolean("visto") && System.currentTimeMillis() - a.getLong("fecha") < VIEJO;
                    // La primera vez llegan los de antes: de esos solo importa lo que todavía lo espera.
                    if (vigente && !(primera && a.getInt("nivel") < 2)) avisar(a, false);
                }
                p.edit().putLong("ultimo", Math.max(0, ultimo)).apply();
                atendidos();
                int n = aLaVista().size();
                decir(n == 0 ? "Pendiente de tus clientes" : n == 1 ? "Un cliente te espera" : n + " clientes te esperan");
            } catch (Red.SinSesion e) {
                decir("Entra a Órbita para recibir avisos");
                // Si cerró la sesión él mismo, ya lo sabe.
                if (!dichoElCorte && Red.galletas(this) != null) {
                    dichoElCorte = true;
                    avisador.notify(CORTE, 0, nueva(2, "Tu sesión terminó", "Entra otra vez a Órbita para que te lleguen los avisos.").setContentIntent(abrir(0)).build());
                }
                dormir(10 * MINUTO);
            } catch (IOException | JSONException e) {
                abierta = null;
                if (cortada) {
                    cortada = false;
                    continue;
                }
                falla = Math.min(MINUTO, Math.max(5_000, falla * 2));
                if (falla > 10_000) decir("Sin conexión con la PC");
                sinPc();
                dormir(falla);
            }
        }
    }

    /** Conviene saberlo: mientras no se llega a la PC, no llega ningún aviso. De noche no se molesta por eso. */
    private void sinPc() {
        if (dichoElCorte || deNoche() || SystemClock.elapsedRealtime() - contesto < SIN_PC || getSystemService(ConnectivityManager.class).getActiveNetwork() == null) return;
        dichoElCorte = true;
        avisador.notify(CORTE, 0, nueva(2, "No llego a tu PC", "Mientras tanto no te llegan avisos. Revisa que la PC esté encendida y que Tailscale diga «Conectado» en este teléfono.").setContentIntent(abrir(0)).build());
    }

    private static boolean deNoche() {
        int hora = Calendar.getInstance().get(Calendar.HOUR_OF_DAY);
        return hora >= 23 || hora < 7;
    }

    private void avisar(JSONObject a, boolean otraVez) throws JSONException {
        long c = a.getLong("conversacion");
        int nivel = Math.max(1, Math.min(3, a.getInt("nivel")));
        String texto = a.getString("texto");
        Notification.Builder b = nueva(deNoche() ? 1 : nivel, a.isNull("cliente") ? "Un cliente" : a.getString("cliente"), a.isNull("dijo") ? texto : texto + "\n«" + a.getString("dijo") + "»")
                .setContentText(texto)
                .setWhen(a.getLong("fecha"))
                .setShowWhen(true)
                .setColor(nivel == 3 ? 0xFFFF5A3C : 0xFF25F48A)
                .setContentIntent(abrir(c));
        if (!a.isNull("telefono")) {
            String t = a.getString("telefono").replaceAll("\\D", "");
            boton(b, "Llamar", new Intent(Intent.ACTION_DIAL, Uri.parse("tel:+" + t)));
            // Solo si aquí está el WhatsApp del negocio: desde el personal le llegaría de otro número.
            if (getPackageManager().getLaunchIntentForPackage("com.whatsapp.w4b") != null) boton(b, "WhatsApp", new Intent(Intent.ACTION_VIEW, Uri.parse("https://wa.me/" + t)).setPackage("com.whatsapp.w4b"));
        }
        Intent visto = new Intent(this, Vigia.class).putExtra("visto", c).setData(Uri.parse("visto:" + c));
        b.addAction(new Notification.Action.Builder(null, "Ya lo vi", PendingIntent.getForegroundService(this, 0, visto, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE)).build());
        // Con esto se sabe después cuál quitar o repetir, aunque Android haya cerrado la aplicación mientras tanto.
        Bundle x = new Bundle();
        x.putLong("aviso", a.getLong("id"));
        x.putLong("puesto", System.currentTimeMillis());
        x.putBoolean("repite", nivel == 3 && !otraVez);
        b.addExtras(x);
        if (otraVez) avisador.cancel(AVISO, (int) c);
        avisador.notify(AVISO, (int) c, b.build());
    }

    private void boton(Notification.Builder b, String nombre, Intent i) {
        b.addAction(new Notification.Action.Builder(null, nombre, PendingIntent.getActivity(this, 0, i.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE)).build());
    }

    private Notification.Builder nueva(int nivel, String titulo, String texto) {
        return new Notification.Builder(this, CANALES[nivel]).setSmallIcon(R.drawable.orbita).setContentTitle(titulo).setContentText(texto).setStyle(new Notification.BigTextStyle().bigText(texto)).setAutoCancel(true).setVisibility(Notification.VISIBILITY_PRIVATE).setCategory(Notification.CATEGORY_MESSAGE);
    }

    private List<StatusBarNotification> aLaVista() {
        List<StatusBarNotification> v = new ArrayList<>();
        for (StatusBarNotification s : avisador.getActiveNotifications()) if (AVISO.equals(s.getTag())) v.add(s);
        return v;
    }

    /** Lo que ya contestó, desde WhatsApp o desde la PC, se quita solo. Lo urgente que sigue esperando vuelve a vibrar una vez. */
    private void atendidos() throws IOException, JSONException {
        List<StatusBarNotification> v = aLaVista();
        if (v.isEmpty()) return;
        long desde = Long.MAX_VALUE;
        for (StatusBarNotification s : v) desde = Math.min(desde, s.getNotification().extras.getLong("aviso"));
        JSONArray a = new JSONArray(Red.pedir(this, "/api/avisos?desde=" + (desde - 1), null, 20, null));
        for (StatusBarNotification s : v) {
            Bundle x = s.getNotification().extras;
            for (int i = 0; i < a.length(); i++) {
                JSONObject y = a.getJSONObject(i);
                if (y.getLong("id") != x.getLong("aviso")) continue;
                if (y.optBoolean("visto")) avisador.cancel(AVISO, s.getId());
                else if (x.getBoolean("repite") && System.currentTimeMillis() - x.getLong("puesto") > INSISTE) avisar(y, true);
            }
        }
    }

    private void visto(long c) {
        avisador.cancel(AVISO, (int) c);
        new Thread(() -> {
            try {
                Red.pedir(this, "/api/avisos/" + c + "/vistos", new byte[0], 15, null);
            } catch (IOException e) {
                // Ya no está a la vista; en la PC queda visto cuando se abra ese chat.
            }
        }).start();
    }

    private Notification propia() {
        return new Notification.Builder(this, CANALES[0]).setSmallIcon(R.drawable.orbita).setContentTitle("Órbita").setContentText(estado).setOngoing(true).setShowWhen(false).setContentIntent(abrir(0)).build();
    }

    /** Solo si cambió: volver a dibujarla cada vez gasta batería. */
    private void decir(String t) {
        if (t.equals(estado)) return;
        estado = t;
        avisador.notify(PROPIA, propia());
    }

    private PendingIntent abrir(long conversacion) {
        Intent i = new Intent(this, Principal.class).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP).setData(Uri.parse("orbita:" + conversacion)).putExtra("conversacion", conversacion);
        return PendingIntent.getActivity(this, 0, i, PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE);
    }

    private synchronized void dormir(long ms) {
        try {
            wait(ms);
        } catch (InterruptedException e) {
            hilo = null;
        }
    }

    private synchronized void despertar() {
        notifyAll();
    }

    /** La conexión abierta se quedó muda o es de otra red: se corta y el vigía pregunta de nuevo. */
    private void cortar() {
        HttpURLConnection h = abierta;
        if (h == null) return;
        cortada = true;
        new Thread(h::disconnect).start();
    }

    @Override
    public void onDestroy() {
        Thread h = hilo;
        hilo = null;
        if (red != null) getSystemService(ConnectivityManager.class).unregisterNetworkCallback(red);
        if (h != null) h.interrupt();
        cortar();
    }

    @Override
    public IBinder onBind(Intent i) {
        return null;
    }
}
