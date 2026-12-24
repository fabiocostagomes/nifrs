use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event;
use rusqlite::{Connection, Statement, params};
use zip::ZipArchive;

use crate::error::{NifrsError, Result};
use crate::ingest::common::{IngestStats, prepare_entity_stmts, upsert_entity};
use crate::nif::{NifParseOutcome, clean_entity_name, normalize_header, parse_collective_nif};

const CORRECAO_ART92_CATEGORIA: &str = "Correção Art.º 92.º CIRC";
const CORRECAO_ART92_BENEFICIO: &str = "Resultado da liquidação (Art.º 92.º do CIRC)";

#[derive(Debug, Clone)]
struct BenefitColumnMeta {
    imposto: String,
    sub_imposto: Option<String>,
    categoria: Option<String>,
    beneficio: String,
}

#[derive(Debug, Clone)]
struct SheetHeaderLayout {
    nif_col: usize,
    name_col: usize,
    retgs_col: Option<usize>,
    art92_col: Option<usize>,
    benefit_cols: HashMap<usize, BenefitColumnMeta>,
}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
struct TipoKey {
    imposto: String,
    sub_imposto: Option<String>,
    categoria: Option<String>,
    beneficio: String,
}

/// Faz ingestão em **streaming XML** de um ficheiro `.xlsx` de Benefícios Fiscais da AT
/// (`BF_1_<ANO>_beneficiarios_por_tipo_de_imposto_e_beneficio.xlsx` e formatos equivalentes `2015–2018`).
///
/// Processa todas as folhas de imposto (`IEC`, `ISV`, `IRC`, `IMT`, `IS`, `IUC`, `IVA`, `IMI`),
/// mantendo consumo de memória reduzido (< 40 MB mesmo em ficheiros de 47 MB / 85k×108 células).
pub fn ingest_at_beneficios_xlsx(
    conn: &mut Connection,
    xlsx_path: &Path,
    ano: u16,
) -> Result<IngestStats> {
    let file = File::open(xlsx_path)?;
    let mut archive = ZipArchive::new(BufReader::new(file))?;

    let shared_strings = read_shared_strings(&mut archive)?;
    let sheets = read_workbook_sheets(&mut archive)?;

    let mut stats = IngestStats::default();
    let mut tipo_cache: HashMap<TipoKey, i64> = HashMap::new();

    // Pré-carrega catálogo de tipos já existentes na BD (ex.: de anos anteriores já ingeridos)
    {
        let mut stmt = conn.prepare(
            "SELECT id, imposto, sub_imposto, categoria, beneficio FROM beneficios_fiscais_tipos",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                TipoKey {
                    imposto: r.get(1)?,
                    sub_imposto: r.get(2)?,
                    categoria: r.get(3)?,
                    beneficio: r.get(4)?,
                },
            ))
        })?;
        for row in rows {
            let (id, key) = row?;
            tipo_cache.insert(key, id);
        }
    }

    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt_tipo = tx.prepare(
            r#"
            INSERT INTO beneficios_fiscais_tipos (imposto, sub_imposto, categoria, beneficio)
            VALUES (?1, ?2, ?3, ?4)
            "#,
        )?;
        let mut stmt_bf = tx.prepare(
            r#"
            INSERT INTO beneficios_fiscais (ano, nif, tipo_id, valor, retgs)
            VALUES (?1, ?2, ?3, ?4, ?5)
            "#,
        )?;

        for (sheet_name, zip_target) in &sheets {
            let imposto = canonical_imposto_name(sheet_name);
            let Some(imposto) = imposto else {
                continue;
            };

            let Ok(entry) = archive.by_name(zip_target) else {
                continue;
            };

            ingest_sheet_stream(
                entry,
                &imposto,
                ano,
                &shared_strings,
                &mut tipo_cache,
                &mut stmt_tipo,
                &mut stmt_bf,
                &mut stmt_ent,
                &mut stmt_name,
                &mut stats,
            )?;
        }
    }
    tx.commit()?;

    Ok(stats)
}

/// Reconhece o nome canónico do imposto a partir do nome da folha Excel; ignora folhas de índice.
fn canonical_imposto_name(sheet_name: &str) -> Option<String> {
    let norm = normalize_header(sheet_name);
    if norm.is_empty() || norm.starts_with("ind") || norm.starts_with("índ") {
        return None;
    }
    let upper = sheet_name.trim().to_uppercase();
    match upper.as_str() {
        "IEC" | "ISV" | "IRC" | "IMT" | "IS" | "IUC" | "IVA" | "IMI" => Some(upper),
        _ => {
            if upper.contains("IRC") {
                Some("IRC".to_string())
            } else if upper.contains("IEC") {
                Some("IEC".to_string())
            } else if upper.contains("ISV") {
                Some("ISV".to_string())
            } else if upper.contains("IMT") {
                Some("IMT".to_string())
            } else if upper.contains("IUC") {
                Some("IUC".to_string())
            } else if upper.contains("IVA") {
                Some("IVA".to_string())
            } else if upper.contains("IMI") {
                Some("IMI".to_string())
            } else if upper == "SELO" || upper.contains("IMPOSTO DO SELO") {
                Some("IS".to_string())
            } else {
                Some(upper)
            }
        }
    }
}

