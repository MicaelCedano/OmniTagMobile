//! Escritor PDF mínimo: una página de 4x3" con la etiqueta como imagen.

use flate2::{write::ZlibEncoder, Compression};
use image::RgbImage;
use std::io::Write;

/// Genera un PDF de una página con la imagen ocupando toda la página.
pub fn image_to_pdf(img: &RgbImage, width_in: f32, height_in: f32) -> Vec<u8> {
    let (w_pt, h_pt) = (width_in * 72.0, height_in * 72.0);

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    enc.write_all(img.as_raw()).expect("compresión en memoria");
    let image_data = enc.finish().expect("compresión en memoria");

    let content = format!("q\n{w_pt:.2} 0 0 {h_pt:.2} 0 0 cm\n/Im0 Do\nQ\n");

    let mut out: Vec<u8> = Vec::new();
    let mut offsets = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");

    let mut obj = |out: &mut Vec<u8>, body: &[u8]| {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", offsets.len()).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };

    obj(&mut out, b"<< /Type /Catalog /Pages 2 0 R >>");
    obj(&mut out, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    obj(
        &mut out,
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w_pt:.2} {h_pt:.2}] \
             /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
        )
        .as_bytes(),
    );
    let mut image_obj = format!(
        "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB \
         /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
        img.width(),
        img.height(),
        image_data.len()
    )
    .into_bytes();
    image_obj.extend_from_slice(&image_data);
    image_obj.extend_from_slice(b"\nendstream");
    obj(&mut out, &image_obj);
    let mut content_obj = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
    content_obj.extend_from_slice(content.as_bytes());
    content_obj.extend_from_slice(b"endstream");
    obj(&mut out, &content_obj);

    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for off in &offsets {
        out.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pdf_bien_formado() {
        let img = RgbImage::from_pixel(40, 30, image::Rgb([255, 255, 255]));
        let pdf = image_to_pdf(&img, 4.0, 3.0);
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.starts_with("%PDF-1.4"));
        assert!(text.contains("/MediaBox [0 0 288.00 216.00]"));
        assert!(text.trim_end().ends_with("%%EOF"));
        // startxref apunta a la tabla xref
        let sx: usize = text
            .rsplit("startxref\n")
            .next()
            .unwrap()
            .lines()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        assert!(pdf[sx..].starts_with(b"xref"));
    }
}
