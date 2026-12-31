//! Rankings por fonte, com filtros de entidade e de ano.
use rusqlite::params_from_iter;

use super::{
    Database, RankingEntry, RankingFilter, RankingResult, RankingSource, ascii_prefix_upper_bound,
    escape_sql_like, join_where,
};
use crate::error::Result;
use crate::nif::{EntityKind, fold_pt_text, sanitize_cp1252_control_chars};

impl Database {
    /// Calcula rankings agregados de entidades por fonte oficial com filtros opcionais.
    pub fn top_entities(&self, filter: &RankingFilter) -> Result<RankingResult> {
        // Para rankings BASE em bases com tabela materializada, revalida `base_resumo_ready` dentro
        // da mesma transação de leitura para não servir resumos obsoletos em ligações já abertas.
        let base = filter.source == RankingSource::Base
            && self.caps.has_base_resumo_table
            && filter.ano.is_none_or(|a| a > 0);
        let igf =
            filter.source == RankingSource::Igf && self.caps.has_igf_top && filter.ano.is_none();
        let _snap = if base || igf {
            Some(self.read_snapshot()?)
        } else {
            None
        };
        let use_base_resumo = base && self.is_base_resumo_ready()?;

        let (res, had_orphan) = self.top_entities_inner(filter, false, use_base_resumo)?;
        if had_orphan {
            return Ok(self.top_entities_inner(filter, true, use_base_resumo)?.0);
        }
        Ok(res)
    }

