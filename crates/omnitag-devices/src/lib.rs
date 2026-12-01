//! Monitor unificado de dispositivos (iOS + Android) en un hilo propio.

pub mod adb;
pub mod ios;

use omnitag_core::device::{DeviceEvent, DeviceInfo, Platform};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

const POLL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Seen {
    Nothing,
    Trust(String),
    Connected(String),
}

/// Monitor en segundo plano. Se detiene al soltarlo.
pub struct DeviceMonitor {
    running: Arc<AtomicBool>,
}

impl Drop for DeviceMonitor {
    fn drop(&mut self) {
        self.running.store(false, Ordering::Relaxed);
    }
}

impl DeviceMonitor {
    /// Arranca el monitor. `notify` se llama tras cada evento (para repintar la UI).
    pub fn spawn(tx: Sender<DeviceEvent>, notify: impl Fn() + Send + 'static) -> Self {
        let running = Arc::new(AtomicBool::new(true));
        let flag = running.clone();
        std::thread::Builder::new()
            .name("monitor-dispositivos".into())
            .spawn(move || {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build();
                let Ok(rt) = rt else {
                    let _ = tx.send(DeviceEvent::Log("No se pudo iniciar el monitor".into()));
                    return;
                };
                let emit = |ev: DeviceEvent| {
                    let ok = tx.send(ev).is_ok();
                    notify();
                    ok
                };
                let mut seen = Seen::Nothing;
                let mut usbmux_warned = false;
                while flag.load(Ordering::Relaxed) {
                    let next = rt.block_on(poll_once(&seen, &mut usbmux_warned, &emit));
                    if let Some(next) = next {
                        if next == Seen::Nothing
                            && seen != Seen::Nothing
                            && !emit(DeviceEvent::Disconnected)
                        {
                            break;
                        }
                        seen = next;
                    }
                    std::thread::sleep(POLL);
                }
            })
            .expect("crear hilo del monitor");
        DeviceMonitor { running }
    }
}

/// Un ciclo de detección. Devuelve el nuevo estado (o `None` si no cambia).
async fn poll_once(
    seen: &Seen,
    usbmux_warned: &mut bool,
    emit: &impl Fn(DeviceEvent) -> bool,
) -> Option<Seen> {
    // 1. iPhone / iPad
    match ios::list_usb_udids().await {
        Ok(devs) if !devs.is_empty() => {
            let dev = &devs[0];
            if *seen == Seen::Connected(dev.udid.clone()) {
                return None;
            }
            return match ios::read_device(dev).await {
                Ok(ios::IosProbe::Info(info)) => {
                    let udid = info.udid.clone();
                    emit(DeviceEvent::Connected(info));
                    Some(Seen::Connected(udid))
                }
                Ok(ios::IosProbe::TrustNeeded { udid }) => {
                    if *seen != Seen::Trust(udid.clone()) {
                        emit(DeviceEvent::TrustNeeded(Platform::Ios));
                    }
                    Some(Seen::Trust(udid))
                }
                Ok(ios::IosProbe::None) => Some(Seen::Nothing),
                Err(e) => {
                    emit(DeviceEvent::Log(format!("iOS: {e}")));
                    None
                }
            };
        }
        Ok(_) => {}
        Err(e) => {
            if !*usbmux_warned {
                *usbmux_warned = true;
                emit(DeviceEvent::Log(format!(
                    "Servicio de dispositivos Apple no disponible ({e}). Instala iTunes o \"Dispositivos Apple\" para detectar iPhone."
                )));
            }
        }
    }

    // 2. Android
    // ADB es síncrono; en este runtime de un solo hilo bloquear es aceptable.
    if let Ok(list) = adb::devices() {
        {
            if let Some(d) = list.iter().find(|d| d.is_ready()) {
                if *seen == Seen::Connected(d.serial.clone()) {
                    return None;
                }
                return match adb::read_device(&d.serial) {
                    Ok(info) => {
                        emit(DeviceEvent::Connected(info));
                        Some(Seen::Connected(d.serial.clone()))
                    }
                    Err(e) => {
                        emit(DeviceEvent::Log(format!("ADB: {e}")));
                        None
                    }
                };
            }
            if let Some(d) = list.iter().find(|d| d.is_unauthorized()) {
                if *seen != Seen::Trust(d.serial.clone()) {
                    emit(DeviceEvent::TrustNeeded(Platform::Android));
                }
                return Some(Seen::Trust(d.serial.clone()));
            }
        }
    }
    Some(Seen::Nothing)
}

/// Apaga el dispositivo en un hilo aparte (no bloquea la interfaz).
pub fn shutdown_device(
    info: DeviceInfo,
    on_done: impl FnOnce(Result<(), String>) + Send + 'static,
) {
    std::thread::spawn(move || {
        let res = match info.platform {
            Platform::Android => adb::shutdown(&info.udid).map_err(|e| e.to_string()),
            Platform::Ios => tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| e.to_string())
                .and_then(|rt| {
                    rt.block_on(ios::shutdown(&info.udid))
                        .map_err(|e| e.to_string())
                }),
        };
        on_done(res);
    });
}
