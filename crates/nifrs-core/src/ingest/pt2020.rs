use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, params};

use crate::error::{NifrsError, Result};
use crate::ingest::common::{
    IngestStats, build_header_map, cell_to_opt_date, cell_to_opt_f64, cell_to_opt_string, col_idx,
    prepare_entity_stmts, read_first_xlsx_sheet, upsert_entity,
};
use crate::nif::{NifParseOutcome, clean_entity_name, parse_collective_nif};

/// Parser unificado para `pt2020_operacoes.xlsx` e `mar2020_operacoes.xlsx` (mesmas 23 colunas).
pub fn ingest_pt2020_operacoes(
    conn: &mut Connection,
    path: &Path,
    programa_fonte: &str,
) -> Result<IngestStats> {
    let range = read_first_xlsx_sheet(path)?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| NifrsError::Excel(format!("{programa_fonte} operações vazio")))?;
    let h = build_header_map(header_row);

    let i_code = col_idx(&h, &["Código da Operação"]);
    let i_desig = col_idx(&h, &["Designação da Operação"]);
    let i_po = col_idx(&h, &["Designação do Programa Operacional da Operação"]);
    let i_fundo = col_idx(&h, &["Sigla do Fundo da Operação"]);
    let i_dom = col_idx(&h, &["Designação Domínio Temático da Operação"]);
    let i_area = col_idx(&h, &["Área Temática"]);
    let i_nat = col_idx(&h, &["Natureza do Investimento da Operação"]);
    let i_estado = col_idx(&h, &["Estado da Operação"]);
    let i_nif = col_idx(&h, &["NIF Beneficiário Principal da Operação"]);
    let i_ben = col_idx(&h, &["Beneficiário Principal da Operação"]);
    let i_apr = col_idx(&h, &["Apoio Total Aprovado - Em Vigor"]);
    let i_exe = col_idx(&h, &["Apoio Executado"]);
    let i_dt_prev = col_idx(&h, &["Data Prevista Conclusão"]);
    let i_dt_efet = col_idx(&h, &["Data Efetiva Conclusão da Operação"]);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt_op = tx.prepare(
            r#"
            INSERT OR REPLACE INTO pt2020_operacoes (
                codigo_operacao, programa_fonte, designacao, programa_operacional,
                fundo_sigla, dominio_tematico, area_tematica, natureza_investimento, estado,
                nif_principal, apoio_aprovado, apoio_executado,
                data_conclusao_prevista, data_conclusao_efetiva
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)
            "#,
        )?;
        // Para MAR2020 (que não tem ficheiro separado de beneficiários), registamos também em pt2020_beneficiarios
        let mut stmt_mar_ben = tx.prepare(
            r#"
            INSERT INTO pt2020_beneficiarios (
                codigo_operacao, nif, designacao, percentagem, principal
            ) VALUES (?1, ?2, ?3, 100.0, 1)
            "#,
        )?;

        for row in rows_iter {
            stats.rows_total += 1;
            let Some(code) = cell_to_opt_string(row, i_code) else {
                continue;
            };
            let raw_nif = cell_to_opt_string(row, i_nif).unwrap_or_default();
            let parsed_nif = match parse_collective_nif(&raw_nif) {
                NifParseOutcome::Accepted { nif, kind } => {
                    let ben_name = cell_to_opt_string(row, i_ben)
                        .map(|s| clean_entity_name(&s))
                        .unwrap_or_default();
                    upsert_entity(
                        &mut stmt_ent,
                        &mut stmt_name,
                        &nif,
                        kind,
                        &ben_name,
                        if programa_fonte == "MAR2020" {
                            "mar2020"
                        } else {
                            "pt2020"
                        },
                        30,
                    )?;
                    if programa_fonte == "MAR2020" {
                        stmt_mar_ben.execute(params![&code, &nif, &ben_name])?;
                    }
                    Some(nif)
                }
                NifParseOutcome::FilteredPersonal => {
                    stats.rows_filtered_rgpd += 1;
                    // Para MAR2020 não guardamos operações cujo único beneficiário é singular
                    if programa_fonte == "MAR2020" {
                        continue;
                    }
                    None
                }
                NifParseOutcome::InvalidOrNonPt => None,
            };

            stmt_op.execute(params![
                code,
                programa_fonte,
                cell_to_opt_string(row, i_desig),
                cell_to_opt_string(row, i_po),
                cell_to_opt_string(row, i_fundo),
                cell_to_opt_string(row, i_dom),
                cell_to_opt_string(row, i_area),
                cell_to_opt_string(row, i_nat),
                cell_to_opt_string(row, i_estado),
                parsed_nif,
                cell_to_opt_f64(row, i_apr),
                cell_to_opt_f64(row, i_exe),
                cell_to_opt_date(row, i_dt_prev),
                cell_to_opt_date(row, i_dt_efet),
            ])?;
            stats.rows_kept += 1;
        }
    }
    tx.commit()?;
    Ok(stats)
}

