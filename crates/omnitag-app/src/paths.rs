//! Rutas de la aplicación y recursos incluidos.

use std::path::{Path, PathBuf};

include!(concat!(env!("OUT_DIR"), "/adb_files.rs"));

/// Logo por defecto incluido en el ejecutable.
pub const DEFAULT_LOGO_PNG: &[u8] = include_bytes!("../../../logo.png");

/// Carpeta del ejecutable (allí viven `etiqueta_config.json` y el Excel por defecto,
/// igual que en v4.x).
pub fn app_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn config_path() -> PathBuf {
    app_dir().join(omnitag_core::config::CONFIG_FILE_NAME)
}

pub fn default_excel_path() -> PathBuf {
    app_dir().join(omnitag_core::config::DEFAULT_EXCEL_NAME)
}

/// Carpeta de datos local (para adb extraído y temporales).
fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("OmniTagMobile")
}

/// Busca adb: incluido en el .exe (se extrae), junto al .exe o en el PATH.
pub fn prepare_adb() -> Option<PathBuf> {
    let exe_name = if cfg!(windows) { "adb.exe" } else { "adb" };
    if !ADB_FILES.is_empty() {
        let dir = data_dir().join("adb");
        if std::fs::create_dir_all(&dir).is_ok() {
            let mut ok = true;
            for (name, bytes) in ADB_FILES {
                let target = dir.join(name);
                let same = std::fs::metadata(&target)
                    .map(|m| m.len() == bytes.len() as u64)
                    .unwrap_or(false);
                if !same && std::fs::write(&target, bytes).is_err() {
                    ok = false;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ =
                        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
                }
            }
            let adb = dir.join(exe_name);
            if ok && adb.is_file() {
                return Some(adb);
            }
        }
    }
    // si no hay ninguno se usará el adb del PATH
    [
        app_dir().join(exe_name),
        app_dir().join("platform-tools").join(exe_name),
    ]
    .into_iter()
    .find(|c| c.is_file())
}
