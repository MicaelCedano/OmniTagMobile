//! Paleta y estilo (mismo tema oscuro "slate + índigo" de v4.x).

use eframe::egui::{self, Color32, CornerRadius, Stroke};

pub const BG_DARK: Color32 = Color32::from_rgb(0x0F, 0x17, 0x2A);
pub const CARD_BG: Color32 = Color32::from_rgb(0x1E, 0x29, 0x3B);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0x33, 0x41, 0x55);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xF8, 0xFA, 0xFC);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x94, 0xA3, 0xB8);
pub const ACCENT: Color32 = Color32::from_rgb(0x63, 0x66, 0xF1);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x4F, 0x46, 0xE5);
pub const SUCCESS: Color32 = Color32::from_rgb(0x10, 0xB9, 0x81);
pub const SECONDARY: Color32 = Color32::from_rgb(0x33, 0x41, 0x55);
pub const SECONDARY_HOVER: Color32 = Color32::from_rgb(0x47, 0x55, 0x69);
pub const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
pub const DANGER_TEXT: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
pub const WARNING: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const INFO: Color32 = Color32::from_rgb(0x02, 0x84, 0xC7);
pub const BLUE: Color32 = Color32::from_rgb(0x3B, 0x82, 0xF6);
pub const CYAN: Color32 = Color32::from_rgb(0x06, 0xB6, 0xD4);
pub const PREVIEW_BG: Color32 = Color32::from_rgb(0x11, 0x18, 0x27);
pub const PREVIEW_BORDER: Color32 = Color32::from_rgb(0x1F, 0x29, 0x37);
pub const BADGE_OK_BG: Color32 = Color32::from_rgb(0x06, 0x5F, 0x46);
pub const BADGE_OK_BORDER: Color32 = Color32::from_rgb(0x04, 0x78, 0x57);
pub const BADGE_OK_FG: Color32 = Color32::from_rgb(0xA7, 0xF3, 0xD0);
pub const BADGE_WARN_BG: Color32 = Color32::from_rgb(0x78, 0x35, 0x0F);
pub const BADGE_WARN_BORDER: Color32 = Color32::from_rgb(0xB4, 0x53, 0x09);
pub const BADGE_WARN_FG: Color32 = Color32::from_rgb(0xFD, 0xE6, 0x8A);
pub const BADGE_OFF_FG: Color32 = Color32::from_rgb(0xCB, 0xD5, 0xE1);
const ROW_ODD: Color32 = Color32::from_rgb(0x16, 0x1E, 0x2E);

/// Tarjeta principal (fondo slate, borde y esquinas de 16 px).
pub fn card() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD_BG)
        .stroke(Stroke::new(1.0, CARD_BORDER))
        .corner_radius(16)
        .inner_margin(egui::Margin::same(18))
}

/// Recuadro interior (impresora, logo, tabla).
pub fn inner_card() -> egui::Frame {
    egui::Frame::new()
        .fill(BG_DARK)
        .stroke(Stroke::new(1.0, CARD_BORDER))
        .corner_radius(10)
        .inner_margin(egui::Margin::symmetric(12, 8))
}

/// Fuentes: Segoe UI (como v4.x) y Segoe UI Symbol/Emoji para íconos, si existen.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let dirs = [
        std::env::var("WINDIR")
            .map(|w| format!("{w}\\Fonts"))
            .unwrap_or_else(|_| r"C:\Windows\Fonts".into()),
        "/usr/share/fonts/truetype/dejavu".into(),
    ];
    let load = |file: &str| {
        dirs.iter()
            .map(|d| std::path::Path::new(d).join(file))
            .find_map(|p| std::fs::read(p).ok())
    };
    let mut primary = Vec::new();
    let mut fallback = Vec::new();
    for (name, file, is_primary) in [
        ("segoeui", "segoeui.ttf", true),
        ("seguisym", "seguisym.ttf", false),
        ("seguiemj", "seguiemj.ttf", false),
        ("dejavu", "DejaVuSans.ttf", false),
    ] {
        if let Some(bytes) = load(file) {
            fonts.font_data.insert(
                name.into(),
                std::sync::Arc::new(egui::FontData::from_owned(bytes)),
            );
            if is_primary {
                primary.push(name.to_string())
            } else {
                fallback.push(name.to_string())
            }
        }
    }
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        let list = fonts.families.entry(family.clone()).or_default();
        if family == egui::FontFamily::Proportional {
            for (i, n) in primary.iter().enumerate() {
                list.insert(i, n.clone());
            }
        }
        list.extend(fallback.iter().cloned());
    }
    ctx.set_fonts(fonts);
}

pub fn apply_theme(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(egui::Theme::Dark);
    ctx.style_mut_of(egui::Theme::Dark, |style| {
        let v = &mut style.visuals;
        v.panel_fill = BG_DARK;
        v.window_fill = CARD_BG;
        v.window_stroke = Stroke::new(1.0, CARD_BORDER);
        v.window_corner_radius = CornerRadius::same(14);
        v.extreme_bg_color = BG_DARK;
        v.faint_bg_color = ROW_ODD;
        v.override_text_color = Some(TEXT_PRIMARY);
        v.selection.bg_fill = ACCENT_HOVER;
        v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
        v.hyperlink_color = ACCENT;
        for w in [
            &mut v.widgets.noninteractive,
            &mut v.widgets.inactive,
            &mut v.widgets.hovered,
            &mut v.widgets.active,
            &mut v.widgets.open,
        ] {
            w.corner_radius = CornerRadius::same(8);
        }
        v.widgets.inactive.bg_fill = SECONDARY;
        v.widgets.inactive.weak_bg_fill = SECONDARY;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, CARD_BORDER);
        v.widgets.hovered.bg_fill = SECONDARY_HOVER;
        v.widgets.hovered.weak_bg_fill = SECONDARY_HOVER;
        v.widgets.active.bg_fill = ACCENT_HOVER;
        v.widgets.active.weak_bg_fill = ACCENT_HOVER;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, CARD_BORDER);
        style.spacing.button_padding = egui::vec2(10.0, 6.0);
        style.spacing.interact_size.y = 28.0;
    });
}
