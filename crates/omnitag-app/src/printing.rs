//! Impresoras e impresión silenciosa.
//!
//! Orden en Windows (igual que v4.x): SumatraPDF si está configurado, si no
//! impresión GDI nativa directa (sin diálogos), y como último recurso el verbo
//! "printto" del shell. En macOS/Linux se usa `lpr`/`lp`.

use image::RgbImage;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const DEFAULT_PRINTER: &str = "Impresora Predeterminada";

pub fn list_printers() -> Vec<String> {
    let mut list = platform::list_printers();
    if list.is_empty() {
        list.push(DEFAULT_PRINTER.to_string());
    }
    list
}

pub fn default_printer() -> String {
    platform::default_printer().unwrap_or_else(|| DEFAULT_PRINTER.to_string())
}

fn named(printer: &str) -> Option<&str> {
    let p = printer.trim();
    (!p.is_empty() && p != DEFAULT_PRINTER).then_some(p)
}

/// Busca SumatraPDF en las rutas habituales de Windows y en el PATH.
pub fn detect_sumatra() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let exe_dir = crate::paths::app_dir();
    let candidates = [
        exe_dir.join("SumatraPDF.exe"),
        Path::new(&env("LOCALAPPDATA"))
            .join("SumatraPDF")
            .join("SumatraPDF.exe"),
        Path::new(&env("ProgramFiles"))
            .join("SumatraPDF")
            .join("SumatraPDF.exe"),
        Path::new(&env("ProgramFiles(x86)"))
            .join("SumatraPDF")
            .join("SumatraPDF.exe"),
        Path::new(&env("APPDATA"))
            .join("SumatraPDF")
            .join("SumatraPDF.exe"),
        Path::new(&env("USERPROFILE"))
            .join("Downloads")
            .join("SumatraPDF.exe"),
        Path::new(&env("USERPROFILE"))
            .join("Desktop")
            .join("SumatraPDF.exe"),
        PathBuf::from(r"C:\SumatraPDF\SumatraPDF.exe"),
    ];
    if let Some(p) = candidates.into_iter().find(|p| p.is_file()) {
        return Some(p);
    }
    std::env::var_os("PATH").and_then(|paths| {
        std::env::split_paths(&paths)
            .map(|d| d.join("SumatraPDF.exe"))
            .find(|p| p.is_file())
    })
}