fn read_shared_strings<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<Vec<String>> {
    let entry = match archive.by_name("xl/sharedStrings.xml") {
        Ok(e) => e,
        Err(_) => return Ok(Vec::new()),
    };

    let mut reader = Reader::from_reader(BufReader::with_capacity(128 * 1024, entry));
    reader.config_mut().trim_text(false);

    let mut strings = Vec::with_capacity(65_536);
    let mut buf = Vec::with_capacity(8192);
    let mut in_si = false;
    let mut in_t = false;
    let mut current = String::new();

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"si" => {
                    in_si = true;
                    current.clear();
                }
                b"t" if in_si => {
                    in_t = true;
                }
                _ => {}
            },
            Ok(Event::Text(e)) if in_si && in_t => {
                if let Ok(text) = e.unescape() {
                    current.push_str(&text);
                }
            }
            Ok(Event::CData(e)) if in_si && in_t => {
                if let Ok(text) = std::str::from_utf8(e.as_ref()) {
                    current.push_str(text);
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"t" => {
                    in_t = false;
                }
                b"si" if in_si => {
                    in_si = false;
                    strings.push(std::mem::take(&mut current));
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(NifrsError::Excel(format!(
                    "Erro ao ler xl/sharedStrings.xml: {e}"
                )));
            }
            _ => {}
        }
    }

    Ok(strings)
}

