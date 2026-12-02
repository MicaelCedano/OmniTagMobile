//! Botones e interruptores con el estilo de la app.

use crate::theme::*;
use eframe::egui::{self, Color32, RichText, Vec2};

pub fn small_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).color(TEXT_PRIMARY))
            .fill(SECONDARY)
            .min_size(Vec2::new(52.0, 30.0)),
    )
}

fn filled(ui: &mut egui::Ui, text: &str, color: Color32, height: f32, size: f32) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .size(size)
                .strong()
                .color(Color32::WHITE),
        )
        .fill(color)
        .corner_radius(10)
        .min_size(Vec2::new(ui.available_width(), height)),
    )
}

pub fn big_button(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    filled(ui, text, color, 40.0, 14.0)
}

pub fn mid_button(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    filled(ui, text, color, 32.0, 12.5)
}

/// Interruptor tipo "switch" (como CTkSwitch).
pub fn toggle(ui: &mut egui::Ui, on: &mut bool, on_color: Color32) -> egui::Response {
    let size = Vec2::new(38.0, 20.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let bg = if *on { on_color } else { SECONDARY_HOVER };
        let radius = rect.height() / 2.0;
        ui.painter().rect_filled(rect, radius, bg);
        let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
        ui.painter()
            .circle_filled(egui::pos2(x, rect.center().y), radius - 3.0, Color32::WHITE);
    }
    resp
}

pub fn toggle_row(
    ui: &mut egui::Ui,
    on: &mut bool,
    text: &str,
    on_color: Color32,
    text_color: Color32,
) -> egui::Response {
    ui.horizontal(|ui| {
        let r = toggle(ui, on, on_color);
        let l = ui.add(
            egui::Label::new(RichText::new(text).size(11.5).strong().color(text_color))
                .sense(egui::Sense::click()),
        );
        if l.clicked() {
            *on = !*on;
            let mut r = r;
            r.mark_changed();
            return r;
        }
        r
    })
    .inner
}
