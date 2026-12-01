//! Resolución de nombres comerciales de dispositivos Apple (iPhone / iPad).

use crate::apple_catalog::APPLE_DEVICES;

/// Mapa histórico de iPhone (prioridad sobre el catálogo general, igual que en v4.x).
pub static IPHONE_MODEL_MAPPING: &[(&str, &str)] = &[
    ("iPhone1,1", "iPhone"),
    ("iPhone1,2", "iPhone 3G"),
    ("iPhone2,1", "iPhone 3GS"),
    ("iPhone3,1", "iPhone 4"),
    ("iPhone3,2", "iPhone 4"),
    ("iPhone3,3", "iPhone 4"),
    ("iPhone4,1", "iPhone 4S"),
    ("iPhone5,1", "iPhone 5"),
    ("iPhone5,2", "iPhone 5"),
    ("iPhone5,3", "iPhone 5c"),
    ("iPhone5,4", "iPhone 5c"),
    ("iPhone6,1", "iPhone 5s"),
    ("iPhone6,2", "iPhone 5s"),
    ("iPhone7,2", "iPhone 6"),
    ("iPhone7,1", "iPhone 6 Plus"),
    ("iPhone8,1", "iPhone 6s"),
    ("iPhone8,2", "iPhone 6s Plus"),
    ("iPhone8,4", "iPhone SE (1st gen)"),
    ("iPhone9,1", "iPhone 7"),
    ("iPhone9,3", "iPhone 7"),
    ("iPhone9,2", "iPhone 7 Plus"),
    ("iPhone9,4", "iPhone 7 Plus"),
    ("iPhone10,1", "iPhone 8"),
    ("iPhone10,4", "iPhone 8"),
    ("iPhone10,2", "iPhone 8 Plus"),
    ("iPhone10,5", "iPhone 8 Plus"),
    ("iPhone10,3", "iPhone X"),
    ("iPhone10,6", "iPhone X"),
    ("iPhone11,8", "iPhone XR"),
    ("iPhone11,2", "iPhone XS"),
    ("iPhone11,4", "iPhone XS Max"),
    ("iPhone11,6", "iPhone XS Max"),
    ("iPhone12,1", "iPhone 11"),
    ("iPhone12,3", "iPhone 11 Pro"),
    ("iPhone12,5", "iPhone 11 Pro Max"),
    ("iPhone12,8", "iPhone SE (2nd gen)"),
    ("iPhone13,2", "iPhone 12"),
    ("iPhone13,1", "iPhone 12 mini"),
    ("iPhone13,3", "iPhone 12 Pro"),
    ("iPhone13,4", "iPhone 12 Pro Max"),
    ("iPhone14,5", "iPhone 13"),
    ("iPhone14,4", "iPhone 13 mini"),
    ("iPhone14,2", "iPhone 13 Pro"),
    ("iPhone14,3", "iPhone 13 Pro Max"),
    ("iPhone14,6", "iPhone SE (3rd gen)"),
    ("iPhone14,7", "iPhone 14"),
    ("iPhone14,8", "iPhone 14 Plus"),
    ("iPhone15,2", "iPhone 14 Pro"),
    ("iPhone15,3", "iPhone 14 Pro Max"),
    ("iPhone15,4", "iPhone 15"),
    ("iPhone15,5", "iPhone 15 Plus"),
    ("iPhone16,1", "iPhone 15 Pro"),
    ("iPhone16,2", "iPhone 15 Pro Max"),
    ("iPhone17,1", "iPhone 16 Pro"),
    ("iPhone17,2", "iPhone 16 Pro Max"),
    ("iPhone17,3", "iPhone 16"),
    ("iPhone17,4", "iPhone 16 Plus"),
    ("iPhone17,5", "iPhone 16e"),
    ("iPhone18,1", "iPhone 17 Pro"),
    ("iPhone18,2", "iPhone 17 Pro Max"),
    ("iPhone18,3", "iPhone 17"),
    // Corrección respecto a v4.x: iPhone18,4 es el iPhone Air (no existe "17 Plus").
    ("iPhone18,4", "iPhone Air"),
    ("iPhone18,5", "iPhone 17e"),
];

