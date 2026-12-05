//! Núcleo de OmniTag Mobile (Rust): todo lo que no depende de la interfaz ni del hardware.

pub mod android;
pub mod apple;
mod apple_catalog;
pub mod barcode;
pub mod config;
pub mod device;
pub mod excel;
pub mod label;
pub mod naming;
pub mod pdf;
pub mod update;

/// Versión de la aplicación (se muestra en la interfaz y se compara con GitHub).
pub const APP_VERSION: &str = concat!("v", env!("CARGO_PKG_VERSION"));
