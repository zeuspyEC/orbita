//! Etiquetas de WhatsApp Business: lleva al teléfono lo que se pidió en Órbita y trae lo que cambió allá.

use std::sync::Arc;
use std::time::Duration;

use orbita_datos::conexiones::Estado;
use orbita_datos::etiquetas::{self, Leida};
use orbita_datos::sqlx::PgPool;
use tokio::sync::watch;
use tokio::time::sleep;
use whatsapp_rust::wacore_binary::Jid;
use whatsapp_rust::{ChatLabel, ChatLabelsSyncState, ChatLabelsView, Client};

const RONDA: Duration = Duration::from_secs(30);

pub async fn atender(base: PgPool, empresa: i64, conexion: i64, cliente: Arc<Client>, mut estado: watch::Receiver<(Estado, Option<&'static str>)>) {
    loop {
        if estado.wait_for(|e| e.0 == Estado::Conectada).await.is_err() {
            return;
        }
        if let Err(e) = ronda(&base, empresa, conexion, &cliente).await {
            eprintln!("etiquetas: {e}");
        }
        sleep(RONDA).await;
    }
}

/// El siguiente identificador libre: WhatsApp los usa como números.
fn libre(v: &ChatLabelsView) -> String {
    (v.labels.iter().filter_map(|l| l.id.parse::<u64>().ok()).max().unwrap_or(0) + 1).to_string()
}

fn mismo(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

async fn ronda(base: &PgPool, empresa: i64, conexion: i64, cliente: &Client) -> Result<(), String> {
    let guarda = cliente.labels().guard().map_err(|e| e.to_string())?;
    let mut vista = guarda.view_all().await.map_err(|e| e.to_string())?;
    if vista.sync_state == ChatLabelsSyncState::Uninitialized {
        let r = guarda.rebuild_if_uninitialized().await.map_err(|e| e.to_string())?;
        if !r.is_complete() {
            return Ok(());
        }
        vista = guarda.view_all().await.map_err(|e| e.to_string())?;
    }
    // A medias: se espera a que WhatsApp termine de mandarlas para no tomar una lista incompleta por la verdad.
    if !vista.is_synced() {
        return Ok(());
    }
    let pedidos = etiquetas::pendientes(base, conexion).await.map_err(|e| e.to_string())?;
    for p in &pedidos {
        let existente = vista.labels.iter().find(|l| mismo(&l.name, &p.nombre) && l.is_active != Some(false)).map(|l| l.id.clone());
        let id = match existente {
            Some(id) => id,
            // Quitar una etiqueta que no existe no tiene nada que hacer.
            None if p.accion == "quitar" => {
                etiquetas::hecho(base, p.id, None).await.map_err(|e| e.to_string())?;
                continue;
            }
            None => {
                let mut nueva = ChatLabel::custom(libre(&vista), p.nombre.clone());
                nueva.color = p.color;
                if let Err(e) = guarda.write_label(&nueva).await {
                    let _ = etiquetas::hecho(base, p.id, Some(&e.to_string())).await;
                    continue;
                }
                println!("etiqueta creada: {}", p.nombre);
                vista.labels.push(nueva.clone());
                nueva.id
            }
        };
        let resultado = match (p.accion.as_str(), p.chat.as_deref().map(str::parse::<Jid>)) {
            ("crear", _) => Ok(()),
            (_, Some(Ok(chat))) => {
                let tiene = vista.memberships.iter().any(|m| m.label_id == id && m.chat_jid == chat);
                match p.accion.as_str() {
                    "poner" if !tiene => guarda.add_chat_label(&id, &chat).await.map(|_| ()).map_err(|e| e.to_string()),
                    "quitar" if tiene => guarda.remove_chat_label(&id, &chat).await.map(|_| ()).map_err(|e| e.to_string()),
                    _ => Ok(()),
                }
            }
            _ => Err("La dirección del chat no es válida".to_owned()),
        };
        etiquetas::hecho(base, p.id, resultado.as_ref().err().map(String::as_str)).await.map_err(|e| e.to_string())?;
    }
    if !pedidos.is_empty() {
        vista = guarda.view_all().await.map_err(|e| e.to_string())?;
    }
    let leidas: Vec<Leida> = vista
        .labels
        .iter()
        .filter(|l| l.is_active != Some(false))
        .map(|l| Leida { id: l.id.clone(), nombre: l.name.clone(), color: l.color, propia: l.is_custom() })
        .collect();
    let chats: Vec<(String, String)> = vista.memberships.iter().map(|m| (m.label_id.clone(), m.chat_jid.to_string())).collect();
    let n = etiquetas::guardar_vista(base, empresa, conexion, &leidas, &chats).await.map_err(|e| e.to_string())?;
    if n > 0 {
        println!("etiquetas: {n} clientes cambiaron desde el teléfono");
    }
    Ok(())
}
