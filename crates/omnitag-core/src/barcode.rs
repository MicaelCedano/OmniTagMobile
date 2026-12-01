//! Codificador Code 128 (subconjuntos B y C con cambio automático) y render a imagen.
//!
//! Reproduce las medidas de `python-barcode` usadas en v4.x: módulo de 0.3 mm,
//! altura 15 mm, zona silenciosa de 6.5 mm y 1 mm de margen arriba/abajo.

use image::{GrayImage, Luma};

/// Anchos barra/espacio de los 107 símbolos Code 128 (106 = STOP).
const PATTERNS: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212",
    "221213", "221312", "231212", "112232", "122132", "122231", "113222", "123122", "123221",
    "223211", "221132", "221231", "213212", "223112", "312131", "311222", "321122", "321221",
    "312212", "322112", "322211", "212123", "212321", "232121", "111323", "131123", "131321",
    "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331", "132131",
    "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131",
    "311123", "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111",
    "111224", "111422", "121124", "121421", "141122", "141221", "112214", "112412", "122114",
    "122411", "142112", "142211", "241211", "221114", "413111", "241112", "134111", "111242",
    "121142", "121241", "114212", "124112", "124211", "411212", "421112", "421211", "212141",
    "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];

const START_B: u8 = 104;
const START_C: u8 = 105;
const CODE_B: u8 = 100; // cambiar a B desde C
const CODE_C: u8 = 99; // cambiar a C desde B
const STOP: u8 = 106;

#[derive(Debug, thiserror::Error)]
#[error("Carácter no soportado en Code128: {0:?}")]
pub struct UnsupportedChar(pub char);

/// Codifica el texto en valores de símbolo (incluye start, checksum y stop).
pub fn encode_symbols(text: &str) -> Result<Vec<u8>, UnsupportedChar> {
    let chars: Vec<char> = text.chars().collect();
    if let Some(&c) = chars.iter().find(|c| !(' '..='~').contains(*c)) {
        return Err(UnsupportedChar(c));
    }
    let digit_run = |from: usize| {
        chars[from..]
            .iter()
            .take_while(|c| c.is_ascii_digit())
            .count()
    };

    let mut symbols = Vec::new();
    let mut in_c;
    let mut i = 0;

    // Arranque: C si empieza con 4+ dígitos (o el texto es 2 dígitos), si no B.
    let first_run = digit_run(0);
    if first_run >= 4 || (first_run == chars.len() && first_run >= 2 && first_run % 2 == 0) {
        symbols.push(START_C);
        in_c = true;
    } else {
        symbols.push(START_B);
        in_c = false;
    }

    while i < chars.len() {
        let run = digit_run(i);
        if in_c {
            if run >= 2 {
                let pair = (chars[i] as u8 - b'0') * 10 + (chars[i + 1] as u8 - b'0');
                symbols.push(pair);
                i += 2;
                continue;
            }
            symbols.push(CODE_B);
            in_c = false;
        }
        // Subconjunto B: pasar a C cuando vienen 4 o más dígitos seguidos.
        if run >= 4 {
            symbols.push(CODE_C);
            in_c = true;
            continue;
        }
        symbols.push(chars[i] as u8 - 32);
        i += 1;
    }

    let checksum = symbols
        .iter()
        .enumerate()
        .map(|(pos, &v)| v as u32 * (pos.max(1) as u32))
        .sum::<u32>()
        % 103;
    symbols.push(checksum as u8);
    symbols.push(STOP);
    Ok(symbols)
}

/// Devuelve la secuencia de módulos (`true` = barra) del código.
pub fn encode_modules(text: &str) -> Result<Vec<bool>, UnsupportedChar> {
    let mut modules = Vec::new();
    for s in encode_symbols(text)? {
        for (k, w) in PATTERNS[s as usize].bytes().enumerate() {
            let bar = k % 2 == 0;
            modules.extend(std::iter::repeat_n(bar, (w - b'0') as usize));
        }
    }
    Ok(modules)
}

/// Medidas del código de barras en milímetros.
#[derive(Debug, Clone, Copy)]
pub struct BarcodeSpec {
    pub module_width_mm: f32,
    pub module_height_mm: f32,
    pub quiet_zone_mm: f32,
    pub margin_mm: f32,
}