fn lookup(table: &[(&str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// Resuelve iPhone/iPad sin etiquetar todos los Apple desconocidos como iPhone.
pub fn resolve_apple_name(product_type: &str, device_class: &str) -> String {
    let product_type = product_type.trim();
    let device_class = device_class.trim();

    if let Some(name) =
        lookup(IPHONE_MODEL_MAPPING, product_type).or_else(|| lookup(APPLE_DEVICES, product_type))
    {
        return name.to_string();
    }

    let family = if !device_class.is_empty() {
        device_class.to_string()
    } else {
        // Equivale a re.sub(r"\d.*$", "", product_type)
        product_type
            .split(|c: char| c.is_ascii_digit())
            .next()
            .unwrap_or("")
            .to_string()
    };

    match family.to_lowercase().as_str() {
        "ipad" => "iPad Desconocido".into(),
        "iphone" => "iPhone Desconocido".into(),
        "" => "Dispositivo Apple Desconocido".into(),
        _ => format!("{family} Desconocido"),
    }
}

/// Mapa de colores (hash `DeviceColor` de lockdown -> nombre comercial).
pub static HASH_COLOR_MAP: &[(&str, &str)] = &[
    ("#3b3b3b", "Space Gray"),
    ("#000000", "Black"),
    ("#ffffff", "White"),
    ("#ff3b30", "Product Red"),
    ("#e1e4e3", "Silver"),
    ("#f9e5c9", "Gold"),
    ("#d8a1bc", "Rose Gold"),
    ("#121212", "Graphite"),
    ("#28344e", "Midnight"),
    ("#faf7f2", "Starlight"),
    ("#a0b4d6", "Sierra Blue"),
    ("#574f6f", "Deep Purple"),
    ("#464c48", "Midnight Green"),
    ("#1d4c7b", "Pacific Blue"),
    ("#f2f0eb", "Silver"),
    ("#2e3c4e", "Pacific Blue"),
    ("#1f4663", "Pacific Blue"),
    ("#003f5d", "Pacific Blue"),
    ("#36495d", "Pacific Blue"),
    ("#e2e4e1", "Silver"),
    ("#fad7bd", "Gold"),
    ("#afe3b2", "Green"),
    ("#ffe681", "Yellow"),
    ("#fec2dc", "Pink"),
    ("#b8afe6", "Purple"),
    ("#1e1e1e", "Space Black"),
    ("#4a4a4c", "Space Gray"),
    ("#c2bcb2", "Natural Titanium"),
    ("#bfa48f", "Desert Titanium"),
    ("#3c3c3d", "Black Titanium"),
    ("#f2f1ed", "White Titanium"),
    ("#f2adda", "Pink"),
    ("#9aadf6", "Ultramarine"),
    ("#b0d4d2", "Teal"),
    ("#3c4042", "Black"),
    ("#fafafa", "White"),
    ("#2f4452", "Blue Titanium"),
    ("#837f7d", "Natural Titanium"),
    ("#1b1b1b", "Black Titanium"),
    ("#dddddd", "White Titanium"),
    ("#e3c8ca", "Pink"),
    ("#ced5d9", "Blue"),
    ("#cad4c5", "Green"),
    ("#e5e0c1", "Yellow"),
    ("#35393b", "Black"),
    ("#594f63", "Deep Purple"),
    ("#403e3d", "Space Black"),
    ("#f0f2f2", "Silver"),
    ("#f4e8ce", "Gold"),
    ("#e6ddeb", "Purple"),
    ("#a0b4c7", "Blue"),
    ("#f9e479", "Yellow"),
    ("#222930", "Midnight"),
    ("#faf6f2", "Starlight"),
    ("#fc0324", "Product Red"),
    ("#5e5566", "Deep Purple"),
    ("#a7c1d9", "Sierra Blue"),
    ("#576856", "Alpine Green"),
    ("#54524f", "Graphite"),
    ("#f1f2ed", "Silver"),
    ("#fae7cf", "Gold"),
    ("#276787", "Blue"),
    ("#1c5c78", "Blue"),
    ("#376e8a", "Blue"),
    ("#394c38", "Green"),
    ("#faddd7", "Pink"),
    ("#232a31", "Midnight"),
    ("#bf0013", "Product Red"),
    ("#95aec5", "Sierra Blue"),
    ("#9bb5ce", "Sierra Blue"),
    ("#201d24", "Black"),
    ("#043458", "Blue"),
    ("#4c4a46", "Graphite"),
    ("#feedd8", "Gold"),
    ("#2e4755", "Pacific Blue"),
    ("#e1f8dc", "Green"),
    ("#e23636", "Red"),
    ("#fbf7f4", "White"),
    ("#4e5851", "Midnight Green"),
    ("#4e5850", "Midnight Green"),
    ("#003e30", "Midnight Green"),
    ("#1f352e", "Midnight Green"),
    ("#535150", "Space Gray"),
    ("#ebebe3", "Silver"),
    ("#272729", "Space Gray"),
    ("#e2e3e4", "Silver"),
    ("#f7e8dd", "Gold"),
    ("#960111", "Product Red"),
];

/// Devuelve el nombre de color para el hash `DeviceColor` (vacío si no se conoce).
pub fn color_from_hash(hash: &str) -> &'static str {
    let key = hash.trim().to_lowercase();
    lookup(HASH_COLOR_MAP, &key).unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resuelve_ipad_conocido_del_catalogo() {
        assert_eq!(
            resolve_apple_name("iPad13,4", "iPad"),
            "iPad Pro 11-inch (3rd gen, WiFi)"
        );
    }

    #[test]
    fn ipad_desconocido_no_se_reporta_como_iphone() {
        assert_eq!(resolve_apple_name("iPad99,1", "iPad"), "iPad Desconocido");
        assert_eq!(resolve_apple_name("iPad99,1", ""), "iPad Desconocido");
    }

    #[test]
    fn iphone_conocido_y_desconocido() {
        assert_eq!(
            resolve_apple_name("iPhone16,2", "iPhone"),
            "iPhone 15 Pro Max"
        );
        assert_eq!(resolve_apple_name("iPhone99,9", ""), "iPhone Desconocido");
        assert_eq!(resolve_apple_name("", ""), "Dispositivo Apple Desconocido");
        assert_eq!(resolve_apple_name("Watch99,1", ""), "Watch Desconocido");
    }

    #[test]
    fn colores() {
        assert_eq!(color_from_hash(" #1E1E1E "), "Space Black");
        assert_eq!(color_from_hash("#123456"), "");
    }
}
