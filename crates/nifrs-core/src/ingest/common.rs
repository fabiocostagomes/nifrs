use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Write};
use std::path::Path;

use calamine::{Data, Range, Reader, Xlsx, open_workbook};
use chrono::{NaiveDate, Utc};
use rusqlite::{Connection, Statement, params};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::catalog::ResolvedResource;
use crate::error::{NifrsError, Result};
use crate::nif::{EntityKind, clean_entity_name, normalize_header, parse_pt_number};

/// Lê a primeira folha de um ficheiro `.xlsx` com tolerância a cabeçalhos ZIP inconsistentes
/// (ex.: `prr_contratualizacao.xlsx` exportado com mismatch de `last_modified_time` em `xl/styles.xml`).
pub fn read_first_xlsx_sheet(path: &Path) -> Result<Range<Data>> {
    match open_workbook::<Xlsx<_>, _>(path) {
        Ok(mut wb) => {
            let sheet = wb
                .sheet_names()
                .first()
                .cloned()
                .ok_or_else(|| NifrsError::Excel(format!("{} sem folhas", path.display())))?;
            wb.worksheet_range(&sheet)
                .map_err(|e| NifrsError::Excel(e.to_string()))
        }
        Err(err) => {
            let msg = err.to_string();
            if !msg.contains("header inconsistency") {
                return Err(NifrsError::Excel(msg));
            }
            // Fallback tolerante: re-empacota as entradas do ZIP em memória para normalizar cabeçalhos
            let file = File::open(path)?;
            let mut src_zip = ZipArchive::new(BufReader::new(file))?;
            let mut out_buf = Cursor::new(Vec::new());
            {
                let mut dst_zip = ZipWriter::new(&mut out_buf);
                let opts =
                    SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
                let mut entry_buf = Vec::new();
                for i in 0..src_zip.len() {
                    let mut entry = src_zip.by_index(i)?;
                    let name = entry.name().to_string();
                    if entry.is_dir() {
                        dst_zip.add_directory(name, opts)?;
                    } else {
                        entry_buf.clear();
                        entry.read_to_end(&mut entry_buf)?;
                        dst_zip.start_file(name, opts)?;
                        dst_zip.write_all(&entry_buf)?;
                    }
                }
                dst_zip.finish()?;
            }
            out_buf.set_position(0);
            let mut wb = Xlsx::new(out_buf).map_err(|e| NifrsError::Excel(e.to_string()))?;
            let sheet = wb
                .sheet_names()
                .first()
                .cloned()
                .ok_or_else(|| NifrsError::Excel(format!("{} sem folhas", path.display())))?;
            wb.worksheet_range(&sheet)
                .map_err(|e| NifrsError::Excel(e.to_string()))
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct IngestStats {
    pub rows_total: u64,
    pub rows_kept: u64,
    pub rows_filtered_rgpd: u64,
    pub orphans: u64,
}

/// Regista uma entidade na tabela `entidades` e uma variante de nome em `entidade_nomes`.
/// Prioridade menor = maior autoridade para `nome_principal` (ex.: 10 = Startup, 15 = BASE entidades, 20 = PRR, 25 = PT2030, 30 = PT2020, 40 = IGF, 45 = BASE contratos).
pub fn upsert_entity(
    stmt_ent: &mut Statement<'_>,
    stmt_name: &mut Statement<'_>,
    nif: &str,
    kind: EntityKind,
    raw_name: &str,
    fonte: &str,
    prioridade: i32,
) -> Result<()> {
    let nome = clean_entity_name(raw_name);
    let fallback_nome = if nome.is_empty() {
        nif.to_string()
    } else {
        nome
    };
    stmt_ent.execute(params![nif, kind.as_str(), &fallback_nome])?;
    if !fallback_nome.is_empty() && fallback_nome != nif {
        stmt_name.execute(params![nif, &fallback_nome, fonte, prioridade])?;
    }
    Ok(())
}

pub fn prepare_entity_stmts<'a>(conn: &'a Connection) -> Result<(Statement<'a>, Statement<'a>)> {
    let stmt_ent = conn.prepare(
        "INSERT OR IGNORE INTO entidades (nif, kind, nome_principal) VALUES (?1, ?2, ?3)",
    )?;
    let stmt_name = conn.prepare(
        "INSERT OR IGNORE INTO entidade_nomes (nif, nome, fonte, prioridade) VALUES (?1, ?2, ?3, ?4)",
    )?;
    Ok((stmt_ent, stmt_name))
}

const ENTITY_UPSERT_CACHE_MAX_NAMES: usize = 300_000;
const ENTITY_UPSERT_CACHE_MAX_PER_NIF: usize = 32;

/// Cache em memória (por transação de ingestão) para evitar milhões de `INSERT OR IGNORE`
/// redundantes em `entidades` e `entidade_nomes` para os mesmos `(nif, nome, fonte)`,
/// mantendo memória estritamente limitada e equivalência 100% exata.
pub struct EntityUpsertCache<'a> {
    stmt_ent: Statement<'a>,
    stmt_name: Statement<'a>,
    /// Presença da chave `nif` indica que `entidades` já recebeu `INSERT OR IGNORE` nesta transação.
    seen: HashMap<String, Vec<(String, &'static str)>>,
    total_names: usize,
}

impl<'a> EntityUpsertCache<'a> {
    pub fn new(conn: &'a Connection) -> Result<Self> {
        let (stmt_ent, stmt_name) = prepare_entity_stmts(conn)?;
        Ok(Self {
            stmt_ent,
            stmt_name,
            seen: HashMap::new(),
            total_names: 0,
        })
    }

    /// Limpa `raw_name` uma única vez e delega para [`Self::upsert_clean`].
    pub fn upsert_raw(
        &mut self,
        nif: &str,
        kind: EntityKind,
        raw_name: &str,
        fonte: &'static str,
        prioridade: i32,
    ) -> Result<()> {
        let cleaned = clean_entity_name(raw_name);
        self.upsert_clean(nif, kind, &cleaned, fonte, prioridade)
    }

    /// Regista uma entidade cujo nome já foi normalizado com [`clean_entity_name`],
    /// evitando uma segunda passagem de limpeza e executando 0 chamadas SQLite em cache hit.
    pub fn upsert_clean(
        &mut self,
        nif: &str,
        kind: EntityKind,
        cleaned_name: &str,
        fonte: &'static str,
        prioridade: i32,
    ) -> Result<()> {
        let fallback_nome = if cleaned_name.is_empty() {
            nif
        } else {
            cleaned_name
        };

        if let Some(names) = self.seen.get_mut(nif) {
            if fallback_nome.is_empty() || fallback_nome == nif {
                return Ok(());
            }
            if names.iter().any(|(n, f)| *f == fonte && n == fallback_nome) {
                return Ok(());
            }
            self.stmt_name
                .execute(params![nif, fallback_nome, fonte, prioridade])?;
            if self.total_names < ENTITY_UPSERT_CACHE_MAX_NAMES
                && names.len() < ENTITY_UPSERT_CACHE_MAX_PER_NIF
            {
                names.push((fallback_nome.to_string(), fonte));
                self.total_names += 1;
            }
            return Ok(());
        }

        self.stmt_ent
            .execute(params![nif, kind.as_str(), fallback_nome])?;
        let has_distinct_name = !fallback_nome.is_empty() && fallback_nome != nif;
        if has_distinct_name {
            self.stmt_name
                .execute(params![nif, fallback_nome, fonte, prioridade])?;
        }
        if self.seen.len() < ENTITY_UPSERT_CACHE_MAX_NAMES {
            if has_distinct_name && self.total_names < ENTITY_UPSERT_CACHE_MAX_NAMES {
                self.seen
                    .insert(nif.to_string(), vec![(fallback_nome.to_string(), fonte)]);
                self.total_names += 1;
            } else {
                self.seen.insert(nif.to_string(), Vec::new());
            }
        }
        Ok(())
    }
}

pub fn record_source_sync(
    conn: &Connection,
    meta: &ResolvedResource,
    sha256: &str,
    stats: &IngestStats,
) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    conn.execute(
        r#"
        INSERT OR REPLACE INTO fontes_sync (
            fonte, entidade_oficial, dataset_slug, resource_title, resource_url,
            license, last_modified, sha256, rows_total, rows_kept, rows_filtered_rgpd,
            orphans, synced_at
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
        "#,
        params![
            meta.fonte_key,
            meta.entidade_oficial,
            meta.dataset_slug,
            meta.resource_title,
            meta.resource_url,
            meta.license,
            meta.last_modified,
            sha256,
            stats.rows_total as i64,
            stats.rows_kept as i64,
            stats.rows_filtered_rgpd as i64,
            stats.orphans as i64,
            now,
        ],
    )?;
    Ok(())
}

/// Constrói um mapa `header_normalizado -> índice_coluna` a partir da linha de cabeçalho.
pub fn build_header_map(row: &[Data]) -> HashMap<String, usize> {
    let mut map = HashMap::new();
    for (idx, cell) in row.iter().enumerate() {
        let s = cell_to_string(cell);
        if !s.is_empty() {
            map.entry(normalize_header(&s)).or_insert(idx);
        }
    }
    map
}

/// Encontra o índice de uma coluna por uma lista de nomes candidatos (já normalizados).
pub fn col_idx(map: &HashMap<String, usize>, candidates: &[&str]) -> Option<usize> {
    for &c in candidates {
        let norm = normalize_header(c);
        if let Some(&idx) = map.get(&norm) {
            return Some(idx);
        }
    }
    None
}

pub fn cell_at(row: &[Data], idx: Option<usize>) -> Option<&Data> {
    idx.and_then(|i| row.get(i))
}

pub fn cell_to_string(cell: &Data) -> String {
    match cell {
        Data::Empty => String::new(),
        Data::String(s) => s
            .trim_matches(|c: char| c.is_whitespace() || c == '\u{00A0}')
            .to_string(),
        Data::Int(i) => i.to_string(),
        Data::Float(f) => {
            if f.fract() == 0.0 && f.abs() < 1e15 {
                format!("{}", *f as i64)
            } else {
                format!("{f}")
            }
        }
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => excel_serial_to_date(dt.as_f64()).unwrap_or_default(),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_string(),
        Data::Error(_) => String::new(),
    }
}

pub fn cell_to_opt_string(row: &[Data], idx: Option<usize>) -> Option<String> {
    let s = cell_at(row, idx).map(cell_to_string).unwrap_or_default();
    if s.is_empty() || s == "-" {
        None
    } else {
        Some(s)
    }
}

pub fn cell_to_opt_f64(row: &[Data], idx: Option<usize>) -> Option<f64> {
    match cell_at(row, idx)? {
        Data::Float(f) => Some(*f),
        Data::Int(i) => Some(*i as f64),
        Data::String(s) => parse_pt_number(s),
        _ => None,
    }
}

pub fn cell_to_opt_date(row: &[Data], idx: Option<usize>) -> Option<String> {
    match cell_at(row, idx)? {
        Data::Empty | Data::Error(_) => None,
        Data::DateTime(dt) => excel_serial_to_date(dt.as_f64()),
        Data::Float(f) => excel_serial_to_date(*f),
        Data::DateTimeIso(s) => Some(s.chars().take(10).collect()),
        Data::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() || trimmed == "-" {
                None
            } else if trimmed.len() >= 10 && trimmed.as_bytes()[4] == b'-' {
                Some(trimmed[..10].to_string())
            } else if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%d/%m/%Y") {
                Some(d.format("%Y-%m-%d").to_string())
            } else {
                Some(trimmed.to_string())
            }
        }
        _ => None,
    }
}

fn excel_serial_to_date(serial: f64) -> Option<String> {
    if !(1.0..100000.0).contains(&serial) {
        return None;
    }
    let epoch = NaiveDate::from_ymd_opt(1899, 12, 30)?;
    let days = serial.floor() as i64;
    epoch
        .checked_add_signed(chrono::Duration::days(days))
        .map(|d| d.format("%Y-%m-%d").to_string())
}