pub fn ingest_pt2020_beneficiarios(conn: &mut Connection, path: &Path) -> Result<IngestStats> {
    let range = read_first_xlsx_sheet(path)?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| NifrsError::Excel("PT2020 beneficiários vazio".into()))?;
    let h = build_header_map(header_row);

    let i_code = col_idx(&h, &["Código da Operação"]);
    let i_nif = col_idx(&h, &["NIF das Entidades Beneficiárias"]);
    let i_desig = col_idx(&h, &["Designação da Entidade"]);
    let i_perc = col_idx(&h, &["Percentagem Beneficiário da operação"]);
    let i_princ = col_idx(&h, &["Principal"]);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt = tx.prepare(
            r#"
            INSERT INTO pt2020_beneficiarios (
                codigo_operacao, nif, designacao, percentagem, principal
            ) VALUES (?1, ?2, ?3, ?4, ?5)
            "#,
        )?;

        for row in rows_iter {
            stats.rows_total += 1;
            let Some(code) = cell_to_opt_string(row, i_code) else {
                continue;
            };
            let raw_nif = cell_to_opt_string(row, i_nif).unwrap_or_default();
            match parse_collective_nif(&raw_nif) {
                NifParseOutcome::Accepted { nif, kind } => {
                    let desig = cell_to_opt_string(row, i_desig)
                        .map(|s| clean_entity_name(&s))
                        .unwrap_or_default();
                    let principal = cell_to_opt_string(row, i_princ)
                        .map(|s| if s.eq_ignore_ascii_case("SIM") { 1 } else { 0 })
                        .unwrap_or(0);
                    stmt.execute(params![
                        code,
                        &nif,
                        &desig,
                        cell_to_opt_f64(row, i_perc),
                        principal,
                    ])?;
                    upsert_entity(
                        &mut stmt_ent,
                        &mut stmt_name,
                        &nif,
                        kind,
                        &desig,
                        "pt2020",
                        30,
                    )?;
                    stats.rows_kept += 1;
                }
                NifParseOutcome::FilteredPersonal => stats.rows_filtered_rgpd += 1,
                NifParseOutcome::InvalidOrNonPt => {}
            }
        }
    }
    tx.commit()?;

    let orphans: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pt2020_beneficiarios b LEFT JOIN pt2020_operacoes o ON b.codigo_operacao = o.codigo_operacao WHERE o.codigo_operacao IS NULL",
        [],
        |r| r.get(0),
    )?;
    stats.orphans = orphans as u64;
    Ok(stats)
}

fn clean_geo_label(raw: Option<String>) -> Option<String> {
    let s = raw?.trim().to_string();
    if s.is_empty() || s == "-" || s.eq_ignore_ascii_case("n/a") || s.eq_ignore_ascii_case("nd") {
        None
    } else {
        Some(s)
    }
}

struct BestRegion {
    perc: f64,
    has_concelho: bool,
    nuts2: Option<String>,
    distrito: Option<String>,
    concelho: Option<String>,
}

/// Enriquece `pt2020_operacoes` com NUTS II, Distrito e Concelho a partir dos ficheiros
/// regionalizados (`pt2020_regionalizadas.xlsx` e `mar2020_regionalizadas.xlsx`).
///
/// Para operações distribuídas por vários concelhos, escolhe a localização predominante
/// (maior percentagem de localização, com desempate a favor de entradas com concelho preenchido).
pub fn ingest_pt2020_regionalizadas(
    conn: &mut Connection,
    path: &Path,
    programa_fonte: &str,
) -> Result<IngestStats> {
    let range = read_first_xlsx_sheet(path)?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| NifrsError::Excel(format!("{programa_fonte} regionalizadas vazio")))?;
    let h = build_header_map(header_row);

    let i_code = col_idx(&h, &["Código da Operação"]);
    let i_nuts2 = col_idx(&h, &["Designação da NUTS II da Operação"]);
    let i_dist = col_idx(&h, &["Designação do Distrito da Operação"]);
    let i_conc = col_idx(&h, &["Designação do Concelho da Operação"]);
    let i_perc = col_idx(&h, &["Percentagem Localização da Operação"]);

    let mut stats = IngestStats::default();
    let mut best: HashMap<String, BestRegion> = HashMap::new();

    for row in rows_iter {
        stats.rows_total += 1;
        let Some(code) = cell_to_opt_string(row, i_code) else {
            continue;
        };
        let nuts2 = clean_geo_label(cell_to_opt_string(row, i_nuts2));
        let distrito = clean_geo_label(cell_to_opt_string(row, i_dist));
        let concelho = clean_geo_label(cell_to_opt_string(row, i_conc));
        if nuts2.is_none() && distrito.is_none() && concelho.is_none() {
            continue;
        }
        let perc = cell_to_opt_f64(row, i_perc).unwrap_or(0.0);
        let has_concelho = concelho.is_some();

        best.entry(code)
            .and_modify(|cur| {
                let better = perc > cur.perc + 1e-6
                    || ((perc - cur.perc).abs() <= 1e-6 && has_concelho && !cur.has_concelho);
                if better {
                    *cur = BestRegion {
                        perc,
                        has_concelho,
                        nuts2: nuts2.clone(),
                        distrito: distrito.clone(),
                        concelho: concelho.clone(),
                    };
                }
            })
            .or_insert(BestRegion {
                perc,
                has_concelho,
                nuts2,
                distrito,
                concelho,
            });
    }

    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            r#"
            UPDATE pt2020_operacoes
            SET nuts2 = COALESCE(?1, nuts2),
                distrito = COALESCE(?2, distrito),
                concelho = COALESCE(?3, concelho)
            WHERE codigo_operacao = ?4 AND programa_fonte = ?5
            "#,
        )?;
        for (code, reg) in best {
            let changed = stmt.execute(params![
                reg.nuts2,
                reg.distrito,
                reg.concelho,
                code,
                programa_fonte
            ])?;
            if changed > 0 {
                stats.rows_kept += 1;
            }
        }
    }
    tx.commit()?;
    Ok(stats)
}
