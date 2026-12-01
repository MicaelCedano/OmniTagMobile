//! Resolución de nombres comerciales y extracción de IMEI en Android.

use regex::Regex;
use std::sync::LazyLock;

/// Mapeo inteligente por prefijos para Samsung (el primer prefijo que coincide gana).
pub static SAMSUNG_BASE_MAPPING: &[(&str, &str)] = &[
    // Z Flip
    ("SM-F766", "Samsung Galaxy Z Flip7"),
    ("SM-F761", "Samsung Galaxy Z Flip7"),
    ("SM-F751", "Samsung Galaxy Z Flip7"),
    ("SM-F741", "Samsung Galaxy Z Flip6"),
    ("SM-F731", "Samsung Galaxy Z Flip5"),
    ("SM-F721", "Samsung Galaxy Z Flip4"),
    ("SM-F711", "Samsung Galaxy Z Flip3"),
    ("SM-F707", "Samsung Galaxy Z Flip 5G"),
    ("SM-F700", "Samsung Galaxy Z Flip"),
    // Z Fold
    ("SM-F966", "Samsung Galaxy Z Fold7"),
    ("SM-F961", "Samsung Galaxy Z Fold7"),
    ("SM-F956", "Samsung Galaxy Z Fold6"),
    ("SM-F946", "Samsung Galaxy Z Fold5"),
    ("SM-F936", "Samsung Galaxy Z Fold4"),
    ("SM-F926", "Samsung Galaxy Z Fold3"),
    ("SM-F916", "Samsung Galaxy Z Fold2"),
    ("SM-F900", "Samsung Galaxy Fold"),
    // S25 (2025)
    ("SM-S939", "Samsung Galaxy S25 Ultra"),
    ("SM-S938", "Samsung Galaxy S25 Ultra"),
    ("SM-S937", "Samsung Galaxy S25+"),
    ("SM-S936", "Samsung Galaxy S25+"),
    ("SM-S931", "Samsung Galaxy S25"),
    ("SM-S934", "Samsung Galaxy S25 FE"),
    // S24
    ("SM-S928", "Samsung Galaxy S24 Ultra"),
    ("SM-S926", "Samsung Galaxy S24+"),
    ("SM-S921", "Samsung Galaxy S24"),
    ("SM-S924", "Samsung Galaxy S24 FE"),
    // S23
    ("SM-S918", "Samsung Galaxy S23 Ultra"),
    ("SM-S916", "Samsung Galaxy S23+"),
    ("SM-S911", "Samsung Galaxy S23"),
    ("SM-S914", "Samsung Galaxy S23 FE"),
    // S22
    ("SM-S908", "Samsung Galaxy S22 Ultra"),
    ("SM-S906", "Samsung Galaxy S22+"),
    ("SM-S901", "Samsung Galaxy S22"),
    // S21
    ("SM-G998", "Samsung Galaxy S21 Ultra"),
    ("SM-G996", "Samsung Galaxy S21+"),
    ("SM-G991", "Samsung Galaxy S21"),
    ("SM-G990", "Samsung Galaxy S21 FE"),
    // S20
    ("SM-G988", "Samsung Galaxy S20 Ultra"),
    ("SM-G986", "Samsung Galaxy S20+"),
    ("SM-G981", "Samsung Galaxy S20"),
    ("SM-G781", "Samsung Galaxy S20 FE"),
    ("SM-G780", "Samsung Galaxy S20 FE"),
    // Note
    ("SM-N986", "Samsung Galaxy Note 20 Ultra"),
    ("SM-N981", "Samsung Galaxy Note 20"),
    ("SM-N975", "Samsung Galaxy Note 10+"),
    ("SM-N970", "Samsung Galaxy Note 10"),
    ("SM-N960", "Samsung Galaxy Note 9"),
    ("SM-N950", "Samsung Galaxy Note 8"),
    // Galaxy A
    ("SM-A556", "Samsung Galaxy A55 5G"),
    ("SM-A546", "Samsung Galaxy A54 5G"),
    ("SM-A536", "Samsung Galaxy A53 5G"),
    ("SM-A526", "Samsung Galaxy A52 5G"),
    ("SM-A525", "Samsung Galaxy A52"),
    ("SM-A515", "Samsung Galaxy A51"),
    ("SM-A356", "Samsung Galaxy A35 5G"),
    ("SM-A346", "Samsung Galaxy A34 5G"),
    ("SM-A336", "Samsung Galaxy A33 5G"),
    ("SM-A256", "Samsung Galaxy A25 5G"),
    ("SM-A245", "Samsung Galaxy A24"),
    ("SM-A156", "Samsung Galaxy A15 5G"),
    ("SM-A155", "Samsung Galaxy A15"),
    ("SM-A146", "Samsung Galaxy A14 5G"),
    ("SM-A145", "Samsung Galaxy A14"),
    ("SM-A136", "Samsung Galaxy A13 5G"),
    ("SM-A135", "Samsung Galaxy A13"),
    ("SM-A125", "Samsung Galaxy A12"),
    ("SM-A105", "Samsung Galaxy A10"),
    ("SM-A057", "Samsung Galaxy A05s"),
    ("SM-A055", "Samsung Galaxy A05"),
    ("SM-A047", "Samsung Galaxy A04s"),
    ("SM-A045", "Samsung Galaxy A04"),
    ("SM-A037", "Samsung Galaxy A03s"),
    ("SM-A035", "Samsung Galaxy A03"),
];

