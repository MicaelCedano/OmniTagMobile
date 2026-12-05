//! Cliente mínimo del servidor ADB (puerto 5037), sin dependencias externas.
//!
//! Sustituye a `adbutils`. Si el servidor no está corriendo se arranca con
//! `adb start-server` usando el adb.exe incluido o el del PATH.

use omnitag_core::android;
use omnitag_core::device::{DeviceInfo, Platform};
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

const SERVER: ([u8; 4], u16) = ([127, 0, 0, 1], 5037);
const IO_TIMEOUT: Duration = Duration::from_secs(10);

/// Estado de un dispositivo según `adb devices`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdbDevice {
    pub serial: String,
    pub state: String,
}

impl AdbDevice {
    pub fn is_ready(&self) -> bool {
        self.state == "device"
    }
    pub fn is_unauthorized(&self) -> bool {
        self.state == "unauthorized"
    }
}

static ADB_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Ruta de adb.exe a usar. La app la fija al arrancar (adb incluido en el .exe).
pub fn set_adb_path(path: Option<PathBuf>) {
    let _ = ADB_PATH.set(path);
}

fn adb_program() -> PathBuf {
    ADB_PATH
        .get()
        .cloned()
        .flatten()
        .unwrap_or_else(|| PathBuf::from(if cfg!(windows) { "adb.exe" } else { "adb" }))
}

fn connect() -> io::Result<TcpStream> {
    let addr = SocketAddr::from(SERVER);
    let s = TcpStream::connect_timeout(&addr, Duration::from_millis(500))?;
    s.set_read_timeout(Some(IO_TIMEOUT))?;
    s.set_write_timeout(Some(IO_TIMEOUT))?;
    Ok(s)
}

/// Arranca el servidor ADB en segundo plano (sin ventana de consola).
pub fn start_server() -> io::Result<()> {
    let mut cmd = Command::new(adb_program());
    cmd.arg("start-server");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.status().map(|_| ())
}

fn send(stream: &mut TcpStream, payload: &str) -> io::Result<()> {
    stream.write_all(format!("{:04x}{payload}", payload.len()).as_bytes())
}

fn read_status(stream: &mut TcpStream) -> io::Result<()> {
    let mut status = [0u8; 4];
    stream.read_exact(&mut status)?;
    match &status {
        b"OKAY" => Ok(()),
        b"FAIL" => {
            let msg = read_len_prefixed(stream).unwrap_or_default();
            Err(io::Error::other(format!("adb: {msg}")))
        }
        other => Err(io::Error::other(format!(
            "adb: respuesta inesperada {other:?}"
        ))),
    }
}

fn read_len_prefixed(stream: &mut TcpStream) -> io::Result<String> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len)?;
    let len = usize::from_str_radix(std::str::from_utf8(&len).unwrap_or("0"), 16)
        .map_err(io::Error::other)?;
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Analiza la salida de `host:devices`.
pub fn parse_devices(text: &str) -> Vec<AdbDevice> {
    text.lines()
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            Some(AdbDevice {
                serial: parts.next()?.to_string(),
                state: parts.next()?.to_string(),
            })
        })
        .collect()
}

/// Lista dispositivos (arranca el servidor si hace falta).
pub fn devices() -> io::Result<Vec<AdbDevice>> {
    let mut stream = match connect() {
        Ok(s) => s,
        Err(_) => {
            start_server()?;
            connect()?
        }
    };
    send(&mut stream, "host:devices")?;
    read_status(&mut stream)?;
    Ok(parse_devices(&read_len_prefixed(&mut stream)?))
}

/// Ejecuta `adb -s SERIAL shell CMD` y devuelve la salida.
pub fn shell(serial: &str, command: &str) -> io::Result<String> {
    let mut stream = connect()?;
    send(&mut stream, &format!("host:transport:{serial}"))?;
    read_status(&mut stream)?;
    send(&mut stream, &format!("shell:{command}"))?;
    read_status(&mut stream)?;
    let mut out = Vec::new();
    stream.read_to_end(&mut out)?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn shell_opt(serial: &str, command: &str) -> Option<String> {
    shell(serial, command).ok()
}

fn getprop(serial: &str, prop: &str) -> Option<String> {
    shell_opt(serial, &format!("getprop {prop}"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Lee la información completa de un Android listo.
pub fn read_device(serial: &str) -> io::Result<DeviceInfo> {
    let brand = android::capitalize(&getprop(serial, "ro.product.brand").unwrap_or_default());
    let model_code = getprop(serial, "ro.product.model").unwrap_or_default();
    let product_name = android::resolve_android_name(&brand, &model_code, |p| getprop(serial, p));
    let serial_number = getprop(serial, "ro.serialno").unwrap_or_else(|| serial.to_string());
    let imei =
        android::find_imei(|cmd| shell_opt(serial, cmd)).unwrap_or_else(|| serial_number.clone());
    let capacity = shell_opt(serial, "df -h /data")
        .and_then(|out| android::capacity_from_df(&out))
        .unwrap_or_default();

    Ok(DeviceInfo {
        udid: serial.to_string(),
        platform: Platform::Android,
        brand,
        product_name,
        serial_number,
        imei,
        capacity,
        color: String::new(),
    })
}

/// Apaga el Android (`reboot -p`).
pub fn shutdown(serial: &str) -> io::Result<()> {
    shell(serial, "reboot -p").map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analiza_lista_de_dispositivos() {
        let devs = parse_devices("R58M123ABC\tdevice\nemulator-5554\tunauthorized\n\n");
        assert_eq!(devs.len(), 2);
        assert!(devs[0].is_ready());
        assert!(devs[1].is_unauthorized());
    }
}
