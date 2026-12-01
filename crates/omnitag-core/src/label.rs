//! Etiqueta 4x3": logo, "Modelo:", "IMEI:", código de barras y número debajo.
//!
//! La misma función genera la vista previa, el PDF y la impresión, así lo que
//! se ve es exactamente lo que sale (en v4.x el PDF y la vista previa se
//! dibujaban por separado y podían diferir).

use crate::barcode::{self, BarcodeSpec};
use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use image::{imageops, Rgb, RgbImage, RgbaImage};
use std::path::Path;
use std::sync::LazyLock;

pub const LABEL_WIDTH_IN: f32 = 4.0;
pub const LABEL_HEIGHT_IN: f32 = 3.0;
/// DPI de la vista previa (igual que v4.x).
pub const PREVIEW_DPI: f32 = 300.0;
/// DPI para PDF e impresión (mayor nitidez que v4.x).
pub const PRINT_DPI: f32 = 600.0;

static FONT_BOLD: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../../../arialbd.ttf")).expect("arialbd.ttf válido")
});
static FONT_REGULAR: LazyLock<FontRef<'static>> = LazyLock::new(|| {
    FontRef::try_from_slice(include_bytes!("../../../arial.ttf")).expect("arial.ttf válido")
});

/// Datos que se imprimen en la etiqueta.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LabelData {
    pub model: String,
    pub imei: String,
}

impl LabelData {
    /// Prepara los textos como en v4.x: mayúsculas y sin colores en el modelo.
    pub fn from_inputs(model_input: &str, imei_input: &str) -> Self {
        let model = crate::naming::strip_colors_for_print(&model_input.trim().to_uppercase());
        LabelData {
            model,
            imei: imei_input.trim().to_uppercase(),
        }
    }
}

fn px_scale(font: &FontRef<'_>, size_px: f32) -> PxScale {
    // Tamaño en "em" como Pillow (`truetype(size=...)`).
    let upem = font.units_per_em().unwrap_or(2048.0);
    PxScale::from(size_px * font.height_unscaled() / upem)
}

/// Ancho del texto en píxeles (con kerning), equivalente a `draw.textlength`.
pub fn text_width(font: &FontRef<'_>, size_px: f32, text: &str) -> f32 {
    let sf = font.as_scaled(px_scale(font, size_px));
    let mut w = 0.0;
    let mut prev = None;
    for c in text.chars() {
        let id = sf.glyph_id(c);
        if let Some(p) = prev {
            w += sf.kern(p, id);
        }
        w += sf.h_advance(id);
        prev = Some(id);
    }
    w
}

/// Dibuja texto en negro; `y` es la línea del ascendente (anchor "la" de Pillow).
fn draw_text(img: &mut RgbImage, font: &FontRef<'_>, size_px: f32, x: f32, y: f32, text: &str) {
    let scale = px_scale(font, size_px);
    let sf = font.as_scaled(scale);
    let baseline = y + sf.ascent();
    let mut caret = x;
    let mut prev = None;
    for c in text.chars() {
        let id = sf.glyph_id(c);
        if let Some(p) = prev {
            caret += sf.kern(p, id);
        }
        let glyph = id.with_scale_and_position(scale, ab_glyph::point(caret, baseline));
        caret += sf.h_advance(id);
        prev = Some(id);
        if let Some(outline) = font.outline_glyph(glyph) {
            let b = outline.px_bounds();
            outline.draw(|gx, gy, cov| {
                let px = b.min.x as i32 + gx as i32;
                let py = b.min.y as i32 + gy as i32;
                if px >= 0 && py >= 0 && (px as u32) < img.width() && (py as u32) < img.height() {
                    let p = img.get_pixel_mut(px as u32, py as u32);
                    for ch in p.0.iter_mut() {
                        *ch = (*ch as f32 * (1.0 - cov.clamp(0.0, 1.0))).round() as u8;
                    }
                }
            });
        }
    }
}

/// Carga el logo (PNG/JPG/...) desde disco.
pub fn load_logo(path: &Path) -> Option<RgbaImage> {
    if path.as_os_str().is_empty() || !path.is_file() {
        return None;
    }
    image::open(path).ok().map(|i| i.to_rgba8())
}

/// Tamaño tipo `Image.thumbnail`: mantiene proporción y nunca agranda.
fn thumbnail_size(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if w <= max_w && h <= max_h {
        return (w, h);
    }
    let ratio = (max_w as f32 / w as f32).min(max_h as f32 / h as f32);
    (
        ((w as f32 * ratio).round() as u32).max(1),
        ((h as f32 * ratio).round() as u32).max(1),
    )
}

fn paste_rgba(dst: &mut RgbImage, src: &RgbaImage, x0: i64, y0: i64) {
    for (x, y, p) in src.enumerate_pixels() {
        let (dx, dy) = (x0 + x as i64, y0 + y as i64);
        if dx < 0 || dy < 0 || dx >= dst.width() as i64 || dy >= dst.height() as i64 {
            continue;
        }
        let a = p.0[3] as f32 / 255.0;
        let d = dst.get_pixel_mut(dx as u32, dy as u32);
        for k in 0..3 {
            d.0[k] = (p.0[k] as f32 * a + d.0[k] as f32 * (1.0 - a)).round() as u8;
        }
    }
}

