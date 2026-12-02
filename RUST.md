# OmniTag Mobile 5 (Rust)

Reescritura completa de OmniTag Mobile en Rust. Mantiene el mismo flujo de
trabajo de la versión 4.x (Python) y es compatible con sus archivos:
`etiqueta_config.json` y los Excel de registro existentes se siguen usando tal cual.

## Qué hace (igual que 4.x)

- Detecta iPhone/iPad por USB (usbmuxd + lockdown) y Android por ADB.
- Obtiene marca, modelo comercial, IMEI, color y capacidad.
- Muestra la vista previa de la etiqueta 4x3" (logo, modelo, IMEI y código de barras Code 128).
- Guarda la etiqueta en PDF e imprime en silencio (SumatraPDF si está, o impresión directa de Windows).
- Registra cada equipo en Excel (IMEI, Marca, Modelo), con búsqueda, edición y borrado.
- Auto-imprimir al conectar y apagar el equipo al terminar.
- Se actualiza sola desde GitHub Releases.

## Mejoras

- **Un solo `OmniTagMobile.exe`** sin Python, sin `updater.exe` y con `adb` incluido. Arranca al instante.
- **Etiqueta igual a la que imprimía 4.x**, y ahora la vista previa, el PDF y la impresión salen del
  mismo diseño. El código de barras ocupa todo el ancho (módulos de ~0.5 mm), va en vectorial en el PDF
  y, al imprimir sin SumatraPDF, se dibuja a la resolución nativa de la impresora con barras en puntos
  enteros, así cualquier lector lo lee. Comprobar: `cargo run -p omnitag-core --example verify_barcode -- carpeta IMEI`.
- **Colores en el modelo**: ya no se rompen nombres como "Redmi" o "Motorola" al quitar colores.
- **Android sin autorizar**: ahora avisa "Permitir depuración por USB" (antes no se detectaba).
- **iPhone olvidado** (se restableció o se quitó la confianza): se vuelve a emparejar solo.
- **Excel más rápido y seguro**: caché en memoria, conserva columnas extra, el IMEI siempre como texto
  y si el archivo está abierto no se pierde nada.
- **Aviso de IMEI**: comprueba el dígito de control (Luhn) sin bloquear.
- **iPhone18,4** se muestra como "iPhone Air" (4.x decía "iPhone 17 Plus").
- Las opciones "Auto-Imprimir" y "Apagar al Terminar" se recuerdan entre sesiones.

## Requisitos en Windows

- Para iPhone: el servicio de Apple ("Dispositivos Apple" de la Microsoft Store o iTunes), igual que antes.
- Para Android: nada extra, `adb` va dentro del .exe.
- SumatraPDF es opcional.

## Estructura

```
crates/
  omnitag-core/     lógica: modelos, Excel, etiqueta, código de barras, PDF, config, actualizaciones
  omnitag-devices/  detección iOS (idevice) y Android (cliente ADB propio)
  omnitag-app/      interfaz egui, impresión y actualizador -> OmniTagMobile.exe
```

## Compilar

```
cargo test --workspace
cargo build --release -p omnitag-app      # target/release/OmniTagMobile(.exe)
```

Para incluir `adb` dentro del .exe, apunta `OMNITAG_ADB_DIR` a una carpeta `platform-tools`
antes de compilar. El workflow `.github/workflows/rust.yml` lo hace solo y publica el .exe en
cada tag `v*`.

La versión Python (`omnitag_mobile.py`) sigue en el repositorio hasta que la versión Rust se
valide con equipos reales.

## Actualización automática

Cada copia de OmniTag Mobile (también las 4.x en Python) consulta al abrir, y cada 15 minutos,
la última release publicada en GitHub. Si es más nueva, ofrece descargarla e instalarla.

Para publicar una versión nueva:

1. Sube el número en `Cargo.toml` (`[workspace.package] version`), por ejemplo `5.0.1`.
2. Crea y sube el tag: `git tag v5.0.1 && git push origin v5.0.1`.
3. El workflow compila `OmniTagMobile.exe` y lo publica en la release `v5.0.1`. Todas las
   instalaciones lo verán como actualización.

Un tag con guion (`v5.1.0-beta.1`) sale como pre-release: sirve para probar y no se ofrece
como actualización automática.
