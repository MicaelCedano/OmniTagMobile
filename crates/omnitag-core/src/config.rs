//! Configuración persistente (`etiqueta_config.json`), compatible con la versión Python.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const CONFIG_FILE_NAME: &str = "etiqueta_config.json";
pub const DEFAULT_EXCEL_NAME: &str = "plantilla_compra_iphone.xlsx";

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Config {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sumatra_pdf_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excel_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub selected_printer: Option<String>,
    /// Nuevas opciones de la versión Rust: se recuerdan entre sesiones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_print: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_shutdown: Option<bool>,
    /// Imprimir la etiqueta sin logo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_logo: Option<bool>,
    /// Claves desconocidas (p. ej. `last_excel_path`) se conservan tal cual.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Config {
    /// Lee la configuración; si no existe o está corrupta devuelve la predeterminada.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    /// Guarda con sangría de 4 espacios (igual que `json.dump(indent=4)`).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut buf = Vec::new();
        let fmt = serde_json::ser::PrettyFormatter::with_indent(b"    ");
        let mut ser = serde_json::Serializer::with_formatter(&mut buf, fmt);
        self.serialize(&mut ser).map_err(std::io::Error::other)?;
        // Escritura atómica: evita dejar el JSON a medias si se corta la luz.
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, &buf)?;
        std::fs::rename(&tmp, path)
    }

    /// Ruta del logo si existe en disco.
    pub fn existing_logo(&self) -> Option<PathBuf> {
        existing_file(self.logo_path.as_deref())
    }

    /// Ruta del Excel configurado si existe en disco.
    pub fn existing_excel(&self) -> Option<PathBuf> {
        existing_file(self.excel_path.as_deref())
    }

    pub fn existing_sumatra(&self) -> Option<PathBuf> {
        existing_file(self.sumatra_pdf_path.as_deref())
    }
}

fn existing_file(p: Option<&str>) -> Option<PathBuf> {
    let p = PathBuf::from(p?.trim());
    p.is_file().then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conserva_claves_desconocidas_y_formato() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE_NAME);
        std::fs::write(
            &path,
            r#"{"sumatra_pdf_path": "C:/x/SumatraPDF.exe", "last_excel_path": "C:/y.xlsx"}"#,
        )
        .unwrap();
        let mut cfg = Config::load(&path);
        assert_eq!(cfg.sumatra_pdf_path.as_deref(), Some("C:/x/SumatraPDF.exe"));
        cfg.selected_printer = Some("Zebra".into());
        cfg.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("\n    \"selected_printer\": \"Zebra\""));
        assert!(text.contains("last_excel_path"));
    }

    #[test]
    fn json_corrupto_da_config_vacia() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(CONFIG_FILE_NAME);
        std::fs::write(&path, "{no es json").unwrap();
        assert_eq!(Config::load(&path), Config::default());
    }
}
