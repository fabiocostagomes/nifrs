use std::path::Path;

use rusqlite::{Connection, params};

use crate::error::{NifrsError, Result};
use crate::ingest::common::{
    IngestStats, build_header_map, cell_to_opt_date, cell_to_opt_f64, cell_to_opt_string, col_idx,
    prepare_entity_stmts, read_first_xlsx_sheet, upsert_entity,
};
use crate::nif::{NifParseOutcome, clean_entity_name, parse_collective_nif};

pub fn ingest_pt2030_operacoes(conn: &mut Connection, path: &Path) -> Result<IngestStats> {
    let range = read_first_xlsx_sheet(path)?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| NifrsError::Excel("PT2030 operações vazio".into()))?;
    let h = build_header_map(header_row);

    let i_code = col_idx(&h, &["Código da Operação"]);
    let i_nome = col_idx(&h, &["Nome da Operação"]);
    let i_prog = col_idx(&h, &["Designação do Programa"]);
    let i_fundo = col_idx(&h, &["Sigla do Fundo"]);
    let i_area = col_idx(&h, &["Área Temática"]);
    let i_mod = col_idx(&h, &["Modalidade"]);
    let i_cae_cod = col_idx(&h, &["Código CAE da Operação"]);
    let i_cae_des = col_idx(&h, &["Designação CAE da Operação"]);
    let i_estado = col_idx(&h, &["Designação do estado da Operação"]);
    let i_aviso = col_idx(&h, &["Código do Aviso da operação"]);
    let i_aviso_des = col_idx(&h, &["Designação do aviso"]);
    let i_obj_est = col_idx(&h, &["Designação do Objetivo Estratégico"]);
    let i_obj_esp = col_idx(&h, &["Designação do Objetivo Específico"]);
    let i_cofin = col_idx(&h, &["Percentagem do Cofinanciamento"]);
    let i_nota = col_idx(&h, &["Nota final de candidatura"]);
    // Sem a coluna da data efetiva, o início fica por preencher. A previsão tem campo próprio.
    let i_dt_ini = col_idx(&h, &["Data de Inicio Efetiva"]);
    let i_dt_ini_prev = col_idx(&h, &["Data de Inicio Prevista"]);
    let i_dt_prev = col_idx(&h, &["Data de Conclusão Prevista"]);
    let i_dt_efet = col_idx(&h, &["Data de Conclusão Efetiva"]);
    let i_custo = col_idx(&h, &["Custo Total Elegível Aprovado"]);
    let i_custo_exe = col_idx(&h, &["Custo Total Elegível Executado"]);
    let i_f_apr = col_idx(&h, &["Fundo Aprovado"]);
    let i_f_exe = col_idx(&h, &["Fundo Executado"]);
    let i_f_pag = col_idx(&h, &["Fundo Pago"]);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let mut stmt = tx.prepare(
            r#"
            INSERT OR REPLACE INTO pt2030_operacoes (
                codigo_operacao, nome, programa, fundo_sigla, area_tematica, modalidade,
                cae_codigo, cae_designacao, estado, aviso_codigo, data_inicio,
                data_inicio_prevista, data_conclusao_prevista, data_conclusao_efetiva,
                custo_elegivel_aprovado, custo_elegivel_executado, cofinanciamento_pct,
                objetivo_estrategico, objetivo_especifico, aviso_designacao, nota_candidatura,
                fundo_aprovado, fundo_executado, fundo_pago
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12,
                ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24
            )
            "#,
        )?;

        for row in rows_iter {
            stats.rows_total += 1;
            let Some(code) = cell_to_opt_string(row, i_code) else {
                continue;
            };
            stmt.execute(params![
                code,
                cell_to_opt_string(row, i_nome),
                cell_to_opt_string(row, i_prog),
                cell_to_opt_string(row, i_fundo),
                cell_to_opt_string(row, i_area),
                cell_to_opt_string(row, i_mod),
                cell_to_opt_string(row, i_cae_cod),
                cell_to_opt_string(row, i_cae_des),
                cell_to_opt_string(row, i_estado),
                cell_to_opt_string(row, i_aviso),
                cell_to_opt_date(row, i_dt_ini),
                cell_to_opt_date(row, i_dt_ini_prev),
                cell_to_opt_date(row, i_dt_prev),
                cell_to_opt_date(row, i_dt_efet),
                cell_to_opt_f64(row, i_custo),
                cell_to_opt_f64(row, i_custo_exe),
                cell_to_opt_f64(row, i_cofin),
                cell_to_opt_string(row, i_obj_est),
                cell_to_opt_string(row, i_obj_esp),
                cell_to_opt_string(row, i_aviso_des),
                cell_to_opt_f64(row, i_nota).filter(|v| *v > 0.0),
                cell_to_opt_f64(row, i_f_apr),
                cell_to_opt_f64(row, i_f_exe),
                cell_to_opt_f64(row, i_f_pag),
            ])?;
            stats.rows_kept += 1;
        }
    }
    tx.commit()?;
    Ok(stats)
}

