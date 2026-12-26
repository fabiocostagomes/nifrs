use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use chrono::NaiveDate;
use rusqlite::{Connection, params};

use crate::error::{NifrsError, Result};
use crate::ingest::common::{IngestStats, prepare_entity_stmts, upsert_entity};
use crate::nif::{
    NifParseOutcome, clean_entity_name, normalize_header, parse_collective_nif,
    redact_personal_nifs_in_text,
};

/// Normaliza um cabeçalho do EU FTS, removendo BOM UTF-8 e convertendo apóstrofos tipográficos
/// (`’`/`‘`) em apóstrofo ASCII (`'`), além de colapsar espaços duplos (ex.: `Commitment  total`).
fn normalize_eu_header(raw: &str) -> String {
    let no_bom = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let ascii_apos = no_bom.replace(['\u{2019}', '\u{2018}'], "'");
    normalize_header(&ascii_apos)
}

fn find_col(map: &HashMap<String, usize>, candidates: &[&str]) -> Option<usize> {
    for &cand in candidates {
        let key = normalize_eu_header(cand);
        if let Some(&idx) = map.get(&key) {
            return Some(idx);
        }
    }
    None
}

/// Faz parse de números no formato inglês do EU FTS (vírgula = milhares, ponto = decimal),
/// ex.: `"2,064,022.33"`, `"-425,604.00"`, `"0.00"`.
pub fn parse_en_number(raw: &str) -> Option<f64> {
    let trimmed = raw
        .trim_matches(|c: char| c.is_whitespace() || c == '\u{00A0}')
        .trim();
    if trimmed.is_empty() || trimmed == "-" || trimmed.eq_ignore_ascii_case("n/a") {
        return None;
    }
    let normalized = trimmed.replace([',', ' ', '\u{00A0}', '€'], "");
    normalized.parse::<f64>().ok()
}

/// Converte datas `DD/MM/YYYY` ou `YYYY-MM-DD` para ISO `YYYY-MM-DD`.
fn parse_eu_date(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "-" {
        return None;
    }
    if let Ok(d) = NaiveDate::parse_from_str(trimmed, "%d/%m/%Y") {
        return Some(d.format("%Y-%m-%d").to_string());
    }
    if let Some(prefix) = trimmed.get(..10)
        && let Ok(d) = NaiveDate::parse_from_str(prefix, "%Y-%m-%d")
    {
        return Some(d.format("%Y-%m-%d").to_string());
    }
    None
}

fn parse_yes_no(raw: &str) -> Option<i64> {
    let low = raw.trim().to_lowercase();
    match low.as_str() {
        "yes" | "y" | "1" | "true" => Some(1),
        "no" | "n" | "0" | "false" => Some(0),
        _ => None,
    }
}

