//! Ingestão em streaming de 1 passe do GLEIF *Golden Copy* (`lei2.csv.zip` + `rr.csv.zip` + opcional `bic-lei.csv.zip`).
//!
//! Algoritmo de baixo consumo de RAM (< 100 MB, sem descomprimir os 4,9 GB do `lei2` para disco):
//! 1. (Opcional) Carrega `bic-lei` (~366 KB) para mapa `LEI -> BICs`.
//! 2. Lê `rr.csv.zip` (~23,5 MB) em streaming: guarda arestas `ACTIVE` e o conjunto de LEIs participantes em `rr` (`HashSet<[u8; 20]>`).
//! 3. Lê `lei2.csv.zip` (~495 MB) em 1 único passe com `ByteRecord` (zero alocações UTF-8 para ~3,52M linhas não-PT fora de `rr`):
//!    - Entidades em Portugal (`Country == "PT"`): aplica `parse_collective_nif` + proteção RGPD (`FilteredPersonal` e `SOLE_PROPRIETOR` sem NIPC coletivo são excluídos) e grava em `gleif_entidades` (+ `entidades`/`entidade_nomes` quando há NIPC coletivo).
//!    - Entidades estrangeiras presentes em `rr`: guarda um mini-registo em memória.
//! 4. Filtra as arestas `rr` que envolvem pelo menos um LEI português (~3 085 relações), persiste apenas as contrapartes estrangeiras referenciadas (~608 entidades) em `gleif_entidades` (`is_pt = 0`) e grava as relações em `gleif_relacoes`.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use chrono::NaiveDate;
use rusqlite::{Connection, params};
use zip::ZipArchive;

use crate::error::{NifrsError, Result};
use crate::ingest::common::{IngestStats, prepare_entity_stmts, upsert_entity};
use crate::nif::{
    NifParseOutcome, clean_entity_name, parse_collective_nif, redact_personal_nifs_in_text,
};

type LeiKey = [u8; 20];

struct RawEdge {
    child: LeiKey,
    parent: LeiKey,
    rel_type: String,
    rel_status: String,
    reg_status: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    ownership_pct: Option<f64>,
}

struct ForeignEntityMini {
    legal_name: String,
    country: String,
    entity_status: Option<String>,
    registration_status: Option<String>,
    entity_category: Option<String>,
    legal_form_elf: Option<String>,
    legal_city: Option<String>,
}

fn parse_lei_key(bytes: &[u8]) -> Option<LeiKey> {
    let trimmed = trim_ascii_bytes(bytes);
    if trimmed.len() != 20 || !trimmed.iter().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let mut key = [0u8; 20];
    for (dst, &src) in key.iter_mut().zip(trimmed.iter()) {
        *dst = src.to_ascii_uppercase();
    }
    Some(key)
}

fn trim_ascii_bytes(mut s: &[u8]) -> &[u8] {
    while let Some(&first) = s.first() {
        if first.is_ascii_whitespace() {
            s = &s[1..];
        } else {
            break;
        }
    }
    while let Some(&last) = s.last() {
        if last.is_ascii_whitespace() {
            s = &s[..s.len() - 1];
        } else {
            break;
        }
    }
    s
}

fn key_to_str(key: &LeiKey) -> &str {
    // Garantido ASCII alfanumérico em `parse_lei_key`
    std::str::from_utf8(key).unwrap_or("")
}

fn parse_iso_date_prefix(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let prefix = trimmed.get(..10)?;
    NaiveDate::parse_from_str(prefix, "%Y-%m-%d")
        .ok()
        .map(|d| d.format("%Y-%m-%d").to_string())
}

fn opt_clean_str(rec: &csv::ByteRecord, idx: Option<usize>) -> Option<String> {
    let bytes = idx.and_then(|i| rec.get(i))?;
    let trimmed = trim_ascii_bytes(bytes);
    if trimmed.is_empty() || trimmed == b"-" {
        return None;
    }
    let s = String::from_utf8_lossy(trimmed);
    let collapsed = s
        .replace('\u{00A0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.is_empty() || collapsed == "-" {
        None
    } else {
        Some(collapsed)
    }
}

fn opt_str_from_string_rec(rec: &csv::StringRecord, idx: Option<usize>) -> Option<String> {
    let s = idx.and_then(|i| rec.get(i))?.trim();
    if s.is_empty() || s == "-" {
        None
    } else {
        Some(s.to_string())
    }
}