const SAMSUNG_BARE_PREFIXES: &[&str] =
    &["S9", "F7", "F9", "G9", "N9", "A0", "A1", "A2", "A3", "A5"];

/// Resuelve el nombre comercial de un Android.
///
/// `getprop` permite consultar propiedades adicionales del dispositivo
/// (`ro.product.marketname`, `bluetooth.device.default_name`); en tests se pasa
/// una función que devuelve `None`.
pub fn resolve_android_name(
    brand: &str,
    model_code: &str,
    getprop: impl Fn(&str) -> Option<String>,
) -> String {
    let mut model_upper = model_code.trim().to_uppercase();

    if !model_upper.starts_with("SM-")
        && SAMSUNG_BARE_PREFIXES
            .iter()
            .any(|p| model_upper.starts_with(p))
    {
        model_upper = format!("SM-{model_upper}");
    }

    if brand.to_uppercase().contains("SAMSUNG") || model_upper.starts_with("SM-") {
        if let Some((_, name)) = SAMSUNG_BASE_MAPPING
            .iter()
            .find(|(prefix, _)| model_upper.starts_with(prefix))
        {
            return (*name).to_string();
        }
    }

    if let Some(market) = getprop("ro.product.marketname").map(|s| s.trim().to_string()) {
        if market.chars().count() > 3 {
            return market;
        }
    }
    if let Some(bt) = getprop("bluetooth.device.default_name").map(|s| s.trim().to_string()) {
        if bt.contains("Galaxy") || bt.contains("Pixel") {
            return bt;
        }
    }

    if model_upper.contains("PIXEL") {
        return format!("Google {model_code}");
    }

    format!("{brand} {model_upper}")
}

/// Capitaliza como `str.capitalize()` de Python: primera letra mayúscula, resto minúscula.
pub fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => first
            .to_uppercase()
            .chain(chars.flat_map(|c| c.to_lowercase()))
            .collect(),
        None => String::new(),
    }
}

/// Decodifica la salida `Result: Parcel(...)` de `service call iphonesubinfo`.
pub fn decode_parcel_utf16(parcel_output: &str) -> Option<String> {
    static HEX_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([0-9a-fA-F]{8})").unwrap());
    let words: Vec<&str> = HEX_WORD
        .find_iter(parcel_output)
        .map(|m| m.as_str())
        .collect();
    if words.len() < 3 {
        return None;
    }
    let mut out = String::new();
    for word in &words[2..] {
        let (hi, lo) = (&word[0..4], &word[4..8]);
        for part in [lo, hi] {
            if let Ok(code) = u16::from_str_radix(part, 16) {
                if (32..=126).contains(&code) {
                    out.push(code as u8 as char);
                }
            }
        }
    }
    first_15_digits(&out)
}

/// Extrae los dígitos del texto; si hay al menos 14 devuelve los primeros 15.
pub fn first_15_digits(text: &str) -> Option<String> {
    let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
    (digits.len() >= 14).then(|| digits.chars().take(15).collect())
}

/// Busca un IMEI dentro de la salida de `dumpsys`.
pub fn imei_from_dumpsys(output: &str) -> Option<String> {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?:mImei|mDeviceId|IMEI|imei)\s*[=:]\s*(\d{14,15})").unwrap()
    });
    RE.captures_iter(output)
        .map(|c| c[1].chars().take(15).collect::<String>())
        .next()
}

/// Secuencia de comandos `adb shell` usados para obtener el IMEI, en orden de prioridad.
pub enum ImeiProbe {
    /// La salida es un Parcel que se decodifica con [`decode_parcel_utf16`].
    Parcel(String),
    /// La salida contiene el IMEI en texto plano.
    Digits(String),
    /// La salida es un volcado de `dumpsys`.
    Dumpsys(String),
}

