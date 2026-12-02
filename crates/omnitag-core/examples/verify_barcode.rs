//! Genera etiquetas a varios DPI y el PDF para comprobar el código con un lector:
//! `cargo run -p omnitag-core --example verify_barcode -- carpeta IMEI [logo.png]`
use omnitag_core::label::{self, LabelData};
use omnitag_core::pdf;
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| ".".into()));
    let imei = args.next().unwrap_or_else(|| "352834619917681".into());
    let logo = args.next().and_then(|p| label::load_logo(p.as_ref()));
    let data = LabelData::from_inputs("IPHONE 12 64GB", &imei);
    for dpi in [203.0_f32, 300.0, 600.0] {
        label::render_label(&data, logo.as_ref(), dpi)
            .save(dir.join(format!("etiqueta_{dpi}.png")))
            .unwrap();
    }
    let img = label::render_label_opts(&data, logo.as_ref(), label::PRINT_DPI, false);
    let bars = label::barcode_bars_pt(&data, logo.as_ref());
    let bytes = pdf::image_to_pdf_with_bars(&img, 4.0, 3.0, &bars);
    std::fs::write(dir.join("etiqueta.pdf"), bytes).unwrap();
}
