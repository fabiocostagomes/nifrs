use std::path::Path;

use rusqlite::{Connection, params};

use crate::error::{NifrsError, Result};
use crate::ingest::common::{
    IngestStats, build_header_map, cell_to_opt_date, cell_to_opt_f64, cell_to_opt_string, col_idx,
    prepare_entity_stmts, read_first_xlsx_sheet, upsert_entity,
};
use crate::nif::{NifParseOutcome, clean_entity_name, parse_collective_nif};

pub fn ingest_prr_projetos(conn: &mut Connection, path: &Path) -> Result<IngestStats> {
    let range = read_first_xlsx_sheet(path)?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| NifrsError::Excel("PRR projetos vazio".into()))?;
    let h = build_header_map(header_row);

    let i_code = col_idx(&h, &["cd_projeto"]);
    let i_ds = col_idx(&h, &["ds_projeto"]);
    let i_inv = col_idx(&h, &["cd_investimento"]);
    let i_apr = col_idx(&h, &["valor_aprovado"]);
    let i_pag = col_idx(&h, &["valor_pago"]);
    let i_sub = col_idx(&h, &["subvencoes"]);
    let i_emp = col_idx(&h, &["emprestimos"]);
    let i_nota = col_idx(&h, &["nota_final_candidatura"]);
    let i_ini = col_idx(&h, &["dt_inicio"]);
    let i_prev = col_idx(&h, &["dt_prevista_conclusao"]);
    let i_efet = col_idx(&h, &["dt_efetiva_conclusao"]);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            r#"
            INSERT OR REPLACE INTO prr_projetos (
                cd_projeto, ds_projeto, cd_investimento, valor_aprovado, valor_pago,
                subvencoes, emprestimos, nota_final_candidatura,
                dt_inicio, dt_prevista_conclusao, dt_efetiva_conclusao
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
            "#,
        )?;

        for row in rows_iter {
            stats.rows_total += 1;
            let Some(code) = cell_to_opt_string(row, i_code) else {
                continue;
            };
            stmt.execute(params![
                code,
                cell_to_opt_string(row, i_ds),
                cell_to_opt_string(row, i_inv),
                cell_to_opt_f64(row, i_apr),
                cell_to_opt_f64(row, i_pag),
                cell_to_opt_f64(row, i_sub),
                cell_to_opt_f64(row, i_emp),
                cell_to_opt_f64(row, i_nota).filter(|v| *v > 0.0),
                cell_to_opt_date(row, i_ini),
                cell_to_opt_date(row, i_prev),
                cell_to_opt_date(row, i_efet),
            ])?;
            stats.rows_kept += 1;
        }
    }
    tx.commit()?;
    Ok(stats)
}

pub fn ingest_prr_entidades(conn: &mut Connection, path: &Path) -> Result<IngestStats> {
    let range = read_first_xlsx_sheet(path)?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| NifrsError::Excel("PRR entidades vazio".into()))?;
    let h = build_header_map(header_row);

    let i_nif = col_idx(&h, &["nif_entidade", "cd_entidade"]);
    let i_ds = col_idx(&h, &["ds_entidade"]);
    let i_papel = col_idx(&h, &["papel_entidade"]);
    let i_cae = col_idx(&h, &["atividade_economica"]);
    let i_sede = col_idx(&h, &["localizacao_sede"]);
    let i_contr = col_idx(&h, &["valor_contratado"]);
    let i_pago = col_idx(&h, &["valor_pago"]);
    let i_proj = col_idx(&h, &["cd_projeto"]);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt = tx.prepare(
            r#"
            INSERT INTO prr_entidades (
                cd_projeto, nif, ds_entidade, papel_entidade, cae,
                localizacao_sede, valor_contratado, valor_pago
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
        )?;

        for row in rows_iter {
            stats.rows_total += 1;
            let Some(proj) = cell_to_opt_string(row, i_proj) else {
                continue;
            };
            let raw_ds = cell_to_opt_string(row, i_ds).unwrap_or_default();
            if raw_ds.eq_ignore_ascii_case("RGPD") {
                stats.rows_filtered_rgpd += 1;
                continue;
            }
            let raw_nif = cell_to_opt_string(row, i_nif).unwrap_or_default();
            match parse_collective_nif(&raw_nif) {
                NifParseOutcome::Accepted { nif, kind } => {
                    let ds = clean_entity_name(&raw_ds);
                    stmt.execute(params![
                        proj,
                        &nif,
                        &ds,
                        cell_to_opt_string(row, i_papel),
                        cell_to_opt_string(row, i_cae),
                        cell_to_opt_string(row, i_sede),
                        cell_to_opt_f64(row, i_contr),
                        cell_to_opt_f64(row, i_pago),
                    ])?;
                    upsert_entity(&mut stmt_ent, &mut stmt_name, &nif, kind, &ds, "prr", 20)?;
                    stats.rows_kept += 1;
                }
                NifParseOutcome::FilteredPersonal => stats.rows_filtered_rgpd += 1,
                NifParseOutcome::InvalidOrNonPt => {}
            }
        }
    }
    tx.commit()?;

    // Remove projetos PRR puramente de pessoas singulares (sem qualquer entidade coletiva associada)
    // para manter a base de dados compacta e limpa
    conn.execute(
        "DELETE FROM prr_projetos WHERE cd_projeto NOT IN (SELECT DISTINCT cd_projeto FROM prr_entidades)",
        [],
    )?;

    let orphans: i64 = conn.query_row(
        "SELECT COUNT(*) FROM prr_entidades e LEFT JOIN prr_projetos p ON e.cd_projeto = p.cd_projeto WHERE p.cd_projeto IS NULL",
        [],
        |r| r.get(0),
    )?;
    stats.orphans = orphans as u64;
    Ok(stats)
}