fn read_workbook_sheets<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<Vec<(String, String)>> {
    let mut rel_map: HashMap<String, String> = HashMap::new();
    {
        let rels_entry = archive
            .by_name("xl/_rels/workbook.xml.rels")
            .map_err(|e| NifrsError::Excel(format!("XLSX sem workbook.xml.rels: {e}")))?;
        let mut reader = Reader::from_reader(BufReader::new(rels_entry));
        let mut buf = Vec::with_capacity(4096);
        loop {
            buf.clear();
            match reader.read_event_into(&mut buf) {
                Ok(Event::Empty(e)) | Ok(Event::Start(e))
                    if e.local_name().as_ref() == b"Relationship" =>
                {
                    let mut id = None;
                    let mut target = None;
                    for attr in e.attributes().flatten() {
                        match attr.key.local_name().as_ref() {
                            b"Id" => {
                                id = attr.unescape_value().ok().map(|v| v.into_owned());
                            }
                            b"Target" => {
                                target = attr.unescape_value().ok().map(|v| v.into_owned());
                            }
                            _ => {}
                        }
                    }
                    if let (Some(id), Some(target)) = (id, target) {
                        let normalized = if target.starts_with('/') {
                            target.trim_start_matches('/').to_string()
                        } else if target.starts_with("xl/") {
                            target
                        } else {
                            format!("xl/{target}")
                        };
                        rel_map.insert(id, normalized);
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => {
                    return Err(NifrsError::Excel(format!(
                        "Erro ao ler workbook.xml.rels: {e}"
                    )));
                }
                _ => {}
            }
        }
    }

    let mut sheets = Vec::new();
    {
        let wb_entry = archive
            .by_name("xl/workbook.xml")
            .map_err(|e| NifrsError::Excel(format!("XLSX sem workbook.xml: {e}")))?;
        let mut reader = Reader::from_reader(BufReader::new(wb_entry));
        let mut buf = Vec::with_capacity(4096);
        loop {
            buf.clear();
            match reader.read_event_into(&mut buf) {
                Ok(Event::Empty(e)) | Ok(Event::Start(e))
                    if e.local_name().as_ref() == b"sheet" =>
                {
                    let mut name = None;
                    let mut rid = None;
                    for attr in e.attributes().flatten() {
                        match attr.key.local_name().as_ref() {
                            b"name" => {
                                name = attr.unescape_value().ok().map(|v| v.into_owned());
                            }
                            b"id" => {
                                rid = attr.unescape_value().ok().map(|v| v.into_owned());
                            }
                            _ => {}
                        }
                    }
                    if let (Some(name), Some(rid)) = (name, rid)
                        && let Some(target) = rel_map.get(&rid)
                    {
                        sheets.push((name, target.clone()));
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => {
                    return Err(NifrsError::Excel(format!("Erro ao ler workbook.xml: {e}")));
                }
                _ => {}
            }
        }
    }

    Ok(sheets)
}

#[allow(clippy::too_many_arguments)]
fn ingest_sheet_stream<R: Read>(
    entry: R,
    imposto: &str,
    ano: u16,
    shared_strings: &[String],
    tipo_cache: &mut HashMap<TipoKey, i64>,
    stmt_tipo: &mut Statement<'_>,
    stmt_bf: &mut Statement<'_>,
    stmt_ent: &mut Statement<'_>,
    stmt_name: &mut Statement<'_>,
    stats: &mut IngestStats,
) -> Result<()> {
    let mut reader = Reader::from_reader(BufReader::with_capacity(128 * 1024, entry));
    reader.config_mut().trim_text(false);

    let mut buf = Vec::with_capacity(8192);
    let mut in_row = false;
    let mut in_cell = false;
    let mut in_v = false;
    let mut in_is_t = false;

    let mut cell_col: usize = 0;
    let mut next_col: usize = 0;
    let mut cell_type: u8 = b'n'; // b'n' = number, b's' = shared string, b'i' = inlineStr, b'r' = str
    let mut cell_val = String::new();

    let mut current_row: Vec<(usize, String)> = Vec::with_capacity(128);
    let mut pre_nif_rows: Vec<HashMap<usize, String>> = Vec::new();
    let mut nif_header_col: Option<usize> = None;
    let mut header_rows: Vec<HashMap<usize, String>> = Vec::new();
    let mut layout: Option<SheetHeaderLayout> = None;

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => match e.local_name().as_ref() {
                b"row" => {
                    in_row = true;
                    current_row.clear();
                    next_col = 0;
                }
                b"c" if in_row => {
                    in_cell = true;
                    in_v = false;
                    in_is_t = false;
                    cell_type = b'n';
                    cell_val.clear();
                    let mut parsed_col = None;
                    for attr in e.attributes().flatten() {
                        match attr.key.local_name().as_ref() {
                            b"r" => {
                                if let Ok(r_str) = std::str::from_utf8(&attr.value) {
                                    parsed_col = parse_col_index(r_str);
                                }
                            }
                            b"t" => match attr.value.as_ref() {
                                b"s" => cell_type = b's',
                                b"inlineStr" => cell_type = b'i',
                                b"str" => cell_type = b'r',
                                b"b" => cell_type = b'b',
                                b"e" => cell_type = b'e',
                                _ => cell_type = b'n',
                            },
                            _ => {}
                        }
                    }
                    cell_col = parsed_col.unwrap_or(next_col);
                    next_col = cell_col + 1;
                }
                b"v" if in_cell => {
                    in_v = true;
                }
                b"t" if in_cell && cell_type == b'i' => {
                    in_is_t = true;
                }
                _ => {}
            },
            Ok(Event::Text(e)) if in_cell && (in_v || in_is_t) => {
                if let Ok(text) = e.unescape() {
                    cell_val.push_str(&text);
                }
            }
            Ok(Event::CData(e)) if in_cell && (in_v || in_is_t) => {
                if let Ok(text) = std::str::from_utf8(e.as_ref()) {
                    cell_val.push_str(text);
                }
            }
            Ok(Event::End(e)) => match e.local_name().as_ref() {
                b"v" => {
                    in_v = false;
                }
                b"t" => {
                    in_is_t = false;
                }
                b"c" if in_cell => {
                    in_cell = false;
                    if cell_type != b'e' && !cell_val.is_empty() {
                        let resolved = if cell_type == b's' {
                            cell_val
                                .trim()
                                .parse::<usize>()
                                .ok()
                                .and_then(|idx| shared_strings.get(idx))
                                .cloned()
                                .unwrap_or_default()
                        } else {
                            std::mem::take(&mut cell_val)
                        };
                        if !resolved.is_empty() {
                            current_row.push((cell_col, resolved));
                        }
                    }
                }
                b"row" if in_row => {
                    in_row = false;
                    if current_row.is_empty() {
                        continue;
                    }

                    if layout.is_none() {
                        if let Some(n_col) = nif_header_col {
                            // Verifica se esta linha já contém um valor na coluna NIF (início dos dados)
                            let nif_cell = current_row
                                .iter()
                                .find(|(c, _)| *c == n_col)
                                .map(|(_, v)| v.trim())
                                .unwrap_or("");
                            if !nif_cell.is_empty() {
                                let built = build_sheet_layout(imposto, n_col, &header_rows);
                                process_data_row(
                                    &current_row,
                                    &built,
                                    ano,
                                    tipo_cache,
                                    stmt_tipo,
                                    stmt_bf,
                                    stmt_ent,
                                    stmt_name,
                                    stats,
                                )?;
                                layout = Some(built);
                            } else {
                                // Sub-cabeçalho (ex.: sub-imposto IABA/ISP/IT ou designações dos benefícios)
                                let map: HashMap<usize, String> =
                                    current_row.iter().map(|(c, v)| (*c, v.clone())).collect();
                                header_rows.push(map);
                            }
                        } else if let Some((c, _)) = current_row
                            .iter()
                            .find(|(_, v)| normalize_header(v) == "nif")
                        {
                            let n_col = *c;
                            nif_header_col = Some(n_col);
                            // Algumas folhas (ex.: IS e IUC 2024) colocam as categorias e "TOTAL DE BENEFÍCIOS"
                            // na linha acima de "NIF", deixando "NIF" na mesma linha das designações dos benefícios.
                            if let Some(prev) = pre_nif_rows.last()
                                && is_upper_group_header_row(prev, n_col)
                            {
                                header_rows.push(prev.clone());
                            }
                            let map: HashMap<usize, String> = current_row
                                .iter()
                                .map(|(col, v)| (*col, v.clone()))
                                .collect();
                            header_rows.push(map);
                        } else if pre_nif_rows.len() < 12 {
                            let map: HashMap<usize, String> = current_row
                                .iter()
                                .map(|(col, v)| (*col, v.clone()))
                                .collect();
                            pre_nif_rows.push(map);
                        }
                    } else if let Some(ref built) = layout {
                        process_data_row(
                            &current_row,
                            built,
                            ano,
                            tipo_cache,
                            stmt_tipo,
                            stmt_bf,
                            stmt_ent,
                            stmt_name,
                            stats,
                        )?;
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(NifrsError::Excel(format!(
                    "Erro XML na folha '{imposto}': {e}"
                )));
            }
            _ => {}
        }
    }

    Ok(())
}

fn is_upper_group_header_row(row: &HashMap<usize, String>, nif_col: usize) -> bool {
    row.iter().any(|(&c, v)| {
        c > nif_col + 1 && {
            let n = normalize_header(v);
            n.starts_with("total") || n.contains("isen") || n.contains("taxa preferencial")
        }
    })
}

fn build_sheet_layout(
    imposto: &str,
    nif_col: usize,
    header_rows: &[HashMap<usize, String>],
) -> SheetHeaderLayout {
    let top = &header_rows[0];

    let name_col = header_rows
        .iter()
        .find_map(|row| {
            row.iter()
                .find(|(_, v)| {
                    let n = normalize_header(v).replace('_', " ");
                    n.contains("designa") || n == "nome"
                })
                .map(|(&c, _)| c)
        })
        .unwrap_or(nif_col + 1);

    let retgs_col = header_rows.iter().find_map(|row| {
        row.iter()
            .find(|(_, v)| normalize_header(v) == "retgs")
            .map(|(&c, _)| c)
    });

    // Primeira coluna "TOTAL..." após o nome/RETGS delimita o fim das colunas de benefícios individuais
    let first_benefit_col = retgs_col.unwrap_or(name_col) + 1;

    let total_start_col = header_rows
        .iter()
        .flat_map(|row| row.iter())
        .filter(|&(&c, v)| c >= first_benefit_col && normalize_header(v).starts_with("total"))
        .map(|(&c, _)| c)
        .min();

    let art92_col = header_rows
        .iter()
        .flat_map(|row| row.iter())
        .filter(|&(&c, v)| {
            let n = normalize_header(v);
            c >= first_benefit_col && n.contains("92") && n.contains("liquida")
        })
        .map(|(&c, _)| c)
        .min();

    let leaf_row = header_rows.last().unwrap_or(top);
    let max_col = total_start_col.unwrap_or_else(|| {
        leaf_row
            .keys()
            .copied()
            .max()
            .map(|m| m + 1)
            .unwrap_or(first_benefit_col)
    });

    // Forward-fill para as linhas de grupo (categoria e, no IEC, sub-imposto)
    let mut cat_fill: HashMap<usize, String> = HashMap::new();
    let mut cur_cat: Option<String> = None;
    for col in first_benefit_col..max_col {
        if let Some(raw) = top.get(&col) {
            let cleaned = clean_category(raw);
            if !cleaned.is_empty() {
                cur_cat = Some(cleaned);
            }
        }
        if let Some(ref c) = cur_cat {
            cat_fill.insert(col, c.clone());
        }
    }

    let mut sub_fill: HashMap<usize, String> = HashMap::new();
    if header_rows.len() >= 3 {
        let mid = &header_rows[1];
        let mut cur_sub: Option<String> = None;
        for col in first_benefit_col..max_col {
            if let Some(raw) = mid.get(&col) {
                let cleaned = collapse_ws(raw);
                if !cleaned.is_empty() {
                    cur_sub = Some(cleaned);
                }
            }
            if let Some(ref s) = cur_sub {
                sub_fill.insert(col, s.clone());
            }
        }
    }

    let mut benefit_cols = HashMap::new();
    for col in first_benefit_col..max_col {
        let raw_leaf = leaf_row
            .get(&col)
            .or_else(|| top.get(&col))
            .map(|s| collapse_ws(s))
            .unwrap_or_default();
        if raw_leaf.is_empty() {
            continue;
        }
        // Proteção extra contra colunas de subtotal sem cabeçalho na linha de topo
        if normalize_header(&raw_leaf).starts_with("total") {
            continue;
        }

        let categoria = if header_rows.len() >= 2 {
            cat_fill.get(&col).cloned()
        } else {
            None
        };
        let sub_imposto = if header_rows.len() >= 3 {
            sub_fill.get(&col).cloned()
        } else {
            None
        };

        benefit_cols.insert(
            col,
            BenefitColumnMeta {
                imposto: imposto.to_string(),
                sub_imposto,
                categoria,
                beneficio: raw_leaf,
            },
        );
    }

    SheetHeaderLayout {
        nif_col,
        name_col,
        retgs_col,
        art92_col,
        benefit_cols,
    }
}

#[allow(clippy::too_many_arguments)]
fn process_data_row(
    row: &[(usize, String)],
    layout: &SheetHeaderLayout,
    ano: u16,
    tipo_cache: &mut HashMap<TipoKey, i64>,
    stmt_tipo: &mut Statement<'_>,
    stmt_bf: &mut Statement<'_>,
    stmt_ent: &mut Statement<'_>,
    stmt_name: &mut Statement<'_>,
    stats: &mut IngestStats,
) -> Result<()> {
    let raw_nif = row
        .iter()
        .find(|(c, _)| *c == layout.nif_col)
        .map(|(_, v)| v.trim())
        .unwrap_or("");
    if raw_nif.is_empty() {
        return Ok(());
    }

    // Ignora linhas de rodapé ("Total", "Total Geral", "TOTAL")
    let lower_nif = raw_nif.to_lowercase();
    if lower_nif.starts_with("total") {
        return Ok(());
    }

    // Normaliza eventuais floats inteiros serializados como "500002045.0"
    let clean_nif = raw_nif.strip_suffix(".0").unwrap_or(raw_nif);

    stats.rows_total += 1;
    let (nif, kind) = match parse_collective_nif(clean_nif) {
        NifParseOutcome::Accepted { nif, kind } => (nif, kind),
        NifParseOutcome::FilteredPersonal => {
            stats.rows_filtered_rgpd += 1;
            return Ok(());
        }
        NifParseOutcome::InvalidOrNonPt => return Ok(()),
    };

    let raw_name = row
        .iter()
        .find(|(c, _)| *c == layout.name_col)
        .map(|(_, v)| v.as_str())
        .unwrap_or("");

    let retgs: Option<i64> = layout.retgs_col.and_then(|rcol| {
        row.iter()
            .find(|(c, _)| *c == rcol)
            .and_then(|(_, v)| match normalize_header(v).as_str() {
                "sim" | "s" | "1" | "true" => Some(1),
                "não" | "nao" | "n" | "0" | "false" => Some(0),
                _ => None,
            })
    });

    let mut inserted_any = false;

    for (col, val_str) in row {
        if let Some(meta) = layout.benefit_cols.get(col) {
            let Some(v) = parse_numeric_cell(val_str) else {
                continue;
            };
            let rounded = round_cents(v);
            if rounded.abs() < 0.005 {
                continue;
            }
            let tipo_id = get_or_insert_tipo(
                tipo_cache,
                stmt_tipo,
                &meta.imposto,
                meta.sub_imposto.as_deref(),
                meta.categoria.as_deref(),
                &meta.beneficio,
            )?;
            stmt_bf.execute(params![ano as i64, &nif, tipo_id, rounded, retgs])?;
            stats.rows_kept += 1;
            inserted_any = true;
        } else if Some(*col) == layout.art92_col {
            let Some(v) = parse_numeric_cell(val_str) else {
                continue;
            };
            let rounded = round_cents(v);
            if rounded.abs() < 0.005 {
                continue;
            }
            // Travão Art.º 92.º CIRC subtrai ao total de benefícios bruto
            let neg_val = -rounded.abs();
            let tipo_id = get_or_insert_tipo(
                tipo_cache,
                stmt_tipo,
                "IRC",
                None,
                Some(CORRECAO_ART92_CATEGORIA),
                CORRECAO_ART92_BENEFICIO,
            )?;
            stmt_bf.execute(params![ano as i64, &nif, tipo_id, neg_val, retgs])?;
            stats.rows_kept += 1;
            inserted_any = true;
        }
    }

    if inserted_any {
        let cleaned_name = clean_entity_name(&repair_cp1252_utf8_mojibake(raw_name));
        upsert_entity(
            stmt_ent,
            stmt_name,
            &nif,
            kind,
            &cleaned_name,
            "at_beneficios_fiscais",
            35,
        )?;
    }

    Ok(())
}

fn get_or_insert_tipo(
    cache: &mut HashMap<TipoKey, i64>,
    stmt_tipo: &mut Statement<'_>,
    imposto: &str,
    sub_imposto: Option<&str>,
    categoria: Option<&str>,
    beneficio: &str,
) -> Result<i64> {
    let key = TipoKey {
        imposto: imposto.to_string(),
        sub_imposto: sub_imposto.map(str::to_string),
        categoria: categoria.map(str::to_string),
        beneficio: beneficio.to_string(),
    };
    if let Some(&id) = cache.get(&key) {
        return Ok(id);
    }
    let id = stmt_tipo.insert(params![
        &key.imposto,
        &key.sub_imposto,
        &key.categoria,
        &key.beneficio
    ])?;
    cache.insert(key, id);
    Ok(id)
}

/// Converte uma referência de célula Excel (ex.: `"AA12"`) em índice de coluna 0-based (`26`).
fn parse_col_index(cell_ref: &str) -> Option<usize> {
    let mut idx: usize = 0;
    let mut saw_alpha = false;
    for b in cell_ref.bytes() {
        if b.is_ascii_alphabetic() {
            saw_alpha = true;
            let upper = b.to_ascii_uppercase();
            idx = idx * 26 + ((upper - b'A') as usize + 1);
        } else {
            break;
        }
    }
    if saw_alpha { Some(idx - 1) } else { None }
}

fn parse_numeric_cell(raw: &str) -> Option<f64> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed == "0" || trimmed == "0.0" {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn round_cents(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn collapse_ws(raw: &str) -> String {
    raw.replace('\u{00A0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Repara mojibake UTF-8→Windows-1252 presente em algumas folhas da AT
/// (ex.: `"AGÃŠNCIA ... INOVAÇÃƒO"` → `"AGÊNCIA ... INOVAÇÃO"`, `"MUNICIPIO DE BAIÃƒO"` → `"MUNICIPIO DE BAIÃO"`).
fn repair_cp1252_utf8_mojibake(s: &str) -> String {
    if !s.contains('Ã') {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == 'Ã'
            && i + 1 < chars.len()
            && let Some(b2) = cp1252_continuation_byte(chars[i + 1])
            && let Ok(decoded) = std::str::from_utf8(&[0xC3, b2])
        {
            out.push_str(decoded);
            i += 2;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Mapeia caracteres Unicode cuja codificação em Windows-1252 corresponde a um byte de continuação UTF-8 (`0x80..=0xBF`).
fn cp1252_continuation_byte(ch: char) -> Option<u8> {
    match ch {
        '\u{20AC}' => Some(0x80),
        '\u{201A}' => Some(0x82),
        '\u{0192}' => Some(0x83),
        '\u{201E}' => Some(0x84),
        '\u{2026}' => Some(0x85),
        '\u{2020}' => Some(0x86),
        '\u{2021}' => Some(0x87),
        '\u{02C6}' => Some(0x88),
        '\u{2030}' => Some(0x89),
        '\u{0160}' => Some(0x8A),
        '\u{2039}' => Some(0x8B),
        '\u{0152}' => Some(0x8C),
        '\u{017D}' => Some(0x8E),
        '\u{2018}' => Some(0x91),
        '\u{2019}' => Some(0x92),
        '\u{201C}' => Some(0x93),
        '\u{201D}' => Some(0x94),
        '\u{2022}' => Some(0x95),
        '\u{2013}' => Some(0x96),
        '\u{2014}' => Some(0x97),
        '\u{02DC}' => Some(0x98),
        '\u{2122}' => Some(0x99),
        '\u{0161}' => Some(0x9A),
        '\u{203A}' => Some(0x9B),
        '\u{0153}' => Some(0x9C),
        '\u{017E}' => Some(0x9E),
        '\u{0178}' => Some(0x9F),
        '\u{0080}'..='\u{00BF}' => Some(ch as u8),
        _ => None,
    }
}

/// Uniformiza pequenas variações de capitalização e gralhas oficiais nas categorias da AT.
fn clean_category(raw: &str) -> String {
    let norm = normalize_header(raw);
    match norm.as_str() {
        "isenção tributária" | "isencao tributaria" | "isenção tribunal" => {
            "Isenção Tributária".to_string()
        }
        "taxa preferencial" | "taxa pref." => "Taxa Preferencial".to_string(),
        "dedução à coleta" | "dedução à colecta" | "deduções à coleta" | "deduções à colecta" => {
            "Deduções à Coleta".to_string()
        }
        "deduções ao rendimento" => "Deduções ao Rendimento".to_string(),
        "isenção definitiva" => "Isenção Definitiva".to_string(),
        "isenção temporária" => "Isenção Temporária".to_string(),
        "redução de taxa" => "Redução de Taxa".to_string(),
        "ded. mat. coletável"
        | "dedução à mat. colet"
        | "dedução à matéria colectável"
        | "dedução à matéria colectavel"
        | "dedução à matéria coletável"
        | "dedução à matéria coletavel" => "Dedução à Matéria Coletável".to_string(),
        "exclusão de tributação autónoma" => "Exclusão de Tributação Autónoma".to_string(),
        "restituição do imposto" | "restituição imposto" => {
            "Restituição do Imposto".to_string()
        }
        "suspensão de inicio de tributação" | "suspensão de início de tributação" => {
            "Suspensão de Início de Tributação".to_string()
        }
        _ => collapse_ws(raw),
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use zip::write::SimpleFileOptions;
    use zip::{CompressionMethod, ZipWriter};

    use super::*;
    use crate::schema::init_schema;

    fn build_synthetic_bf_xlsx(path: &Path) {
        let file = File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        let workbook_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"
          xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>
    <sheet name="Indice" sheetId="1" r:id="rId1"/>
    <sheet name="IEC" sheetId="2" r:id="rId2"/>
    <sheet name="IRC" sheetId="3" r:id="rId3"/>
    <sheet name="IUC" sheetId="4" r:id="rId4"/>
  </sheets>
</workbook>"#;

        let rels_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet2.xml"/>
  <Relationship Id="rId3" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet3.xml"/>
  <Relationship Id="rId4" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet4.xml"/>
</Relationships>"#;

        // Shared strings
        let strings = [
            "NIF",
            "DESIGNAÇÃO SOCIAL",
            "Isenção Tributária",
            "ISP",
            "Gasóleo profissional - Art. 93-A CIEC",
            "TOTAL DE BENEFÍCIOS",
            "RETGS",
            "DEDUÇÕES À COLETA",
            "SIFIDE II",
            "RESULTADO DA LIQUIDAÇÃO (ART.º 92.º CIRC)",
            "TOTAL DE BENEFÍCIOS CORRIGIDO",
            "EMPRESA EXEMPLO SA",
            "HERANÇA INDIVISA TESTE",
            "Sim",
            "Não",
            "Total Geral",
            "501373357",
        ];
        let mut ss_xml = String::from(
            r#"<?xml version="1.0" encoding="UTF-8"?><sst xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">"#,
        );
        for s in strings {
            ss_xml.push_str("<si><t>");
            ss_xml.push_str(s);
            ss_xml.push_str("</t></si>");
        }
        ss_xml.push_str("</sst>");

        // Sheet 1: Indice
        let sheet1_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
  <row r="1"><c r="A1" t="inlineStr"><is><t>Indice</t></is></c></row>
</sheetData></worksheet>"#;

        // Sheet 2: IEC (estilo 2019: coluna A vazia, 3 níveis de cabeçalho, NIF como string)
        let sheet2_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
  <row r="4"><c r="B4" t="s"><v>0</v></c><c r="C4" t="s"><v>1</v></c><c r="D4" t="s"><v>2</v></c><c r="E4" t="s"><v>5</v></c></row>
  <row r="5"><c r="D5" t="s"><v>3</v></c></row>
  <row r="6"><c r="D6" t="s"><v>4</v></c></row>
  <row r="7"><c r="B7" t="s"><v>16</v></c><c r="C7" t="s"><v>11</v></c><c r="D7"><v>1234.567</v></c><c r="E7"><v>1234.567</v></c></row>
  <row r="8"><c r="B8"><v>746153406</v></c><c r="C8" t="s"><v>12</v></c><c r="D8"><v>500</v></c><c r="E8"><v>500</v></c></row>
  <row r="9"><c r="B9" t="s"><v>15</v></c><c r="D9"><v>1734.567</v></c><c r="E9"><v>1734.567</v></c></row>
</sheetData></worksheet>"#;

        // Sheet 3: IRC (estilo 2025: NIF na col A, RETGS + Art 92) + Sheet 4: IUC (estilo 2024: categorias acima da linha NIF)
        let sheet3_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
  <row r="3">
    <c r="A3" t="s"><v>0</v></c>
    <c r="B3" t="s"><v>1</v></c>
    <c r="C3" t="s"><v>6</v></c>
    <c r="D3" t="s"><v>7</v></c>
    <c r="E3" t="s"><v>5</v></c>
    <c r="F3" t="s"><v>9</v></c>
    <c r="G3" t="s"><v>10</v></c>
  </row>
  <row r="4"><c r="D4" t="s"><v>8</v></c></row>
  <row r="5">
    <c r="A5"><v>501373357</v></c>
    <c r="B5" t="s"><v>11</v></c>
    <c r="C5" t="s"><v>13</v></c>
    <c r="D5"><v>10000.00</v></c>
    <c r="E5"><v>10000.00</v></c>
    <c r="F5"><v>1500.25</v></c>
    <c r="G5"><v>8499.75</v></c>
  </row>
  <row r="6"><c r="E6"><v>10000.00</v></c><c r="G6"><v>8499.75</v></c></row>
</sheetData></worksheet>"#;

        let sheet4_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>
  <row r="3"><c r="C3" t="s"><v>2</v></c><c r="D3" t="s"><v>5</v></c><c r="E3" t="inlineStr"><is><t>TOTAL</t></is></c></row>
  <row r="4"><c r="A4" t="s"><v>0</v></c><c r="B4" t="inlineStr"><is><t>NOME</t></is></c><c r="C4" t="inlineStr"><is><t>Veículos elétricos - Art. 5 CIUC</t></is></c><c r="E4" t="s"><v>2</v></c></row>
  <row r="5"><c r="A5"><v>501373357</v></c><c r="B5" t="s"><v>11</v></c><c r="C5"><v>250.00</v></c><c r="D5"><v>250.00</v></c><c r="E5"><v>250.00</v></c></row>
</sheetData></worksheet>"#;

        for (name, content) in [
            ("xl/workbook.xml", workbook_xml),
            ("xl/_rels/workbook.xml.rels", rels_xml),
            ("xl/sharedStrings.xml", ss_xml.as_str()),
            ("xl/worksheets/sheet1.xml", sheet1_xml),
            ("xl/worksheets/sheet2.xml", sheet2_xml),
            ("xl/worksheets/sheet3.xml", sheet3_xml),
            ("xl/worksheets/sheet4.xml", sheet4_xml),
        ] {
            zip.start_file(name, opts).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn parses_col_indices() {
        assert_eq!(parse_col_index("A1"), Some(0));
        assert_eq!(parse_col_index("B4"), Some(1));
        assert_eq!(parse_col_index("Z10"), Some(25));
        assert_eq!(parse_col_index("AA5"), Some(26));
        assert_eq!(parse_col_index("DD3"), Some(107));
    }

    #[test]
    fn repairs_cp1252_utf8_mojibake_without_touching_valid_portuguese() {
        assert_eq!(
            repair_cp1252_utf8_mojibake(
                "IAPMEI - AGÃŠNCIA PARA A COMPETITIVIDADE E INOVAÇÃƒO, I.P."
            ),
            "IAPMEI - AGÊNCIA PARA A COMPETITIVIDADE E INOVAÇÃO, I.P."
        );
        assert_eq!(
            repair_cp1252_utf8_mojibake("MUNICIPIO DE GUIMARÃƒES"),
            "MUNICIPIO DE GUIMARÃES"
        );
        assert_eq!(
            repair_cp1252_utf8_mojibake("INOVAÇÃO E GESTÃO DE MÃOS DADAS"),
            "INOVAÇÃO E GESTÃO DE MÃOS DADAS"
        );
    }

    #[test]
    fn ingests_multi_sheet_at_xlsx_with_rgpd_and_art92() {
        let tmp = std::env::temp_dir().join("nifrs_test_at_bf.xlsx");
        build_synthetic_bf_xlsx(&tmp);

        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        let stats = ingest_at_beneficios_xlsx(&mut conn, &tmp, 2025).unwrap();
        let _ = std::fs::remove_file(&tmp);

        // 4 linhas de NIF no total: 3 válidas (501373357 em IEC, IRC e IUC) + 1 filtrada RGPD (746153406)
        assert_eq!(stats.rows_total, 4);
        assert_eq!(stats.rows_filtered_rgpd, 1);
        // 4 registos de benefício mantidos: IEC (1234.57), IRC SIFIDE II (10000.00), IRC Art. 92 (-1500.25), IUC (250.00, ignorando subtotais!)
        assert_eq!(stats.rows_kept, 4);

        let (iuc_cat, iuc_val): (Option<String>, f64) = conn
            .query_row(
                r#"
                SELECT t.categoria, b.valor
                FROM beneficios_fiscais b
                JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
                WHERE b.nif = '501373357' AND t.imposto = 'IUC'
                "#,
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(iuc_cat.as_deref(), Some("Isenção Tributária"));
        assert!((iuc_val - 250.0).abs() < 1e-6);

        let total_irc: f64 = conn
            .query_row(
                r#"
                SELECT SUM(b.valor)
                FROM beneficios_fiscais b
                JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
                WHERE b.nif = '501373357' AND t.imposto = 'IRC'
                "#,
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!((total_irc - 8499.75).abs() < 1e-6);

        let (sub_imp, val_iec): (Option<String>, f64) = conn
            .query_row(
                r#"
                SELECT t.sub_imposto, b.valor
                FROM beneficios_fiscais b
                JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
                WHERE b.nif = '501373357' AND t.imposto = 'IEC'
                "#,
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(sub_imp.as_deref(), Some("ISP"));
        assert!((val_iec - 1234.57).abs() < 1e-6);

        let retgs: Option<i64> = conn
            .query_row(
                r#"
                SELECT MAX(b.retgs)
                FROM beneficios_fiscais b
                JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
                WHERE b.nif = '501373357' AND t.imposto = 'IRC'
                "#,
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(retgs, Some(1));
    }
}