    fn top_entities_inner(
        &self,
        filter: &RankingFilter,
        force_inner_join: bool,
        use_base_resumo: bool,
    ) -> Result<(RankingResult, bool)> {
        let limit = filter.limit.clamp(1, 200);
        let mut params_vec: Vec<rusqlite::types::Value> = Vec::new();
        let mut ent_conds: Vec<String> = Vec::new();

        if let Some(sede) = filter
            .sede
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            params_vec.push(rusqlite::types::Value::Text(format!(
                "%{}%",
                escape_sql_like(&fold_pt_text(sede))
            )));
            if self.caps.use_sede_fold {
                ent_conds.push(format!(
                    "e.sede_fold LIKE ?{} ESCAPE '\\'",
                    params_vec.len()
                ));
            } else {
                ent_conds.push(format!(
                    "nifrs_fold(COALESCE(e.sede, '')) LIKE ?{} ESCAPE '\\'",
                    params_vec.len()
                ));
            }
        }
        if let Some(cae) = filter
            .cae
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if let Some(hi) = ascii_prefix_upper_bound(cae) {
                params_vec.push(rusqlite::types::Value::Text(cae.to_string()));
                let lo_i = params_vec.len();
                params_vec.push(rusqlite::types::Value::Text(hi));
                let hi_i = params_vec.len();
                ent_conds.push(format!("e.cae >= ?{lo_i} AND e.cae < ?{hi_i}"));
            } else {
                params_vec.push(rusqlite::types::Value::Text(format!("{cae}%")));
                ent_conds.push(format!("COALESCE(e.cae, '') LIKE ?{}", params_vec.len()));
            }
        }
        if let Some(pme) = filter.pme {
            params_vec.push(rusqlite::types::Value::Integer(if pme { 1 } else { 0 }));
            ent_conds.push(format!("e.pme = ?{}", params_vec.len()));
        }
        if filter.only_startup {
            ent_conds.push("EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif)".to_string());
        }

        let defer_ent_join = ent_conds.is_empty() && !force_inner_join;
        let (sql, metrica_label): (String, &'static str) = match filter.source {
            RankingSource::Bf => {
                if !self.caps.has_beneficios_fiscais {
                    return Ok((
                        RankingResult {
                            fonte: filter.source.as_str().to_string(),
                            metrica: "Valor líquido de benefícios fiscais (EUR)".to_string(),
                            entries: Vec::new(),
                        },
                        false,
                    ));
                }
                let mut bf_conds: Vec<String> = Vec::new();
                if let Some(ano) = filter.ano {
                    params_vec.push(rusqlite::types::Value::Integer(ano));
                    bf_conds.push(format!("b.ano = ?{}", params_vec.len()));
                }
                if let Some(imp) = filter
                    .imposto
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    params_vec.push(rusqlite::types::Value::Text(imp.to_uppercase()));
                    // O unário `+` mantém o SQLite no índice covering (`idx_bf_nif_ano` / `idx_bf_ano_nif_val`)
                    // em vez de saltar para `idx_bf_tipo` com lookups aleatórios à tabela.
                    bf_conds.push(format!(
                        "+b.tipo_id IN (SELECT id FROM beneficios_fiscais_tipos WHERE imposto = ?{})",
                        params_vec.len()
                    ));
                } else {
                    // Preserva a equivalência do INNER JOIN a `beneficios_fiscais_tipos` contra `tipo_id` órfãos
                    bf_conds.push(
                        "+b.tipo_id IN (SELECT id FROM beneficios_fiscais_tipos)".to_string(),
                    );
                }
                params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                let lim_idx = params_vec.len();
                let sql_body = if defer_ent_join {
                    let where_clause = join_where(&bf_conds);
                    format!(
                        r#"
                        WITH top_nifs AS (
                            SELECT b.nif, COUNT(*) AS cnt, COALESCE(SUM(b.valor), 0.0) AS val
                            FROM beneficios_fiscais b
                            {where_clause}
                            GROUP BY b.nif
                            ORDER BY val DESC
                            LIMIT ?{lim_idx}
                        )
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               t.cnt, t.val, NULL
                        FROM top_nifs t
                        LEFT JOIN entidades e ON e.nif = t.nif
                        ORDER BY t.val DESC
                        "#
                    )
                } else {
                    let mut conds = ent_conds;
                    conds.extend(bf_conds);
                    let where_clause = join_where(&conds);
                    format!(
                        r#"
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               COUNT(*),
                               COALESCE(SUM(b.valor), 0.0),
                               NULL
                        FROM beneficios_fiscais b
                        JOIN entidades e ON e.nif = b.nif
                        {where_clause}
                        GROUP BY e.nif
                        ORDER BY COALESCE(SUM(b.valor), 0.0) DESC
                        LIMIT ?{lim_idx}
                        "#
                    )
                };
                (sql_body, "Valor líquido de benefícios fiscais (EUR)")
            }
            RankingSource::Base => {
                let papel = filter
                    .papel
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("adjudicatario");
                params_vec.push(rusqlite::types::Value::Text(papel.to_lowercase()));
                let papel_idx = params_vec.len();

                let sql_body = if use_base_resumo && filter.ano.is_none_or(|a| a > 0) {
                    // Caminho rápido O(LIMIT) / PK-lookup sobre a tabela materializada `base_nif_papel_ano_resumo`
                    // (`ano = 0` contém o rollup exato de todos os anos, incluindo contratos com `c.ano IS NULL`).
                    let ano_key = filter.ano.unwrap_or(0);
                    params_vec.push(rusqlite::types::Value::Integer(ano_key));
                    let ano_idx = params_vec.len();
                    params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                    let lim_idx = params_vec.len();

                    if !ent_conds.is_empty() {
                        let ent_where = join_where(&ent_conds);
                        format!(
                            r#"
                            SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                                   EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                                   r.num_contratos, r.valor_total, NULL
                            FROM entidades e
                            JOIN base_nif_papel_ano_resumo r
                              ON r.papel = ?{papel_idx} AND r.ano = ?{ano_idx} AND r.nif = e.nif
                            {ent_where}
                            ORDER BY r.valor_total DESC, r.num_contratos DESC, r.nif ASC
                            LIMIT ?{lim_idx}
                            "#
                        )
                    } else if defer_ent_join {
                        format!(
                            r#"
                            WITH top_nifs AS (
                                SELECT r.nif, r.num_contratos AS cnt, r.valor_total AS val
                                FROM base_nif_papel_ano_resumo r
                                WHERE r.papel = ?{papel_idx} AND r.ano = ?{ano_idx}
                                ORDER BY r.valor_total DESC, r.num_contratos DESC, r.nif ASC
                                LIMIT ?{lim_idx}
                            )
                            SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                                   EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                                   t.cnt, t.val, NULL
                            FROM top_nifs t
                            LEFT JOIN entidades e ON e.nif = t.nif
                            ORDER BY t.val DESC, t.cnt DESC, t.nif ASC
                            "#
                        )
                    } else {
                        format!(
                            r#"
                            SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                                   EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                                   r.num_contratos, r.valor_total, NULL
                            FROM base_nif_papel_ano_resumo r
                            JOIN entidades e ON e.nif = r.nif
                            WHERE r.papel = ?{papel_idx} AND r.ano = ?{ano_idx}
                            ORDER BY r.valor_total DESC, r.num_contratos DESC, r.nif ASC
                            LIMIT ?{lim_idx}
                            "#
                        )
                    }
                } else {
                    // Fallback retrocompatível para snapshots v1–v10 (ou filtros `ano <= 0`)
                    let ano_cond = if let Some(ano) = filter.ano {
                        params_vec.push(rusqlite::types::Value::Integer(ano));
                        Some(format!("c.ano = ?{}", params_vec.len()))
                    } else {
                        None
                    };
                    params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                    let lim_idx = params_vec.len();

                    if !ent_conds.is_empty() {
                        // Com filtros sobre `entidades` (sede/CAE/PME/startup), filtramos primeiro a coorte
                        let ent_where = join_where(&ent_conds);
                        let ano_and = ano_cond
                            .as_deref()
                            .map(|a| format!("AND {a}"))
                            .unwrap_or_default();
                        format!(
                            r#"
                            WITH filtered_ent AS MATERIALIZED (
                                SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme
                                FROM entidades e
                                {ent_where}
                            ),
                            distinct_contracts AS (
                                SELECT DISTINCT fe.nif, p.id_contrato
                                FROM filtered_ent fe
                                CROSS JOIN base_contrato_partes p
                                  ON p.nif = fe.nif AND p.papel = ?{papel_idx}
                            )
                            SELECT fe.nif, fe.kind, fe.nome_principal, fe.sede, fe.cae, fe.pme,
                                   EXISTS(SELECT 1 FROM startups s WHERE s.nif = fe.nif),
                                   COUNT(*),
                                   COALESCE(SUM(c.preco_contratual), 0.0),
                                   NULL
                            FROM distinct_contracts dc
                            JOIN base_contratos c ON c.id_contrato = dc.id_contrato
                            JOIN filtered_ent fe ON fe.nif = dc.nif
                            WHERE 1 = 1 {ano_and}
                            GROUP BY fe.nif
                            ORDER BY COALESCE(SUM(c.preco_contratual), 0.0) DESC, COUNT(*) DESC, fe.nif ASC
                            LIMIT ?{lim_idx}
                            "#
                        )
                    } else if let Some(ano_c) = ano_cond {
                        if defer_ent_join {
                            // Com filtro por ano, partimos do índice `base_contratos(ano, id_contrato, preco_contratual)`
                            // e adiamos o JOIN a `entidades` + `startups` para depois do LIMIT
                            format!(
                                r#"
                                WITH distinct_contracts AS (
                                    SELECT DISTINCT p.nif, c.id_contrato, c.preco_contratual
                                    FROM base_contratos c
                                    JOIN base_contrato_partes p
                                      ON p.id_contrato = c.id_contrato AND p.papel = ?{papel_idx}
                                    WHERE {ano_c}
                                ),
                                top_nifs AS (
                                    SELECT dc.nif, COUNT(*) AS cnt, COALESCE(SUM(dc.preco_contratual), 0.0) AS val
                                    FROM distinct_contracts dc
                                    GROUP BY dc.nif
                                    ORDER BY val DESC, cnt DESC, dc.nif ASC
                                    LIMIT ?{lim_idx}
                                )
                                SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                                       EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                                       t.cnt, t.val, NULL
                                FROM top_nifs t
                                LEFT JOIN entidades e ON e.nif = t.nif
                                ORDER BY t.val DESC, t.cnt DESC, t.nif ASC
                                "#
                            )
                        } else {
                            format!(
                                r#"
                                WITH distinct_contracts AS (
                                    SELECT DISTINCT p.nif, c.id_contrato, c.preco_contratual
                                    FROM base_contratos c
                                    JOIN base_contrato_partes p
                                      ON p.id_contrato = c.id_contrato AND p.papel = ?{papel_idx}
                                    WHERE {ano_c}
                                )
                                SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                                       EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                                       COUNT(*),
                                       COALESCE(SUM(dc.preco_contratual), 0.0),
                                       NULL
                                FROM distinct_contracts dc
                                JOIN entidades e ON e.nif = dc.nif
                                GROUP BY e.nif
                                ORDER BY COALESCE(SUM(dc.preco_contratual), 0.0) DESC, COUNT(*) DESC, e.nif ASC
                                LIMIT ?{lim_idx}
                                "#
                            )
                        }
                    } else if defer_ent_join {
                        format!(
                            r#"
                            WITH distinct_contracts AS (
                                SELECT DISTINCT p.nif, p.id_contrato
                                FROM base_contrato_partes p
                                WHERE p.papel = ?{papel_idx}
                            ),
                            top_nifs AS (
                                SELECT dc.nif, COUNT(*) AS cnt, COALESCE(SUM(c.preco_contratual), 0.0) AS val
                                FROM distinct_contracts dc
                                JOIN base_contratos c ON c.id_contrato = dc.id_contrato
                                GROUP BY dc.nif
                                ORDER BY val DESC, cnt DESC, dc.nif ASC
                                LIMIT ?{lim_idx}
                            )
                            SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                                   EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                                   t.cnt, t.val, NULL
                            FROM top_nifs t
                            LEFT JOIN entidades e ON e.nif = t.nif
                            ORDER BY t.val DESC, t.cnt DESC, t.nif ASC
                            "#
                        )
                    } else {
                        format!(
                            r#"
                            WITH distinct_contracts AS (
                                SELECT DISTINCT p.nif, p.id_contrato
                                FROM base_contrato_partes p
                                WHERE p.papel = ?{papel_idx}
                            )
                            SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                                   EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                                   COUNT(*),
                                   COALESCE(SUM(c.preco_contratual), 0.0),
                                   NULL
                            FROM distinct_contracts dc
                            JOIN base_contratos c ON c.id_contrato = dc.id_contrato
                            JOIN entidades e ON e.nif = dc.nif
                            GROUP BY e.nif
                            ORDER BY COALESCE(SUM(c.preco_contratual), 0.0) DESC, COUNT(*) DESC, e.nif ASC
                            LIMIT ?{lim_idx}
                            "#
                        )
                    }
                };
                (sql_body, "Soma contratual no Portal BASE (EUR)")
            }
            RankingSource::BaseModificacoes => {
                if !self.caps.has_base_modificacoes {
                    return Ok((
                        RankingResult {
                            fonte: filter.source.as_str().to_string(),
                            metrica: "Derrapagem líquida acumulada em modificações BASE (EUR)"
                                .to_string(),
                            entries: Vec::new(),
                        },
                        false,
                    ));
                }
                let papel = filter
                    .papel
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("adjudicatario");
                params_vec.push(rusqlite::types::Value::Text(papel.to_lowercase()));
                let papel_idx = params_vec.len();
                let ano_where = if let Some(ano) = filter.ano {
                    params_vec.push(rusqlite::types::Value::Integer(ano));
                    format!("WHERE c.ano = ?{}", params_vec.len())
                } else {
                    String::new()
                };
                let outer_where = join_where(&ent_conds);
                params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                let lim_idx = params_vec.len();
                // Arranca da tabela compacta `base_modificacoes` (~38k–92k linhas) com ROW_NUMBER() em vez de varrer `base_contrato_partes`
                let final_select = if defer_ent_join {
                    format!(
                        r#"
                        top_nifs AS (
                            SELECT d.nif, COUNT(*) AS cnt,
                                   COALESCE(SUM(d.dp), 0.0) AS val,
                                   CAST(COALESCE(SUM(d.dd), 0) AS REAL) AS val2
                            FROM distinct_partes d
                            GROUP BY d.nif
                            HAVING COALESCE(SUM(d.dp), 0.0) > 0.0
                            ORDER BY val DESC
                            LIMIT ?{lim_idx}
                        )
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               t.cnt, t.val, t.val2
                        FROM top_nifs t
                        LEFT JOIN entidades e ON e.nif = t.nif
                        ORDER BY t.val DESC
                        "#
                    )
                } else {
                    format!(
                        r#"
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               COUNT(*),
                               COALESCE(SUM(d.dp), 0.0),
                               CAST(COALESCE(SUM(d.dd), 0) AS REAL)
                        FROM distinct_partes d
                        JOIN entidades e ON e.nif = d.nif
                        {outer_where}
                        GROUP BY e.nif
                        HAVING COALESCE(SUM(d.dp), 0.0) > 0.0
                        ORDER BY 9 DESC
                        LIMIT ?{lim_idx}
                        "#
                    )
                };
                let comma = if defer_ent_join { "," } else { "" };
                (
                    format!(
                        r#"
                        WITH mod_ranked AS (
                            SELECT
                                id_contrato,
                                preco_alterado,
                                prazo_alterado,
                                CASE WHEN preco_alterado IS NOT NULL THEN
                                    ROW_NUMBER() OVER (
                                        PARTITION BY id_contrato, CASE WHEN preco_alterado IS NOT NULL THEN 1 ELSE 0 END
                                        ORDER BY COALESCE(data_modificacao, '') DESC, id DESC
                                    )
                                END AS rn_p,
                                CASE WHEN prazo_alterado IS NOT NULL THEN
                                    ROW_NUMBER() OVER (
                                        PARTITION BY id_contrato, CASE WHEN prazo_alterado IS NOT NULL THEN 1 ELSE 0 END
                                        ORDER BY COALESCE(data_modificacao, '') DESC, id DESC
                                    )
                                END AS rn_d
                            FROM base_modificacoes
                        ),
                        mod_latest AS (
                            SELECT
                                id_contrato,
                                MAX(CASE WHEN rn_p = 1 THEN preco_alterado END) AS preco_final,
                                MAX(CASE WHEN rn_d = 1 THEN prazo_alterado END) AS prazo_final
                            FROM mod_ranked
                            GROUP BY id_contrato
                        ),
                        contract_delta AS (
                            SELECT
                                ml.id_contrato,
                                CASE
                                    WHEN ml.preco_final IS NOT NULL AND c.preco_contratual IS NOT NULL
                                    THEN ml.preco_final - c.preco_contratual
                                    ELSE 0.0
                                END AS dp,
                                CASE
                                    WHEN ml.prazo_final IS NOT NULL AND c.prazo_execucao IS NOT NULL
                                    THEN ml.prazo_final - c.prazo_execucao
                                    ELSE 0
                                END AS dd
                            FROM mod_latest ml
                            JOIN base_contratos c ON c.id_contrato = ml.id_contrato
                            {ano_where}
                        ),
                        distinct_partes AS (
                            SELECT DISTINCT p.nif, cd.id_contrato, cd.dp, cd.dd
                            FROM contract_delta cd
                            JOIN base_contrato_partes p
                              ON p.id_contrato = cd.id_contrato AND p.papel = ?{papel_idx}
                        ){comma}
                        {final_select}
                        "#
                    ),
                    "Derrapagem líquida acumulada em modificações BASE (EUR)",
                )
            }
            RankingSource::Prr => {
                let papel = filter
                    .papel
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Beneficiário Final");
                params_vec.push(rusqlite::types::Value::Text(papel.to_string()));
                let papel_idx = params_vec.len();
                params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                let lim_idx = params_vec.len();
                let sql_body = if defer_ent_join {
                    format!(
                        r#"
                        WITH top_nifs AS (
                            SELECT p.nif, COUNT(DISTINCT p.cd_projeto) AS cnt,
                                   COALESCE(SUM(p.valor_contratado), 0.0) AS val,
                                   COALESCE(SUM(p.valor_pago), 0.0) AS val2
                            FROM prr_entidades p
                            WHERE p.papel_entidade = ?{papel_idx}
                            GROUP BY p.nif
                            ORDER BY val DESC
                            LIMIT ?{lim_idx}
                        )
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               t.cnt, t.val, t.val2
                        FROM top_nifs t
                        LEFT JOIN entidades e ON e.nif = t.nif
                        ORDER BY t.val DESC
                        "#
                    )
                } else {
                    let mut conds = ent_conds;
                    conds.push(format!("p.papel_entidade = ?{papel_idx}"));
                    let where_clause = join_where(&conds);
                    format!(
                        r#"
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               COUNT(DISTINCT p.cd_projeto),
                               COALESCE(SUM(p.valor_contratado), 0.0),
                               COALESCE(SUM(p.valor_pago), 0.0)
                        FROM prr_entidades p
                        JOIN entidades e ON e.nif = p.nif
                        {where_clause}
                        GROUP BY e.nif
                        ORDER BY COALESCE(SUM(p.valor_contratado), 0.0) DESC
                        LIMIT ?{lim_idx}
                        "#
                    )
                };
                (sql_body, "Valor contratado PRR por entidade (EUR)")
            }
            RankingSource::Pt2030 => {
                params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                let lim_idx = params_vec.len();
                let sql_body = if defer_ent_join {
                    format!(
                        r#"
                        WITH top_nifs AS (
                            SELECT p.nif, COUNT(*) AS cnt,
                                   COALESCE(SUM(p.fundo_aprovado), 0.0) AS val,
                                   COALESCE(SUM(p.fundo_pago), 0.0) AS val2
                            FROM pt2030_entidades p
                            GROUP BY p.nif
                            ORDER BY val DESC
                            LIMIT ?{lim_idx}
                        )
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               t.cnt, t.val, t.val2
                        FROM top_nifs t
                        LEFT JOIN entidades e ON e.nif = t.nif
                        ORDER BY t.val DESC
                        "#
                    )
                } else {
                    let where_clause = join_where(&ent_conds);
                    format!(
                        r#"
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               COUNT(*),
                               COALESCE(SUM(p.fundo_aprovado), 0.0),
                               COALESCE(SUM(p.fundo_pago), 0.0)
                        FROM pt2030_entidades p
                        JOIN entidades e ON e.nif = p.nif
                        {where_clause}
                        GROUP BY e.nif
                        ORDER BY COALESCE(SUM(p.fundo_aprovado), 0.0) DESC
                        LIMIT ?{lim_idx}
                        "#
                    )
                };
                (sql_body, "Fundo aprovado PT2030 por entidade (EUR)")
            }
            RankingSource::Pt2020 => {
                params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                let lim_idx = params_vec.len();
                let quotas = r#"
                        SELECT nif, codigo_operacao,
                               CASE WHEN count(percentagem)=count(*) THEN sum(percentagem) END AS percentagem
                        FROM pt2020_beneficiarios GROUP BY nif,codigo_operacao
                "#;
                let sql_body = if defer_ent_join {
                    format!(
                        r#"
                        WITH top_nifs AS (
                            SELECT b.nif, COUNT(*) AS cnt,
                                   COALESCE(SUM(o.apoio_aprovado * b.percentagem / 100.0), 0.0) AS val,
                                   COALESCE(SUM(o.apoio_executado * b.percentagem / 100.0), 0.0) AS val2
                            FROM ({quotas}) b
                            LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = b.codigo_operacao
                            GROUP BY b.nif
                            ORDER BY val DESC
                            LIMIT ?{lim_idx}
                        )
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               t.cnt, t.val, t.val2
                        FROM top_nifs t
                        LEFT JOIN entidades e ON e.nif = t.nif
                        ORDER BY t.val DESC
                        "#
                    )
                } else {
                    let where_clause = join_where(&ent_conds);
                    format!(
                        r#"
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                               COUNT(*),
                               COALESCE(SUM(o.apoio_aprovado * b.percentagem / 100.0), 0.0),
                               COALESCE(SUM(o.apoio_executado * b.percentagem / 100.0), 0.0)
                        FROM ({quotas}) b
                        LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = b.codigo_operacao
                        JOIN entidades e ON e.nif = b.nif
                        {where_clause}
                        GROUP BY e.nif
                        ORDER BY 9 DESC
                        LIMIT ?{lim_idx}
                        "#
                    )
                };
                (sql_body, "Quota proporcional estimada PT2020/MAR2020 (EUR)")
            }
            RankingSource::Igf => {
                let mut igf_conds: Vec<String> = Vec::new();
                if let Some(ano) = filter.ano {
                    params_vec.push(rusqlite::types::Value::Integer(ano));
                    igf_conds.push(format!("s.ano = ?{}", params_vec.len()));
                }
                let is_concedidas = filter
                    .papel
                    .as_deref()
                    .map(|p| {
                        let p = p.trim();
                        p.eq_ignore_ascii_case("concedidas") || p.eq_ignore_ascii_case("concedente")
                    })
                    .unwrap_or(false);
                let join_col = if is_concedidas {
                    "s.nif_concedente"
                } else {
                    "s.nif_beneficiario"
                };
                params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                let lim_idx = params_vec.len();
                let cached = defer_ent_join
                    && filter.ano.is_none()
                    && self.caps.has_igf_top
                    && self.conn.query_row(
                        "SELECT EXISTS(SELECT 1 FROM igf_top WHERE concedidas = ?1)",
                        [is_concedidas],
                        |row| row.get::<_, bool>(0),
                    )?;
                let sql_body = if cached {
                    params_vec.push(rusqlite::types::Value::Integer(i64::from(is_concedidas)));
                    let role_idx = params_vec.len();
                    format!(
                        r#"
                        WITH top_nifs AS (
                            SELECT nif, registos, valor FROM igf_top
                            WHERE concedidas = ?{role_idx}
                            ORDER BY valor DESC, nif ASC LIMIT ?{lim_idx}
                        )
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups st WHERE st.nif = e.nif),
                               t.registos, t.valor, NULL
                        FROM top_nifs t LEFT JOIN entidades e ON e.nif = t.nif
                        ORDER BY t.valor DESC, t.nif ASC
                        "#
                    )
                } else if defer_ent_join {
                    igf_conds.insert(0, format!("{join_col} IS NOT NULL"));
                    let where_clause = join_where(&igf_conds);
                    format!(
                        r#"
                        WITH top_nifs AS (
                            SELECT {join_col} AS nif, COUNT(*) AS cnt, COALESCE(SUM(s.valor), 0.0) AS val
                            FROM subvencoes s
                            {where_clause}
                            GROUP BY {join_col}
                            ORDER BY val DESC, nif ASC
                            LIMIT ?{lim_idx}
                        )
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups st WHERE st.nif = e.nif),
                               t.cnt, t.val, NULL
                        FROM top_nifs t
                        LEFT JOIN entidades e ON e.nif = t.nif
                        ORDER BY t.val DESC, t.nif ASC
                        "#
                    )
                } else {
                    let mut conds = ent_conds;
                    conds.extend(igf_conds);
                    let where_clause = join_where(&conds);
                    format!(
                        r#"
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups st WHERE st.nif = e.nif),
                               COUNT(*),
                               COALESCE(SUM(s.valor), 0.0),
                               NULL
                        FROM subvencoes s
                        JOIN entidades e ON e.nif = {join_col}
                        {where_clause}
                        GROUP BY e.nif
                        ORDER BY COALESCE(SUM(s.valor), 0.0) DESC
                        LIMIT ?{lim_idx}
                        "#
                    )
                };
                (
                    sql_body,
                    if is_concedidas {
                        "Subvenções concedidas IGF (EUR)"
                    } else {
                        "Subvenções recebidas IGF (EUR)"
                    },
                )
            }
            RankingSource::BaseAnuncios => {
                if !self.caps.has_base_anuncios {
                    return Ok((
                        RankingResult {
                            fonte: filter.source.as_str().to_string(),
                            metrica: "Preço base acumulado em anúncios BASE (EUR)".to_string(),
                            entries: Vec::new(),
                        },
                        false,
                    ));
                }
                let mut an_conds: Vec<String> = Vec::new();
                if let Some(ano) = filter.ano {
                    params_vec.push(rusqlite::types::Value::Integer(ano));
                    an_conds.push(format!("a.ano = ?{}", params_vec.len()));
                }
                params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                let lim_idx = params_vec.len();
                let sql_body = if defer_ent_join {
                    let where_clause = join_where(&an_conds);
                    format!(
                        r#"
                        WITH top_nifs AS (
                            SELECT a.nif_entidade AS nif, COUNT(*) AS cnt,
                                   COALESCE(SUM(a.preco_base), 0.0) AS val
                            FROM base_anuncios a
                            {where_clause}
                            GROUP BY a.nif_entidade
                            ORDER BY val DESC, cnt DESC
                            LIMIT ?{lim_idx}
                        )
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups st WHERE st.nif = e.nif),
                               t.cnt, t.val, NULL
                        FROM top_nifs t
                        LEFT JOIN entidades e ON e.nif = t.nif
                        ORDER BY t.val DESC, t.cnt DESC
                        "#
                    )
                } else {
                    let mut conds = ent_conds;
                    conds.extend(an_conds);
                    let where_clause = join_where(&conds);
                    format!(
                        r#"
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups st WHERE st.nif = e.nif),
                               COUNT(*),
                               COALESCE(SUM(a.preco_base), 0.0),
                               NULL
                        FROM base_anuncios a
                        JOIN entidades e ON e.nif = a.nif_entidade
                        {where_clause}
                        GROUP BY e.nif
                        ORDER BY COALESCE(SUM(a.preco_base), 0.0) DESC, COUNT(*) DESC
                        LIMIT ?{lim_idx}
                        "#
                    )
                };
                (sql_body, "Preço base acumulado em anúncios BASE (EUR)")
            }
            RankingSource::EuFts => {
                if !self.caps.has_eu_fts_grants {
                    return Ok((
                        RankingResult {
                            fonte: filter.source.as_str().to_string(),
                            metrica: "Montante contratado em Fundos UE diretos — EU FTS (EUR)"
                                .to_string(),
                            entries: Vec::new(),
                        },
                        false,
                    ));
                }
                let mut fts_conds: Vec<String> = Vec::new();
                if let Some(ano) = filter.ano {
                    params_vec.push(rusqlite::types::Value::Integer(ano));
                    fts_conds.push(format!("f.ano = ?{}", params_vec.len()));
                }
                params_vec.push(rusqlite::types::Value::Integer(limit as i64));
                let lim_idx = params_vec.len();
                let sql_body = if defer_ent_join {
                    let where_clause = join_where(&fts_conds);
                    format!(
                        r#"
                        WITH top_nifs AS (
                            SELECT f.nif, COUNT(*) AS cnt,
                                   COALESCE(SUM(COALESCE(f.montante_contratado, f.montante_estimado, 0.0)), 0.0) AS val,
                                   COALESCE(SUM(COALESCE(f.montante_consumido, 0.0)), 0.0) AS val2
                            FROM eu_fts_grants f
                            {where_clause}
                            GROUP BY f.nif
                            ORDER BY val DESC, cnt DESC
                            LIMIT ?{lim_idx}
                        )
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups st WHERE st.nif = e.nif),
                               t.cnt, t.val, t.val2
                        FROM top_nifs t
                        LEFT JOIN entidades e ON e.nif = t.nif
                        ORDER BY t.val DESC, t.cnt DESC
                        "#
                    )
                } else {
                    let mut conds = ent_conds;
                    conds.extend(fts_conds);
                    let where_clause = join_where(&conds);
                    format!(
                        r#"
                        SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                               EXISTS(SELECT 1 FROM startups st WHERE st.nif = e.nif),
                               COUNT(*),
                               COALESCE(SUM(COALESCE(f.montante_contratado, f.montante_estimado, 0.0)), 0.0),
                               COALESCE(SUM(COALESCE(f.montante_consumido, 0.0)), 0.0)
                        FROM eu_fts_grants f
                        JOIN entidades e ON e.nif = f.nif
                        {where_clause}
                        GROUP BY e.nif
                        ORDER BY 9 DESC, COUNT(*) DESC
                        LIMIT ?{lim_idx}
                        "#
                    )
                };
                (
                    sql_body,
                    "Montante contratado em Fundos UE diretos — EU FTS (EUR)",
                )
            }
        };

        let mut stmt = self.conn.prepare(&sql)?;
        let mut had_orphan = false;
        let mut entries = Vec::new();
        let mut rows = stmt.query(params_from_iter(params_vec.iter()))?;
        while let Some(r) = rows.next()? {
            let nif_opt: Option<String> = r.get(0)?;
            let Some(nif) = nif_opt else {
                had_orphan = true;
                continue;
            };
            let nome_raw: String = r.get(2)?;
            entries.push(RankingEntry {
                rank: entries.len() + 1,
                nif,
                kind: EntityKind::from_db_str(&r.get::<_, String>(1)?),
                nome_principal: sanitize_cp1252_control_chars(&nome_raw),
                sede: r.get(3)?,
                cae: r.get(4)?,
                pme: r.get::<_, Option<i64>>(5)?.map(|v| v != 0),
                is_startup: r.get::<_, i64>(6)? != 0,
                registos: r.get::<_, i64>(7)? as u64,
                valor_principal: r.get(8)?,
                valor_secundario: r.get(9)?,
            });
        }

        Ok((
            RankingResult {
                fonte: filter.source.as_str().to_string(),
                metrica: metrica_label.to_string(),
                entries,
            },
            had_orphan,
        ))
    }
}
