//! OmniTag Mobile (versión Rust).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod paths;
mod printing;
mod theme;
mod updater;
mod widgets;

use eframe::egui;

fn main() -> eframe::Result {
    // Limpieza de restos de una actualización anterior.
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(exe.with_extension("exe.new"));
    }

    let icon = image::load_from_memory(paths::DEFAULT_LOGO_PNG)
        .ok()
        .map(|i| {
            let i = i
                .resize(256, 256, image::imageops::FilterType::Lanczos3)
                .to_rgba8();
            egui::IconData {
                width: i.width(),
                height: i.height(),
                rgba: i.into_raw(),
            }
        });

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(format!(
            "OmniTag Mobile {} - Detección Multimarca & Etiquetas",
            omnitag_core::APP_VERSION
        ))
        .with_inner_size([1300.0, 740.0])
        .with_min_inner_size([1200.0, 640.0]);
    if let Some(icon) = icon {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "OmniTag Mobile",
        options,
        Box::new(|cc| Ok(Box::new(app::OmniTagApp::new(cc)))),
    )
}