fn find_csv_entry_index<R: std::io::Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<usize> {
    for i in 0..archive.len() {
        let entry = archive.by_index(i)?;
        if !entry.is_dir() && entry.name().to_lowercase().ends_with(".csv") {
            return Ok(i);
        }
    }
    Err(NifrsError::Other(
        "Nenhum ficheiro .csv encontrado dentro do arquivo ZIP GLEIF".into(),
    ))
}

fn load_bic_lei_map(path: &Path) -> Result<HashMap<LeiKey, String>> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))?;
    let csv_idx = find_csv_entry_index(&mut archive)?;
    let entry = archive.by_index(csv_idx)?;

    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(BufReader::with_capacity(64 * 1024, entry));

    let headers = rdr.headers()?.clone();
    let mut lei_col = None;
    let mut bic_col = None;
    for (idx, h) in headers.iter().enumerate() {
        let clean = h.strip_prefix('\u{FEFF}').unwrap_or(h).trim();
        if clean.eq_ignore_ascii_case("LEI") {
            lei_col = Some(idx);
        } else if clean.eq_ignore_ascii_case("BIC") {
            bic_col = Some(idx);
        }
    }
    let (Some(lei_col), Some(bic_col)) = (lei_col, bic_col) else {
        return Err(NifrsError::Other(format!(
            "Ficheiro BIC-LEI inválido (colunas LEI/BIC ausentes) em {}",
            path.display()
        )));
    };

    let mut grouped: HashMap<LeiKey, Vec<String>> = HashMap::new();
    let mut rec = csv::StringRecord::new();
    while rdr.read_record(&mut rec)? {
        let Some(lei_raw) = rec.get(lei_col) else {
            continue;
        };
        let Some(bic_raw) = rec.get(bic_col).map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let Some(key) = parse_lei_key(lei_raw.as_bytes()) else {
            continue;
        };
        let list = grouped.entry(key).or_default();
        if !list.iter().any(|b| b == bic_raw) {
            list.push(bic_raw.to_string());
        }
    }

    Ok(grouped
        .into_iter()
        .map(|(k, v)| (k, v.join(", ")))
        .collect())
}

fn load_rr_edges(path: &Path) -> Result<(Vec<RawEdge>, HashSet<LeiKey>)> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))?;
    let csv_idx = find_csv_entry_index(&mut archive)?;
    let entry = archive.by_index(csv_idx)?;

    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(BufReader::with_capacity(128 * 1024, entry));

    let headers = rdr.headers()?.clone();
    let mut hmap: HashMap<String, usize> = HashMap::with_capacity(headers.len());
    for (idx, h) in headers.iter().enumerate() {
        let clean = h.strip_prefix('\u{FEFF}').unwrap_or(h).trim();
        hmap.entry(clean.to_string()).or_insert(idx);
    }

    let col_start = hmap.get("Relationship.StartNode.NodeID").copied();
    let col_end = hmap.get("Relationship.EndNode.NodeID").copied();
    let col_type = hmap.get("Relationship.RelationshipType").copied();
    let col_status = hmap.get("Relationship.RelationshipStatus").copied();
    if col_start.is_none() || col_end.is_none() || col_type.is_none() || col_status.is_none() {
        return Err(NifrsError::Other(format!(
            "Ficheiro GLEIF RR inválido (cabeçalhos obrigatórios ausentes) em {}",
            path.display()
        )));
    }
    let col_start = col_start.unwrap();
    let col_end = col_end.unwrap();
    let col_type = col_type.unwrap();
    let col_status = col_status.unwrap();

    let col_p1_start = hmap.get("Relationship.Period.1.startDate").copied();
    let col_p1_end = hmap.get("Relationship.Period.1.endDate").copied();
    let col_q1_amt = hmap
        .get("Relationship.Quantifiers.1.QuantifierAmount")
        .copied();
    let col_q1_units = hmap
        .get("Relationship.Quantifiers.1.QuantifierUnits")
        .copied();
    let col_reg_status = hmap.get("Registration.RegistrationStatus").copied();

    let mut edges = Vec::with_capacity(65_536);
    let mut rr_leis: HashSet<LeiKey> = HashSet::with_capacity(262_144);
    let mut rec = csv::StringRecord::new();

    while rdr.read_record(&mut rec)? {
        let status = rec.get(col_status).map(str::trim).unwrap_or("");
        if !status.eq_ignore_ascii_case("ACTIVE") {
            continue;
        }
        let Some(child) = rec.get(col_start).and_then(|s| parse_lei_key(s.as_bytes())) else {
            continue;
        };
        let Some(parent) = rec.get(col_end).and_then(|s| parse_lei_key(s.as_bytes())) else {
            continue;
        };
        let rel_type = rec.get(col_type).map(str::trim).unwrap_or("");
        if rel_type.is_empty() {
            continue;
        }

        let ownership_pct = opt_str_from_string_rec(&rec, col_q1_amt).and_then(|raw_amt| {
            let units = opt_str_from_string_rec(&rec, col_q1_units);
            if units
                .as_deref()
                .is_none_or(|u| u.eq_ignore_ascii_case("PERCENTAGE"))
            {
                raw_amt.parse::<f64>().ok()
            } else {
                None
            }
        });

        rr_leis.insert(child);
        rr_leis.insert(parent);
        edges.push(RawEdge {
            child,
            parent,
            rel_type: rel_type.to_string(),
            rel_status: "ACTIVE".to_string(),
            reg_status: opt_str_from_string_rec(&rec, col_reg_status),
            start_date: opt_str_from_string_rec(&rec, col_p1_start)
                .as_deref()
                .and_then(parse_iso_date_prefix),
            end_date: opt_str_from_string_rec(&rec, col_p1_end)
                .as_deref()
                .and_then(parse_iso_date_prefix),
            ownership_pct,
        });
    }

    Ok((edges, rr_leis))
}

