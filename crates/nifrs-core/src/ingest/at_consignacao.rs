use std::path::Path;

use calamine::{Data, Range, Reader, Xls, open_workbook};
use rusqlite::{Connection, params};

use crate::error::{NifrsError, Result};
use crate::ingest::common::{
    IngestStats, build_header_map, cell_to_opt_string, cell_to_string, prepare_entity_stmts,
    read_first_xlsx_sheet, upsert_entity,
};
use crate::nif::{
    NifParseOutcome, clean_entity_name, normalize_header, parse_collective_nif,
    redact_personal_nifs_in_text,
};

/// Lê a primeira folha de um ficheiro `.xls` (BIFF8, usado em 2015) ou `.xlsx` (`2016..=2025`).
fn read_first_excel_sheet(path: &Path) -> Result<Range<Data>> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    if ext == "xls" {
        let mut wb: Xls<_> = open_workbook(path)
            .map_err(|e| NifrsError::Excel(format!("{}: {e}", path.display())))?;
        let sheet = wb
            .sheet_names()
            .first()
            .cloned()
            .ok_or_else(|| NifrsError::Excel(format!("{} sem folhas", path.display())))?;
        wb.worksheet_range(&sheet)
            .map_err(|e| NifrsError::Excel(e.to_string()))
    } else {
        read_first_xlsx_sheet(path)
    }
}

/// Extrai data ISO `YYYY-MM-DD` de uma linha de subtítulo da AT (ex.: `"... (dados de 2026-10-01)"`).
fn extract_subtitle_date(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    for i in 0..bytes.len().saturating_sub(9) {
        if bytes[i..i + 4].iter().all(|b| b.is_ascii_digit())
            && bytes[i + 4] == b'-'
            && bytes[i + 5..i + 7].iter().all(|b| b.is_ascii_digit())
            && bytes[i + 7] == b'-'
            && bytes[i + 8..i + 10].iter().all(|b| b.is_ascii_digit())
        {
            return Some(text[i..i + 10].to_string());
        }
    }
    None
}

/// Remove acentos básicos em português para matching tolerante a gralhas de cabeçalho (ex.: `DENOMINAÇÂO`).
fn fold_header_pt(raw: &str) -> String {
    normalize_header(raw)
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

/// Faz ingestão de um ficheiro oficial da Autoridade Tributária com as entidades autorizadas
/// à consignação de IRS/IVA (`2015.xls` ou `2016..=2025.xlsx`).
pub fn ingest_at_consignacao_excel(
    conn: &mut Connection,
    path: &Path,
    ano: u16,
) -> Result<IngestStats> {
    let range = read_first_excel_sheet(path)?;
    let rows: Vec<&[Data]> = range.rows().collect();

    let mut header_row_idx: Option<usize> = None;
    let mut nif_col: Option<usize> = None;
    let mut name_col: Option<usize> = None;
    let mut loc_col: Option<usize> = None;
    let mut data_lista: Option<String> = None;

    for (r_idx, row) in rows.iter().enumerate().take(15) {
        if data_lista.is_none() {
            for cell in *row {
                let s = cell_to_string(cell);
                if let Some(d) = extract_subtitle_date(&s) {
                    data_lista = Some(d);
                    break;
                }
            }
        }

        let hmap = build_header_map(row);
        let mut found_nif = None;
        let mut found_name = None;
        let mut found_loc = None;

        for (raw_key, &c_idx) in &hmap {
            let k = fold_header_pt(raw_key);
            if matches!(
                k.as_str(),
                "nif" | "nipc" | "nif entidade" | "n. fiscal" | "n fiscal" | "numero fiscal"
            ) {
                found_nif = Some(c_idx);
            } else if k == "nome" || k.starts_with("designa") || k.starts_with("denomina") {
                found_name = Some(c_idx);
            } else if k == "localidade" || k == "concelho" {
                found_loc = Some(c_idx);
            }
        }

        if let Some(nc) = found_nif {
            header_row_idx = Some(r_idx);
            nif_col = Some(nc);
            name_col = found_name.or(Some(nc + 1));
            loc_col = found_loc.or(Some(nc + 2));
            break;
        }
    }

    let Some(hdr_idx) = header_row_idx else {
        return Err(NifrsError::Excel(format!(
            "Cabeçalho NIF/NIPC não encontrado em {}",
            path.display()
        )));
    };

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt_ins = tx.prepare(
            r#"
            INSERT OR IGNORE INTO at_consignacao (nif, ano, designacao, localidade, data_lista)
            VALUES (?1, ?2, ?3, ?4, ?5)
            "#,
        )?;

        for row in rows.iter().skip(hdr_idx + 1) {
            let Some(raw_nif) = cell_to_opt_string(row, nif_col) else {
                continue;
            };
            let clean_nif = raw_nif.strip_suffix(".0").unwrap_or(&raw_nif);
            stats.rows_total += 1;

            let (nif, kind) = match parse_collective_nif(clean_nif) {
                NifParseOutcome::Accepted { nif, kind } => (nif, kind),
                NifParseOutcome::FilteredPersonal => {
                    stats.rows_filtered_rgpd += 1;
                    continue;
                }
                NifParseOutcome::InvalidOrNonPt => continue,
            };

            let raw_name = cell_to_opt_string(row, name_col).unwrap_or_default();
            let designacao = redact_personal_nifs_in_text(&clean_entity_name(&raw_name));
            let final_name = if designacao.is_empty() {
                nif.clone()
            } else {
                designacao
            };
            let localidade = cell_to_opt_string(row, loc_col)
                .map(|s| redact_personal_nifs_in_text(&clean_entity_name(&s)));

            let inserted = stmt_ins.execute(params![
                &nif,
                ano as i64,
                &final_name,
                &localidade,
                &data_lista,
            ])?;
            if inserted > 0 {
                upsert_entity(
                    &mut stmt_ent,
                    &mut stmt_name,
                    &nif,
                    kind,
                    &final_name,
                    "at_consignacao",
                    35,
                )?;
                stats.rows_kept += 1;
            }
        }
    }
    tx.commit()?;

    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_subtitle_date_and_handles_header_typo() {
        assert_eq!(
            extract_subtitle_date("Listagem de entidades autorizadas (dados de 2026-10-01)"),
            Some("2026-10-01".to_string())
        );
        assert_eq!(extract_subtitle_date("Sem data"), None);
        assert_eq!(fold_header_pt("DENOMINAÇÂO"), "denominacao");
        assert_eq!(fold_header_pt("N. FISCAL"), "n. fiscal");
    }
}
