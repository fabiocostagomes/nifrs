use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use rusqlite::{Connection, params};
use serde::Deserialize;

use crate::error::Result;
use crate::ingest::common::{IngestStats, prepare_entity_stmts, upsert_entity};
use crate::nif::{NifParseOutcome, clean_entity_name, parse_collective_nif};

#[derive(Debug, Deserialize)]
struct StartupRow {
    estatuto: Option<String>,
    #[serde(rename = "titularNipc")]
    titular_nipc: Option<serde_json::Value>,
    #[serde(rename = "titularFirma")]
    titular_firma: Option<String>,
    #[serde(rename = "titularNome")]
    titular_nome: Option<String>,
    #[serde(rename = "fileDate")]
    file_date: Option<String>,
}

pub fn ingest_startup(conn: &mut Connection, path: &Path) -> Result<IngestStats> {
    let file = File::open(path)?;
    let rows: Vec<StartupRow> = serde_json::from_reader(BufReader::new(file))?;

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt_st = tx.prepare(
            "INSERT OR REPLACE INTO startups (nif, firma, estatuto, file_date) VALUES (?1, ?2, ?3, ?4)",
        )?;

        for row in rows {
            stats.rows_total += 1;
            let raw_nif = match row.titular_nipc {
                Some(serde_json::Value::Number(n)) => n.to_string(),
                Some(serde_json::Value::String(s)) => s,
                _ => String::new(),
            };

            match parse_collective_nif(&raw_nif) {
                NifParseOutcome::Accepted { nif, kind } => {
                    let firma_raw = row
                        .titular_firma
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .or(row.titular_nome.as_deref())
                        .unwrap_or("");
                    let firma = clean_entity_name(firma_raw);
                    let estatuto = row.estatuto.unwrap_or_else(|| "StartUp".to_string());

                    stmt_st.execute(params![&nif, &firma, &estatuto, row.file_date])?;
                    upsert_entity(
                        &mut stmt_ent,
                        &mut stmt_name,
                        &nif,
                        kind,
                        &firma,
                        "startup",
                        10,
                    )?;
                    stats.rows_kept += 1;
                }
                NifParseOutcome::FilteredPersonal => stats.rows_filtered_rgpd += 1,
                NifParseOutcome::InvalidOrNonPt => {}
            }
        }
    }
    tx.commit()?;
    Ok(stats)
}