/// Renderiza la etiqueta completa al DPI indicado.
pub fn render_label(data: &LabelData, logo: Option<&RgbaImage>, dpi: f32) -> RgbImage {
    let s = dpi / 300.0; // factor respecto al diseño original a 300 DPI
    let width = (LABEL_WIDTH_IN * dpi) as u32;
    let height = (LABEL_HEIGHT_IN * dpi) as u32;
    let top_margin = (0.20 * dpi) as i64;
    let side_margin = (0.15 * dpi) as u32;
    let mut img = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));

    let bold_px = ((12.0 * dpi / 72.0) as u32) as f32;
    let regular_px = ((9.0 * dpi / 72.0) as u32) as f32;
    let mut y = top_margin;

    // 1. Logo
    if let Some(logo) = logo {
        // El tamaño se calcula en el diseño de referencia (300 DPI) y se escala,
        // así el logo mide lo mismo en la vista previa, el PDF y la impresión.
        let (ref_w, ref_h) = (LABEL_WIDTH_IN * 300.0, LABEL_HEIGHT_IN * 300.0);
        let max_w = (ref_w - 2.0 * (0.15 * 300.0)) as u32;
        let max_h = (0.28 * ref_h) as u32;
        let (bw, bh) = thumbnail_size(logo.width(), logo.height(), max_w, max_h);
        let (tw, th) = (
            ((bw as f32 * s).round() as u32).max(1),
            ((bh as f32 * s).round() as u32).max(1),
        );
        let resized = if (tw, th) == logo.dimensions() {
            logo.clone()
        } else {
            imageops::resize(logo, tw, th, imageops::FilterType::Lanczos3)
        };
        let x = (width as i64 - tw as i64) / 2;
        paste_rgba(&mut img, &resized, x, y);
        y += th as i64 + (0.1 * dpi) as i64;
    }

    // 2. Texto
    for (label, value) in [("Modelo", &data.model), ("IMEI", &data.imei)] {
        if value.trim().is_empty() {
            continue;
        }
        let text = format!("{label}: {value}");
        let tw = text_width(&FONT_BOLD, bold_px, &text);
        let x = ((width as f32 - tw) / 2.0).floor();
        draw_text(&mut img, &FONT_BOLD, bold_px, x, y as f32, &text);
        y += bold_px as i64 + (4.0 * s).round() as i64;
    }

    // 3. Código de barras + número
    if !data.imei.is_empty() {
        if let Ok(bc) = barcode::render(&data.imei, BarcodeSpec::default(), dpi) {
            y += (0.1 * dpi) as i64;
            let max_w = width - 2 * side_margin;
            let bc = if bc.width() > max_w {
                let ratio = max_w as f32 / bc.width() as f32;
                let nh = (bc.height() as f32 * ratio) as u32;
                imageops::resize(&bc, max_w, nh, imageops::FilterType::Lanczos3)
            } else {
                bc
            };
            let x0 = (width as i64 - bc.width() as i64) / 2;
            for (x, by, p) in bc.enumerate_pixels() {
                let (dx, dy) = (x0 + x as i64, y + by as i64);
                if dx >= 0 && dy >= 0 && (dx as u32) < width && (dy as u32) < height {
                    img.put_pixel(dx as u32, dy as u32, Rgb([p.0[0]; 3]));
                }
            }
            y += bc.height() as i64 + (0.03 * dpi) as i64;
            let tw = text_width(&FONT_REGULAR, regular_px, &data.imei);
            let x = ((width as f32 - tw) / 2.0).floor();
            draw_text(&mut img, &FONT_REGULAR, regular_px, x, y as f32, &data.imei);
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dimensiones_y_contenido() {
        let data =
            LabelData::from_inputs("iPhone 15 Pro Natural Titanium 256GB", "356789012345678");
        assert_eq!(data.model, "IPHONE 15 PRO 256GB");
        let img = render_label(&data, None, PREVIEW_DPI);
        assert_eq!(img.dimensions(), (1200, 900));
        let dark = img.pixels().filter(|p| p.0[0] < 128).count();
        assert!(
            dark > 10_000,
            "debe haber texto y barras dibujados ({dark})"
        );

        let hi = render_label(&data, None, PRINT_DPI);
        assert_eq!(hi.dimensions(), (2400, 1800));
    }

    #[test]
    fn etiqueta_vacia_es_blanca() {
        let img = render_label(&LabelData::default(), None, PREVIEW_DPI);
        assert!(img.pixels().all(|p| p.0 == [255, 255, 255]));
    }

    #[test]
    fn logo_se_reduce_y_centra() {
        let logo = RgbaImage::from_pixel(2000, 400, image::Rgba([255, 0, 0, 255]));
        let img = render_label(&LabelData::default(), Some(&logo), PREVIEW_DPI);
        // 2000x400 -> cabe en 1110x252 => 1110x222, centrado en x=45..1155, y=60..282
        assert_eq!(img.get_pixel(600, 100).0, [255, 0, 0]);
        assert_eq!(img.get_pixel(20, 100).0, [255, 255, 255]);
        assert_eq!(img.get_pixel(600, 300).0, [255, 255, 255]);
    }

    #[test]
    fn logo_mide_lo_mismo_a_cualquier_dpi() {
        // Logo pequeño (no se reduce): a 600 DPI debe ocupar el doble de píxeles.
        let logo = RgbaImage::from_pixel(200, 100, image::Rgba([255, 0, 0, 255]));
        let count = |dpi| {
            render_label(&LabelData::default(), Some(&logo), dpi)
                .pixels()
                .filter(|p| p.0 == [255, 0, 0])
                .count()
        };
        assert_eq!(count(PREVIEW_DPI), 200 * 100);
        assert_eq!(count(PRINT_DPI), 400 * 200);
    }

    #[test]
    fn thumbnail_no_agranda() {
        assert_eq!(thumbnail_size(100, 50, 1110, 252), (100, 50));
        assert_eq!(thumbnail_size(2000, 400, 1110, 252), (1110, 222));
    }
}
