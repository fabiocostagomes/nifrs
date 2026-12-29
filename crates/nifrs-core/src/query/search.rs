//! Pesquisa por NIF, nome e filtros estruturados.
use rusqlite::params_from_iter;

use super::{
    Database, SearchFilter, SearchHit, SearchSourceFilter, ascii_prefix_upper_bound,
    escape_sql_like, join_where,
};
use crate::error::Result;
use crate::nif::{EntityKind, NifParseOutcome, fold_pt_text, parse_collective_nif};

impl Database {
    pub fn search_entities(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        self.search_entities_filtered(&SearchFilter {
            query: Some(query.to_string()),
            limit,
            ..Default::default()
        })
    }

    /// Pesquisa entidades por nome/NIF combinada com filtros estruturados (`sede`, `cae`, `pme`, `startup`, `fonte`).
    /// Permite também pesquisa apenas por filtros (quando `query` está ausente/vazia mas há pelo menos um filtro ativo).
    pub fn search_entities_filtered(&self, filter: &SearchFilter) -> Result<Vec<SearchHit>> {
        let limit = filter.limit.clamp(1, 200);
        let trimmed = filter.query.as_deref().map(str::trim).unwrap_or("");

        let mut params_vec: Vec<rusqlite::types::Value> = Vec::new();
        let mut conds: Vec<String> = Vec::new();

        if let Some(sede) = filter
            .sede
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if self.caps.v10 && filter.fonte == Some(SearchSourceFilter::Freguesias) {
                // A designação exata ou o NIF distinguem Porto, Porto de Mós, etc.
                params_vec.push(fold_pt_text(sede).into());
                let i = params_vec.len();
                conds.push(format!(
                    "e.nif IN (SELECT nif FROM dgal_freguesias
                    WHERE municipio_nif=?{i} OR nifrs_fold(municipio)=?{i})"
                ));
            } else {
                params_vec.push(rusqlite::types::Value::Text(format!(
                    "%{}%",
                    escape_sql_like(&fold_pt_text(sede))
                )));
                if self.caps.use_sede_fold {
                    conds.push(format!(
                        "e.sede_fold LIKE ?{} ESCAPE '\\'",
                        params_vec.len()
                    ));
                } else {
                    conds.push(format!(
                        "nifrs_fold(COALESCE(e.sede, '')) LIKE ?{} ESCAPE '\\'",
                        params_vec.len()
                    ));
                }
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
                conds.push(format!("e.cae >= ?{lo_i} AND e.cae < ?{hi_i}"));
            } else {
                params_vec.push(rusqlite::types::Value::Text(format!("{cae}%")));
                conds.push(format!("COALESCE(e.cae, '') LIKE ?{}", params_vec.len()));
            }
        }
        if let Some(cpv) = filter
            .cpv
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !self.caps.v10 {
                return Ok(Vec::new());
            }
            let predicate = if cpv.bytes().all(|c| c.is_ascii_digit() || c == b'-') {
                params_vec.push(format!("{cpv}*").into());
                format!("d.codigo GLOB ?{}", params_vec.len())
            } else {
                params_vec.push(fold_pt_text(cpv).into());
                format!("instr(nifrs_fold(d.descricao),?{})>0", params_vec.len())
            };
            conds.push(format!(
                "e.nif IN (SELECT p.nif FROM base_cpv d
                CROSS JOIN base_contrato_cpv cc ON cc.codigo=d.codigo
                CROSS JOIN base_contrato_partes p ON p.id_contrato=cc.id_contrato
                WHERE p.papel='adjudicatario' AND {predicate})"
            ));
        }
        if let Some(pme) = filter.pme {
            params_vec.push(rusqlite::types::Value::Integer(if pme { 1 } else { 0 }));
            conds.push(format!("e.pme = ?{}", params_vec.len()));
        }
        let has_cae = filter
            .cae
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        let has_cpv = filter
            .cpv
            .as_deref()
            .map(str::trim)
            .is_some_and(|s| !s.is_empty());
        let mut drive_cte: Option<&'static str> = None;

        if filter.only_startup {
            if trimmed.is_empty() && !has_cpv && filter.fonte.is_none() {
                drive_cte = Some("SELECT nif FROM startups");
            } else {
                conds.push("EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif)".to_string());
            }
        }
        if let Some(src) = filter.fonte {
            let can_drive = trimmed.is_empty() && !has_cpv;
            match src {
                SearchSourceFilter::Prr => {
                    if can_drive && !has_cae {
                        drive_cte = Some(
                            "SELECT nif FROM prr_entidades UNION SELECT nif FROM prr_contratualizacao",
                        );
                    } else {
                        conds.push(
                            "(EXISTS(SELECT 1 FROM prr_entidades p WHERE p.nif = e.nif) OR EXISTS(SELECT 1 FROM prr_contratualizacao c WHERE c.nif = e.nif))"
                                .to_string(),
                        );
                    }
                }
                SearchSourceFilter::Pt2030 => {
                    if can_drive {
                        drive_cte = Some("SELECT DISTINCT nif FROM pt2030_entidades");
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM pt2030_entidades p WHERE p.nif = e.nif)"
                                .to_string(),
                        );
                    }
                }
                SearchSourceFilter::Pt2020 => {
                    if can_drive && !has_cae {
                        drive_cte = Some("SELECT DISTINCT nif FROM pt2020_beneficiarios");
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM pt2020_beneficiarios b WHERE b.nif = e.nif)"
                                .to_string(),
                        );
                    }
                }
                SearchSourceFilter::Base => {
                    // O Portal BASE cobre a grande maioria das entidades e `base_contrato_partes`
                    // tem milhões de linhas; manter EXISTS sobre `entidades` evita um UNION gigante.
                    conds.push(
                        "(EXISTS(SELECT 1 FROM base_entidades_resumo b WHERE b.nif = e.nif) OR EXISTS(SELECT 1 FROM base_contrato_partes bp WHERE bp.nif = e.nif))"
                            .to_string(),
                    );
                }
                SearchSourceFilter::BaseModificacoes => {
                    if !self.caps.has_base_modificacoes {
                        return Ok(Vec::new());
                    }
                    if can_drive {
                        drive_cte = Some(
                            "SELECT DISTINCT p.nif FROM (SELECT DISTINCT id_contrato FROM base_modificacoes) m JOIN base_contrato_partes p ON p.id_contrato = m.id_contrato",
                        );
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM base_contrato_partes bp JOIN base_modificacoes m ON m.id_contrato = bp.id_contrato WHERE bp.nif = e.nif)"
                                .to_string(),
                        );
                    }
                }
                SearchSourceFilter::BaseAnuncios => {
                    if !self.caps.has_base_anuncios {
                        return Ok(Vec::new());
                    }
                    if can_drive {
                        drive_cte = Some("SELECT DISTINCT nif_entidade AS nif FROM base_anuncios");
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM base_anuncios a WHERE a.nif_entidade = e.nif)"
                                .to_string(),
                        );
                    }
                }
                SearchSourceFilter::Igf => {
                    if can_drive && !has_cae {
                        drive_cte = Some(
                            "SELECT nif_beneficiario AS nif FROM subvencoes WHERE nif_beneficiario IS NOT NULL UNION SELECT nif_concedente AS nif FROM subvencoes WHERE nif_concedente IS NOT NULL",
                        );
                    } else {
                        conds.push(
                            "(EXISTS(SELECT 1 FROM subvencoes s WHERE s.nif_beneficiario = e.nif) OR EXISTS(SELECT 1 FROM subvencoes s WHERE s.nif_concedente = e.nif))"
                                .to_string(),
                        );
                    }
                }
                SearchSourceFilter::Bf => {
                    if !self.caps.has_beneficios_fiscais {
                        return Ok(Vec::new());
                    }
                    if can_drive && !has_cae {
                        drive_cte = Some("SELECT DISTINCT nif FROM beneficios_fiscais");
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM beneficios_fiscais b WHERE b.nif = e.nif)"
                                .to_string(),
                        );
                    }
                }
                SearchSourceFilter::Startup => {
                    if can_drive {
                        drive_cte = Some("SELECT nif FROM startups");
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif)".to_string(),
                        );
                    }
                }
                SearchSourceFilter::EuFts => {
                    if !self.caps.has_eu_fts_grants {
                        return Ok(Vec::new());
                    }
                    if can_drive {
                        drive_cte = Some("SELECT DISTINCT nif FROM eu_fts_grants");
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM eu_fts_grants f WHERE f.nif = e.nif)".to_string(),
                        );
                    }
                }
                SearchSourceFilter::Consignacao => {
                    if !self.caps.has_at_consignacao {
                        return Ok(Vec::new());
                    }
                    if can_drive {
                        drive_cte = Some("SELECT DISTINCT nif FROM at_consignacao");
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM at_consignacao ac WHERE ac.nif = e.nif)"
                                .to_string(),
                        );
                    }
                }
                SearchSourceFilter::Gleif => {
                    if !self.caps.has_gleif_entidades {
                        return Ok(Vec::new());
                    }
                    if can_drive {
                        drive_cte =
                            Some("SELECT DISTINCT nif FROM gleif_entidades WHERE nif IS NOT NULL");
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM gleif_entidades g WHERE g.nif = e.nif)"
                                .to_string(),
                        );
                    }
                }
                SearchSourceFilter::Freguesias | SearchSourceFilter::BaseConvites => {
                    if !self.caps.v10 {
                        return Ok(Vec::new());
                    }
                    if can_drive && src == SearchSourceFilter::Freguesias {
                        drive_cte = Some("SELECT nif FROM dgal_freguesias");
                    } else if can_drive && !has_cae && src == SearchSourceFilter::BaseConvites {
                        drive_cte = Some("SELECT DISTINCT nif FROM base_convites");
                    } else {
                        let predicate = if src == SearchSourceFilter::Freguesias {
                            "e.nif IN (SELECT nif FROM dgal_freguesias)"
                        } else {
                            "e.nif IN (SELECT nif FROM base_convites)"
                        };
                        conds.push(predicate.into());
                    }
                }
                SearchSourceFilter::Municipios => {
                    if !self.caps.has_ine_municipais {
                        return Ok(Vec::new());
                    }
                    if can_drive {
                        drive_cte = Some("SELECT DISTINCT nif FROM ine_financas_municipais");
                    } else {
                        conds.push(
                            "EXISTS(SELECT 1 FROM ine_financas_municipais m WHERE m.nif = e.nif)"
                                .to_string(),
                        );
                    }
                }
            }
        }

        if trimmed.is_empty() && conds.is_empty() && drive_cte.is_none() {
            return Ok(Vec::new());
        }

        let consig_expr = if self.caps.has_at_consignacao {
            "EXISTS(SELECT 1 FROM at_consignacao ac WHERE ac.nif = e.nif)"
        } else {
            "0"
        };

        // Se o utilizador passou um NIF válido, devolve correspondência direta (respeitando filtros ativos)
        if !trimmed.is_empty()
            && let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(trimmed)
        {
            let mut nif_params = params_vec.clone();
            let mut nif_conds = conds.clone();
            nif_params.push(rusqlite::types::Value::Text(nif));
            nif_conds.push(format!("e.nif = ?{}", nif_params.len()));
            let sql = format!(
                r#"
                SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae,
                       EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                       {consig_expr}
                FROM entidades e
                {}
                LIMIT 1
                "#,
                join_where(&nif_conds)
            );
            let mut stmt = self.conn.prepare(&sql)?;
            let hits = stmt
                .query_map(params_from_iter(nif_params.iter()), |r| {
                    Ok(SearchHit {
                        nif: r.get(0)?,
                        kind: EntityKind::from_db_str(&r.get::<_, String>(1)?),
                        nome_principal: r.get(2)?,
                        sede: r.get(3)?,
                        cae: r.get(4)?,
                        is_startup: r.get::<_, i64>(5)? != 0,
                        is_consignacao_irs: r.get::<_, i64>(6)? != 0,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            if !hits.is_empty() || !conds.is_empty() {
                return Ok(hits);
            }
        }

        let sql = if !trimmed.is_empty() {
            let fts_expr = build_fts_query(trimmed);
            if fts_expr.is_empty() {
                return Ok(Vec::new());
            }
            params_vec.push(rusqlite::types::Value::Text(fts_expr));
            conds.insert(0, format!("entidades_fts MATCH ?{}", params_vec.len()));
            params_vec.push(rusqlite::types::Value::Integer(limit as i64));
            let lim_idx = params_vec.len();
            format!(
                r#"
                SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae,
                       EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                       {consig_expr}
                FROM entidades_fts f
                JOIN entidades e ON e.nif = f.nif
                {}
                ORDER BY bm25(entidades_fts, 1.0, 5.0, 2.0)
                LIMIT ?{lim_idx}
                "#,
                join_where(&conds)
            )
        } else if let Some(cte_sql) = drive_cte {
            params_vec.push(rusqlite::types::Value::Integer(limit as i64));
            let lim_idx = params_vec.len();
            format!(
                r#"
                WITH driver_nifs AS (
                    {cte_sql}
                )
                SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae,
                       EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                       {consig_expr}
                FROM driver_nifs dn
                JOIN entidades e ON e.nif = dn.nif
                {}
                ORDER BY e.nome_principal ASC
                LIMIT ?{lim_idx}
                "#,
                join_where(&conds)
            )
        } else {
            params_vec.push(rusqlite::types::Value::Integer(limit as i64));
            let lim_idx = params_vec.len();
            format!(
                r#"
                SELECT e.nif, e.kind, e.nome_principal, e.sede, e.cae,
                       EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                       {consig_expr}
                FROM entidades e
                {}
                ORDER BY e.nome_principal ASC
                LIMIT ?{lim_idx}
                "#,
                join_where(&conds)
            )
        };

        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params_from_iter(params_vec.iter()), |r| {
                Ok(SearchHit {
                    nif: r.get(0)?,
                    kind: EntityKind::from_db_str(&r.get::<_, String>(1)?),
                    nome_principal: r.get(2)?,
                    sede: r.get(3)?,
                    cae: r.get(4)?,
                    is_startup: r.get::<_, i64>(5)? != 0,
                    is_consignacao_irs: r.get::<_, i64>(6)? != 0,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(rows)
    }
}

/// Sanitiza termos de pesquisa do utilizador para uma query FTS5 segura com prefix matching.
fn build_fts_query(raw: &str) -> String {
    raw.split(|c: char| !c.is_alphanumeric())
        .filter(|tok| !tok.is_empty())
        .map(|tok| format!("\"{}\"*", tok.replace('"', "")))
        .collect::<Vec<_>>()
        .join(" ")
}