fn opt_text(rec: &csv::StringRecord, idx: Option<usize>) -> Option<String> {
    let raw = idx.and_then(|i| rec.get(i))?.trim();
    if raw.is_empty() || raw == "-" || raw.eq_ignore_ascii_case("n/a - not applicable") {
        None
    } else {
        let collapsed = raw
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
}

/// Limpa a designação do beneficiário proveniente do SAP da Comissão Europeia:
/// remove sufixos de sigla separados por `*` (ex.: `"UNIVERSIDADE DE AVEIRO*"` ou `"AMA IP*AMA IP"`).
fn clean_eu_beneficiary_name(raw: &str) -> String {
    let base = raw.split('*').next().unwrap_or(raw);
    clean_entity_name(base)
}

/// Aplica redação RGPD de NIFs singulares em texto livre do EU FTS, preservando códigos de projeto
/// europeus (`project_id` e identificadores Horizon Europe / CERV de 9 dígitos com prefixo `101`,
/// que ocasionalmente passam o dígito de controlo Mod 11 por coincidência numérica).
pub fn redact_eu_fts_text(raw: &str, project_id: Option<&str>) -> String {
    if !raw.bytes().any(|b| b.is_ascii_digit()) {
        return raw.to_string();
    }
    let pid_trimmed = project_id.map(str::trim).filter(|s| !s.is_empty());
    let mut placeholders: Vec<(String, String)> = Vec::new();
    let mut working = raw.to_string();

    if let Some(pid) = pid_trimmed
        && pid.len() == 9
        && pid.bytes().all(|b| b.is_ascii_digit())
        && working.contains(pid)
    {
        let token = "__NIFRS_EU_PID_0__".to_string();
        working = working.replace(pid, &token);
        placeholders.push((token, pid.to_string()));
    }

    // Protege ainda IDs Horizon Europe / CERV (`101xxxxxx`) no início ou delimitados por fronteira de token
    let bytes = working.as_bytes();
    let mut protected = String::with_capacity(working.len());
    let mut i = 0;
    let mut seq = 1usize;
    while i < bytes.len() {
        if i + 9 <= bytes.len()
            && &bytes[i..i + 3] == b"101"
            && bytes[i..i + 9].iter().all(|b| b.is_ascii_digit())
            && (i == 0 || !bytes[i - 1].is_ascii_digit())
            && (i + 9 == bytes.len() || !bytes[i + 9].is_ascii_digit())
        {
            let original = working[i..i + 9].to_string();
            let token = format!("__NIFRS_EU_PID_{seq}__");
            seq += 1;
            protected.push_str(&token);
            placeholders.push((token, original));
            i += 9;
        } else {
            let ch = working[i..].chars().next().unwrap();
            protected.push(ch);
            i += ch.len_utf8();
        }
    }

    let mut redacted = redact_personal_nifs_in_text(&protected);
    for (token, original) in placeholders {
        redacted = redacted.replace(&token, &original);
    }
    redacted
}

/// Faz ingestão em streaming de um ficheiro CSV anual do EU Financial Transparency System (FTS),
/// filtrando apenas beneficiários em `Portugal` com NIF/NIPC português coletivo ou público válido.
///
/// Suporta as 3 gerações de esquema da Comissão Europeia (`2007–2013`, `2014–2023`, `2024–2025`),
/// BOM UTF-8, campos citados multilinha (RFC 4180) e resolução `VAT` → fallback `Main registration`.
pub fn ingest_eu_fts_csv(conn: &mut Connection, csv_path: &Path, ano: u16) -> Result<IngestStats> {
    let file = File::open(csv_path)?;
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(true)
        .flexible(true)
        .from_reader(BufReader::with_capacity(128 * 1024, file));

    let headers = rdr.headers()?.clone();
    let mut hmap: HashMap<String, usize> = HashMap::with_capacity(headers.len());
    for (idx, h) in headers.iter().enumerate() {
        let norm = normalize_eu_header(h);
        if !norm.is_empty() {
            hmap.entry(norm).or_insert(idx);
        }
    }

    let col_year = find_col(&hmap, &["year"]);
    let col_budget = find_col(&hmap, &["budget"]);
    let col_lc = find_col(&hmap, &["reference of the legal commitment (lc)"]);
    let col_ref_budget = find_col(&hmap, &["reference (budget)"]);
    let col_name = find_col(&hmap, &["name of beneficiary"]);
    let col_main_reg = find_col(
        &hmap,
        &[
            "main registration number of beneficiary",
            "recipient main registration number",
        ],
    );
    let col_vat = find_col(&hmap, &["vat number of beneficiary"]);
    let col_nfpo = find_col(&hmap, &["not-for-profit organisation (nfpo)"]);
    let col_ngo = find_col(&hmap, &["non-governmental organisation (ngo)"]);
    let col_coord = find_col(&hmap, &["coordinator"]);
    let col_address = find_col(&hmap, &["address"]);
    let col_city = find_col(&hmap, &["city"]);
    let col_postal = find_col(&hmap, &["postal code"]);
    let col_country = find_col(&hmap, &["beneficiary country"]);
    let col_nuts2 = find_col(&hmap, &["nuts2"]);
    let col_benef_contracted = find_col(&hmap, &["beneficiary's contracted amount (eur)"]);
    let col_benef_est_contracted =
        find_col(&hmap, &["beneficiary's estimated contracted amount (eur)"]);
    let col_benef_consumed = find_col(&hmap, &["beneficiary's estimated consumed amount (eur)"]);
    let col_commit_total = find_col(&hmap, &["commitment total amount (eur) (a+b)"]);
    let col_expense = find_col(&hmap, &["expense type"]);
    let col_call_id = find_col(&hmap, &["call id", "call for proposals reference"]);
    let col_project_id = find_col(&hmap, &["project id", "project / contract reference"]);
    let col_acronym = find_col(&hmap, &["project acronym", "project / contract acronym"]);
    let col_subject = find_col(&hmap, &["subject of grant or contract"]);
    let col_dept = find_col(&hmap, &["responsible department"]);
    let col_budget_line = find_col(&hmap, &["budget line number"]);
    let col_programme = find_col(&hmap, &["programme name"]);
    let col_benef_type = find_col(&hmap, &["beneficiary type"]);
    let col_start_date = find_col(&hmap, &["project start date"]);
    let col_end_date = find_col(&hmap, &["project end date"]);
    let col_contract_type = find_col(&hmap, &["type of contract*", "type of contract"]);
    let col_mgmt_type = find_col(&hmap, &["management type"]);

    if col_country.is_none() || (col_vat.is_none() && col_main_reg.is_none()) {
        return Err(NifrsError::Other(format!(
            "Ficheiro EU FTS inválido (cabeçalhos obrigatórios ausentes: país/NIF) em {}",
            csv_path.display()
        )));
    }

    let mut stats = IngestStats::default();
    let mut record = csv::StringRecord::new();

    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt_ins = tx.prepare(
            r#"
            INSERT INTO eu_fts_grants (
                ano, nif, nome_beneficiario, ref_compromisso_legal, ref_orcamento,
                orcamento, programa, departamento, linha_orcamental, tipo_despesa,
                tipo_contrato, tipo_gestao, tipo_beneficiario, nfpo, ngo, coordenador,
                call_id, project_id, acronimo, assunto, data_inicio, data_fim,
                montante_contratado, montante_estimado, montante_consumido, compromisso_total,
                morada, cidade, codigo_postal, nuts2
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5,
                ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15, ?16,
                ?17, ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26,
                ?27, ?28, ?29, ?30
            )
            "#,
        )?;

        while rdr.read_record(&mut record)? {
            // Filtragem rápida em streaming apenas para Portugal
            let country = col_country
                .and_then(|i| record.get(i))
                .map(str::trim)
                .unwrap_or("");
            if !country.eq_ignore_ascii_case("portugal") {
                continue;
            }

            stats.rows_total += 1;

            // Regra validada na Fase 0: tentar VAT primeiro (mais atualizado em reorganizações
            // e presente em 2007–2025) e usar Main registration number como fallback.
            let raw_vat = col_vat.and_then(|i| record.get(i)).unwrap_or("");
            let raw_reg = col_main_reg.and_then(|i| record.get(i)).unwrap_or("");

            let vat_res = parse_collective_nif(raw_vat);
            let resolved = match vat_res {
                NifParseOutcome::Accepted { nif, kind } => Some((nif, kind)),
                _ => match parse_collective_nif(raw_reg) {
                    NifParseOutcome::Accepted { nif, kind } => Some((nif, kind)),
                    NifParseOutcome::FilteredPersonal => {
                        stats.rows_filtered_rgpd += 1;
                        None
                    }
                    NifParseOutcome::InvalidOrNonPt => {
                        if vat_res == NifParseOutcome::FilteredPersonal {
                            stats.rows_filtered_rgpd += 1;
                        }
                        None
                    }
                },
            };

            let Some((nif, kind)) = resolved else {
                continue;
            };

            let row_year = col_year
                .and_then(|i| record.get(i))
                .and_then(|s| s.trim().parse::<i64>().ok())
                .unwrap_or(ano as i64);

            let project_id = opt_text(&record, col_project_id);
            let raw_name = opt_text(&record, col_name);
            let nome_beneficiario = raw_name
                .as_deref()
                .map(|n| redact_eu_fts_text(&clean_eu_beneficiary_name(n), project_id.as_deref()));

            let assunto = opt_text(&record, col_subject)
                .map(|s| redact_eu_fts_text(&s, project_id.as_deref()));
            let morada = opt_text(&record, col_address)
                .map(|s| redact_eu_fts_text(&s, project_id.as_deref()));

            let montante_contratado = col_benef_contracted
                .and_then(|i| record.get(i))
                .and_then(parse_en_number);
            let montante_estimado = col_benef_est_contracted
                .and_then(|i| record.get(i))
                .and_then(parse_en_number);
            let montante_consumido = col_benef_consumed
                .and_then(|i| record.get(i))
                .and_then(parse_en_number);
            let compromisso_total = col_commit_total
                .and_then(|i| record.get(i))
                .and_then(parse_en_number);

            stmt_ins.execute(params![
                row_year,
                &nif,
                &nome_beneficiario,
                opt_text(&record, col_lc),
                opt_text(&record, col_ref_budget),
                opt_text(&record, col_budget),
                opt_text(&record, col_programme),
                opt_text(&record, col_dept),
                opt_text(&record, col_budget_line),
                opt_text(&record, col_expense),
                opt_text(&record, col_contract_type),
                opt_text(&record, col_mgmt_type),
                opt_text(&record, col_benef_type),
                col_nfpo.and_then(|i| record.get(i)).and_then(parse_yes_no),
                col_ngo.and_then(|i| record.get(i)).and_then(parse_yes_no),
                col_coord.and_then(|i| record.get(i)).and_then(parse_yes_no),
                opt_text(&record, col_call_id),
                &project_id,
                opt_text(&record, col_acronym),
                &assunto,
                col_start_date
                    .and_then(|i| record.get(i))
                    .and_then(parse_eu_date),
                col_end_date
                    .and_then(|i| record.get(i))
                    .and_then(parse_eu_date),
                montante_contratado,
                montante_estimado,
                montante_consumido,
                compromisso_total,
                &morada,
                opt_text(&record, col_city),
                opt_text(&record, col_postal),
                opt_text(&record, col_nuts2),
            ])?;

            // Prioridade 70 em entidade_nomes para evitar sobrepor nomes oficiais PT
            // com eventuais truncagens de 35 caracteres do SAP da Comissão Europeia.
            upsert_entity(
                &mut stmt_ent,
                &mut stmt_name,
                &nif,
                kind,
                nome_beneficiario.as_deref().unwrap_or(""),
                "eu_fts",
                70,
            )?;

            stats.rows_kept += 1;
        }
    }
    tx.commit()?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::init_schema;
    use std::io::Write;

    #[test]
    fn parses_english_amounts_and_preserves_horizon_project_ids() {
        assert_eq!(parse_en_number("2,064,022.33"), Some(2_064_022.33));
        assert_eq!(parse_en_number("-425,604.00"), Some(-425_604.0));
        assert_eq!(parse_en_number("-"), None);

        // Datas malformadas ou com caracteres UTF-8 multibyte nunca causam panic
        assert_eq!(parse_eu_date("01/01/2025"), Some("2025-01-01".to_string()));
        assert_eq!(
            parse_eu_date("2025-01-15T00:00:00Z"),
            Some("2025-01-15".to_string())
        );
        assert_eq!(parse_eu_date("2025-01-€"), None);

        // 101213727 passa Mod 11 como se fosse NIF singular 1xx, mas é um ID Horizon Europe
        assert_eq!(
            redact_eu_fts_text("101213727 - PIXEUROPE", Some("101213727")),
            "101213727 - PIXEUROPE"
        );
        // NIF pessoal real no meio de texto livre continua a ser redigido
        assert_eq!(
            redact_eu_fts_text("101213727 - contacto 215123140", Some("101213727")),
            "101213727 - contacto [NIF-RGPD]"
        );
    }

    #[test]
    fn ingests_eu_fts_with_bom_unicode_apostrophe_multiline_and_vat_priority() {
        let csv_content = concat!(
            "\u{FEFF}Year,Budget,Reference of the Legal Commitment (LC),Reference (Budget),",
            "Name of beneficiary,Main registration number of beneficiary,VAT number of beneficiary,",
            "Not-for-profit organisation (NFPO),Non-governmental organisation (NGO),Coordinator,",
            "Address,City,Postal code,Beneficiary country,NUTS2,",
            "Beneficiary\u{2019}s contracted amount (EUR),Beneficiary\u{2019}s estimated contracted amount (EUR),",
            "Beneficiary\u{2019}s estimated consumed amount (EUR),Commitment  total amount (EUR) (A+B),",
            "Expense type,Call ID,Project ID,Project Acronym,Subject of grant or contract,",
            "Responsible department,Budget line number,Programme name,Beneficiary type,",
            "Project start date,Project end date,Type of contract*,Management type\n",
            // Registo 1: PT com VAT diferente de Main Reg -> deve escolher VAT (510265006)
            "2025,EU,LC.1,LC.1.1,\"ANQEP IP*ANQEP\",508208327,PT510265006,Yes,No,Yes,",
            "\"Av. 24 de Julho\nLisboa\",Lisboa,1200-869,Portugal,Lisboa,",
            "\"1,234,567.89\",\"1,234,567.89\",\"500,000.00\",\"2,000,000.00\",",
            "Operational,HORIZON-2025,101213727,PIXEU,\"101213727 - PIXEUROPE\",",
            "REA,01.02,Horizon Europe,Other public bodies,01/01/2025,31/12/2028,Action Grant,Direct management\n",
            // Registo 2: PT só com Main Reg (sem VAT) -> fallback Main Reg (501389660)
            "2025,EU,LC.2,LC.2.1,\"LNEC*\",501389660,-,No,No,No,",
            "Av. do Brasil,Lisboa,1700-066,Portugal,Lisboa,",
            "\"48,675.00\",-,\"0.00\",\"48,675.00\",",
            "Operational,-,870635,DE4A,Infraestrutura,REA,01.02,Horizon 2020,Other public bodies,01/03/2025,31/12/2026,Grant,Direct\n",
            // Registo 3: Outro país -> ignorado
            "2025,EU,LC.3,LC.3.1,FOREIGN ORG,501373357,DE123456789,No,No,No,",
            "Berlin,Berlin,10115,Germany,DE30,\"100,000.00\",\"100,000.00\",\"50,000.00\",\"100,000.00\",",
            "Operational,-,-,-,Other,REA,01.02,Horizon Europe,Private,01/01/2025,31/12/2025,Grant,Direct\n",
            // Registo 4: NIF pessoal PT -> filtrado RGPD
            "2025,EU,LC.4,LC.4.1,PESSOA SINGULAR,215123140,-,No,No,No,",
            "Rua X,Porto,4000-001,Portugal,Norte,\"10,000.00\",\"10,000.00\",\"5,000.00\",\"10,000.00\",",
            "Operational,-,-,-,Personal,REA,01.02,Erasmus+,Private Persons,01/01/2025,31/12/2025,Grant,Direct\n"
        );

        let dir = std::env::temp_dir().join(format!("nifrs_eu_fts_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let csv_path = dir.join("test_eu_fts.csv");
        let mut f = File::create(&csv_path).unwrap();
        f.write_all(csv_content.as_bytes()).unwrap();

        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        let stats = ingest_eu_fts_csv(&mut conn, &csv_path, 2025).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(stats.rows_total, 3);
        assert_eq!(stats.rows_kept, 2);
        assert_eq!(stats.rows_filtered_rgpd, 1);

        let (nif1, nome1, contracted1, consumed1, assunto1, start1): (
            String,
            String,
            f64,
            f64,
            String,
            String,
        ) = conn
            .query_row(
                "SELECT nif, nome_beneficiario, montante_contratado, montante_consumido, assunto, data_inicio FROM eu_fts_grants WHERE ref_compromisso_legal = 'LC.1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .unwrap();
        assert_eq!(nif1, "510265006");
        assert_eq!(nome1, "ANQEP IP");
        assert!((contracted1 - 1_234_567.89).abs() < 1e-6);
        assert!((consumed1 - 500_000.0).abs() < 1e-6);
        assert_eq!(assunto1, "101213727 - PIXEUROPE");
        assert_eq!(start1, "2025-01-01");

        let nif2: String = conn
            .query_row(
                "SELECT nif FROM eu_fts_grants WHERE ref_compromisso_legal = 'LC.2'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(nif2, "501389660");
    }

    #[test]
    fn rejects_csv_missing_required_eu_fts_headers() {
        let dir = std::env::temp_dir().join(format!("nifrs_eu_fts_bad_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let csv_path = dir.join("bad.csv");
        std::fs::write(&csv_path, "status\ntemporarily unavailable\n").unwrap();

        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        let res = ingest_eu_fts_csv(&mut conn, &csv_path, 2025);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(res.is_err());
    }
}
