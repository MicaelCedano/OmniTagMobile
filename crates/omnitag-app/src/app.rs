//! Ventana principal: controles, vista previa de etiqueta e historial Excel.

use crate::printing;
use crate::theme::*;
use crate::updater::{self, UpdateMsg};
use crate::{paths, widgets};
use eframe::egui::{self, Align, Color32, Layout, RichText, Vec2};
use egui_extras::{Column, TableBuilder};
use image::RgbaImage;
use omnitag_core::config::Config;
use omnitag_core::device::{DeviceEvent, DeviceInfo, Platform};
use omnitag_core::excel::{filter_records, ExcelError, ExcelStore, Record};
use omnitag_core::label::{self, LabelData, PREVIEW_DPI, PRINT_DPI};
use omnitag_core::update::UpdateInfo;
use omnitag_core::{pdf, APP_VERSION};
use omnitag_devices::DeviceMonitor;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

const PREVIEW_DEBOUNCE: Duration = Duration::from_millis(300);
const EXCEL_DEBOUNCE: Duration = Duration::from_millis(1500);
const UPDATE_INTERVAL: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, PartialEq)]
enum Status {
    Disconnected,
    Connected(String),
    Trust,
}

enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(UpdateInfo),
    Downloading(f32),
    Ready(PathBuf),
}

enum Dialog {
    Info { title: String, text: String },
    Error { title: String, text: String },
    EditModel { imei: String, text: String },
    ConfirmDelete { imei: String },
    Update(UpdateInfo),
}

pub struct OmniTagApp {
    cfg: Config,
    cfg_path: PathBuf,

    excel: Option<ExcelStore>,
    records: Vec<Record>,
    search: String,
    selected_imei: Option<String>,

    model: String,
    imei: String,
    logo_path: String,
    printer: String,
    printers: Vec<String>,
    auto_print: bool,
    auto_shutdown: bool,
    no_logo: bool,
    sumatra: Option<PathBuf>,

    dev_rx: Receiver<DeviceEvent>,
    _monitor: DeviceMonitor,
    status: Status,
    trust_alert: Option<Platform>,
    current_device: Option<DeviceInfo>,
    manual_models: HashMap<String, String>,

    logo_cache: Option<(String, Option<RgbaImage>)>,
    preview: Option<egui::TextureHandle>,
    preview_due: Option<Instant>,
    excel_due: Option<Instant>,
    print_due: Option<Instant>,
    shutdown_due: Option<Instant>,

    upd_tx: Sender<UpdateMsg>,
    upd_rx: Receiver<UpdateMsg>,
    update: UpdateState,
    next_update_check: Instant,

    dialog: Option<Dialog>,
    toast: Option<(String, Instant)>,
    log: Vec<String>,
}

