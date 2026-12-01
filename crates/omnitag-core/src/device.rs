//! Información de un dispositivo detectado y eventos del monitor.

use crate::naming;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Platform {
    Ios,
    Android,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub udid: String,
    pub platform: Platform,
    pub brand: String,
    pub product_name: String,
    pub serial_number: String,
    pub imei: String,
    pub capacity: String,
    pub color: String,
}

impl DeviceInfo {
    /// Clave para recordar correcciones manuales del modelo.
    pub fn key(&self) -> String {
        [&self.udid, &self.imei, &self.serial_number]
            .into_iter()
            .find(|s| !s.is_empty())
            .cloned()
            .unwrap_or_default()
    }

    /// Texto "Modelo Color Capacidad" sin la marca repetida.
    pub fn full_model_text(&self) -> String {
        let model = naming::strip_repeated_brand(&self.product_name, &self.brand);
        naming::full_model_text(&model, &self.color, &self.capacity)
    }

    /// IMEI o, si no hay, número de serie.
    pub fn imei_or_serial(&self) -> &str {
        if self.imei.is_empty() {
            &self.serial_number
        } else {
            &self.imei
        }
    }
}

/// Eventos que el monitor de dispositivos envía a la interfaz.
#[derive(Debug, Clone)]
pub enum DeviceEvent {
    Connected(DeviceInfo),
    /// Falta "Confiar" en iPhone o autorizar depuración USB en Android.
    TrustNeeded(Platform),
    Disconnected,
    /// Mensaje informativo para el registro (p. ej. servicio de Apple no disponible).
    Log(String),
}
