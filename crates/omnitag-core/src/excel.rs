//! Registro de dispositivos en Excel (.xlsx), compatible con los archivos de v4.x.
//!
//! Columnas base: `IMEI`, `Marca`, `Modelo`. Cualquier otra columna del archivo
//! se conserva al guardar.

use calamine::{open_workbook_auto, Data, Reader};
use rust_xlsxwriter::{Format, Workbook};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub const BASE_COLUMNS: [&str; 3] = ["IMEI", "Marca", "Modelo"];

#[derive(Debug, thiserror::Error)]
pub enum ExcelError {
    #[error("Error: El archivo Excel está abierto. Ciérralo para guardar.")]
    Locked,
    #[error("IMEI inválido: {0} (menos de 14 dígitos)")]
    InvalidImei(String),
    #[error("El IMEI {0} ya está registrado.")]
    Duplicate(String),
    #[error("Error Excel: {0}")]
    Other(String),
}

impl From<std::io::Error> for ExcelError {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::PermissionDenied || e.raw_os_error() == Some(32) {
            // 32 = ERROR_SHARING_VIOLATION en Windows (archivo abierto en Excel).
            ExcelError::Locked
        } else {
            ExcelError::Other(e.to_string())
        }
    }
}

/// Valor de una celda conservando su tipo.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Empty,
    Text(String),
    Number(f64),
    Bool(bool),
}

impl Cell {
    pub fn as_text(&self) -> String {
        match self {
            Cell::Empty => String::new(),
            Cell::Text(s) => s.clone(),
            Cell::Number(n) => format_number(*n),
            Cell::Bool(b) => {
                if *b {
                    "True".into()
                } else {
                    "False".into()
                }
            }
        }
    }
}

fn format_number(n: f64) -> String {
    if n.fract() == 0.0 && n.abs() < 1e17 {
        format!("{}", n as i64)
    } else {
        n.to_string()
    }
}

/// Un registro tal como se muestra en la tabla.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub imei: String,
    pub brand: String,
    pub model: String,
}

#[derive(Debug, Clone, Default)]
struct Sheet {
    name: String,
    headers: Vec<String>,
    rows: Vec<Vec<Cell>>,
}

impl Sheet {
    fn empty() -> Self {
        Sheet {
            name: "Sheet1".into(),
            headers: BASE_COLUMNS.iter().map(|s| s.to_string()).collect(),
            rows: Vec::new(),
        }
    }

    fn col(&self, name: &str) -> Option<usize> {
        self.headers.iter().position(|h| h == name)
    }

    /// Garantiza IMEI/Marca/Modelo al inicio, conservando el resto de columnas.
    fn normalize(&mut self) {
        let mut order: Vec<Option<usize>> = BASE_COLUMNS.iter().map(|b| self.col(b)).collect();
        let others: Vec<usize> = (0..self.headers.len())
            .filter(|i| !BASE_COLUMNS.contains(&self.headers[*i].as_str()))
            .collect();
        order.extend(others.into_iter().map(Some));

        let headers: Vec<String> = order
            .iter()
            .enumerate()
            .map(|(pos, idx)| match idx {
                Some(i) => self.headers[*i].clone(),
                None => BASE_COLUMNS[pos].to_string(),
            })
            .collect();
        let rows = self
            .rows
            .iter()
            .map(|row| {
                order
                    .iter()
                    .map(|idx| idx.and_then(|i| row.get(i).cloned()).unwrap_or(Cell::Empty))
                    .collect()
            })
            .collect();
        self.headers = headers;
        self.rows = rows;
    }

    fn imei_of(&self, row: &[Cell]) -> String {
        row.first()
            .map(|c| c.as_text().trim().to_string())
            .unwrap_or_default()
    }
}

/// Gestor del archivo Excel con caché en memoria (se recarga solo si el archivo cambia).
pub struct ExcelStore {
    path: PathBuf,
    sheet: Sheet,
    loaded_mtime: Option<SystemTime>,
}

