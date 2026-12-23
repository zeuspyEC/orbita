//! WhatsApp hacia el modelo común (W-05). Solo recibe: aquí no hay nada que envíe.

pub mod historial;
pub mod lotes;
pub mod vivo;

use whatsapp_rust::wacore::store::device::{DevicePropsOverride, default_history_sync_config};
use whatsapp_rust::waproto::whatsapp::device_props::PlatformType;

/// Lo que Órbita declara al vincularse. Se presenta con su propio nombre y como aplicación de
/// escritorio; no se hace pasar por el cliente oficial de Windows (`UWP`).
pub fn identidad(dias: u32) -> DevicePropsOverride {
    let mut historial = default_history_sync_config();
    historial.full_sync_days_limit = Some(dias);
    historial.on_demand_ready = Some(true);
    historial.complete_on_demand_ready = Some(true);
    DevicePropsOverride::new()
        .with_os("Orbita")
        .with_platform_type(PlatformType::DESKTOP)
        .with_require_full_sync(true)
        .with_history_sync_config(historial)
}