pub fn ingest_pt2030_entidades(conn: &mut Connection, path: &Path) -> Result<IngestStats> {
    let range = read_first_xlsx_sheet(path)?;

    let mut rows_iter = range.rows();
    let header_row = rows_iter
        .next()
        .ok_or_else(|| NifrsError::Excel("PT2030 entidades vazio".into()))?;
    let h = build_header_map(header_row);

    let i_code = col_idx(&h, &["Código da Operação"]);
    let i_nif = col_idx(&h, &["Nif entidade", "NIF entidade"]);
    let i_desig = col_idx(&h, &["Designação da entidade"]);
    let i_papel = col_idx(&h, &["Papel da entidade"]);
    let i_perc = col_idx(&h, &["Percentagem Beneficiário na Operação"]);
    let i_val = col_idx(&h, &["Valor contratualizado"]);
    let i_f_apr = col_idx(&h, &["Fundo Aprovado"]);
    let i_f_exe = col_idx(&h, &["Fundo Executado"]);
    let i_f_pag = col_idx(&h, &["Fundo Pago"]);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt = tx.prepare(
            r#"
            INSERT INTO pt2030_entidades (
                codigo_operacao, nif, designacao, papel, percentagem,
                valor_contratualizado, fundo_aprovado, fundo_executado, fundo_pago
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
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
                    stmt.execute(params![
                        code,
                        &nif,
                        &desig,
                        cell_to_opt_string(row, i_papel),
                        cell_to_opt_f64(row, i_perc),
                        cell_to_opt_f64(row, i_val),
                        cell_to_opt_f64(row, i_f_apr),
                        cell_to_opt_f64(row, i_f_exe),
                        cell_to_opt_f64(row, i_f_pag),
                    ])?;
                    upsert_entity(
                        &mut stmt_ent,
                        &mut stmt_name,
                        &nif,
                        kind,
                        &desig,
                        "pt2030",
                        25,
                    )?;
                    stats.rows_kept += 1;
                }
                NifParseOutcome::FilteredPersonal => stats.rows_filtered_rgpd += 1,
                NifParseOutcome::InvalidOrNonPt => {}
            }
        }
    }
    tx.commit()?;

    // Métrica de integridade: operações referenciadas em entidades sem registo em pt2030_operacoes
    let orphans: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pt2030_entidades e LEFT JOIN pt2030_operacoes o ON e.codigo_operacao = o.codigo_operacao WHERE o.codigo_operacao IS NULL",
        [],
        |r| r.get(0),
    )?;
    stats.orphans = orphans as u64;
    Ok(stats)
}

