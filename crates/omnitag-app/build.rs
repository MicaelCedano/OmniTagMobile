//! - Incrusta el ícono y los metadatos en el .exe de Windows.
//! - Si `OMNITAG_ADB_DIR` apunta a una carpeta con adb.exe, AdbWinApi.dll y
//!   AdbWinUsbApi.dll, los incrusta en el ejecutable (un solo archivo).

use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-env-changed=OMNITAG_ADB_DIR");
    println!("cargo:rerun-if-changed=../../app_icon.ico");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let mut code = String::from("pub static ADB_FILES: &[(&str, &[u8])] = &[\n");
    if let Ok(dir) = std::env::var("OMNITAG_ADB_DIR") {
        for name in ["adb.exe", "AdbWinApi.dll", "AdbWinUsbApi.dll", "adb"] {
            let p = Path::new(&dir).join(name);
            if p.is_file() {
                let abs = p.canonicalize().unwrap();
                println!("cargo:rerun-if-changed={}", abs.display());
                code.push_str(&format!(
                    "    ({name:?}, include_bytes!({:?})),\n",
                    abs.display().to_string()
                ));
            }
        }
    }
    code.push_str("];\n");
    std::fs::write(out.join("adb_files.rs"), code).unwrap();

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        #[cfg(windows)]
        {
            let mut res = winresource::WindowsResource::new();
            res.set_icon("../../app_icon.ico");
            res.set("ProductName", "OmniTag Mobile");
            res.set("FileDescription", "OmniTag Mobile");
            res.set("CompanyName", "Micael Cedano");
            let _ = res.compile();
        }
    }
}
