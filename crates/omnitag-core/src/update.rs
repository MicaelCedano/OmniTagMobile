//! Lógica de actualizaciones desde GitHub Releases (sin red: solo análisis).

use serde::Deserialize;

pub const REPO_OWNER: &str = "MicaelCedano";
pub const REPO_NAME: &str = "OmniTagMobile";

pub fn latest_release_url() -> String {
    format!("https://api.github.com/repos/{REPO_OWNER}/{REPO_NAME}/releases/latest")
}

/// "v4.5.9" -> [4, 5, 9]. Texto inválido -> [0, 0, 0].
pub fn parse_version(v: &str) -> Vec<u32> {
    let clean: String = v
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let parts: Option<Vec<u32>> = clean.split('.').map(|p| p.parse().ok()).collect();
    parts.unwrap_or_else(|| vec![0, 0, 0])
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    parse_version(latest) > parse_version(current)
}

#[derive(Debug, Deserialize)]
pub struct GhAsset {
    pub name: String,
    pub browser_download_url: String,
}

#[derive(Debug, Deserialize)]
pub struct GhRelease {
    #[serde(default)]
    pub tag_name: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
    #[serde(default)]
    pub assets: Vec<GhAsset>,
}

/// Actualización disponible.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateInfo {
    pub version_tag: String,
    pub changelog: String,
    pub exe_url: Option<String>,
    pub exe_name: Option<String>,
    pub html_url: String,
}

/// Analiza la respuesta de `releases/latest`; devuelve `Some` si hay versión más nueva.
pub fn check_release(
    json: &str,
    current_version: &str,
) -> Result<Option<UpdateInfo>, serde_json::Error> {
    let rel: GhRelease = serde_json::from_str(json)?;
    let mut tag = rel.tag_name.clone();
    if !tag.chars().any(|c| c.is_ascii_digit()) {
        if let Some(n) = rel.name.as_ref().filter(|n| !n.is_empty()) {
            tag = n.clone();
        }
    }
    if !is_newer(
        tag.trim_start_matches('v'),
        current_version.trim_start_matches('v'),
    ) {
        return Ok(None);
    }
    // Preferir OmniTagMobile.exe; si no, el primer .exe.
    let exe = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("OmniTagMobile.exe"))
        .or_else(|| {
            rel.assets
                .iter()
                .find(|a| a.name.to_lowercase().ends_with(".exe"))
        });
    // Release recién creada cuyo .exe todavía se está compilando: aún no se
    // ofrece (se volverá a mirar en la próxima consulta).
    if exe.is_none() {
        return Ok(None);
    }
    Ok(Some(UpdateInfo {
        version_tag: tag,
        changelog: rel.body.unwrap_or_default(),
        exe_url: exe.map(|a| a.browser_download_url.clone()),
        exe_name: exe.map(|a| a.name.clone()),
        html_url: rel
            .html_url
            .unwrap_or_else(|| format!("https://github.com/{REPO_OWNER}/{REPO_NAME}/releases")),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versiones() {
        assert_eq!(parse_version("v4.5.9"), vec![4, 5, 9]);
        assert!(is_newer("5.0.0", "4.5.9"));
        assert!(is_newer("4.10.0", "4.9.9"));
        assert!(!is_newer("4.5.9", "4.5.9"));
        assert_eq!(parse_version("abc.."), vec![0, 0, 0]);
    }

    #[test]
    fn analiza_release() {
        let json = r#"{"tag_name":"v5.1.0","body":"Cambios","html_url":"https://x",
            "assets":[{"name":"notas.txt","browser_download_url":"u1"},
                      {"name":"OmniTagMobile.exe","browser_download_url":"u2"}]}"#;
        let info = check_release(json, "v5.0.0").unwrap().unwrap();
        assert_eq!(info.exe_url.as_deref(), Some("u2"));
        assert_eq!(info.version_tag, "v5.1.0");
        assert!(check_release(json, "v5.1.0").unwrap().is_none());
    }

    #[test]
    fn sin_exe_no_se_ofrece() {
        let json = r#"{"tag_name":"v5.1.0","body":"","html_url":"https://x","assets":[]}"#;
        assert!(check_release(json, "v5.0.0").unwrap().is_none());
    }
}
