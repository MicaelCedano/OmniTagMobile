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

/// Rectángulo en puntos PDF (1/72"), origen arriba a la izquierda.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RectPt {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

// Geometría de la etiqueta IMPRESA en v4.x (ReportLab), en puntos.
const W_PT: f32 = LABEL_WIDTH_IN * 72.0;
const H_PT: f32 = LABEL_HEIGHT_IN * 72.0;
const TOP_PT: f32 = 0.20 * 72.0;
const SIDE_PT: f32 = 0.15 * 72.0;
const GAP_PT: f32 = 0.1 * 72.0;
const TEXT_PT: f32 = 12.0;
const SN_PT: f32 = 9.0;

/// Posiciones de la etiqueta en puntos, calculadas como la versión 4.x al imprimir:
/// el logo llena su recuadro y el código de barras ocupa todo el ancho útil
/// (módulos de ~0.5 mm, que cualquier lector lee sin problema).
struct Layout {
    logo: Option<RectPt>,
    /// (texto, línea base en pt, tamaño en pt)
    lines: Vec<(String, f32, f32, bool)>,
    /// Zona del código (incluye zonas silenciosas) y altura de las barras.
    barcode: Option<(Vec<bool>, RectPt)>,
}

fn layout(data: &LabelData, logo: Option<&RgbaImage>) -> Layout {
    let spec = BarcodeSpec::default();
    let mut t = TOP_PT;
    let mut out = Layout {
        logo: None,
        lines: Vec::new(),
        barcode: None,
    };

    if let Some(logo) = logo.filter(|l| l.width() > 0 && l.height() > 0) {
        let max_w = W_PT - 2.0 * SIDE_PT;
        let max_h = 0.28 * H_PT;
        let aspect = logo.height() as f32 / logo.width() as f32;
        let (mut w, mut h) = (max_w, max_w * aspect);
        if h > max_h {
            h = max_h;
            w = h / aspect;
        }
        out.logo = Some(RectPt {
            x: (W_PT - w) / 2.0,
            y: t,
            w,
            h,
        });
        t += h + GAP_PT;
    }

    for (label, value) in [("Modelo", &data.model), ("IMEI", &data.imei)] {
        if value.trim().is_empty() {
            continue;
        }
        t += TEXT_PT;
        out.lines
            .push((format!("{label}: {value}"), t, TEXT_PT, true));
        t += 4.0;
    }

    if !data.imei.is_empty() {
        if let Ok(modules) = barcode::encode_modules(&data.imei) {
            t += GAP_PT;
            // Igual que v4.x: la imagen de python-barcode (zona silenciosa incluida)
            // se ajusta al ancho útil y conserva su proporción.
            let width_mm = 2.0 * spec.quiet_zone_mm + modules.len() as f32 * spec.module_width_mm;
            let height_mm = 2.0 * spec.margin_mm + spec.module_height_mm;
            let w = W_PT - 2.0 * SIDE_PT;
            let h = w * height_mm / width_mm;
            out.barcode = Some((
                modules,
                RectPt {
                    x: SIDE_PT,
                    y: t,
                    w,
                    h,
                },
            ));
            t += h + 3.0 + SN_PT;
            if t <= H_PT - 2.0 {
                out.lines.push((data.imei.clone(), t, SN_PT, false));
            }
        }
    }
    // Sin logo: el contenido se centra en vertical en vez de quedar arriba.
    if out.logo.is_none() {
        let dy = ((H_PT - t.min(H_PT)) / 2.0 - TOP_PT / 2.0).max(0.0);
        for line in &mut out.lines {
            line.1 += dy;
        }
        if let Some((_, r)) = &mut out.barcode {
            r.y += dy;
        }
    }
    out
}

/// Barras del código en puntos (para el PDF vectorial).
pub fn barcode_bars_pt(data: &LabelData, logo: Option<&RgbaImage>) -> Vec<RectPt> {
    let Some((modules, area)) = layout(data, logo).barcode else {
        return Vec::new();
    };
    let spec = BarcodeSpec::default();
    let total_mm = 2.0 * spec.quiet_zone_mm + modules.len() as f32 * spec.module_width_mm;
    let pt_per_mm = area.w / total_mm;
    let module = spec.module_width_mm * pt_per_mm;
    let x0 = area.x + spec.quiet_zone_mm * pt_per_mm;
    let y = area.y + spec.margin_mm * pt_per_mm;
    let h = spec.module_height_mm * pt_per_mm;
    runs(&modules)
        .map(|(start, len)| RectPt {
            x: x0 + start as f32 * module,
            y,
            w: len as f32 * module,
            h,
        })
        .collect()
}

/// Rachas de barras: (módulo inicial, ancho en módulos).
fn runs(modules: &[bool]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        while i < modules.len() && !modules[i] {
            i += 1;
        }
        if i >= modules.len() {
            return None;
        }
        let start = i;
        while i < modules.len() && modules[i] {
            i += 1;
        }
        Some((start, i - start))
    })
}

/// Renderiza la etiqueta completa al DPI indicado.
///
/// Las barras se alinean a píxeles enteros (todas las barras de un mismo ancho
/// miden exactamente lo mismo), así se imprimen nítidas a cualquier resolución.
pub fn render_label(data: &LabelData, logo: Option<&RgbaImage>, dpi: f32) -> RgbImage {
    render_label_opts(data, logo, dpi, true)
}