/// Faz ingestão em streaming (1 passe) dos ficheiros Golden Copy GLEIF (`lei2.csv.zip`, opcional
/// `rr.csv.zip` e opcional `bic-lei.csv.zip`) para as tabelas `gleif_entidades` e `gleif_relacoes`.
pub fn ingest_gleif_golden_copy(
    conn: &mut Connection,
    lei2_zip_path: &Path,
    rr_zip_path: Option<&Path>,
    bic_lei_zip_path: Option<&Path>,
) -> Result<IngestStats> {
    let bic_map = match bic_lei_zip_path {
        Some(p) if p.is_file() => match load_bic_lei_map(p) {
            Ok(m) => m,
            Err(err) => {
                eprintln!("    [aviso] falha ao ler BIC-LEI ({err}) — a continuar sem BICs.");
                HashMap::new()
            }
        },
        _ => HashMap::new(),
    };

    let (raw_edges, rr_leis) = match rr_zip_path {
        Some(p) if p.is_file() => load_rr_edges(p)?,
        _ => (Vec::new(), HashSet::new()),
    };

    let file = File::open(lei2_zip_path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))?;
    let csv_idx = find_csv_entry_index(&mut archive)?;
    let entry = archive.by_index(csv_idx)?;

    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(BufReader::with_capacity(256 * 1024, entry));

    let headers = rdr.headers()?.clone();
    let mut hmap: HashMap<String, usize> = HashMap::with_capacity(headers.len());
    for (idx, h) in headers.iter().enumerate() {
        let clean = h.strip_prefix('\u{FEFF}').unwrap_or(h).trim();
        hmap.entry(clean.to_string()).or_insert(idx);
    }

    let col_lei = hmap.get("LEI").copied();
    let col_name = hmap.get("Entity.LegalName").copied();
    let col_country = hmap.get("Entity.LegalAddress.Country").copied();
    let col_ra_id = hmap
        .get("Entity.RegistrationAuthority.RegistrationAuthorityEntityID")
        .copied();
    if col_lei.is_none() || col_name.is_none() || col_country.is_none() || col_ra_id.is_none() {
        return Err(NifrsError::Other(format!(
            "Ficheiro GLEIF LEI2 inválido (cabeçalhos obrigatórios ausentes) em {}",
            lei2_zip_path.display()
        )));
    }
    let col_lei = col_lei.unwrap();
    let col_name = col_name.unwrap();
    let col_country = col_country.unwrap();
    let col_ra_id = col_ra_id.unwrap();

    let col_val_ra_id = hmap
        .get("Registration.ValidationAuthority.ValidationAuthorityEntityID")
        .copied();
    let col_addr1 = hmap.get("Entity.LegalAddress.FirstAddressLine").copied();
    let col_addr2 = hmap
        .get("Entity.LegalAddress.AdditionalAddressLine.1")
        .copied();
    let col_city = hmap.get("Entity.LegalAddress.City").copied();
    let col_region = hmap.get("Entity.LegalAddress.Region").copied();
    let col_postal = hmap.get("Entity.LegalAddress.PostalCode").copied();
    let col_hq_addr1 = hmap
        .get("Entity.HeadquartersAddress.FirstAddressLine")
        .copied();
    let col_hq_addr2 = hmap
        .get("Entity.HeadquartersAddress.AdditionalAddressLine.1")
        .copied();
    let col_hq_city = hmap.get("Entity.HeadquartersAddress.City").copied();
    let col_hq_postal = hmap.get("Entity.HeadquartersAddress.PostalCode").copied();
    let col_hq_country = hmap.get("Entity.HeadquartersAddress.Country").copied();
    let col_cat = hmap.get("Entity.EntityCategory").copied();
    let col_elf = hmap.get("Entity.LegalForm.EntityLegalFormCode").copied();
    let col_ent_status = hmap.get("Entity.EntityStatus").copied();
    let col_creation = hmap.get("Entity.EntityCreationDate").copied();
    let col_init_reg = hmap.get("Registration.InitialRegistrationDate").copied();
    let col_last_upd = hmap.get("Registration.LastUpdateDate").copied();
    let col_reg_status = hmap.get("Registration.RegistrationStatus").copied();

    let mut stats = IngestStats::default();
    let mut pt_leis: HashSet<LeiKey> = HashSet::with_capacity(24_000);
    let mut excluded_rgpd_leis: HashSet<LeiKey> = HashSet::new();
    let mut foreign_map: HashMap<LeiKey, ForeignEntityMini> = HashMap::with_capacity(65_536);
    let mut rec = csv::ByteRecord::new();

    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt_gleif = tx.prepare(
            r#"
            INSERT OR REPLACE INTO gleif_entidades (
                lei, nif, legal_name, country, entity_status, registration_status,
                entity_category, legal_form_elf, legal_address, legal_city,
                legal_region, legal_postal_code, hq_address, hq_city,
                hq_postal_code, hq_country, creation_date, initial_reg_date,
                last_update_date, bic, is_pt
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14,
                ?15, ?16, ?17, ?18,
                ?19, ?20, ?21
            )
            "#,
        )?;
        let mut stmt_rel = tx.prepare(
            r#"
            INSERT OR IGNORE INTO gleif_relacoes (
                child_lei, parent_lei, rel_type, rel_status, reg_status,
                start_date, end_date, ownership_pct
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
        )?;

        while rdr.read_byte_record(&mut rec)? {
            let Some(lei_bytes) = rec.get(col_lei) else {
                continue;
            };
            let Some(lei_key) = parse_lei_key(lei_bytes) else {
                continue;
            };

            let country_bytes = rec
                .get(col_country)
                .map(trim_ascii_bytes)
                .unwrap_or_default();
            let is_pt = country_bytes.eq_ignore_ascii_case(b"PT");

            if is_pt {
                stats.rows_total += 1;

                let raw_ra = rec
                    .get(col_ra_id)
                    .map(|b| String::from_utf8_lossy(b))
                    .unwrap_or_default();
                let raw_val_ra = col_val_ra_id
                    .and_then(|i| rec.get(i))
                    .map(|b| String::from_utf8_lossy(b))
                    .unwrap_or_default();

                let ra_outcome = parse_collective_nif(&raw_ra);
                let resolved_nif = match ra_outcome {
                    NifParseOutcome::Accepted { nif, kind } => Some((nif, kind)),
                    NifParseOutcome::FilteredPersonal => {
                        excluded_rgpd_leis.insert(lei_key);
                        stats.rows_filtered_rgpd += 1;
                        continue;
                    }
                    NifParseOutcome::InvalidOrNonPt => match parse_collective_nif(&raw_val_ra) {
                        NifParseOutcome::Accepted { nif, kind } => Some((nif, kind)),
                        NifParseOutcome::FilteredPersonal => {
                            excluded_rgpd_leis.insert(lei_key);
                            stats.rows_filtered_rgpd += 1;
                            continue;
                        }
                        NifParseOutcome::InvalidOrNonPt => None,
                    },
                };

                let entity_category = opt_clean_str(&rec, col_cat);
                // Proteção RGPD: excluir empresários em nome individual (SOLE_PROPRIETOR) sem NIPC coletivo válido
                if resolved_nif.is_none()
                    && entity_category
                        .as_deref()
                        .is_some_and(|c| c.eq_ignore_ascii_case("SOLE_PROPRIETOR"))
                {
                    excluded_rgpd_leis.insert(lei_key);
                    stats.rows_filtered_rgpd += 1;
                    continue;
                }

                let raw_name = opt_clean_str(&rec, Some(col_name)).unwrap_or_default();
                let legal_name = redact_personal_nifs_in_text(&clean_entity_name(&raw_name));
                if legal_name.is_empty() {
                    continue;
                }

                let legal_address = combine_address(
                    opt_clean_str(&rec, col_addr1),
                    opt_clean_str(&rec, col_addr2),
                )
                .map(|a| redact_personal_nifs_in_text(&a));
                let legal_city =
                    opt_clean_str(&rec, col_city).map(|c| redact_personal_nifs_in_text(&c));
                let hq_address = combine_address(
                    opt_clean_str(&rec, col_hq_addr1),
                    opt_clean_str(&rec, col_hq_addr2),
                )
                .map(|a| redact_personal_nifs_in_text(&a));
                let hq_city =
                    opt_clean_str(&rec, col_hq_city).map(|c| redact_personal_nifs_in_text(&c));

                let nif_opt = resolved_nif.as_ref().map(|(n, _)| n.as_str());
                let bic = bic_map.get(&lei_key).map(String::as_str);

                stmt_gleif.execute(params![
                    key_to_str(&lei_key),
                    nif_opt,
                    &legal_name,
                    "PT",
                    opt_clean_str(&rec, col_ent_status),
                    opt_clean_str(&rec, col_reg_status),
                    &entity_category,
                    opt_clean_str(&rec, col_elf),
                    &legal_address,
                    &legal_city,
                    opt_clean_str(&rec, col_region),
                    opt_clean_str(&rec, col_postal),
                    &hq_address,
                    &hq_city,
                    opt_clean_str(&rec, col_hq_postal),
                    opt_clean_str(&rec, col_hq_country),
                    opt_clean_str(&rec, col_creation)
                        .as_deref()
                        .and_then(parse_iso_date_prefix),
                    opt_clean_str(&rec, col_init_reg)
                        .as_deref()
                        .and_then(parse_iso_date_prefix),
                    opt_clean_str(&rec, col_last_upd)
                        .as_deref()
                        .and_then(parse_iso_date_prefix),
                    bic,
                    1i64,
                ])?;

                if let Some((nif, kind)) = resolved_nif {
                    upsert_entity(
                        &mut stmt_ent,
                        &mut stmt_name,
                        &nif,
                        kind,
                        &legal_name,
                        "gleif",
                        22,
                    )?;
                }

                pt_leis.insert(lei_key);
                stats.rows_kept += 1;
            } else if rr_leis.contains(&lei_key) {
                let entity_category = opt_clean_str(&rec, col_cat);
                // Proteção RGPD: excluir também contrapartes estrangeiras ENI (SOLE_PROPRIETOR)
                if entity_category
                    .as_deref()
                    .is_some_and(|c| c.eq_ignore_ascii_case("SOLE_PROPRIETOR"))
                {
                    excluded_rgpd_leis.insert(lei_key);
                    stats.rows_filtered_rgpd += 1;
                    continue;
                }
                let raw_name = opt_clean_str(&rec, Some(col_name)).unwrap_or_default();
                let legal_name = redact_personal_nifs_in_text(&clean_entity_name(&raw_name));
                let country = String::from_utf8_lossy(country_bytes).to_uppercase();
                if !legal_name.is_empty() && !country.is_empty() {
                    foreign_map.insert(
                        lei_key,
                        ForeignEntityMini {
                            legal_name,
                            country,
                            entity_status: opt_clean_str(&rec, col_ent_status),
                            registration_status: opt_clean_str(&rec, col_reg_status),
                            entity_category,
                            legal_form_elf: opt_clean_str(&rec, col_elf),
                            legal_city: opt_clean_str(&rec, col_city)
                                .map(|c| redact_personal_nifs_in_text(&c)),
                        },
                    );
                }
            }
        }

        // Passo final em memória: grava apenas relações que envolvam LEIs PT e cujos dois extremos
        // sejam permitidos pelo filtro RGPD, bem como as respetivas contrapartes estrangeiras.
        let mut needed_foreign: HashSet<LeiKey> = HashSet::new();
        let mut kept_edges = Vec::new();

        for edge in raw_edges {
            if excluded_rgpd_leis.contains(&edge.child) || excluded_rgpd_leis.contains(&edge.parent)
            {
                continue;
            }
            let child_pt = pt_leis.contains(&edge.child);
            let parent_pt = pt_leis.contains(&edge.parent);
            if !child_pt && !parent_pt {
                continue;
            }
            if !child_pt {
                needed_foreign.insert(edge.child);
            }
            if !parent_pt {
                needed_foreign.insert(edge.parent);
            }
            kept_edges.push(edge);
        }

        for fk in needed_foreign {
            if let Some(mini) = foreign_map.remove(&fk) {
                let bic = bic_map.get(&fk).map(String::as_str);
                stmt_gleif.execute(params![
                    key_to_str(&fk),
                    Option::<&str>::None,
                    &mini.legal_name,
                    &mini.country,
                    &mini.entity_status,
                    &mini.registration_status,
                    &mini.entity_category,
                    &mini.legal_form_elf,
                    Option::<&str>::None,
                    &mini.legal_city,
                    Option::<&str>::None,
                    Option::<&str>::None,
                    Option::<&str>::None,
                    Option::<&str>::None,
                    Option::<&str>::None,
                    Option::<&str>::None,
                    Option::<&str>::None,
                    Option::<&str>::None,
                    Option::<&str>::None,
                    bic,
                    0i64,
                ])?;
            }
        }

        for edge in kept_edges {
            stmt_rel.execute(params![
                key_to_str(&edge.child),
                key_to_str(&edge.parent),
                &edge.rel_type,
                &edge.rel_status,
                &edge.reg_status,
                &edge.start_date,
                &edge.end_date,
                edge.ownership_pct,
            ])?;
        }
    }
    tx.commit()?;

    Ok(stats)
}