/// Imprime la etiqueta. `pdf` es el PDF ya generado; `render` dibuja la etiqueta
/// al DPI que se le pida (la impresión GDI la dibuja a la resolución nativa de la
/// impresora para que cada barra caiga en puntos enteros).
pub fn print_label(
    pdf: &Path,
    render: &dyn Fn(f32) -> RgbImage,
    printer: &str,
    sumatra: Option<&Path>,
) -> Result<(), String> {
    #[cfg(windows)]
    {
        if let Some(sumatra) = sumatra.filter(|p| p.is_file()) {
            let mut cmd = Command::new(sumatra);
            match named(printer) {
                Some(p) => cmd.args(["-print-to", p]),
                None => cmd.arg("-print-to-default"),
            };
            cmd.arg("-silent").arg(pdf);
            return cmd
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("SumatraPDF: {e}"));
        }
        match platform::print_image_gdi(render, named(printer)) {
            Ok(()) => Ok(()),
            Err(gdi_err) => {
                platform::shell_print(pdf, named(printer)).map_err(|e| format!("{gdi_err}; {e}"))
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (render, sumatra);
        let mut cmd = Command::new(if cfg!(target_os = "macos") {
            "lpr"
        } else {
            "lp"
        });
        if let Some(p) = named(printer) {
            cmd.args([
                if cfg!(target_os = "macos") {
                    "-P"
                } else {
                    "-d"
                },
                p,
            ]);
        }
        let status = cmd.arg(pdf).status().map_err(|e| e.to_string())?;
        status
            .success()
            .then_some(())
            .ok_or_else(|| format!("La impresión terminó con {status}"))
    }
}

#[cfg(not(windows))]
mod platform {
    use std::process::Command;

    pub fn list_printers() -> Vec<String> {
        Command::new("lpstat")
            .arg("-a")
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter_map(|l| l.split_whitespace().next().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn default_printer() -> Option<String> {
        let o = Command::new("lpstat").arg("-d").output().ok()?;
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        text.split(':')
            .nth(1)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

#[cfg(windows)]
mod platform {
    use image::RgbImage;
    use std::path::Path;
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Graphics::Gdi::{
        CreateDCW, DeleteDC, GetDeviceCaps, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS, LOGPIXELSX, LOGPIXELSY, PHYSICALOFFSETX, PHYSICALOFFSETY, SRCCOPY,
    };
    use windows::Win32::Graphics::Printing::{
        EnumPrintersW, GetDefaultPrinterW, PRINTER_ENUM_CONNECTIONS, PRINTER_ENUM_LOCAL,
        PRINTER_INFO_4W,
    };
    use windows::Win32::Storage::Xps::{EndDoc, EndPage, StartDocW, StartPage, DOCINFOW};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn list_printers() -> Vec<String> {
        unsafe {
            let flags = PRINTER_ENUM_LOCAL | PRINTER_ENUM_CONNECTIONS;
            let mut needed = 0u32;
            let mut count = 0u32;
            let _ = EnumPrintersW(flags, PCWSTR::null(), 4, None, &mut needed, &mut count);
            if needed == 0 {
                return Vec::new();
            }
            let mut buf = vec![0u8; needed as usize];
            if EnumPrintersW(
                flags,
                PCWSTR::null(),
                4,
                Some(&mut buf),
                &mut needed,
                &mut count,
            )
            .is_err()
            {
                return Vec::new();
            }
            let infos =
                std::slice::from_raw_parts(buf.as_ptr() as *const PRINTER_INFO_4W, count as usize);
            infos
                .iter()
                .filter_map(|i| i.pPrinterName.to_string().ok())
                .collect()
        }
    }

    pub fn default_printer() -> Option<String> {
        unsafe {
            let mut len = 0u32;
            let _ = GetDefaultPrinterW(None, &mut len);
            if len == 0 {
                return None;
            }
            let mut buf = vec![0u16; len as usize];
            if !GetDefaultPrinterW(Some(PWSTR(buf.as_mut_ptr())), &mut len).as_bool() {
                return None;
            }
            String::from_utf16(&buf[..(len as usize).saturating_sub(1)]).ok()
        }
    }

    /// Impresión GDI directa: la etiqueta se dibuja a la resolución nativa de la
    /// impresora y se envía 1:1 (sin reescalar) colocada sobre la hoja de 4x3".
    pub fn print_image_gdi(
        render: &dyn Fn(f32) -> RgbImage,
        printer: Option<&str>,
    ) -> Result<(), String> {
        let printer = match printer {
            Some(p) => p.to_string(),
            None => default_printer().ok_or("No hay impresora predeterminada")?,
        };
        unsafe {
            let name = wide(&printer);
            let hdc = CreateDCW(PCWSTR::null(), PCWSTR(name.as_ptr()), PCWSTR::null(), None);
            if hdc.is_invalid() {
                return Err(format!("No se pudo abrir la impresora \"{printer}\""));
            }
            let dpi_x = GetDeviceCaps(Some(hdc), LOGPIXELSX).clamp(72, 2400);
            let dpi_y = GetDeviceCaps(Some(hdc), LOGPIXELSY).clamp(72, 2400);
            let off_x = GetDeviceCaps(Some(hdc), PHYSICALOFFSETX);
            let off_y = GetDeviceCaps(Some(hdc), PHYSICALOFFSETY);
            let img = render(dpi_x as f32);
            let (w, h) = img.dimensions();
            // Destino en puntos de la impresora (la altura se ajusta si el DPI vertical difiere).
            let dest_w = w as i32;
            let dest_h = (h as f32 * dpi_y as f32 / dpi_x as f32).round() as i32;
            // DIB de 24 bits: BGR y filas alineadas a 4 bytes.
            let stride = ((w * 3 + 3) & !3) as usize;
            let mut bits = vec![255u8; stride * h as usize];
            for (x, y, p) in img.enumerate_pixels() {
                let o = y as usize * stride + x as usize * 3;
                bits[o] = p.0[2];
                bits[o + 1] = p.0[1];
                bits[o + 2] = p.0[0];
            }
            let doc_name = wide("OmniTag Label");
            let doc = DOCINFOW {
                cbSize: std::mem::size_of::<DOCINFOW>() as i32,
                lpszDocName: PCWSTR(doc_name.as_ptr()),
                ..Default::default()
            };
            let result = (|| {
                if StartDocW(hdc, &doc) <= 0 {
                    return Err("StartDoc falló".to_string());
                }
                if StartPage(hdc) <= 0 {
                    let _ = EndDoc(hdc);
                    return Err("StartPage falló".to_string());
                }
                let bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w as i32,
                        biHeight: -(h as i32), // de arriba hacia abajo
                        biPlanes: 1,
                        biBitCount: 24,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let lines = StretchDIBits(
                    hdc,
                    -off_x,
                    -off_y,
                    dest_w,
                    dest_h,
                    0,
                    0,
                    w as i32,
                    h as i32,
                    Some(bits.as_ptr() as *const _),
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
                let _ = EndPage(hdc);
                let _ = EndDoc(hdc);
                if lines == 0 {
                    Err("StretchDIBits falló".to_string())
                } else {
                    Ok(())
                }
            })();
            let _ = DeleteDC(hdc);
            result
        }
    }

    /// Último recurso: verbo "printto"/"print" del shell de Windows.
    pub fn shell_print(pdf: &Path, printer: Option<&str>) -> Result<(), String> {
        let file = wide(&pdf.display().to_string());
        let (verb, params) = match printer {
            Some(p) => (wide("printto"), Some(wide(&format!("\"{p}\"")))),
            None => (wide("print"), None),
        };
        let dir = wide(".");
        let r = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb.as_ptr()),
                PCWSTR(file.as_ptr()),
                params
                    .as_ref()
                    .map(|p| PCWSTR(p.as_ptr()))
                    .unwrap_or(PCWSTR::null()),
                PCWSTR(dir.as_ptr()),
                SW_HIDE,
            )
        };
        if r.0 as isize > 32 {
            Ok(())
        } else {
            Err("No hay aplicación asociada para imprimir PDF".into())
        }
    }
}