impl OmniTagApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        apply_theme(&cc.egui_ctx);
        omnitag_devices::adb::set_adb_path(paths::prepare_adb());

        let cfg_path = paths::config_path();
        let cfg = Config::load(&cfg_path);

        let (dev_tx, dev_rx) = channel();
        let ctx = cc.egui_ctx.clone();
        // Modo de prueba sin hardware: OMNITAG_SIMULAR=1 simula un iPhone conectado.
        if std::env::var_os("OMNITAG_SIMULAR").is_some() {
            let _ = dev_tx.send(DeviceEvent::Connected(DeviceInfo {
                udid: "SIMULADO-0001".into(),
                platform: Platform::Ios,
                brand: "Apple".into(),
                product_name: "iPhone 15 Pro Max".into(),
                serial_number: "F2LXK0ABCD12".into(),
                imei: "356789012345672".into(),
                capacity: "256GB".into(),
                color: "Natural Titanium".into(),
            }));
        }
        let monitor = DeviceMonitor::spawn(dev_tx, move || ctx.request_repaint());
        let (upd_tx, upd_rx) = channel();

        let printers = printing::list_printers();
        let printer = cfg
            .selected_printer
            .clone()
            .filter(|p| printers.contains(p))
            .unwrap_or_else(printing::default_printer);
        let sumatra = cfg.existing_sumatra().or_else(printing::detect_sumatra);
        let logo_path = cfg
            .existing_logo()
            .map(|p| p.display().to_string())
            .unwrap_or_default();

        let mut app = OmniTagApp {
            auto_print: cfg.auto_print.unwrap_or(false),
            auto_shutdown: cfg.auto_shutdown.unwrap_or(false),
            no_logo: cfg.no_logo.unwrap_or(false),
            cfg,
            cfg_path,
            excel: None,
            records: Vec::new(),
            search: String::new(),
            selected_imei: None,
            model: String::new(),
            imei: String::new(),
            logo_path,
            printer,
            printers,
            sumatra,
            dev_rx,
            _monitor: monitor,
            status: Status::Disconnected,
            trust_alert: None,
            current_device: None,
            manual_models: HashMap::new(),
            logo_cache: None,
            preview: None,
            preview_due: Some(Instant::now()),
            excel_due: None,
            print_due: None,
            shutdown_due: None,
            upd_tx,
            upd_rx,
            update: UpdateState::Idle,
            next_update_check: Instant::now() + Duration::from_millis(1500),
            dialog: None,
            toast: None,
            log: Vec::new(),
        };
        let excel_path = app
            .cfg
            .existing_excel()
            .unwrap_or_else(paths::default_excel_path);
        app.open_excel(&excel_path, false);
        if app.sumatra.is_some() && app.cfg.sumatra_pdf_path.is_none() {
            app.cfg.sumatra_pdf_path = app.sumatra.as_ref().map(|p| p.display().to_string());
            app.save_config();
        }
        app
    }

    // ---------- utilidades ----------

    fn save_config(&mut self) {
        if let Err(e) = self.cfg.save(&self.cfg_path) {
            self.push_log(format!("No se pudo guardar la configuración: {e}"));
        }
    }

    fn push_log(&mut self, msg: impl Into<String>) {
        self.log.push(msg.into());
        if self.log.len() > 50 {
            self.log.remove(0);
        }
    }

    fn info(&mut self, title: &str, text: impl Into<String>) {
        self.dialog = Some(Dialog::Info {
            title: title.into(),
            text: text.into(),
        });
    }

    fn error(&mut self, title: &str, text: impl Into<String>) {
        self.dialog = Some(Dialog::Error {
            title: title.into(),
            text: text.into(),
        });
    }

    fn toast(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), Instant::now()));
    }

    fn logo(&mut self) -> Option<RgbaImage> {
        if self.no_logo {
            return None;
        }
        let path = self.logo_path.trim().to_string();
        if self
            .logo_cache
            .as_ref()
            .map(|(p, _)| p != &path)
            .unwrap_or(true)
        {
            let img = if path.is_empty() {
                image::load_from_memory(paths::DEFAULT_LOGO_PNG)
                    .ok()
                    .map(|i| i.to_rgba8())
            } else {
                label::load_logo(Path::new(&path))
            };
            self.logo_cache = Some((path, img));
        }
        self.logo_cache.as_ref().and_then(|(_, i)| i.clone())
    }

    fn label_data(&self) -> LabelData {
        LabelData::from_inputs(&self.model, &self.imei)
    }

    // ---------- Excel ----------

    fn open_excel(&mut self, path: &Path, remember: bool) {
        match ExcelStore::open(path) {
            Ok(store) => {
                self.excel = Some(store);
                if remember {
                    self.cfg.excel_path = Some(path.display().to_string());
                    self.save_config();
                }
                self.refresh_records();
            }
            Err(e) => self.error(
                "Error Excel",
                format!("No se pudo abrir {}:\n{e}", path.display()),
            ),
        }
    }

    fn refresh_records(&mut self) {
        let mut err = None;
        if let Some(x) = self.excel.as_mut() {
            if let Err(e) = x.refresh_if_changed() {
                err = Some(e.to_string());
            }
            self.records = x.records();
        }
        if let Some(e) = err {
            self.push_log(e);
        }
    }

    fn new_excel(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Crear Nuevo Proyecto Excel")
            .add_filter("Excel", &["xlsx"])
            .set_directory(paths::app_dir())
            .set_file_name("registro.xlsx")
            .save_file()
        else {
            return;
        };
        let path = with_ext(path, "xlsx");
        match ExcelStore::create_new(&path) {
            Ok(_) => {
                self.open_excel(&path, true);
                self.info("Proyecto Nuevo", format!("Creado: {}", file_name(&path)));
            }
            Err(e) => self.error("Error", format!("No se pudo crear:\n{e}")),
        }
    }

    fn load_excel(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Cargar Proyecto Excel")
            .add_filter("Excel", &["xlsx"])
            .set_directory(paths::app_dir())
            .pick_file()
        {
            self.open_excel(&path, true);
        }
    }

    fn export_excel(&mut self) {
        let Some(src) = self.excel.as_ref().map(|x| x.path().to_path_buf()) else {
            return;
        };
        if let Some(dest) = rfd::FileDialog::new()
            .set_title("Exportar Copia Como")
            .add_filter("Excel", &["xlsx"])
            .set_file_name(format!("Copia_{}", file_name(&src)))
            .save_file()
        {
            let dest = with_ext(dest, "xlsx");
            match std::fs::copy(&src, &dest) {
                Ok(_) => self.info(
                    "Exportado",
                    format!("Copia guardada en:\n{}", dest.display()),
                ),
                Err(e) => self.error("Error", format!("Falló la exportación:\n{e}")),
            }
        }
    }

    // ---------- dispositivos ----------

    fn handle_device_events(&mut self) {
        while let Ok(ev) = self.dev_rx.try_recv() {
            match ev {
                DeviceEvent::Connected(info) => self.on_device(info),
                DeviceEvent::TrustNeeded(p) => {
                    self.status = Status::Trust;
                    self.trust_alert = Some(p);
                }
                DeviceEvent::Disconnected => {
                    self.status = Status::Disconnected;
                    self.trust_alert = None;
                    self.current_device = None;
                }
                DeviceEvent::Log(m) => self.push_log(m),
            }
        }
    }

    fn on_device(&mut self, info: DeviceInfo) {
        self.trust_alert = None;
        self.status = Status::Connected(info.brand.clone());
        let key = info.key();
        self.model = self
            .manual_models
            .get(&key)
            .cloned()
            .unwrap_or_else(|| info.full_model_text());
        self.imei = info.imei_or_serial().to_string();
        self.preview_due = Some(Instant::now());
        self.excel_due = None;

        if !self.imei.is_empty() {
            if let Some(x) = self.excel.as_mut() {
                match x.register(&self.imei, &self.model, &info.brand) {
                    Ok(n) => self.toast(format!("Registrado en Excel ({n})")),
                    Err(ExcelError::Locked) => {
                        self.error("Error Excel", ExcelError::Locked.to_string());
                    }
                    Err(ExcelError::Duplicate(_)) => self.toast("Ya estaba registrado en el Excel"),
                    Err(e) => self.push_log(e.to_string()),
                }
            }
            self.refresh_records();
            self.selected_imei = Some(self.imei.clone());
        }
        self.current_device = Some(info);
        if self.auto_print {
            self.print_due = Some(Instant::now() + Duration::from_millis(500));
        }
    }

    fn remember_manual_model(&mut self) {
        if let Some(info) = &self.current_device {
            let m = self.model.trim();
            if !m.is_empty() {
                self.manual_models.insert(info.key(), m.to_string());
            }
        }
    }

    fn shutdown_device(&mut self) {
        let Some(info) = self.current_device.clone() else {
            return;
        };
        let name = info.full_model_text();
        omnitag_devices::shutdown_device(info, move |res| {
            if let Err(e) = res {
                eprintln!("Error al apagar {name}: {e}");
            }
        });
        self.toast("Apagando dispositivo…");
    }

    // ---------- etiqueta ----------

    /// PDF de la etiqueta: texto y logo a 600 DPI y las barras del código en
    /// vectorial, para que la impresora las trace nítidas a su resolución.
    fn render_print_pdf(&mut self) -> Vec<u8> {
        let logo = self.logo();
        let data = self.label_data();
        let img = label::render_label_opts(&data, logo.as_ref(), PRINT_DPI, false);
        let bars = label::barcode_bars_pt(&data, logo.as_ref());
        pdf::image_to_pdf_with_bars(&img, label::LABEL_WIDTH_IN, label::LABEL_HEIGHT_IN, &bars)
    }

    fn save_pdf(&mut self) {
        let imei = self.label_data().imei;
        let name = if imei.is_empty() {
            "Etiqueta.pdf".to_string()
        } else {
            format!("Etiqueta_{imei}.pdf")
        };
        let Some(dest) = rfd::FileDialog::new()
            .add_filter("PDF", &["pdf"])
            .set_file_name(name)
            .save_file()
        else {
            return;
        };
        let bytes = self.render_print_pdf();
        match std::fs::write(with_ext(dest, "pdf"), bytes) {
            Ok(()) => self.info("Guardado", "Etiqueta guardada exitosamente."),
            Err(e) => self.error("Error", format!("No se pudo guardar:\n{e}")),
        }
    }

    fn print(&mut self) {
        let bytes = self.render_print_pdf();
        let (data, logo) = (self.label_data(), self.logo());
        let render = |dpi: f32| label::render_label(&data, logo.as_ref(), dpi);
        let tmp = tempfile::Builder::new()
            .prefix("etiqueta_omni_")
            .suffix(".pdf")
            .tempfile();
        let tmp = match tmp.and_then(|mut f| {
            use std::io::Write;
            f.write_all(&bytes)?;
            f.keep().map_err(|e| e.error)
        }) {
            Ok((_, path)) => path,
            Err(e) => return self.error("Error", format!("No se pudo crear el PDF:\n{e}")),
        };
        self.cfg.selected_printer = Some(self.printer.clone());
        self.save_config();
        match printing::print_label(&tmp, &render, &self.printer, self.sumatra.as_deref()) {
            Ok(()) => self.toast(format!("Enviado a {}", self.printer)),
            Err(e) => self.error("Error Impresión", format!("No se pudo imprimir:\n{e}")),
        }
        // El PDF temporal se borra pasado un minuto (la cola de impresión ya lo leyó).
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(60));
            let _ = std::fs::remove_file(tmp);
        });
        if self.auto_shutdown {
            self.shutdown_due = Some(Instant::now() + Duration::from_secs(2));
        }
    }

    fn update_preview(&mut self, ctx: &egui::Context) {
        let logo = self.logo();
        let img = label::render_label(&self.label_data(), logo.as_ref(), PREVIEW_DPI);
        let color =
            egui::ColorImage::from_rgb([img.width() as usize, img.height() as usize], img.as_raw());
        match &mut self.preview {
            Some(tex) => tex.set(color, egui::TextureOptions::LINEAR),
            None => {
                self.preview =
                    Some(ctx.load_texture("preview", color, egui::TextureOptions::LINEAR))
            }
        }
    }

    // ---------- actualizaciones ----------

    fn check_updates(&mut self, ctx: &egui::Context, manual: bool) {
        if matches!(
            self.update,
            UpdateState::Checking | UpdateState::Downloading(_) | UpdateState::Ready(_)
        ) {
            return;
        }
        self.update = UpdateState::Checking;
        let c = ctx.clone();
        updater::check_async(manual, self.upd_tx.clone(), move || c.request_repaint());
    }

    fn start_download(&mut self, ctx: &egui::Context, info: &UpdateInfo) {
        match &info.exe_url {
            Some(url) => {
                self.update = UpdateState::Downloading(0.0);
                let c = ctx.clone();
                updater::download_async(url.clone(), self.upd_tx.clone(), move || {
                    c.request_repaint()
                });
            }
            None => {
                let _ = open_url(&info.html_url);
            }
        }
    }

    fn handle_update_msgs(&mut self) {
        while let Ok(msg) = self.upd_rx.try_recv() {
            match msg {
                UpdateMsg::Checked { manual, result } => match result {
                    Ok(Some(info)) => {
                        self.dialog = Some(Dialog::Update(info.clone()));
                        self.update = UpdateState::Available(info);
                    }
                    Ok(None) => {
                        self.update = UpdateState::UpToDate;
                        if manual {
                            self.info(
                                "Actualizado",
                                format!("Ya tienes la versión más reciente ({APP_VERSION})."),
                            );
                        }
                    }
                    Err(e) => {
                        self.update = UpdateState::Idle;
                        if manual {
                            self.error("Error", format!("No se pudo buscar actualizaciones:\n{e}"));
                        } else {
                            self.push_log(format!("Actualizaciones: {e}"));
                        }
                    }
                },
                UpdateMsg::Progress(p) => self.update = UpdateState::Downloading(p),
                UpdateMsg::Downloaded(path) => {
                    // Descargada: se instala y la app se reinicia sola con la versión nueva.
                    self.update = UpdateState::Ready(path);
                    self.install_update();
                }
                UpdateMsg::DownloadFailed(e) => {
                    self.update = UpdateState::Idle;
                    self.error(
                        "Error de Descarga",
                        format!("No se pudo descargar la actualización. Verifica tu conexión a internet.\n{e}"),
                    );
                }
            }
        }
    }

    fn install_update(&mut self) {
        if let UpdateState::Ready(path) = &self.update {
            let path = path.clone();
            if let Err(e) = updater::install_and_restart(&path) {
                self.error(
                    "Error de Instalación",
                    format!("No se pudo instalar la actualización:\n{e}"),
                );
            }
        }
    }

    // ---------- interfaz ----------

    fn header(&mut self, ui: &mut egui::Ui) {
        card().inner_margin(egui::Margin::symmetric(20, 12)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("OMNITAG MOBILE").size(20.0).strong().color(TEXT_PRIMARY));
                    ui.label(
                        RichText::new(format!("{APP_VERSION} • Detección Multimarca • Etiquetas 4x3\" • Auto-Update ✔"))
                            .size(11.0)
                            .color(TEXT_SECONDARY),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    self.update_button(ui);
                    ui.add_space(10.0);
                    let (text, fill, stroke, fg) = match &self.status {
                        Status::Connected(b) => (format!("Conectado: {b} ✔"), BADGE_OK_BG, BADGE_OK_BORDER, BADGE_OK_FG),
                        Status::Trust => ("¡Falta Confiar / Depuración! ⚠".to_string(), BADGE_WARN_BG, BADGE_WARN_BORDER, BADGE_WARN_FG),
                        Status::Disconnected => ("Estado: Desconectado ✖".to_string(), SECONDARY, SECONDARY_HOVER, BADGE_OFF_FG),
                    };
                    egui::Frame::new()
                        .fill(fill)
                        .stroke((1.0, stroke))
                        .corner_radius(18)
                        .inner_margin(egui::Margin::symmetric(15, 8))
                        .show(ui, |ui| ui.label(RichText::new(text).size(12.0).strong().color(fg)));
                });
            });
            if let UpdateState::Downloading(p) = self.update {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "Descargando actualización… {}%. La app se reiniciará sola al terminar.",
                        (p * 100.0) as u32
                    ))
                    .size(12.0)
                    .color(TEXT_SECONDARY),
                );
                ui.add(egui::ProgressBar::new(p).desired_height(5.0).fill(ACCENT));
            }
        });
    }

    fn update_button(&mut self, ui: &mut egui::Ui) {
        let (text, color) = match &self.update {
            UpdateState::Idle => ("Buscar act.".to_string(), SECONDARY),
            UpdateState::Checking => ("Buscando...".to_string(), SECONDARY),
            UpdateState::UpToDate => ("Al día".to_string(), SUCCESS),
            UpdateState::Available(_) => ("¡Nueva act.!".to_string(), DANGER),
            UpdateState::Downloading(p) => (format!("Descargando {}%", (p * 100.0) as u32), INFO),
            UpdateState::Ready(_) => ("✨ Instalar ahora".to_string(), SUCCESS),
        };
        let enabled = !matches!(
            self.update,
            UpdateState::Checking | UpdateState::Downloading(_)
        );
        let btn = egui::Button::new(
            RichText::new(text)
                .strong()
                .size(12.0)
                .color(Color32::WHITE),
        )
        .fill(color)
        .corner_radius(18)
        .min_size(Vec2::new(120.0, 36.0));
        if ui.add_enabled(enabled, btn).clicked() {
            match &self.update {
                UpdateState::Ready(_) => self.install_update(),
                UpdateState::Available(info) => self.dialog = Some(Dialog::Update(info.clone())),
                _ => self.check_updates(ui.ctx(), true),
            }
        }
    }

    fn controls(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 6.0;
        let field_w = ui.available_width() - 64.0;
        field_label(ui, "Modelo Dispositivo:");
        ui.horizontal(|ui| {
            let w = field_w;
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.model)
                    .hint_text("Ej: Samsung S23 Ultra Black 256GB")
                    .desired_width(w)
                    .min_size(Vec2::new(w, 30.0)),
            );
            if r.changed() {
                self.remember_manual_model();
                self.preview_due = Some(Instant::now() + PREVIEW_DEBOUNCE);
                self.excel_due = Some(Instant::now() + EXCEL_DEBOUNCE);
            }
            if widgets::small_button(ui, "Pegar").clicked() {
                if let Some(t) = read_clipboard() {
                    self.model = omnitag_core::naming::collapse_spaces(&t);
                    self.remember_manual_model();
                    self.preview_due = Some(Instant::now());
                    self.excel_due = Some(Instant::now() + EXCEL_DEBOUNCE);
                }
            }
        });

        field_label(ui, "IMEI:");
        ui.horizontal(|ui| {
            let w = field_w;
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.imei)
                    .hint_text("Ingrese IMEI...")
                    .desired_width(w)
                    .min_size(Vec2::new(w, 30.0)),
            );
            if r.changed() {
                self.preview_due = Some(Instant::now() + PREVIEW_DEBOUNCE);
            }
            if widgets::small_button(ui, "Pegar").clicked() {
                if let Some(t) = read_clipboard() {
                    self.imei = t.trim().to_string();
                    self.preview_due = Some(Instant::now());
                }
            }
        });
        if let Some(w) = imei_warning(&self.imei) {
            ui.label(RichText::new(w).size(10.5).color(WARNING));
        }
        ui.add_space(4.0);

        inner_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("🖨 Impresora Seleccionada:")
                    .size(11.0)
                    .strong()
                    .color(TEXT_SECONDARY),
            );
            ui.horizontal(|ui| {
                let w = ui.available_width() - 42.0;
                let mut chosen = None;
                egui::ComboBox::from_id_salt("printer")
                    .width(w)
                    .selected_text(self.printer.clone())
                    .show_ui(ui, |ui| {
                        for p in &self.printers {
                            if ui.selectable_label(*p == self.printer, p).clicked() {
                                chosen = Some(p.clone());
                            }
                        }
                    });
                if let Some(p) = chosen {
                    self.printer = p.clone();
                    self.cfg.selected_printer = Some(p);
                    self.save_config();
                }
                if widgets::small_button(ui, "⟳")
                    .on_hover_text("Actualizar lista de impresoras")
                    .clicked()
                {
                    self.printers = printing::list_printers();
                    if !self.printers.contains(&self.printer) {
                        self.printer = printing::default_printer();
                        self.cfg.selected_printer = Some(self.printer.clone());
                        self.save_config();
                    }
                    let n = self.printers.len();
                    self.toast(format!(
                        "Lista de impresoras actualizada ({n} encontradas)."
                    ));
                }
            });
        });
        ui.add_space(4.0);

        inner_card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new("Ruta del Logo:")
                    .size(11.0)
                    .strong()
                    .color(TEXT_SECONDARY),
            );
            ui.horizontal(|ui| {
                let w = ui.available_width() - 82.0;
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.logo_path)
                        .hint_text("(logo incluido)")
                        .desired_width(w)
                        .min_size(Vec2::new(w, 28.0)),
                );
                if r.changed() {
                    self.preview_due = Some(Instant::now() + PREVIEW_DEBOUNCE);
                }
                if r.lost_focus() {
                    self.cfg.logo_path =
                        Some(self.logo_path.trim().to_string()).filter(|s| !s.is_empty());
                    self.save_config();
                }
                if widgets::small_button(ui, "Buscar...").clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_title("Seleccionar Logo")
                        .add_filter("Imágenes", &["png", "jpg", "jpeg", "bmp", "webp"])
                        .pick_file()
                    {
                        self.logo_path = p.display().to_string();
                        self.cfg.logo_path = Some(self.logo_path.clone());
                        self.save_config();
                        self.preview_due = Some(Instant::now());
                    }
                }
            });
        });
        ui.add_space(8.0);

        ui.columns(2, |cols| {
            if widgets::big_button(&mut cols[0], "Guardar PDF 💾", ACCENT).clicked() {
                self.save_pdf();
            }
            if widgets::big_button(&mut cols[1], "Imprimir 🖨", SUCCESS).clicked() {
                self.print();
            }
        });
        ui.add_space(8.0);

        if widgets::toggle_row(
            ui,
            &mut self.auto_print,
            "Auto-Imprimir al Conectar",
            SUCCESS,
            TEXT_SECONDARY,
        )
        .changed()
        {
            self.cfg.auto_print = Some(self.auto_print);
            self.save_config();
        }
        if widgets::toggle_row(ui, &mut self.no_logo, "Sin Logo", INFO, TEXT_SECONDARY).changed() {
            self.cfg.no_logo = Some(self.no_logo);
            self.save_config();
            self.preview_due = Some(Instant::now());
        }
        if widgets::toggle_row(
            ui,
            &mut self.auto_shutdown,
            "Apagar al Terminar",
            DANGER,
            DANGER_TEXT,
        )
        .changed()
        {
            self.cfg.auto_shutdown = Some(self.auto_shutdown);
            self.save_config();
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            ui.label(
                RichText::new("OmniTag Mobile • Micael Cedano")
                    .size(10.0)
                    .italics()
                    .color(Color32::GRAY),
            );
            if cfg!(windows) {
                let text = match &self.sumatra {
                    Some(_) => "⚙ SumatraPDF configurado",
                    None => "⚙ Configurar SumatraPDF (opcional)",
                };
                let btn = egui::Button::new(RichText::new(text).color(TEXT_PRIMARY))
                    .fill(SECONDARY)
                    .min_size(Vec2::new(ui.available_width(), 30.0));
                if ui
                    .add(btn)
                    .on_hover_text(
                        "Sin SumatraPDF se imprime directo con el controlador de Windows",
                    )
                    .clicked()
                {
                    if let Some(p) = rfd::FileDialog::new()
                        .set_title("Localizar SumatraPDF.exe")
                        .add_filter("Ejecutable", &["exe"])
                        .pick_file()
                    {
                        if file_name(&p).eq_ignore_ascii_case("sumatrapdf.exe") {
                            self.cfg.sumatra_pdf_path = Some(p.display().to_string());
                            self.sumatra = Some(p.clone());
                            self.save_config();
                            self.info("Éxito", format!("SumatraPDF establecido:\n{}", p.display()));
                        }
                    }
                }
            }
        });
    }

    fn preview_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("VISTA PREVIA DE ETIQUETA")
                .size(12.0)
                .strong()
                .color(TEXT_PRIMARY),
        );
        ui.add_space(6.0);
        egui::Frame::new()
            .fill(PREVIEW_BG)
            .stroke((1.0, PREVIEW_BORDER))
            .corner_radius(12)
            .inner_margin(12)
            .show(ui, |ui| {
                let avail = ui.available_size();
                ui.set_min_size(avail);
                ui.centered_and_justified(|ui| match &self.preview {
                    Some(tex) => {
                        let w = avail.x.min(380.0);
                        let size = Vec2::new(w, w * 0.75);
                        ui.add(egui::Image::new((tex.id(), size)).corner_radius(6));
                    }
                    None => {
                        ui.label(
                            RichText::new("La previsualización aparecerá aquí.")
                                .italics()
                                .color(Color32::GRAY),
                        );
                    }
                });
            });
    }

    fn excel_panel(&mut self, ui: &mut egui::Ui) {
        let filtered: Vec<Record> = filter_records(&self.records, &self.search)
            .into_iter()
            .cloned()
            .collect();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("HISTORIAL DE REGISTROS EXCEL")
                    .size(12.0)
                    .strong()
                    .color(TEXT_PRIMARY),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.search.trim().is_empty() {
                    ui.label(
                        RichText::new(format!("Registros: {}", self.records.len()))
                            .strong()
                            .color(SUCCESS),
                    );
                } else {
                    ui.label(
                        RichText::new(format!(
                            "Filtrados: {} de {}",
                            filtered.len(),
                            self.records.len()
                        ))
                        .strong()
                        .color(CYAN),
                    );
                }
            });
        });
        ui.add_space(4.0);
        inner_card()
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Excel:")
                            .size(11.0)
                            .strong()
                            .color(TEXT_SECONDARY),
                    );
                    let name = self
                        .excel
                        .as_ref()
                        .map(|x| file_name(x.path()))
                        .unwrap_or_else(|| "—".into());
                    let full = self
                        .excel
                        .as_ref()
                        .map(|x| x.path().display().to_string())
                        .unwrap_or_default();
                    ui.label(RichText::new(name).monospace().strong().color(SUCCESS))
                        .on_hover_text(full);
                });
            });
        ui.add_space(4.0);
        ui.columns(3, |cols| {
            if widgets::mid_button(&mut cols[0], "Nuevo Excel", SUCCESS).clicked() {
                self.new_excel();
            }
            if widgets::mid_button(&mut cols[1], "Cargar Excel", BLUE).clicked() {
                self.load_excel();
            }
            if widgets::mid_button(&mut cols[2], "Exportar Copia", ACCENT).clicked() {
                self.export_excel();
            }
        });
        ui.add_space(4.0);
        ui.add_sized(
            [ui.available_width(), 32.0],
            egui::TextEdit::singleline(&mut self.search)
                .hint_text("🔍  Buscar IMEI, marca o modelo..."),
        );
        ui.add_space(6.0);

        inner_card().inner_margin(4).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            let mut action: Option<Dialog> = None;
            let mut select: Option<String> = None;
            let width = ui.available_width();
            TableBuilder::new(ui)
                .id_salt("tabla_excel")
                .striped(true)
                .sense(egui::Sense::click())
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(150.0_f32.min(width * 0.32)))
                .column(Column::exact(90.0))
                .column(Column::remainder().clip(true))
                .min_scrolled_height(0.0)
                .header(28.0, |mut h| {
                    for t in ["IMEI", "Marca", "Modelo del Dispositivo"] {
                        h.col(|ui| {
                            ui.label(RichText::new(t).strong().color(TEXT_PRIMARY));
                        });
                    }
                })
                .body(|body| {
                    body.rows(28.0, filtered.len(), |mut row| {
                        let rec = &filtered[row.index()];
                        row.set_selected(self.selected_imei.as_deref() == Some(rec.imei.as_str()));
                        row.col(|ui| {
                            ui.label(RichText::new(&rec.imei).monospace());
                        });
                        row.col(|ui| {
                            ui.label(&rec.brand);
                        });
                        row.col(|ui| {
                            ui.label(&rec.model);
                        });
                        let resp = row.response();
                        if resp.clicked() || resp.secondary_clicked() {
                            select = Some(rec.imei.clone());
                        }
                        if resp.double_clicked() {
                            action = Some(Dialog::EditModel {
                                imei: rec.imei.clone(),
                                text: rec.model.clone(),
                            });
                        }
                        resp.context_menu(|ui| {
                            if ui.button("✏ Editar Modelo").clicked() {
                                action = Some(Dialog::EditModel {
                                    imei: rec.imei.clone(),
                                    text: rec.model.clone(),
                                });
                                ui.close();
                            }
                            if ui.button("📋 Copiar IMEI").clicked() {
                                ui.ctx().copy_text(rec.imei.clone());
                                ui.close();
                            }
                            if ui.button("❌ Eliminar Registro").clicked() {
                                action = Some(Dialog::ConfirmDelete {
                                    imei: rec.imei.clone(),
                                });
                                ui.close();
                            }
                        });
                    });
                });
            if select.is_some() {
                self.selected_imei = select;
            }
            if action.is_some() {
                self.dialog = action;
            }
        });
    }

    fn dialogs(&mut self, ctx: &egui::Context) {
        if let Some(p) = &self.trust_alert {
            let msg = match p {
                Platform::Ios => "El iPhone detectado no ha confiado en este equipo.\n\n1. Desbloquea el iPhone.\n2. Presiona 'Confiar' en la pantalla del iPhone.",
                Platform::Android => "El teléfono Android requiere autorización ADB.\n\n1. Desbloquea la pantalla.\n2. Acepta 'Permitir depuración por USB'.",
            };
            egui::Window::new("PERMISO REQUERIDO")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(440.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("⚠ ACCIÓN REQUERIDA EN TELÉFONO ⚠")
                                .size(16.0)
                                .strong()
                                .color(Color32::YELLOW),
                        );
                        ui.add_space(10.0);
                        ui.label(RichText::new(msg).size(13.0));
                        ui.add_space(6.0);
                        ui.spinner();
                    });
                });
        }

        let Some(dialog) = self.dialog.take() else {
            return;
        };
        let mut keep = true;
        let mut next: Option<Dialog> = None;
        let modal = egui::Modal::new(egui::Id::unique("dialogo")).show(ctx, |ui| {
            ui.set_width(380.0);
            match &dialog {
                Dialog::Info { title, text } | Dialog::Error { title, text } => {
                    let color = if matches!(dialog, Dialog::Error { .. }) {
                        DANGER
                    } else {
                        TEXT_PRIMARY
                    };
                    ui.heading(RichText::new(title).color(color));
                    ui.add_space(6.0);
                    ui.label(text);
                    ui.add_space(10.0);
                    if ui.button("Aceptar").clicked() {
                        keep = false;
                    }
                }
                Dialog::EditModel { imei, text } => {
                    ui.heading("Editar Modelo");
                    ui.label(format!("Editar Modelo para IMEI {imei}:"));
                    let mut t = text.clone();
                    let r = ui.add(egui::TextEdit::singleline(&mut t).desired_width(f32::INFINITY));
                    r.request_focus();
                    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Guardar").clicked() || enter {
                            let new_model = t.trim().to_string();
                            if !new_model.is_empty() {
                                if let Some(x) = self.excel.as_mut() {
                                    if let Err(e) = x.update_model(imei, &new_model) {
                                        next = Some(Dialog::Error {
                                            title: "Error Excel".into(),
                                            text: e.to_string(),
                                        });
                                    }
                                }
                                if self.imei.trim() == imei {
                                    self.model = new_model;
                                    self.remember_manual_model();
                                    self.preview_due = Some(Instant::now());
                                }
                            }
                            keep = false;
                        }
                        if ui.button("Cancelar").clicked() {
                            keep = false;
                        }
                    });
                    if keep {
                        next = Some(Dialog::EditModel {
                            imei: imei.clone(),
                            text: t,
                        });
                    }
                }
                Dialog::ConfirmDelete { imei } => {
                    ui.heading("Confirmar Eliminación");
                    ui.label(format!("¿Eliminar registro?\nIMEI: {imei}"));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Eliminar").color(Color32::WHITE))
                                    .fill(DANGER),
                            )
                            .clicked()
                        {
                            if let Some(x) = self.excel.as_mut() {
                                if let Err(e) = x.delete(imei) {
                                    next = Some(Dialog::Error {
                                        title: "Error Excel".into(),
                                        text: e.to_string(),
                                    });
                                }
                            }
                            keep = false;
                        }
                        if ui.button("Cancelar").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::Update(info) => {
                    ui.heading(
                        RichText::new(format!("Nueva versión {}", info.version_tag))
                            .color(TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("Versión actual: {APP_VERSION}"))
                            .color(TEXT_SECONDARY),
                    );
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            ui.label(if info.changelog.trim().is_empty() {
                                "Sin notas de versión."
                            } else {
                                &info.changelog
                            });
                        });
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let label = if info.exe_url.is_some() {
                            "Actualizar ahora"
                        } else {
                            "Abrir página de descarga"
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(label).color(Color32::WHITE))
                                    .fill(ACCENT),
                            )
                            .clicked()
                        {
                            self.start_download(ui.ctx(), info);
                            keep = false;
                        }
                        if ui.button("Más tarde").clicked() {
                            keep = false;
                        }
                    });
                }
            }
        });
        if modal.should_close() && !matches!(dialog, Dialog::Update(_)) {
            keep = false;
        }
        if modal.should_close() {
            keep = false;
        }
        if let Some(n) = next {
            if matches!(n, Dialog::Error { .. }) || keep {
                self.dialog = Some(n);
            }
        } else if keep {
            self.dialog = Some(dialog);
        }
        if !keep {
            self.refresh_records();
        }
    }

    fn timers(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let mut soonest: Option<Instant> = None;
        let mut due = |slot: &mut Option<Instant>| -> bool {
            match *slot {
                Some(t) if t <= now => {
                    *slot = None;
                    true
                }
                Some(t) => {
                    soonest = Some(soonest.map_or(t, |s: Instant| s.min(t)));
                    false
                }
                None => false,
            }
        };
        let preview = due(&mut self.preview_due);
        let excel = due(&mut self.excel_due);
        let print = due(&mut self.print_due);
        let shutdown = due(&mut self.shutdown_due);
        if let Some(t) = soonest {
            ctx.request_repaint_after(t.saturating_duration_since(now));
        }

        if preview {
            self.update_preview(ctx);
        }
        if excel {
            let (imei, model) = (self.imei.trim().to_string(), self.model.trim().to_string());
            if !imei.is_empty() && !model.is_empty() {
                if let Some(x) = self.excel.as_mut() {
                    match x.update_model(&imei, &model) {
                        Ok(_) => {}
                        Err(ExcelError::Locked) => {
                            self.toast("Excel abierto: cierra el archivo para guardar cambios")
                        }
                        Err(e) => self.push_log(e.to_string()),
                    }
                }
                self.refresh_records();
            }
        }
        if print {
            self.print();
        }
        if shutdown {
            self.shutdown_device();
        }
        if now >= self.next_update_check {
            self.next_update_check = now + UPDATE_INTERVAL;
            self.check_updates(ctx, false);
        }
        ctx.request_repaint_after(self.next_update_check.saturating_duration_since(now));
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        if let Some((text, at)) = &self.toast {
            if at.elapsed() > Duration::from_secs(3) {
                self.toast = None;
                return;
            }
            ctx.request_repaint_after(Duration::from_millis(250));
            egui::Area::new(egui::Id::unique("toast"))
                .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -24.0))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(CARD_BG)
                        .stroke((1.0, ACCENT))
                        .corner_radius(10)
                        .inner_margin(egui::Margin::symmetric(16, 10))
                        .show(ui, |ui| {
                            // El aviso se ajusta al texto en una sola línea (antes el
                            // área estrecha partía las palabras letra a letra).
                            ui.add(
                                egui::Label::new(
                                    RichText::new(text.as_str()).size(14.0).color(TEXT_PRIMARY),
                                )
                                .extend(),
                            )
                        });
                });
        }
    }
}

