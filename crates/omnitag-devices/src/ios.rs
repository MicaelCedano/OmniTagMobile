//! iPhone / iPad por usbmuxd + lockdown (sustituye a pymobiledevice3).
//!
//! En Windows usbmuxd lo provee el servicio "Apple Mobile Device Service"
//! (iTunes / Dispositivos Apple) en 127.0.0.1:27015, igual que en v4.x.

use idevice::diagnostics_relay::DiagnosticsRelayClient;
use idevice::lockdown::LockdownClient;
use idevice::pairing_file::PairingFile;
use idevice::provider::UsbmuxdProvider;
use idevice::usbmuxd::{Connection, UsbmuxdAddr, UsbmuxdConnection, UsbmuxdDevice};
use idevice::{IdeviceError, IdeviceService};
use omnitag_core::apple;
use omnitag_core::device::{DeviceInfo, Platform};
use omnitag_core::naming;
use plist::Value;
use std::time::Duration;

const LABEL: &str = "OmniTagMobile";

/// Resultado de un intento de lectura de un dispositivo iOS.
#[derive(Debug)]
pub enum IosProbe {
    /// No hay ningún iPhone/iPad conectado por USB.
    None,
    /// Hay un dispositivo pero falta pulsar "Confiar" (o está bloqueado con código).
    TrustNeeded {
        udid: String,
    },
    Info(DeviceInfo),
}

/// Lista los UDID de dispositivos Apple conectados por USB.
pub async fn list_usb_udids() -> Result<Vec<UsbmuxdDevice>, IdeviceError> {
    let mut mux = UsbmuxdConnection::default().await?;
    Ok(mux
        .get_devices()
        .await?
        .into_iter()
        .filter(|d| d.connection_type == Connection::Usb)
        .collect())
}

fn provider(dev: &UsbmuxdDevice) -> UsbmuxdProvider {
    dev.to_provider(UsbmuxdAddr::default(), LABEL)
}

fn as_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_string()).filter(|s| !s.is_empty()),
        Value::Integer(i) => i.as_unsigned().map(|u| u.to_string()),
        _ => None,
    }
}

async fn get_text(
    lockdown: &mut LockdownClient,
    key: &str,
    domain: Option<&str>,
) -> Option<String> {
    lockdown
        .get_value(Some(key), domain)
        .await
        .ok()
        .as_ref()
        .and_then(as_text)
}

fn is_trust_error(e: &IdeviceError) -> bool {
    matches!(
        e,
        IdeviceError::PairingDialogResponsePending
            | IdeviceError::PasswordProtected
            | IdeviceError::UserDeniedPairing
    )
}

/// Obtiene el registro de emparejamiento; si no existe, empareja (el iPhone
/// muestra "¿Confiar en esta computadora?") y lo guarda en usbmuxd.
async fn ensure_paired(dev: &UsbmuxdDevice) -> Result<PairingFile, IdeviceError> {
    let mut mux = UsbmuxdConnection::default().await?;
    if let Ok(pf) = mux.get_pair_record(&dev.udid).await {
        return Ok(pf);
    }
    let buid = mux.get_buid().await?;
    let host_id = uuid::Uuid::new_v4().to_string().to_uppercase();
    let mut lockdown = LockdownClient::connect(&provider(dev)).await?;
    let pf = lockdown.pair_once(host_id, buid, Some(LABEL)).await?;
    let bytes = pf.clone().serialize()?;
    let mut mux = UsbmuxdConnection::default().await?;
    mux.save_pair_record(&dev.udid, bytes).await?;
    Ok(pf)
}

/// Lee toda la información del dispositivo.
pub async fn read_device(dev: &UsbmuxdDevice) -> Result<IosProbe, IdeviceError> {
    let pf = match ensure_paired(dev).await {
        Ok(pf) => pf,
        Err(e) if is_trust_error(&e) => {
            return Ok(IosProbe::TrustNeeded {
                udid: dev.udid.clone(),
            })
        }
        Err(e) => return Err(e),
    };

    let mut lockdown = LockdownClient::connect(&provider(dev)).await?;
    if let Err(e) = lockdown.start_session(&pf).await {
        if matches!(e, IdeviceError::InvalidHostID) {
            // El iPhone olvidó esta PC (p. ej. se restableció): borrar y volver a emparejar.
            if let Ok(mut mux) = UsbmuxdConnection::default().await {
                let _ = mux.delete_pair_record(&dev.udid).await;
            }
            return Ok(IosProbe::TrustNeeded {
                udid: dev.udid.clone(),
            });
        }
        if is_trust_error(&e) {
            return Ok(IosProbe::TrustNeeded {
                udid: dev.udid.clone(),
            });
        }
        return Err(e);
    }

    let product_type = get_text(&mut lockdown, "ProductType", None)
        .await
        .unwrap_or_default();
    let device_class = get_text(&mut lockdown, "DeviceClass", None)
        .await
        .unwrap_or_default();
    let serial = get_text(&mut lockdown, "SerialNumber", None)
        .await
        .unwrap_or_default();
    let mut imei = get_text(&mut lockdown, "InternationalMobileEquipmentIdentity", None).await;
    if imei.is_none() {
        imei = get_text(&mut lockdown, "MobileEquipmentIdentifier", None).await;
    }
    let imei = imei.unwrap_or_else(|| serial.clone());
    if imei.is_empty() {
        return Err(IdeviceError::UnexpectedResponse("IMEI vacío".into()));
    }

    let mut capacity = String::new();
    for domain in [Some("com.apple.disk_usage"), None] {
        if let Ok(v) = lockdown.get_value(Some("TotalDiskCapacity"), domain).await {
            if let Some(bytes) = v.as_unsigned_integer() {
                capacity = naming::capacity_from_bytes(bytes);
                break;
            }
        }
    }

    let mut color = String::new();
    for key in ["DeviceColor", "DeviceEnclosureColor"] {
        if let Some(hash) = get_text(&mut lockdown, key, None).await {
            let c = apple::color_from_hash(&hash);
            if !c.is_empty() {
                color = c.to_string();
                break;
            }
        }
    }

    Ok(IosProbe::Info(DeviceInfo {
        udid: dev.udid.clone(),
        platform: Platform::Ios,
        brand: "Apple".into(),
        product_name: apple::resolve_apple_name(&product_type, &device_class),
        serial_number: serial,
        imei,
        capacity,
        color,
    }))
}

/// Apaga el iPhone por DiagnosticsRelay con hasta 3 intentos.
pub async fn shutdown(udid: &str) -> Result<(), IdeviceError> {
    let mut last = None;
    for _ in 0..3 {
        let devices = list_usb_udids().await?;
        // Solo el equipo indicado: nunca apagar otro iPhone conectado.
        let Some(dev) = devices.iter().find(|d| d.udid == udid) else {
            return Err(IdeviceError::DeviceNotFound);
        };
        match DiagnosticsRelayClient::connect(&provider(dev)).await {
            Ok(mut diag) => match diag.shutdown().await {
                Ok(()) => return Ok(()),
                Err(e) => last = Some(e),
            },
            Err(e) => last = Some(e),
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    Err(last.unwrap_or(IdeviceError::DeviceNotFound))
}
