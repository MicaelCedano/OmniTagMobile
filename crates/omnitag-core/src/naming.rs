//! Normalización de textos de modelo (marca repetida, colores, capacidad).

use regex::Regex;
use std::sync::LazyLock;

/// Colores que se eliminan del modelo al imprimir la etiqueta.
pub static COLORES_PARA_REMOVER: &[&str] = &[
    "BLACK",
    "WHITE",
    "SILVER",
    "GOLD",
    "ROSE GOLD",
    "SPACE GRAY",
    "SPACE BLACK",
    "GRAPHITE",
    "MIDNIGHT",
    "STARLIGHT",
    "RED",
    "PRODUCT RED",
    "BLUE",
    "SIERRA BLUE",
    "PACIFIC BLUE",
    "PINK",
    "GREEN",
    "MIDNIGHT GREEN",
    "YELLOW",
    "PURPLE",
    "DEEP PURPLE",
    "TITANIUM",
    "NATURAL TITANIUM",
    "BLUE TITANIUM",
    "WHITE TITANIUM",
    "BLACK TITANIUM",
    "GRAY",
    "CORAL",
    "TEAL",
    "ULTRAMARINE",
    "DESERT TITANIUM",
    "NEGRO",
    "BLANCO",
    "PLATA",
    "PLATEADO",
    "DORADO",
    "ORO",
    "ROJO",
    "AZUL",
    "VERDE",
    "AMARILLO",
    "ROSA",
    "PURPURA",
    "MORADO",
    "GRIS",
    "GRIS ESPACIAL",
    // Añadidos en la versión Rust (colores de la tabla de iPhone que faltaban).
    "ALPINE GREEN",
    "ULTRAMARINE",
];

/// Colapsa espacios repetidos y recorta.
pub fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Quita los colores del modelo para imprimir.
///
/// Mejora respecto a v4.x: solo elimina palabras completas, así "REDMI" o
/// "MOTOROLA" ya no se convierten en "MI" / "MOTLA".
pub fn strip_colors_for_print(text: &str) -> String {
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        let mut colors: Vec<&str> = COLORES_PARA_REMOVER.to_vec();
        colors.sort_by_key(|c| std::cmp::Reverse(c.len()));
        colors.dedup();
        let alternation = colors
            .iter()
            .map(|c| regex::escape(c).replace(' ', r"\s+"))
            .collect::<Vec<_>>()
            .join("|");
        Regex::new(&format!(r"(?i)\b(?:{alternation})\b")).unwrap()
    });
    if text.is_empty() {
        return String::new();
    }
    collapse_spaces(&RE.replace_all(text, " "))
}

/// Mantiene Marca y Modelo separados (quita "Samsung"/"Google" al inicio del modelo).
pub fn strip_repeated_brand(model: &str, brand: &str) -> String {
    let model = model.trim();
    let brand = brand.trim();
    if model.is_empty() || brand.is_empty() {
        return model.to_string();
    }
    let brand_lower = brand.to_lowercase();
    if brand_lower == "samsung" || brand_lower == "google" {
        let prefix_len = brand.len();
        if model.len() > prefix_len
            && model.is_char_boundary(prefix_len)
            && model[..prefix_len].eq_ignore_ascii_case(brand)
            && model[prefix_len..].starts_with(char::is_whitespace)
        {
            return model[prefix_len..].trim().to_string();
        }
    }
    model.to_string()
}

/// Redondea a la capacidad comercial más cercana ("128GB", "1TB").
pub fn closest_capacity(gb: f64, options: &[u32]) -> String {
    let mut best = options[0];
    for &o in options {
        if (o as f64 - gb).abs() < (best as f64 - gb).abs() {
            best = o;
        }
    }
    if best == 1024 {
        "1TB".into()
    } else {
        format!("{best}GB")
    }
}

/// Capacidad de un iPhone/iPad a partir de `TotalDiskCapacity` en bytes.
pub fn capacity_from_bytes(bytes: u64) -> String {
    closest_capacity(bytes as f64 / 1e9, &[16, 32, 64, 128, 256, 512, 1024])
}

/// Texto completo del modelo que se muestra/registra: "Modelo Color Capacidad".
pub fn full_model_text(model: &str, color: &str, capacity: &str) -> String {
    collapse_spaces(&format!("{model} {color} {capacity}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quita_colores_completos() {
        assert_eq!(
            strip_colors_for_print("IPHONE 15 PRO NATURAL TITANIUM 256GB"),
            "IPHONE 15 PRO 256GB"
        );
        assert_eq!(
            strip_colors_for_print("IPHONE 13 PRODUCT RED 128GB"),
            "IPHONE 13 128GB"
        );
        assert_eq!(
            strip_colors_for_print("IPHONE 11 ROSE GOLD 64GB"),
            "IPHONE 11 64GB"
        );
        assert_eq!(strip_colors_for_print("Galaxy S23 Negro"), "Galaxy S23");
    }

    #[test]
    fn no_rompe_nombres_que_contienen_colores() {
        assert_eq!(
            strip_colors_for_print("REDMI NOTE 13 BLUE"),
            "REDMI NOTE 13"
        );
        assert_eq!(
            strip_colors_for_print("MOTOROLA EDGE 40"),
            "MOTOROLA EDGE 40"
        );
    }

    #[test]
    fn quita_marca_repetida() {
        assert_eq!(
            strip_repeated_brand("Samsung Galaxy S24", "Samsung"),
            "Galaxy S24"
        );
        assert_eq!(strip_repeated_brand("Google Pixel 8", "Google"), "Pixel 8");
        assert_eq!(strip_repeated_brand("Xiaomi 13", "Xiaomi"), "Xiaomi 13");
        assert_eq!(strip_repeated_brand("SamsungX", "Samsung"), "SamsungX");
        assert_eq!(strip_repeated_brand("Galaxy S24", ""), "Galaxy S24");
    }

    #[test]
    fn capacidades() {
        assert_eq!(capacity_from_bytes(255_900_000_000), "256GB");
        assert_eq!(capacity_from_bytes(1_000_000_000_000), "1TB");
        assert_eq!(capacity_from_bytes(63_000_000_000), "64GB");
    }

    #[test]
    fn texto_completo() {
        assert_eq!(full_model_text("iPhone 15", "", "128GB"), "iPhone 15 128GB");
        assert_eq!(full_model_text("iPhone 15", "Black", ""), "iPhone 15 Black");
    }
}
