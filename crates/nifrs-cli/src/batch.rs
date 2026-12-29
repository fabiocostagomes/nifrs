use crate::format;
use nifrs_core::query::Database;
use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

pub(super) fn cmd_batch(
    db_path: &Path,
    input: Option<PathBuf>,
    out_format: &str,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let content = match input {
        Some(path) if path.as_os_str() != "-" => fs::read_to_string(&path)?,
        _ => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf)?;
            buf
        }
    };
    let raw_nifs = parse_batch_input(&content);
    if raw_nifs.is_empty() {
        return Err(nifrs_core::error::NifrsError::Other(
            "Nenhum NIF encontrado na entrada.".into(),
        ));
    }

    let db = Database::open_readonly(db_path)?;
    let rows = db.batch_summaries(&raw_nifs)?;

    let effective_fmt = if as_json { "json" } else { out_format.trim() };
    match effective_fmt.to_lowercase().as_str() {
        "json" => println!("{}", serde_json::to_string_pretty(&rows)?),
        "table" => format::print_batch_table(&rows),
        "csv" => print!("{}", format::format_batch_csv(&rows)),
        other => {
            return Err(nifrs_core::error::NifrsError::Other(format!(
                "Formato inválido '{other}'. Valores válidos: csv, table, json"
            )));
        }
    }
    Ok(())
}

/// Extrai NIFs de texto livre (um por linha) ou CSV RFC 4180 (respeita aspas, separadores dentro
/// de campos entre aspas e registos multilinha; deteta cabeçalho `nif`/`nipc`).
fn parse_batch_input(raw: &str) -> Vec<String> {
    let cleaned = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let first_non_empty = cleaned.lines().map(str::trim).find(|l| !l.is_empty());
    let Some(first_line) = first_non_empty else {
        return Vec::new();
    };

    let sep = detect_csv_delimiter(first_line);
    let records = parse_csv_records(cleaned, sep);
    let mut iter = records
        .into_iter()
        .filter(|row| row.iter().any(|c| !c.trim().is_empty()));
    let Some(first_cols) = iter.next() else {
        return Vec::new();
    };

    let mut nif_col_idx: Option<usize> = None;
    let is_header = first_cols.iter().enumerate().any(|(idx, col)| {
        let low = col.trim().to_lowercase();
        if matches!(
            low.as_str(),
            "nif" | "nipc" | "nif_entidade" | "entidade_nif" | "tax_id"
        ) {
            nif_col_idx = Some(idx);
            true
        } else {
            false
        }
    });

    let mut out = Vec::new();
    if !is_header && let Some(tok) = extract_row_nif(&first_cols, nif_col_idx) {
        out.push(tok);
    }
    for cols in iter {
        if let Some(tok) = extract_row_nif(&cols, nif_col_idx) {
            out.push(tok);
        }
    }
    out
}

/// Deteta o separador provável fora de aspas na primeira linha (prioridade `;`, `,`, `\t`).
fn detect_csv_delimiter(line: &str) -> char {
    let (mut semi, mut comma, mut tab) = (0usize, 0usize, 0usize);
    let mut in_quotes = false;
    for ch in line.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => semi += 1,
            ',' if !in_quotes => comma += 1,
            '\t' if !in_quotes => tab += 1,
            _ => {}
        }
    }
    if semi >= comma && semi >= tab && semi > 0 {
        ';'
    } else if tab > comma && tab > 0 {
        '\t'
    } else {
        ','
    }
}

/// Parser CSV compatível com RFC 4180 (aspas, aspas duplas escapadas `""` e quebras de linha entre aspas).
fn parse_csv_records(input: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if field.trim().is_empty() => {
                    field.clear();
                    in_quotes = true;
                }
                c if c == sep => {
                    row.push(field.trim().to_string());
                    field.clear();
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(field.trim().to_string());
                    field.clear();
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(field.trim().to_string());
                    field.clear();
                    rows.push(std::mem::take(&mut row));
                }
                other => field.push(other),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field.trim().to_string());
        rows.push(row);
    }
    rows
}

fn extract_row_nif(cols: &[String], preferred_idx: Option<usize>) -> Option<String> {
    if let Some(idx) = preferred_idx {
        return cols
            .get(idx)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
    // Prefere primeira coluna que contenha 9 dígitos (ex.: "500391670" ou "PT500391670")
    for col in cols {
        let digits: String = col.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() == 9 {
            return Some(col.clone());
        }
    }
    cols.first()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_batch_csv_with_header_and_plain_lines() {
        let csv = "\u{FEFF}empresa;nif;notas\nAlfa;500391670;ok\nBeta;PT 504615947;teste\n";
        assert_eq!(parse_batch_input(csv), vec!["500391670", "PT 504615947"]);

        // Respeita vírgulas e quebras de linha dentro de campos entre aspas
        let quoted_csv = "empresa,nif,notas\n\"Alfa, SA\",501373357,\"nota\nmultilinha\"\n\"Beta \"\"PT\"\", Lda\",500391670,ok\n";
        assert_eq!(
            parse_batch_input(quoted_csv),
            vec!["501373357", "500391670"]
        );

        let plain = "500391670\n\n504615947\n";
        assert_eq!(parse_batch_input(plain), vec!["500391670", "504615947"]);
    }
}
