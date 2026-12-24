use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use chrono::NaiveDate;
use quick_xml::Reader;
use quick_xml::events::Event;
use rusqlite::{Connection, params};
use zip::ZipArchive;

use crate::error::{NifrsError, Result};
use crate::ingest::common::{IngestStats, prepare_entity_stmts, upsert_entity};
use crate::nif::{NifParseOutcome, clean_entity_name, parse_collective_nif, parse_pt_number};

#[derive(Debug, Default)]
struct OdsCell {
    text: String,
    office_value: Option<String>,
}

/// Faz ingestão em **streaming XML** de ficheiros `.ods` de Subvenções e Doações da IGF
/// (< 10 MB RAM mesmo em ficheiros com 400k+ linhas).
pub fn ingest_igf_ods(
    conn: &mut Connection,
    ods_path: &Path,
    ano: u16,
    tipo: &str, // "subvencao" ou "doacao"
) -> Result<IngestStats> {
    let file = File::open(ods_path)?;
    let mut archive = ZipArchive::new(file)?;
    let xml_entry = archive
        .by_name("content.xml")
        .map_err(|e| NifrsError::Ods(format!("ODS sem content.xml: {e}")))?;

    let mut reader = Reader::from_reader(BufReader::with_capacity(128 * 1024, xml_entry));
    reader.config_mut().trim_text(false);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt_sub = tx.prepare(
            r#"
            INSERT INTO subvencoes (
                ano, tipo, nif_concedente, nome_concedente, nif_beneficiario,
                nome_beneficiario, valor, data_decisao, finalidade, fundamento_legal
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            "#,
        )?;

        let mut buf = Vec::with_capacity(8192);
        let mut in_first_table = false;
        let mut in_row = false;
        let mut in_cell = false;
        let mut in_text_p = false;

        let mut current_row: Vec<OdsCell> = Vec::with_capacity(12);
        let mut current_cell_text = String::new();
        let mut current_cell_val: Option<String> = None;
        let mut current_cell_repeat: usize = 1;

        let mut data_started = false;
        let mut header_seen = false;

        loop {
            buf.clear();
            match reader.read_event_into(&mut buf) {
                Ok(Event::Start(e)) => {
                    let local = e.local_name();
                    match local.as_ref() {
                        b"table" => {
                            in_first_table = true;
                        }
                        b"table-row" if in_first_table => {
                            in_row = true;
                            current_row.clear();
                        }
                        b"table-cell" if in_row => {
                            in_cell = true;
                            current_cell_text.clear();
                            current_cell_val = None;
                            current_cell_repeat = 1;
                            for attr in e.attributes().flatten() {
                                let k = attr.key.local_name();
                                if k.as_ref() == b"number-columns-repeated" {
                                    if let Ok(v) = std::str::from_utf8(&attr.value) {
                                        current_cell_repeat = v.parse::<usize>().unwrap_or(1);
                                    }
                                } else if k.as_ref() == b"value"
                                    && let Ok(v) = std::str::from_utf8(&attr.value)
                                {
                                    current_cell_val = Some(v.to_string());
                                }
                            }
                        }
                        b"p" if in_cell => {
                            in_text_p = true;
                            if !current_cell_text.is_empty() {
                                current_cell_text.push(' ');
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::Empty(e)) => {
                    let local = e.local_name();
                    if local.as_ref() == b"table-cell" && in_row {
                        let mut rep = 1usize;
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"number-columns-repeated"
                                && let Ok(v) = std::str::from_utf8(&attr.value)
                            {
                                rep = v.parse::<usize>().unwrap_or(1);
                            }
                        }
                        // Ignora padding gigante vazio no fim da linha ODS (ex.: 1024 colunas vazias)
                        if rep <= 16 && current_row.len() < 16 {
                            let take = rep.min(16 - current_row.len());
                            for _ in 0..take {
                                current_row.push(OdsCell::default());
                            }
                        }
                    }
                }
                Ok(Event::Text(e)) if in_text_p => {
                    if let Ok(txt) = e.unescape() {
                        current_cell_text.push_str(&txt);
                    }
                }
                Ok(Event::End(e)) => {
                    let local = e.local_name();
                    match local.as_ref() {
                        b"p" if in_cell => {
                            in_text_p = false;
                        }
                        b"table-cell" if in_cell => {
                            in_cell = false;
                            in_text_p = false;
                            let txt = current_cell_text.trim().to_string();
                            let val = current_cell_val.take();
                            if !(current_cell_repeat > 16 && txt.is_empty() && val.is_none())
                                && current_row.len() < 16
                            {
                                let take = current_cell_repeat.min(16 - current_row.len());
                                for _ in 0..take {
                                    current_row.push(OdsCell {
                                        text: txt.clone(),
                                        office_value: val.clone(),
                                    });
                                }
                            }
                        }
                        b"table-row" if in_row => {
                            in_row = false;
                            if current_row.is_empty() {
                                continue;
                            }
                            let c0 = current_row[0].text.trim();
                            if !data_started {
                                // Linha 9: cabeçalho principal "NIF (EO)" ou "NIF (EP)"
                                if c0.to_uppercase().starts_with("NIF (") {
                                    header_seen = true;
                                    continue;
                                }
                                // Linha 10: sub-cabeçalho "TIPO DE ATO" — os dados começam logo a seguir
                                if header_seen {
                                    if c0.eq_ignore_ascii_case("TIPO DE ATO") || c0.is_empty() {
                                        data_started = true;
                                        continue;
                                    }
                                    data_started = true;
                                } else {
                                    continue;
                                }
                            }

                            if current_row.iter().all(|c| c.text.is_empty()) {
                                continue;
                            }

                            stats.rows_total += 1;

                            let nif_eo_raw =
                                current_row.first().map(|c| c.text.as_str()).unwrap_or("");
                            let nome_eo_raw =
                                current_row.get(1).map(|c| c.text.as_str()).unwrap_or("");
                            let nif_b_raw =
                                current_row.get(2).map(|c| c.text.as_str()).unwrap_or("");
                            let nome_b_raw =
                                current_row.get(3).map(|c| c.text.as_str()).unwrap_or("");

                            let ben_outcome = parse_collective_nif(nif_b_raw);
                            let con_outcome = parse_collective_nif(nif_eo_raw);

                            // Se o beneficiário for pessoa singular, exclui o registo por RGPD!
                            if ben_outcome == NifParseOutcome::FilteredPersonal {
                                stats.rows_filtered_rgpd += 1;
                                continue;
                            }

                            let ben_accepted = match ben_outcome {
                                NifParseOutcome::Accepted { nif, kind } => Some((nif, kind)),
                                _ => None,
                            };
                            let con_accepted = match con_outcome {
                                NifParseOutcome::Accepted { nif, kind } => Some((nif, kind)),
                                _ => None,
                            };

                            // Só guardamos registos com beneficiário coletivo válido (evita guardar linhas de singulares ou estrangeiros soltos)
                            let Some((nif_ben, kind_ben)) = ben_accepted else {
                                continue;
                            };

                            let nome_ben = clean_entity_name(nome_b_raw);
                            let nome_con = clean_entity_name(nome_eo_raw);

                            let valor = current_row.get(4).and_then(|c| {
                                c.office_value
                                    .as_deref()
                                    .and_then(|v| v.parse::<f64>().ok())
                                    .or_else(|| parse_pt_number(&c.text))
                            });

                            let data_dec = current_row
                                .get(5)
                                .map(|c| parse_igf_date(&c.text))
                                .filter(|s| !s.is_empty());

                            let finalidade = current_row
                                .get(6)
                                .map(|c| clean_entity_name(&c.text))
                                .filter(|s| !s.is_empty());

                            let fundamento = build_fundamento(&current_row);

                            let nif_con_str = con_accepted.as_ref().map(|(n, _)| n.as_str());
                            stmt_sub.execute(params![
                                ano as i64,
                                tipo,
                                nif_con_str,
                                if nome_con.is_empty() {
                                    None
                                } else {
                                    Some(&nome_con)
                                },
                                &nif_ben,
                                &nome_ben,
                                valor,
                                data_dec,
                                finalidade,
                                fundamento,
                            ])?;

                            upsert_entity(
                                &mut stmt_ent,
                                &mut stmt_name,
                                &nif_ben,
                                kind_ben,
                                &nome_ben,
                                "igf_subvencoes",
                                40,
                            )?;
                            if let Some((nif_con, kind_con)) = con_accepted {
                                upsert_entity(
                                    &mut stmt_ent,
                                    &mut stmt_name,
                                    &nif_con,
                                    kind_con,
                                    &nome_con,
                                    "igf_subvencoes",
                                    40,
                                )?;
                            }
                            stats.rows_kept += 1;
                        }
                        b"table" if in_first_table => {
                            break;
                        }
                        _ => {}
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => {
                    return Err(NifrsError::Ods(format!(
                        "XML inválido em {}: {e}",
                        ods_path.display()
                    )));
                }
                _ => {}
            }
        }
    }
    tx.commit()?;
    Ok(stats)
}

fn parse_igf_date(raw: &str) -> String {
    let s = raw.trim();
    if let Ok(d) = NaiveDate::parse_from_str(s, "%d/%m/%Y") {
        d.format("%Y-%m-%d").to_string()
    } else {
        s.to_string()
    }
}

fn build_fundamento(row: &[OdsCell]) -> Option<String> {
    let parts: Vec<&str> = [7, 8, 9]
        .into_iter()
        .filter_map(|i| row.get(i))
        .map(|c| c.text.trim())
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("Não existe"))
        .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}