impl ExcelStore {
    /// Abre el archivo, creándolo con las columnas base si no existe.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, ExcelError> {
        let mut store = ExcelStore {
            path: path.into(),
            sheet: Sheet::empty(),
            loaded_mtime: None,
        };
        store.ensure_file_exists()?;
        store.reload()?;
        Ok(store)
    }

    /// Crea un Excel nuevo vacío (sobrescribe si ya existe).
    pub fn create_new(path: impl Into<PathBuf>) -> Result<Self, ExcelError> {
        let mut store = ExcelStore {
            path: path.into(),
            sheet: Sheet::empty(),
            loaded_mtime: None,
        };
        store.save()?;
        Ok(store)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn ensure_file_exists(&mut self) -> Result<(), ExcelError> {
        if !self.path.exists() {
            self.sheet = Sheet::empty();
            self.save()?;
        }
        Ok(())
    }

    fn mtime(&self) -> Option<SystemTime> {
        std::fs::metadata(&self.path)
            .and_then(|m| m.modified())
            .ok()
    }

    /// Recarga desde disco si el archivo cambió fuera de la app.
    pub fn refresh_if_changed(&mut self) -> Result<bool, ExcelError> {
        if self.mtime() != self.loaded_mtime {
            self.reload()?;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn reload(&mut self) -> Result<(), ExcelError> {
        if !self.path.exists() {
            self.sheet = Sheet::empty();
            self.loaded_mtime = None;
            return Ok(());
        }
        let mut wb =
            open_workbook_auto(&self.path).map_err(|e| ExcelError::Other(e.to_string()))?;
        let name = wb
            .sheet_names()
            .first()
            .cloned()
            .unwrap_or_else(|| "Sheet1".into());
        let range = wb
            .worksheet_range(&name)
            .map_err(|e| ExcelError::Other(e.to_string()))?;

        let mut rows_iter = range.rows();
        let headers: Vec<String> = rows_iter
            .next()
            .map(|r| {
                r.iter()
                    .map(|c| data_to_cell(c).as_text().trim().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let rows: Vec<Vec<Cell>> = rows_iter
            .map(|r| r.iter().map(data_to_cell).collect::<Vec<_>>())
            .filter(|r: &Vec<Cell>| r.iter().any(|c| *c != Cell::Empty))
            .collect();

        let mut sheet = Sheet {
            name,
            headers,
            rows,
        };
        if sheet.headers.iter().all(|h| h.is_empty()) {
            sheet.headers = BASE_COLUMNS.iter().map(|s| s.to_string()).collect();
        }
        sheet.normalize();
        self.sheet = sheet;
        self.loaded_mtime = self.mtime();
        Ok(())
    }

    fn save(&mut self) -> Result<(), ExcelError> {
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        ws.set_name(&self.sheet.name)
            .map_err(|e| ExcelError::Other(e.to_string()))?;
        let bold = Format::new().set_bold();
        let xl = |e: rust_xlsxwriter::XlsxError| ExcelError::Other(e.to_string());

        for (c, h) in self.sheet.headers.iter().enumerate() {
            ws.write_string_with_format(0, c as u16, h, &bold)
                .map_err(xl)?;
        }
        for (r, row) in self.sheet.rows.iter().enumerate() {
            let r = (r + 1) as u32;
            for (c, cell) in row.iter().enumerate() {
                let c = c as u16;
                match cell {
                    Cell::Empty => {}
                    // El IMEI siempre como texto (evita notación científica en Excel).
                    Cell::Number(n) if c == 0 => {
                        ws.write_string(r, c, format_number(*n)).map_err(xl)?;
                    }
                    Cell::Number(n) => {
                        ws.write_number(r, c, *n).map_err(xl)?;
                    }
                    Cell::Text(s) => {
                        ws.write_string(r, c, s).map_err(xl)?;
                    }
                    Cell::Bool(b) => {
                        ws.write_boolean(r, c, *b).map_err(xl)?;
                    }
                }
            }
        }
        ws.set_column_width(0, 20).map_err(xl)?;
        ws.set_column_width(1, 14).map_err(xl)?;
        ws.set_column_width(2, 40).map_err(xl)?;

        let buf = wb.save_to_buffer().map_err(xl)?;
        // Si Excel tiene el archivo abierto, la apertura para escritura falla y
        // se informa como `Locked` sin dejar el archivo dañado.
        std::fs::write(&self.path, buf)?;
        self.loaded_mtime = self.mtime();
        Ok(())
    }

    /// Registra un dispositivo. Devuelve el total de registros tras añadirlo.
    pub fn register(&mut self, imei: &str, model: &str, brand: &str) -> Result<usize, ExcelError> {
        let imei = imei.trim();
        let digits = imei.chars().filter(|c| c.is_ascii_digit()).count();
        if digits < 14 {
            return Err(ExcelError::InvalidImei(imei.to_string()));
        }
        self.refresh_if_changed()?;
        if self
            .sheet
            .rows
            .iter()
            .any(|r| self.sheet.imei_of(r) == imei)
        {
            return Err(ExcelError::Duplicate(imei.to_string()));
        }
        let mut row = vec![
            Cell::Text(imei.to_string()),
            Cell::Text(brand.trim().to_string()),
            Cell::Text(model.to_string()),
        ];
        row.resize(self.sheet.headers.len(), Cell::Empty);
        self.sheet.rows.push(row);
        if let Err(e) = self.save() {
            self.sheet.rows.pop();
            return Err(e);
        }
        Ok(self.sheet.rows.len())
    }

    /// Cambia el modelo de un IMEI existente. Devuelve `false` si no existe.
    pub fn update_model(&mut self, imei: &str, new_model: &str) -> Result<bool, ExcelError> {
        self.refresh_if_changed()?;
        let imei = imei.trim();
        let Some(idx) = self
            .sheet
            .rows
            .iter()
            .position(|r| self.sheet.imei_of(r) == imei)
        else {
            return Ok(false);
        };
        let model_col = self.sheet.col("Modelo").unwrap_or(2);
        let new_cell = Cell::Text(new_model.to_string());
        if self.sheet.rows[idx].get(model_col) == Some(&new_cell) {
            return Ok(true);
        }
        let old = std::mem::replace(&mut self.sheet.rows[idx][model_col], new_cell);
        if let Err(e) = self.save() {
            self.sheet.rows[idx][model_col] = old;
            return Err(e);
        }
        Ok(true)
    }

    /// Elimina el registro de un IMEI. Devuelve `false` si no existía.
    pub fn delete(&mut self, imei: &str) -> Result<bool, ExcelError> {
        self.refresh_if_changed()?;
        let imei = imei.trim();
        let before = self.sheet.rows.clone();
        let sheet = &self.sheet;
        let kept: Vec<Vec<Cell>> = sheet
            .rows
            .iter()
            .filter(|r| sheet.imei_of(r) != imei)
            .cloned()
            .collect();
        if kept.len() == before.len() {
            return Ok(false);
        }
        self.sheet.rows = kept;
        if let Err(e) = self.save() {
            self.sheet.rows = before;
            return Err(e);
        }
        Ok(true)
    }

    pub fn count(&self) -> usize {
        self.sheet.rows.len()
    }

    /// Registros del más reciente al más antiguo (como la tabla de v4.x).
    pub fn records(&self) -> Vec<Record> {
        let brand_col = self.sheet.col("Marca").unwrap_or(1);
        let model_col = self.sheet.col("Modelo").unwrap_or(2);
        self.sheet
            .rows
            .iter()
            .rev()
            .map(|r| Record {
                imei: self.sheet.imei_of(r),
                brand: r.get(brand_col).map(Cell::as_text).unwrap_or_default(),
                model: r.get(model_col).map(Cell::as_text).unwrap_or_default(),
            })
            .collect()
    }
}

fn data_to_cell(d: &Data) -> Cell {
    match d {
        Data::Empty => Cell::Empty,
        Data::String(s) => {
            // pandas escribía NaN como celda vacía, pero por si acaso:
            if s == "nan" {
                Cell::Empty
            } else {
                Cell::Text(s.clone())
            }
        }
        Data::Float(f) => Cell::Number(*f),
        Data::Int(i) => Cell::Number(*i as f64),
        Data::Bool(b) => Cell::Bool(*b),
        Data::DateTime(dt) => Cell::Number(dt.as_f64()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => Cell::Text(s.clone()),
        Data::Error(_) => Cell::Empty,
    }
}

/// Filtra registros por texto (IMEI, marca o modelo), sin distinguir mayúsculas.
pub fn filter_records<'a>(records: &'a [Record], query: &str) -> Vec<&'a Record> {
    let q = query.trim().to_lowercase();
    records
        .iter()
        .filter(|r| {
            q.is_empty()
                || r.imei.to_lowercase().contains(&q)
                || r.brand.to_lowercase().contains(&q)
                || r.model.to_lowercase().contains(&q)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ciclo_completo() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("registro.xlsx");
        let mut s = ExcelStore::open(&path).unwrap();
        assert_eq!(s.count(), 0);

        assert_eq!(
            s.register("356789012345678", "iPhone 15 Black 128GB", "Apple")
                .unwrap(),
            1
        );
        assert_eq!(
            s.register("356789012345679", "Galaxy S24", "Samsung")
                .unwrap(),
            2
        );
        assert!(matches!(
            s.register("356789012345678", "x", "Apple"),
            Err(ExcelError::Duplicate(_))
        ));
        assert!(matches!(
            s.register("123", "x", "Apple"),
            Err(ExcelError::InvalidImei(_))
        ));

        assert!(s.update_model("356789012345678", "iPhone 15 Pro").unwrap());
        assert!(!s.update_model("000000000000000", "x").unwrap());

        // Reabrir desde disco
        let s2 = ExcelStore::open(&path).unwrap();
        let recs = s2.records();
        assert_eq!(recs.len(), 2);
        assert_eq!(recs[0].brand, "Samsung"); // más reciente primero
        assert_eq!(recs[1].model, "iPhone 15 Pro");

        let mut s3 = s2;
        assert!(s3.delete("356789012345679").unwrap());
        assert!(!s3.delete("356789012345679").unwrap());
        assert_eq!(s3.count(), 1);
        assert_eq!(filter_records(&s3.records(), "pro").len(), 1);
        assert_eq!(filter_records(&s3.records(), "samsung").len(), 0);
    }

    #[test]
    fn conserva_columnas_extra_e_imei_numerico() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("viejo.xlsx");
        // Archivo "antiguo": Modelo antes que IMEI, sin Marca, IMEI numérico y columna extra.
        let mut wb = Workbook::new();
        let ws = wb.add_worksheet();
        ws.write_string(0, 0, "Modelo").unwrap();
        ws.write_string(0, 1, "IMEI").unwrap();
        ws.write_string(0, 2, "Precio").unwrap();
        ws.write_string(1, 0, "iPhone 12").unwrap();
        ws.write_number(1, 1, 356789012345678.0).unwrap();
        ws.write_number(1, 2, 250.5).unwrap();
        wb.save(&path).unwrap();

        let mut s = ExcelStore::open(&path).unwrap();
        assert_eq!(s.records()[0].imei, "356789012345678");
        s.register("356789012345670", "iPhone 13", "Apple").unwrap();

        let mut wb = open_workbook_auto(&path).unwrap();
        let range = wb.worksheet_range("Sheet1").unwrap();
        let header: Vec<String> = range
            .rows()
            .next()
            .unwrap()
            .iter()
            .map(|d| d.to_string())
            .collect();
        assert_eq!(header, vec!["IMEI", "Marca", "Modelo", "Precio"]);
        let first: Vec<String> = range
            .rows()
            .nth(1)
            .unwrap()
            .iter()
            .map(|d| d.to_string())
            .collect();
        assert_eq!(first, vec!["356789012345678", "", "iPhone 12", "250.5"]);
    }
}