impl eframe::App for OmniTagApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_device_events();
        self.handle_update_msgs();
        self.timers(&ctx);

        egui::Frame::new()
            .fill(BG_DARK)
            .inner_margin(egui::Margin {
                left: 20,
                right: 20,
                top: 15,
                bottom: 20,
            })
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                self.header(ui);
                ui.add_space(10.0);
                let h = ui.available_height();
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 20.0;
                    ui.allocate_ui_with_layout(
                        Vec2::new(320.0, h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            card().show(ui, |ui| {
                                ui.set_min_size(ui.available_size());
                                self.controls(ui);
                            });
                        },
                    );
                    let rest = ui.available_width();
                    let preview_w = (rest * 0.45).clamp(360.0, 460.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(preview_w, h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            card().show(ui, |ui| {
                                ui.set_min_size(ui.available_size());
                                self.preview_panel(ui);
                            });
                        },
                    );
                    let rest = ui.available_width();
                    ui.allocate_ui_with_layout(
                        Vec2::new(rest, h),
                        Layout::top_down(Align::Min),
                        |ui| {
                            card().show(ui, |ui| {
                                ui.set_min_size(ui.available_size());
                                self.excel_panel(ui);
                            });
                        },
                    );
                });
            });

        self.dialogs(&ctx);
        self.toast_ui(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.cfg.logo_path = Some(self.logo_path.trim().to_string()).filter(|s| !s.is_empty());
        self.cfg.selected_printer = Some(self.printer.clone());
        self.save_config();
        if let UpdateState::Ready(path) = &self.update {
            // Igual que v4.x: si hay una actualización descargada, se instala al cerrar.
            if self_replace::self_replace(path).is_ok() {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

// ---------- ayudantes ----------

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(12.0).strong().color(TEXT_PRIMARY));
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn with_ext(p: PathBuf, ext: &str) -> PathBuf {
    if p.extension()
        .map(|e| e.eq_ignore_ascii_case(ext))
        .unwrap_or(false)
    {
        p
    } else {
        p.with_extension(ext)
    }
}

fn read_clipboard() -> Option<String> {
    arboard::Clipboard::new()
        .ok()?
        .get_text()
        .ok()
        .filter(|s| !s.trim().is_empty())
}

fn open_url(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new("cmd");
        c.args(["/C", "start", "", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn().map(|_| ())
}

/// Aviso no bloqueante si el IMEI parece incorrecto (dígito de control Luhn).
fn imei_warning(imei: &str) -> Option<&'static str> {
    let t = imei.trim();
    if t.is_empty() || !t.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    match t.len() {
        15 if !luhn_ok(t) => Some("⚠ El dígito de control del IMEI no coincide. Revísalo."),
        1..=13 => Some("⚠ El IMEI debe tener 15 dígitos."),
        _ => None,
    }
}

fn luhn_ok(digits: &str) -> bool {
    let sum: u32 = digits
        .chars()
        .rev()
        .enumerate()
        .map(|(i, c)| {
            let d = c.to_digit(10).unwrap_or(0);
            if i % 2 == 1 {
                let x = d * 2;
                if x > 9 {
                    x - 9
                } else {
                    x
                }
            } else {
                d
            }
        })
        .sum();
    sum.is_multiple_of(10)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luhn() {
        assert!(luhn_ok("490154203237518"));
        assert!(!luhn_ok("490154203237519"));
        assert_eq!(imei_warning("490154203237518"), None);
        assert!(imei_warning("12345").is_some());
        assert_eq!(imei_warning("F2LXK0ABCD12"), None); // número de serie: sin aviso
    }
}