pub fn imei_probes() -> Vec<ImeiProbe> {
    let mut v = Vec::new();
    for code in [1, 2, 3, 4, 5, 7, 8, 9, 10] {
        v.push(ImeiProbe::Parcel(format!(
            "service call iphonesubinfo {code} s16 \"com.android.shell\""
        )));
    }
    for code in [1, 2, 3, 4] {
        v.push(ImeiProbe::Parcel(format!(
            "service call iphonesubinfo {code}"
        )));
    }
    for cmd in [
        "cmd phone get-imei 0 s16 \"com.android.shell\"",
        "cmd phone get-imei 1 s16 \"com.android.shell\"",
        "cmd phone get-imei",
        "cmd phone get-device-id",
    ] {
        v.push(ImeiProbe::Digits(cmd.into()));
    }
    for cmd in ["dumpsys iphonesubinfo", "dumpsys telephony.registry"] {
        v.push(ImeiProbe::Dumpsys(cmd.into()));
    }
    for prop in [
        "gsm.baseband.imei",
        "ril.imei",
        "ril.IMEI",
        "ro.ril.oem_imei",
        "persist.radio.imei",
        "gsm.imei1",
        "gsm.imei",
        "ril.serialnumber",
    ] {
        v.push(ImeiProbe::Digits(format!("getprop {prop}")));
    }
    v
}

/// Ejecuta las sondas de IMEI con la función `shell` dada y devuelve el primer IMEI válido.
pub fn find_imei(shell: impl Fn(&str) -> Option<String>) -> Option<String> {
    for probe in imei_probes() {
        let found = match &probe {
            ImeiProbe::Parcel(cmd) => shell(cmd)
                .filter(|out| out.contains("Result: Parcel"))
                .and_then(|out| decode_parcel_utf16(&out)),
            ImeiProbe::Digits(cmd) => shell(cmd).and_then(|out| first_15_digits(out.trim())),
            ImeiProbe::Dumpsys(cmd) => shell(cmd).and_then(|out| imei_from_dumpsys(&out)),
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// Convierte la salida de `df -h /data` en una capacidad comercial ("128GB", "1TB").
pub fn capacity_from_df(df_output: &str) -> Option<String> {
    let last = df_output.trim().lines().last()?;
    let size = last.split_whitespace().nth(1)?;
    let numeric: String = size
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let gb: f64 = numeric.parse().ok()?;
    Some(crate::naming::closest_capacity(
        gb,
        &[32, 64, 128, 256, 512, 1024],
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn samsung_por_prefijo() {
        assert_eq!(
            resolve_android_name("Samsung", "SM-S928B", none),
            "Samsung Galaxy S24 Ultra"
        );
        assert_eq!(
            resolve_android_name("Samsung", "F766U", none),
            "Samsung Galaxy Z Flip7"
        );
        assert_eq!(
            resolve_android_name("Samsung", "SM-F966B", none),
            "Samsung Galaxy Z Fold7"
        );
    }

    #[test]
    fn usa_marketname_y_pixel() {
        let props = |k: &str| (k == "ro.product.marketname").then(|| "Redmi Note 13".to_string());
        assert_eq!(
            resolve_android_name("Xiaomi", "23129RAA4G", props),
            "Redmi Note 13"
        );
        assert_eq!(
            resolve_android_name("Google", "Pixel 8", none),
            "Google Pixel 8"
        );
        assert_eq!(
            resolve_android_name("Motorola", "xt2343", none),
            "Motorola XT2343"
        );
    }

    #[test]
    fn decodifica_parcel() {
        let out = "Result: Parcel(\n  0x00000000: 00000000 0000000f 00350033 00320039 '........3.5.9.2'\n  0x00000010: 00310034 00300030 00330031 00350034 '4.1.0.0.1.3.4.5'\n  0x00000020: 00370036 00000038                   '6.7.8...        ')";
        assert_eq!(decode_parcel_utf16(out).as_deref(), Some("359241001345678"));
    }

    #[test]
    fn imei_desde_dumpsys_y_df() {
        assert_eq!(
            imei_from_dumpsys("  mImei=356789012345678 foo").as_deref(),
            Some("356789012345678")
        );
        let df =
            "Filesystem Size Used Avail Use% Mounted on\n/dev/block/dm-50 226G 30G 196G 14% /data";
        assert_eq!(capacity_from_df(df).as_deref(), Some("256GB"));
    }

    #[test]
    fn capitaliza_como_python() {
        assert_eq!(capitalize("samsung"), "Samsung");
        assert_eq!(capitalize("XIAOMI"), "Xiaomi");
    }
}
