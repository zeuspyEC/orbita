package com.orbita.movil;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** Al prender el teléfono, o al actualizar la aplicación, el vigía vuelve solo. */
public class Arranque extends BroadcastReceiver {
    @Override
    public void onReceive(Context c, Intent i) {
        String que = i.getAction();
        if (!Intent.ACTION_BOOT_COMPLETED.equals(que) && !Intent.ACTION_MY_PACKAGE_REPLACED.equals(que)) return;
        // Solo si ya se había entrado: sin sesión no hay de qué estar pendiente.
        if (Red.galletas(c) != null) Vigia.encender(c);
    }
}
