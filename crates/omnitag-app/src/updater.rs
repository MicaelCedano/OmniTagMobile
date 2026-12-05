//! Actualización automática desde GitHub Releases.
//!
//! Mejora respecto a v4.x: ya no se necesita `updater.exe` ni scripts .bat;
//! el ejecutable se reemplaza a sí mismo de forma segura (`self-replace`).

use omnitag_core::update::{self, UpdateInfo};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

const USER_AGENT: &str = concat!("OmniTagMobile/", env!("CARGO_PKG_VERSION"));

#[derive(Debug)]
pub enum UpdateMsg {
    Checked {
        manual: bool,
        result: Result<Option<UpdateInfo>, String>,
    },
    Progress(f32),
    Downloaded(PathBuf),
    DownloadFailed(String),
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(120)))
        .build()
        .into()
}

/// Consulta la última versión en segundo plano.
pub fn check_async(manual: bool, tx: Sender<UpdateMsg>, notify: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let result = (|| {
            let body = agent()
                .get(&update::latest_release_url())
                .header("User-Agent", USER_AGENT)
                .header("Accept", "application/vnd.github+json")
                .call()
                .map_err(|e| e.to_string())?
                .body_mut()
                .read_to_string()
                .map_err(|e| e.to_string())?;
            update::check_release(&body, omnitag_core::APP_VERSION).map_err(|e| e.to_string())
        })();
        let _ = tx.send(UpdateMsg::Checked { manual, result });
        notify();
    });
}

/// Descarga el nuevo .exe junto al actual (`<exe>.new`) informando el progreso.
pub fn download_async(url: String, tx: Sender<UpdateMsg>, notify: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let res = (|| -> Result<PathBuf, String> {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let target = exe.with_extension("exe.new");
            let resp = agent()
                .get(&url)
                .header("User-Agent", USER_AGENT)
                .call()
                .map_err(|e| e.to_string())?;
            let total: u64 = resp
                .headers()
                .get("content-length")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            let mut reader = resp.into_body().into_reader();
            let mut file = std::fs::File::create(&target).map_err(|e| e.to_string())?;
            let mut buf = vec![0u8; 64 * 1024];
            let mut done = 0u64;
            loop {
                let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                done += n as u64;
                if total > 0 {
                    let _ = tx.send(UpdateMsg::Progress(done as f32 / total as f32));
                    notify();
                }
            }
            file.flush().map_err(|e| e.to_string())?;
            if total > 0 && done != total {
                return Err("Descarga incompleta".into());
            }
            Ok(target)
        })();
        let _ = tx.send(match res {
            Ok(p) => UpdateMsg::Downloaded(p),
            Err(e) => UpdateMsg::DownloadFailed(e),
        });
        notify();
    });
}

/// Reemplaza el ejecutable por la versión descargada y la abre.
pub fn install_and_restart(new_exe: &Path) -> Result<(), String> {
    self_replace::self_replace(new_exe).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(new_exe);
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    std::process::Command::new(exe)
        .spawn()
        .map_err(|e| e.to_string())?;
    std::process::exit(0);
}
