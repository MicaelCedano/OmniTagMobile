//! Genera una etiqueta de ejemplo: `cargo run -p omnitag-core --example render_label -- salida.png [logo.png]`
use omnitag_core::label::{load_logo, render_label, LabelData, PREVIEW_DPI};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let out = args.get(1).map(String::as_str).unwrap_or("etiqueta.png");
    let logo = args.get(2).and_then(|p| load_logo(Path::new(p)));
    let data = LabelData::from_inputs(
        "iPhone 15 Pro Max Natural Titanium 256GB",
        "356789012345678",
    );
    render_label(&data, logo.as_ref(), PREVIEW_DPI)
        .save(out)
        .expect("guardar PNG");
    println!("{out}");
}