/// Igual que [`render_label`] pero permite omitir las barras (el PDF las dibuja en vectorial).
pub fn render_label_opts(
    data: &LabelData,
    logo: Option<&RgbaImage>,
    dpi: f32,
    bars: bool,
) -> RgbImage {
    let k = dpi / 72.0;
    let width = (LABEL_WIDTH_IN * dpi).round() as u32;
    let height = (LABEL_HEIGHT_IN * dpi).round() as u32;
    let mut img = RgbImage::from_pixel(width, height, Rgb([255, 255, 255]));
    let lay = layout(data, logo);

    if let (Some(r), Some(logo)) = (lay.logo, logo) {
        let (tw, th) = (
            ((r.w * k).round() as u32).max(1),
            ((r.h * k).round() as u32).max(1),
        );
        let resized = if (tw, th) == logo.dimensions() {
            logo.clone()
        } else {
            imageops::resize(logo, tw, th, imageops::FilterType::Lanczos3)
        };
        paste_rgba(
            &mut img,
            &resized,
            (width as i64 - tw as i64) / 2,
            (r.y * k).round() as i64,
        );
    }

    for (text, baseline, size_pt, bold) in &lay.lines {
        let font: &FontRef<'static> = if *bold { &FONT_BOLD } else { &FONT_REGULAR };
        let size_px = size_pt * k;
        let tw = text_width(font, size_px, text);
        let ascent = font.as_scaled(px_scale(font, size_px)).ascent();
        let x = ((width as f32 - tw) / 2.0).round();
        draw_text(&mut img, font, size_px, x, baseline * k - ascent, text);
    }

    if bars {
        if let Some((modules, area)) = &lay.barcode {
            let spec = BarcodeSpec::default();
            let total_units =
                modules.len() as f32 + 2.0 * spec.quiet_zone_mm / spec.module_width_mm;
            // Ancho de módulo entero en píxeles (como hace una impresora térmica).
            let ideal = area.w * k / total_units;
            // Se redondea al entero más cercano mientras las barras quepan en el ancho útil
            // (la zona silenciosa sigue siendo de más de 10 módulos).
            let mut module_px = if ideal >= 2.0 { ideal.round() } else { ideal }.max(1.0);
            while module_px > 2.0 && modules.len() as f32 * module_px > area.w * k * 0.9 {
                module_px -= 1.0;
            }
            let bars_w = modules.len() as f32 * module_px;
            let x0 = ((width as f32 - bars_w) / 2.0).round();
            let pt_per_mm =
                area.w / (2.0 * spec.quiet_zone_mm + modules.len() as f32 * spec.module_width_mm);
            let y0 = ((area.y + spec.margin_mm * pt_per_mm) * k).round() as u32;
            let y1 = (((area.y + (spec.margin_mm + spec.module_height_mm) * pt_per_mm) * k).round()
                as u32)
                .min(height);
            for (start, len) in runs(modules) {
                let xa = (x0 + start as f32 * module_px).round() as u32;
                let xb = ((x0 + (start + len) as f32 * module_px).round() as u32).min(width);
                for y in y0..y1 {
                    for x in xa..xb {
                        img.put_pixel(x, y, Rgb([0, 0, 0]));
                    }
                }
            }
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
    fn codigo_ocupa_el_ancho_con_modulos_enteros() {
        let data = LabelData::from_inputs("iPhone 12 64GB", "352834619917681");
        for dpi in [203.0_f32, 300.0, 600.0] {
            let img = render_label(&data, None, dpi);
            // Fila en mitad de las barras: medir anchos de barras.
            let bars = barcode_bars_pt(&data, None);
            let y = ((bars[0].y + bars[0].h / 2.0) * dpi / 72.0) as u32;
            let row: Vec<bool> = (0..img.width())
                .map(|x| img.get_pixel(x, y).0[0] < 128)
                .collect();
            let mut widths = Vec::new();
            let mut i = 0;
            while i < row.len() {
                if row[i] {
                    let s = i;
                    while i < row.len() && row[i] {
                        i += 1;
                    }
                    widths.push(i - s);
                } else {
                    i += 1;
                }
            }
            let min = *widths.iter().min().unwrap();
            assert!(
                widths.iter().all(|w| w % min == 0),
                "dpi {dpi}: anchos {widths:?}"
            );
            // módulo >= 0.45 mm (v4.x imprimía ~0.5 mm)
            assert!(
                min as f32 / dpi * 25.4 >= 0.45,
                "dpi {dpi}: módulo de {min} px"
            );
            // el código ocupa más del 60% del ancho de la etiqueta
            let first = row.iter().position(|b| *b).unwrap();
            let last = row.iter().rposition(|b| *b).unwrap();
            assert!(
                (last - first) as f32 > img.width() as f32 * 0.6,
                "dpi {dpi}: {} px",
                last - first
            );
        }
    }

    #[test]
    fn logo_llena_su_recuadro_y_se_centra() {
        let logo = RgbaImage::from_pixel(200, 40, image::Rgba([255, 0, 0, 255]));
        let img = render_label(&LabelData::default(), Some(&logo), PREVIEW_DPI);
        // 200x40 -> 266.4pt de ancho (1110 px) x 53.3pt (222 px), desde y=60
        assert_eq!(img.get_pixel(600, 100).0, [255, 0, 0]);
        assert_eq!(img.get_pixel(50, 100).0, [255, 0, 0]);
        assert_eq!(img.get_pixel(20, 100).0, [255, 255, 255]);
        assert_eq!(img.get_pixel(600, 300).0, [255, 255, 255]);
    }
}