pub fn ingest_prr_contratualizacao(conn: &mut Connection, path: &Path) -> Result<IngestStats> {
    let range = read_first_xlsx_sheet(path)?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| NifrsError::Excel("PRR contratualização vazio".into()))?;
    let h = build_header_map(header_row);

    let i_cd = col_idx(&h, &["Código do Contrato"]);
    let i_ds = col_idx(&h, &["Designação do Contrato"]);
    let i_dt = col_idx(&h, &["Data da Assinatura do Contrato"]);
    let i_mc = col_idx(&h, &["Montante Contratualizado"]);
    let i_ms = col_idx(&h, &["Montante Subvenção"]);
    let i_me = col_idx(&h, &["Montante Empréstimos"]);
    let i_vt = col_idx(&h, &["Valor Transferido"]);
    let i_vp = col_idx(&h, &["Valor Pago"]);
    let i_inv = col_idx(&h, &["Código do investimento"]);
    let i_nif = col_idx(&h, &["Código da Entidade"]);
    let i_ent = col_idx(&h, &["Designação da Entidade"]);
    let i_est = col_idx(&h, &["Estado Contratualização"]);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt = tx.prepare(
            r#"
            INSERT INTO prr_contratualizacao (
                cd_contrato, ds_contrato, cd_investimento, nif, ds_entidade, dt_assinatura,
                montante_contratualizado, montante_subvencao, montante_emprestimos,
                valor_transferido, valor_pago, estado
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
            "#,
        )?;

        for row in rows_iter {
            stats.rows_total += 1;
            let raw_nif = cell_to_opt_string(row, i_nif).unwrap_or_default();
            match parse_collective_nif(&raw_nif) {
                NifParseOutcome::Accepted { nif, kind } => {
                    let ent = cell_to_opt_string(row, i_ent)
                        .map(|s| clean_entity_name(&s))
                        .unwrap_or_default();
                    stmt.execute(params![
                        cell_to_opt_string(row, i_cd),
                        cell_to_opt_string(row, i_ds),
                        cell_to_opt_string(row, i_inv),
                        &nif,
                        &ent,
                        cell_to_opt_date(row, i_dt),
                        cell_to_opt_f64(row, i_mc),
                        cell_to_opt_f64(row, i_ms),
                        cell_to_opt_f64(row, i_me),
                        cell_to_opt_f64(row, i_vt),
                        cell_to_opt_f64(row, i_vp),
                        cell_to_opt_string(row, i_est),
                    ])?;
                    upsert_entity(
                        &mut stmt_ent,
                        &mut stmt_name,
                        &nif,
                        kind,
                        &ent,
                        "prr_contr",
                        22,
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

pub fn ingest_prr_contratos_publicos(conn: &mut Connection, path: &Path) -> Result<IngestStats> {
    let range = read_first_xlsx_sheet(path)?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| NifrsError::Excel("PRR contratos públicos vazio".into()))?;
    let h = build_header_map(header_row);

    let i_cd = col_idx(&h, &["cd_contrato"]);
    let i_ds = col_idx(&h, &["ds_contrato"]);
    let i_base = col_idx(&h, &["cd_base_gov"]);
    let i_dt = col_idx(&h, &["dt_assinatura_contrato"]);
    let i_val = col_idx(&h, &["montante_contratualizado"]);
    let i_proj = col_idx(&h, &["cd_projeto"]);
    let i_pds = col_idx(&h, &["ds_projeto"]);
    let i_perc = col_idx(&h, &["perc_contrato_projeto"]);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            r#"
            INSERT INTO prr_contratos_publicos (
                cd_contrato, ds_contrato, cd_base_gov, dt_assinatura,
                montante_contratualizado, cd_projeto, ds_projeto, perc_contrato_projeto
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
        )?;

        for row in rows_iter {
            stats.rows_total += 1;
            let base_id = cell_to_opt_string(row, i_base);
            if base_id.is_none() && cell_to_opt_string(row, i_cd).is_none() {
                continue;
            }
            stmt.execute(params![
                cell_to_opt_string(row, i_cd),
                cell_to_opt_string(row, i_ds),
                base_id,
                cell_to_opt_date(row, i_dt),
                cell_to_opt_f64(row, i_val),
                cell_to_opt_string(row, i_proj),
                cell_to_opt_string(row, i_pds),
                cell_to_opt_f64(row, i_perc),
            ])?;
            stats.rows_kept += 1;
        }
    }
    tx.commit()?;
    Ok(stats)
}