/// O plano tem uma linha de título acima do cabeçalho e pode repetir a
/// designação em vários programas. Só o ID identifica a linha da edição.
pub(super) fn plano(conn: &Connection, path: &Path) -> Result<IngestStats> {
    use crate::ingest::common::cell_to_string;
    use crate::texto::words;
    use chrono::NaiveDate;

    let sheet = read_first_xlsx_sheet(path)?;
    let mut rows = sheet.rows();
    let headers = rows
        .by_ref()
        .take(10)
        .map(|r| {
            r.iter()
                .map(|c| words(&cell_to_string(c)))
                .collect::<Vec<_>>()
        })
        .find(|h| h.iter().any(|s| s == "id") && h.iter().any(|s| s == "programa"))
        .ok_or_else(|| NifrsError::Excel("Falta o cabeçalho do Plano Anual de Avisos".into()))?;
    let col = |name: &str| {
        let key = words(name);
        headers
            .iter()
            .position(|v| *v == key)
            .ok_or_else(|| NifrsError::Excel(format!("Falta a coluna «{name}» no plano")))
    };
    let id = col("ID")?;
    let name = col("Designação do Aviso")?;
    let program = col("Programa")?;
    let start = col("Data Início Prevista")?;
    let end = col("Data Fim Prevista")?;
    let period = col("Quadrimestre")?;
    let budget = col("Dotação Fundo")?;
    let fund = col("Fundo")?;
    let regions = col("NUTS II")?;
    let beneficiaries = col("Tipo Ent. Beneficiária")?;
    let nature = col("Natureza Aviso")?;
    let mode = col("Modalidade Apresentação Candidatura")?;
    let objective = col("Objetivo Específico")?;

    let mut insert = conn.prepare(
        "INSERT INTO pt2030_plano(id, designacao, programa, inicio_previsto, fim_previsto,
            quadrimestre, dotacao_fundo, fundo, regioes, tipo_beneficiario, natureza,
            modalidade, objetivo_especifico)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
    )?;
    let mut stats = IngestStats::default();
    for row in rows {
        if row.iter().any(|c| matches!(c, calamine::Data::Error(_))) {
            return Err(NifrsError::Excel(
                "Célula com erro no plano de avisos".into(),
            ));
        }
        if row.iter().all(|c| cell_to_string(c).is_empty()) {
            continue;
        }
        stats.rows_total += 1;
        let text = |i| {
            cell_to_opt_string(row, Some(i))
                .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        };
        let invalid = |i: usize| {
            NifrsError::Excel(format!(
                "Valor inválido em «{}» no registo {} do plano",
                headers[i], stats.rows_total
            ))
        };
        let required = |i| text(i).ok_or_else(|| invalid(i));
        let date = |i| -> Result<Option<String>> {
            // Uma célula com um número de série inválido também dá texto vazio.
            let blank = match row.get(i) {
                None | Some(calamine::Data::Empty) => true,
                Some(calamine::Data::String(_)) => text(i).is_none(),
                Some(_) => false,
            };
            if blank {
                return Ok(None);
            }
            cell_to_opt_date(row, Some(i))
                .and_then(|s| s.parse::<NaiveDate>().ok())
                .map(|d| Some(d.to_string()))
                .ok_or_else(|| invalid(i))
        };
        let (from, to) = (date(start)?, date(end)?);
        if matches!((&from, &to), (Some(a), Some(b)) if a > b) {
            return Err(invalid(end));
        }
        let amount = cell_to_opt_f64(row, Some(budget)).filter(|n| n.is_finite() && *n >= 0.);
        if amount.is_none() && text(budget).is_some() {
            return Err(invalid(budget));
        }
        insert.execute(params![
            required(id)?,
            required(name)?,
            required(program)?,
            from,
            to,
            text(period),
            amount,
            text(fund),
            text(regions),
            text(beneficiaries),
            text(nature),
            text(mode),
            text(objective),
        ])?;
        stats.rows_kept += 1;
    }
    Ok(stats)
}