impl Default for BarcodeSpec {
    fn default() -> Self {
        BarcodeSpec {
            module_width_mm: 0.3,
            module_height_mm: 15.0,
            quiet_zone_mm: 6.5,
            margin_mm: 1.0,
        }
    }
}

fn mm2px(mm: f32, dpi: f32) -> f32 {
    mm * dpi / 25.4
}

/// Renderiza el código como imagen en escala de grises al DPI indicado.
pub fn render(text: &str, spec: BarcodeSpec, dpi: f32) -> Result<GrayImage, UnsupportedChar> {
    let modules = encode_modules(text)?;
    let width_mm = 2.0 * spec.quiet_zone_mm + modules.len() as f32 * spec.module_width_mm;
    let height_mm = 2.0 * spec.margin_mm + spec.module_height_mm;
    let w = mm2px(width_mm, dpi).round() as u32;
    let h = mm2px(height_mm, dpi).round() as u32;
    let mut img = GrayImage::from_pixel(w, h, Luma([255]));

    let y0 = mm2px(spec.margin_mm, dpi).round() as u32;
    let y1 = (mm2px(spec.margin_mm + spec.module_height_mm, dpi).round() as u32).min(h);
    let mut i = 0;
    while i < modules.len() {
        if !modules[i] {
            i += 1;
            continue;
        }
        let start = i;
        while i < modules.len() && modules[i] {
            i += 1;
        }
        let x0 = mm2px(
            spec.quiet_zone_mm + start as f32 * spec.module_width_mm,
            dpi,
        )
        .round() as u32;
        let x1 = (mm2px(spec.quiet_zone_mm + i as f32 * spec.module_width_mm, dpi).round() as u32)
            .min(w);
        for y in y0..y1 {
            for x in x0..x1 {
                img.put_pixel(x, y, Luma([0]));
            }
        }
    }
    Ok(img)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patrones_validos() {
        for (i, p) in PATTERNS.iter().enumerate() {
            let sum: u32 = p.bytes().map(|b| (b - b'0') as u32).sum();
            assert_eq!(sum, if i == 106 { 13 } else { 11 }, "símbolo {i}");
        }
    }

    #[test]
    fn imei_usa_subconjunto_c() {
        // Valores de referencia obtenidos con python-barcode (v4.x).
        let s = encode_symbols("356789012345678").unwrap();
        assert_eq!(
            &s[..s.len() - 2],
            &[105, 35, 67, 89, 1, 23, 45, 67, 100, 24]
        );
        assert_eq!(*s.last().unwrap(), STOP);
        let s = encode_symbols("AB12345").unwrap();
        assert_eq!(&s[..s.len() - 2], &[104, 33, 34, 99, 12, 34, 100, 21]);
        let s = encode_symbols("F2LXK0ABCD12").unwrap();
        assert_eq!(
            &s[..s.len() - 2],
            &[104, 38, 18, 44, 56, 43, 16, 33, 34, 35, 36, 17, 18]
        );

        let s = encode_symbols("35678901234567").unwrap();
        assert_eq!(s[0], START_C);
    }

    #[test]
    fn texto_mixto() {
        let s = encode_symbols("SN-ABC").unwrap();
        assert_eq!(s[0], START_B);
        assert!(encode_symbols("ñ").is_err());
    }

    #[test]
    fn checksum_conocido() {
        // 104 + 48*1 + 42*2 + 42*3 + 17*4 + 18*5 + 19*6 + 35*7 = 879; 879 % 103 = 55
        let s = encode_symbols("PJJ123C").unwrap();
        assert_eq!(s[s.len() - 2], 55);
        assert_eq!(encode_modules("356789012345678").unwrap().len(), 134);
    }

    #[test]
    fn modulos_identicos_a_python_barcode() {
        let reference = "11010011100100010001101000010110011011011110110011011001110110111010111011000100001011001011110111011101001100101110001101100011101011";
        let ours: String = encode_modules("356789012345678")
            .unwrap()
            .iter()
            .map(|b| if *b { '1' } else { '0' })
            .collect();
        assert_eq!(ours, reference);
    }
}