fn combine_address(line1: Option<String>, line2: Option<String>) -> Option<String> {
    match (line1, line2) {
        (Some(a), Some(b)) if !b.eq_ignore_ascii_case(&a) => Some(format!("{a}, {b}")),
        (Some(a), _) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::init_schema;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    fn write_single_csv_zip(path: &Path, entry_name: &str, content: &str) {
        let f = File::create(path).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        zw.start_file(entry_name, SimpleFileOptions::default())
            .unwrap();
        zw.write_all(content.as_bytes()).unwrap();
        zw.finish().unwrap();
    }

    #[test]
    fn ingests_gleif_one_pass_with_foreign_parent_bic_and_rgpd_filter() {
        let dir = std::env::temp_dir().join(format!("nifrs_gleif_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let lei2_zip = dir.join("lei2.csv.zip");
        let rr_zip = dir.join("rr.csv.zip");
        let bic_zip = dir.join("bic.csv.zip");

        let lei2_csv = concat!(
            "LEI,Entity.LegalName,Entity.LegalAddress.FirstAddressLine,Entity.LegalAddress.City,",
            "Entity.LegalAddress.Region,Entity.LegalAddress.Country,Entity.LegalAddress.PostalCode,",
            "Entity.RegistrationAuthority.RegistrationAuthorityEntityID,Entity.EntityCategory,",
            "Entity.LegalForm.EntityLegalFormCode,Entity.EntityStatus,Entity.EntityCreationDate,",
            "Registration.InitialRegistrationDate,Registration.LastUpdateDate,Registration.RegistrationStatus\n",
            // PT empresa válida com mãe no Luxemburgo
            "2138001DVMVYUP4PDJ22,\"INTERVISA - VIAGENS SA\",\"RUA DO OURO 10\",LISBOA,PT-11,PT,1100-060,500100144,GENERAL,DFE5,ACTIVE,1990-01-01T00:00:00Z,2018-01-01T00:00:00Z,2026-06-01T00:00:00Z,ISSUED\n",
            // PT SOLE_PROPRIETOR sem NIPC coletivo -> deve ser filtrado RGPD
            "213800SOLEPROPRIET01,\"JOAO SILVA ENI\",\"RUA X\",PORTO,PT-13,PT,4000-001,5386,SOLE_PROPRIETOR,8888,ACTIVE,2020-01-01T00:00:00Z,2020-01-01T00:00:00Z,2026-01-01T00:00:00Z,ISSUED\n",
            // PT NIF pessoal -> deve ser filtrado RGPD
            "213800PERSONALNIF002,\"MARIA SANTOS\",\"RUA Y\",PORTO,PT-13,PT,4000-002,215123140,GENERAL,8888,ACTIVE,2020-01-01T00:00:00Z,2020-01-01T00:00:00Z,2026-01-01T00:00:00Z,ISSUED\n",
            // Mãe estrangeira (LU) ligada em RR -> deve ser preservada com is_pt=0
            "213800141HC4V3X8R172,\"PESTANA INTERNATIONAL HOLDINGS S.A.\",\"RUE 1\",LUXEMBOURG,LU-LU,LU,L-1000,B12345,GENERAL,8888,ACTIVE,2010-01-01T00:00:00Z,2017-01-01T00:00:00Z,2026-05-01T00:00:00Z,ISSUED\n",
            // Empresa estrangeira sem ligação a PT -> NÃO deve entrar no SQLite
            "549300UNRELATEDDE001,\"UNRELATED GMBH\",\"STR 1\",BERLIN,DE-BE,DE,10115,HRB1,GENERAL,8888,ACTIVE,2010-01-01T00:00:00Z,2017-01-01T00:00:00Z,2026-05-01T00:00:00Z,ISSUED\n",
            // Contraparte estrangeira SOLE_PROPRIETOR ligada a PT -> deve ser excluída (entidade e relação)
            "549300FOREIGNENI0009,\"HANS MULLER ENI\",\"STR 2\",MUNICH,DE-BY,DE,80331,HRB2,SOLE_PROPRIETOR,8888,ACTIVE,2015-01-01T00:00:00Z,2018-01-01T00:00:00Z,2026-05-01T00:00:00Z,ISSUED\n"
        );
        let rr_csv = concat!(
            "Relationship.StartNode.NodeID,Relationship.EndNode.NodeID,Relationship.RelationshipType,",
            "Relationship.RelationshipStatus,Relationship.Period.1.startDate,Relationship.Period.1.endDate,",
            "Relationship.Quantifiers.1.QuantifierAmount,Relationship.Quantifiers.1.QuantifierUnits,Registration.RegistrationStatus\n",
            "2138001DVMVYUP4PDJ22,213800141HC4V3X8R172,IS_DIRECTLY_CONSOLIDATED_BY,ACTIVE,2022-01-01T00:00:00Z,,100.0,PERCENTAGE,PUBLISHED\n",
            "2138001DVMVYUP4PDJ22,213800PERSONALNIF002,IS_DIRECTLY_CONSOLIDATED_BY,ACTIVE,2022-01-01T00:00:00Z,,100.0,PERCENTAGE,PUBLISHED\n",
            "2138001DVMVYUP4PDJ22,549300FOREIGNENI0009,IS_DIRECTLY_CONSOLIDATED_BY,ACTIVE,2022-01-01T00:00:00Z,,100.0,PERCENTAGE,PUBLISHED\n",
            "549300UNRELATEDDE001,213800141HC4V3X8R172,IS_DIRECTLY_CONSOLIDATED_BY,ACTIVE,2022-01-01T00:00:00Z,,100.0,PERCENTAGE,PUBLISHED\n"
        );
        let bic_csv = "LEI,BIC\n2138001DVMVYUP4PDJ22,IVISPTPLXXX\n";

        write_single_csv_zip(&lei2_zip, "lei2.csv", lei2_csv);
        write_single_csv_zip(&rr_zip, "rr.csv", rr_csv);
        write_single_csv_zip(&bic_zip, "bic.csv", bic_csv);

        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        let stats =
            ingest_gleif_golden_copy(&mut conn, &lei2_zip, Some(&rr_zip), Some(&bic_zip)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(stats.rows_total, 3);
        assert_eq!(stats.rows_kept, 1);
        assert_eq!(stats.rows_filtered_rgpd, 3);

        // Apenas 2 entidades em gleif_entidades: a PT + a mãe LU (nunca a DE não relacionada)
        let total_gleif: i64 = conn
            .query_row("SELECT COUNT(*) FROM gleif_entidades", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total_gleif, 2);

        let bic: Option<String> = conn
            .query_row(
                "SELECT bic FROM gleif_entidades WHERE lei = '2138001DVMVYUP4PDJ22'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(bic.as_deref(), Some("IVISPTPLXXX"));

        // Apenas 1 relação (PT -> LU)
        let total_rels: i64 = conn
            .query_row("SELECT COUNT(*) FROM gleif_relacoes", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total_rels, 1);
    }
}
