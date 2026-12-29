use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::Event;
use rusqlite::{Connection, Statement, params};
use zip::ZipArchive;

use crate::error::{NifrsError, Result};
use crate::ingest::common::{EntityUpsertCache, IngestStats};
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
        let mut entity_cache = EntityUpsertCache::new(&tx)?;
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
                &mut entity_cache,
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
    entity_cache: &mut EntityUpsertCache<'_>,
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
                                    entity_cache,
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
                            entity_cache,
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
    entity_cache: &mut EntityUpsertCache<'_>,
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

    // Ignora linhas de rodapé ("Total", "Total Geral", "TOTAL") sem alocar String
    if raw_nif
        .as_bytes()
        .get(..5)
        .is_some_and(|b| b.eq_ignore_ascii_case(b"total"))
    {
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
        let cleaned_name = clean_entity_name(raw_name);
        entity_cache.upsert_clean(&nif, kind, &cleaned_name, "at_beneficios_fiscais", 35)?;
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
mod tests;
