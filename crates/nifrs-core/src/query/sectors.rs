//! Distribuição e agregação de entidades por setor de atividade e região.
use std::collections::HashMap;

use rusqlite::{OptionalExtension, params, params_from_iter};

use super::{
    BucketCount, CohortTotals, Database, EntityCompactSummary, RegionRankEntry, RegionSummary,
    SectorRankEntry, SectorSummary, ascii_prefix_upper_bound, escape_sql_like,
};
use crate::error::{NifrsError, Result};
use crate::nif::fold_pt_text;

impl Database {
    /// Lista as divisões CAE (2 dígitos) mais representadas na base de dados local.
    pub fn list_sectors(&self, limit: usize) -> Result<Vec<SectorRankEntry>> {
        let limit = limit.clamp(1, 200) as i64;
        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT substr(cae, 1, 2) AS div,
                   COUNT(*) AS total_entidades,
                   COALESCE(SUM(CASE WHEN pme = 1 THEN 1 ELSE 0 END), 0) AS pme_count,
                   COALESCE(SUM(COALESCE(b.tot_valor_adjudicatario, 0.0)), 0.0) AS base_adj_eur
            FROM entidades e
            LEFT JOIN base_entidades_resumo b ON b.nif = e.nif
            WHERE e.cae IS NOT NULL AND length(e.cae) >= 2
            GROUP BY div
            ORDER BY total_entidades DESC, base_adj_eur DESC
            LIMIT ?1
            "#,
        )?;
        let rows = stmt
            .query_map([limit], |r| {
                let div: String = r.get(0)?;
                let designacao = cae_division_label_pt(&div).to_string();
                Ok(SectorRankEntry {
                    cae_divisao: div,
                    designacao,
                    total_entidades: r.get::<_, i64>(1)? as u64,
                    entidades_pme: r.get::<_, i64>(2)? as u64,
                    base_adjudicatario_eur: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Lista os concelhos/sedes mais representados na base de dados local (agrupando sem acentos/maiúsculas).
    pub fn list_regions(&self, limit: usize) -> Result<Vec<RegionRankEntry>> {
        // Uma consulta explícita à lista nacional deve poder incluir
        // todos os concelhos, mantendo o limite das sedes não normalizadas.
        let limit = limit.clamp(1, if self.caps.use_concelho { 400 } else { 200 }) as i64;
        let (display, group, filter) = if self.caps.use_concelho {
            (
                "e.concelho",
                "e.concelho_fold",
                "e.concelho_fold IS NOT NULL",
            )
        } else if self.caps.use_sede_fold {
            ("e.sede", "e.sede_fold", "e.sede_fold IS NOT NULL")
        } else {
            (
                "e.sede",
                "nifrs_fold(trim(e.sede))",
                "e.sede IS NOT NULL AND trim(e.sede) != ''",
            )
        };
        let sql=format!("SELECT MAX(trim({display})), COUNT(*) AS total_entidades,
                   COALESCE(SUM(CASE WHEN e.pme = 1 THEN 1 ELSE 0 END), 0),
                   COALESCE(SUM(COALESCE(b.tot_valor_adjudicatario, 0.0)), 0.0) AS base_adj_eur
            FROM entidades e LEFT JOIN base_entidades_resumo b ON b.nif=e.nif
            WHERE {filter} GROUP BY {group} ORDER BY total_entidades DESC, base_adj_eur DESC, {group} ASC LIMIT ?1");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt
            .query_map([limit], |r| {
                Ok(RegionRankEntry {
                    sede: r.get(0)?,
                    total_entidades: r.get::<_, i64>(1)? as u64,
                    entidades_pme: r.get::<_, i64>(2)? as u64,
                    base_adjudicatario_eur: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Agrega métricas multi-fonte, distribuição territorial, top entidades e benchmark BdP
    /// para um prefixo CAE (2 a 5 dígitos, ex.: `62`, `620`, `11071`).
    pub fn sector_summary(&self, raw_cae_prefix: &str, top_limit: usize) -> Result<SectorSummary> {
        let digits: String = raw_cae_prefix
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        if digits.len() < 2 || digits.len() > 5 {
            return Err(NifrsError::Other(format!(
                "Prefixo CAE inválido '{raw_cae_prefix}': indica entre 2 e 5 dígitos (ex.: 62, 620, 11071)."
            )));
        }
        let top_limit = top_limit.clamp(1, 50);

        let (effective_prefix, where_sql, params_vec): (
            String,
            &'static str,
            Vec<rusqlite::types::Value>,
        ) = if digits.len() == 5 {
            (
                digits.clone(),
                "e.cae = ?1",
                vec![rusqlite::types::Value::Text(digits.clone())],
            )
        } else if digits.len() == 4 {
            let hi = ascii_prefix_upper_bound(&digits).unwrap_or_else(|| format!("{digits}\u{FF}"));
            let has_direct: bool = self.conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM entidades e WHERE e.cae >= ?1 AND e.cae < ?2)",
                params![&digits, &hi],
                |r| r.get::<_, i64>(0),
            )? != 0;
            // Um prefixo com série própria no INE continua válido mesmo sem
            // entidades locais. A correção de zeros serve só para códigos antigos.
            if has_direct || digits.starts_with('0') || !self.ine_setor(&digits)?.is_empty() {
                (
                    digits.clone(),
                    "e.cae >= ?1 AND e.cae < ?2",
                    vec![
                        rusqlite::types::Value::Text(digits.clone()),
                        rusqlite::types::Value::Text(hi),
                    ],
                )
            } else {
                let padded = format!("0{digits}");
                (
                    padded.clone(),
                    "e.cae = ?1",
                    vec![rusqlite::types::Value::Text(padded)],
                )
            }
        } else {
            let hi = ascii_prefix_upper_bound(&digits).unwrap_or_else(|| format!("{digits}\u{FF}"));
            (
                digits.clone(),
                "e.cae >= ?1 AND e.cae < ?2",
                vec![
                    rusqlite::types::Value::Text(digits.clone()),
                    rusqlite::types::Value::Text(hi),
                ],
            )
        };

        let agg = self.aggregate_cohort(where_sql, &params_vec, top_limit, true, false)?;

        // Benchmark oficial BPstat para o setor (usando o prefixo preenchido com zeros à direita para 5 dígitos)
        let cae5_for_bpstat = if effective_prefix.len() == 5 {
            effective_prefix.clone()
        } else {
            format!("{effective_prefix:0<5}")
        };
        let benchmark_setor = self.load_bpstat_benchmark(&cae5_for_bpstat)?;

        let div = &effective_prefix[..2];
        Ok(SectorSummary {
            ine_portugal: self.ine_setor(&effective_prefix)?,
            cae_prefixo: effective_prefix.clone(),
            designacao_divisao: cae_division_label_pt(div).to_string(),
            totais: agg.totais,
            top_sedes: agg.top_sedes,
            top_entidades: agg.top_entidades,
            benchmark_setor,
            built_at: self.built_at()?,
        })
    }

    /// Agrega métricas multi-fonte, distribuição por CAE, top entidades e finanças municipais INE
    /// para um concelho/sede (correspondência exata sem acentos primeiro, com fallback parcial).
    pub fn region_summary(&self, raw_sede: &str, top_limit: usize) -> Result<RegionSummary> {
        let trimmed = raw_sede.trim();
        if trimmed.is_empty() {
            return Err(NifrsError::Other(
                "Indica o nome de um concelho ou sede (ex.: Lisboa, Porto, Braga).".into(),
            ));
        }
        let top_limit = top_limit.clamp(1, 50);
        let folded = fold_pt_text(trimmed);

        let exact_where = if self.caps.use_concelho {
            "e.concelho_fold = ?1"
        } else if self.caps.use_sede_fold {
            "e.sede_fold = ?1"
        } else {
            "e.sede IS NOT NULL AND nifrs_fold(trim(e.sede)) = ?1"
        };
        let exact_params = vec![rusqlite::types::Value::Text(folded.clone())];
        let exact_agg =
            self.aggregate_cohort(exact_where, &exact_params, top_limit, false, true)?;

        let (correspondencia, agg) = if exact_agg.totais.total_entidades > 0 {
            ("exata".to_string(), exact_agg)
        } else {
            let escaped = escape_sql_like(&folded);
            let partial_where = if self.caps.use_concelho {
                "e.concelho_fold LIKE ?1 ESCAPE '\\'"
            } else if self.caps.use_sede_fold {
                "e.sede_fold LIKE ?1 ESCAPE '\\'"
            } else {
                "e.sede IS NOT NULL AND nifrs_fold(trim(e.sede)) LIKE ?1 ESCAPE '\\'"
            };
            let partial_params = vec![rusqlite::types::Value::Text(format!("%{escaped}%"))];
            if self.caps.use_concelho {
                let matches: i64 = self.conn.query_row(
                    &format!("SELECT COUNT(DISTINCT concelho_fold) FROM entidades e WHERE {partial_where}"),
                    rusqlite::params_from_iter(&partial_params),
                    |r| r.get(0),
                )?;
                if matches > 1 {
                    return Err(NifrsError::Other(
                        "Há vários concelhos com esse nome parcial. Indica o nome completo.".into(),
                    ));
                }
            }
            (
                "parcial".to_string(),
                self.aggregate_cohort(partial_where, &partial_params, top_limit, false, true)?,
            )
        };

        let sede_canonica = agg.sede_canonica.unwrap_or_else(|| trimmed.to_string());

        // Finanças Municipais (INE) do município correspondente, se existir
        let financas_municipais = if self.caps.has_ine_municipais {
            let mun_nif: Option<String> = self
                .conn
                .query_row(
                    "SELECT nif FROM ine_financas_municipais WHERE nifrs_fold(municipio_nome) = ?1 LIMIT 1",
                    [&folded],
                    |r| r.get(0),
                )
                .optional()?
                .or_else(|| {
                    let canon_fold = fold_pt_text(&sede_canonica);
                    self.conn
                        .query_row(
                            "SELECT nif FROM ine_financas_municipais WHERE nifrs_fold(municipio_nome) = ?1 LIMIT 1",
                            [&canon_fold],
                            |r| r.get(0),
                        )
                        .optional()
                        .ok()
                        .flatten()
                });
            match mun_nif {
                Some(nif) => self.load_financas_municipais(&nif)?,
                None => None,
            }
        } else {
            None
        };

        Ok(RegionSummary {
            sede_pesquisada: trimmed.to_string(),
            sede_canonica,
            correspondencia,
            totais: agg.totais,
            top_caes: agg.top_caes,
            top_entidades: agg.top_entidades,
            financas_municipais,
            built_at: self.built_at()?,
        })
    }

    // A ficha agregada e a lista por NIF partilham a seleção de parcelas,
    // a atribuição por papel e o tratamento de quotas incompletas.
    pub(super) fn cohort_sql(&self, where_sql: &str, members: bool) -> String {
        let consig_exists = if self.caps.has_at_consignacao {
            "EXISTS(SELECT 1 FROM at_consignacao ac WHERE ac.nif = c.nif)"
        } else {
            "0"
        };
        let gleif_exists = if self.caps.has_gleif_entidades {
            "EXISTS(SELECT 1 FROM gleif_entidades g WHERE g.nif = c.nif)"
        } else {
            "0"
        };
        let eu_fts_cte = if self.caps.has_eu_fts_grants {
            "SELECT c.nif, SUM(COALESCE(f.montante_contratado, f.montante_estimado)) AS v, count(*) AS n, max(f.montante_contratado IS NULL AND f.montante_estimado IS NULL) AS gap FROM cohort c CROSS JOIN eu_fts_grants f ON f.nif = c.nif GROUP BY c.nif"
        } else {
            "SELECT '' AS nif, NULL AS v, 0 AS n, 0 AS gap WHERE 0"
        };
        let bf_cte = if self.caps.has_beneficios_fiscais {
            "SELECT c.nif, SUM(bf.valor) AS v, count(*) AS n, max(bf.valor IS NULL) AS gap FROM cohort c CROSS JOIN beneficios_fiscais bf ON bf.nif = c.nif GROUP BY c.nif"
        } else {
            "SELECT '' AS nif, NULL AS v, 0 AS n, 0 AS gap WHERE 0"
        };

        let location = if self.caps.use_concelho {
            "e.concelho"
        } else {
            "e.sede"
        };
        let name = if members { ", e.nome_principal" } else { "" };
        let details = if members {
            r#"c.nome_principal,
               b.tot_adjudicatario, b.tot_valor_adjudicatario, b.tot_valor_adjudicatario IS NULL,
               b.tot_adjudicante, b.tot_valor_adjudicante, b.tot_valor_adjudicante IS NULL,
               prr_t.n, prr_t.v, prr_t.gap, pt30_t.n, pt30_t.v, pt30_t.gap,
               pt20_t.n, pt20_t.v, pt20_t.gap, fts_t.n, fts_t.v, fts_t.gap,
               bf_t.n, bf_t.v, bf_t.gap, igf_t.n, igf_t.v, igf_t.gap"#
                .to_owned()
        } else {
            format!(
                r#"
                {consig_exists},
                {gleif_exists},
                COALESCE(b.tot_adjudicatario, 0),
                COALESCE(b.tot_valor_adjudicatario, 0.0),
                COALESCE(b.tot_adjudicante, 0),
                COALESCE(b.tot_valor_adjudicante, 0.0),
                CASE WHEN prr_t.nif IS NOT NULL THEN 1 ELSE 0 END,
                COALESCE(prr_t.v, 0.0),
                COALESCE(prr_t.vp, 0.0),
                CASE WHEN pt30_t.nif IS NOT NULL THEN 1 ELSE 0 END,
                COALESCE(pt30_t.v, 0.0),
                CASE WHEN pt20_t.nif IS NOT NULL THEN 1 ELSE 0 END,
                COALESCE(pt20_t.v, 0.0),
                CASE WHEN fts_t.nif IS NOT NULL THEN 1 ELSE 0 END,
                COALESCE(fts_t.v, 0.0),
                CASE WHEN bf_t.nif IS NOT NULL THEN 1 ELSE 0 END,
                COALESCE(bf_t.v, 0.0),
                CASE WHEN igf_t.nif IS NOT NULL THEN 1 ELSE 0 END,
                COALESCE(igf_t.v, 0.0)"#
            )
        };
        let projects = if members {
            "count(DISTINCT p.cd_projeto)"
        } else {
            "0"
        };
        format!(
            r#"
            WITH cohort AS MATERIALIZED (
                SELECT e.nif, e.pme, {location} AS sede, e.cae{name}
                FROM entidades e
                WHERE {where_sql}
            ),
            prr_t AS (
                SELECT c.nif,
                       SUM(p.valor_contratado) AS v,
                       {projects} AS n,
                       max(p.valor_contratado IS NULL) AS gap,
                       SUM(COALESCE(p.valor_pago, 0.0)) AS vp
                FROM cohort c
                CROSS JOIN prr_entidades p ON p.nif = c.nif
                WHERE p.papel_entidade = 'Beneficiário Final'
                GROUP BY c.nif
            ),
            pt30_t AS (
                SELECT c.nif,
                       SUM(p.fundo_aprovado) AS v, count(*) AS n,
                       max(p.fundo_aprovado IS NULL) AS gap
                FROM cohort c
                CROSS JOIN pt2030_entidades p ON p.nif = c.nif
                GROUP BY c.nif
            ),
            pt20_t AS (
                SELECT b.nif, SUM(o.apoio_aprovado * b.percentagem / 100.0) AS v,
                       count(*) AS n, max(o.apoio_aprovado IS NULL OR b.percentagem IS NULL) AS gap
                FROM (
                    SELECT c.nif,p.codigo_operacao,
                           CASE WHEN count(p.percentagem)=count(*) THEN sum(p.percentagem) END AS percentagem
                    FROM cohort c CROSS JOIN pt2020_beneficiarios p ON p.nif=c.nif
                    GROUP BY c.nif,p.codigo_operacao
                ) b
                LEFT JOIN pt2020_operacoes o USING(codigo_operacao)
                GROUP BY b.nif
            ),
            fts_t AS ({eu_fts_cte}),
            bf_t AS ({bf_cte}),
            igf_t AS (
                SELECT c.nif,
                       SUM(s.valor) AS v, count(*) AS n, max(s.valor IS NULL) AS gap
                FROM cohort c
                CROSS JOIN subvencoes s ON s.nif_beneficiario = c.nif
                GROUP BY c.nif
            )
            SELECT
                c.nif,
                c.pme,
                c.sede,
                c.cae,
                EXISTS(SELECT 1 FROM startups st WHERE st.nif = c.nif),
                {details}
            FROM cohort c
            LEFT JOIN base_entidades_resumo b ON b.nif = c.nif
            LEFT JOIN prr_t ON prr_t.nif = c.nif
            LEFT JOIN pt30_t ON pt30_t.nif = c.nif
            LEFT JOIN pt20_t ON pt20_t.nif = c.nif
            LEFT JOIN fts_t ON fts_t.nif = c.nif
            LEFT JOIN bf_t ON bf_t.nif = c.nif
            LEFT JOIN igf_t ON igf_t.nif = c.nif
            "#
        )
    }

    /// Agrega todas as fontes, distribuições (sedes/CAEs) e ranking de topo de uma coorte numa
    /// única passagem SQLite (`WITH cohort AS MATERIALIZED` + `CROSS JOIN` a partir da coorte).
    fn aggregate_cohort(
        &self,
        where_sql: &str,
        params_slice: &[rusqlite::types::Value],
        top_limit: usize,
        collect_top_sedes: bool,
        collect_top_caes: bool,
    ) -> Result<CohortAggregation> {
        let sql = self.cohort_sql(where_sql, false);
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = stmt.query(params_from_iter(params_slice.iter()))?;

        let mut totais = CohortTotals::default();
        let mut scored: Vec<(f64, String)> = Vec::new();
        let mut sedes_map: HashMap<String, (u64, String)> = HashMap::new();
        let mut raw_sedes_count: HashMap<String, u64> = HashMap::new();
        let mut caes_map: HashMap<String, u64> = HashMap::new();

        while let Some(r) = rows.next()? {
            let nif: String = r.get(0)?;
            let pme: Option<i64> = r.get(1)?;
            let sede: Option<String> = r.get(2)?;
            let cae: Option<String> = r.get(3)?;
            let is_startup: i64 = r.get(4)?;
            let is_consig: i64 = r.get(5)?;
            let is_gleif: i64 = r.get(6)?;
            let b_adj_cnt: i64 = r.get(7)?;
            let b_adj_eur: f64 = r.get(8)?;
            let b_buy_cnt: i64 = r.get(9)?;
            let b_buy_eur: f64 = r.get(10)?;
            let has_prr: i64 = r.get(11)?;
            let prr_v: f64 = r.get(12)?;
            let prr_vp: f64 = r.get(13)?;
            let has_pt30: i64 = r.get(14)?;
            let pt30_v: f64 = r.get(15)?;
            let has_pt20: i64 = r.get(16)?;
            let pt20_v: f64 = r.get(17)?;
            let has_fts: i64 = r.get(18)?;
            let fts_v: f64 = r.get(19)?;
            let has_bf: i64 = r.get(20)?;
            let bf_v: f64 = r.get(21)?;
            let has_igf: i64 = r.get(22)?;
            let igf_v: f64 = r.get(23)?;

            totais.total_entidades += 1;
            match pme {
                Some(1) => totais.entidades_pme += 1,
                Some(0) => totais.entidades_nao_pme += 1,
                _ => {}
            }
            if is_startup != 0 {
                totais.entidades_startup += 1;
            }
            if is_consig != 0 {
                totais.entidades_consignacao_irs += 1;
            }
            if is_gleif != 0 {
                totais.entidades_gleif += 1;
            }
            totais.base_adjudicatario_contratos += b_adj_cnt.max(0) as u64;
            totais.base_adjudicatario_eur += b_adj_eur;
            totais.base_adjudicante_contratos += b_buy_cnt.max(0) as u64;
            totais.base_adjudicante_eur += b_buy_eur;
            if has_prr != 0 {
                totais.prr_entidades += 1;
                totais.prr_contratado_eur += prr_v;
                totais.prr_pago_eur += prr_vp;
            }
            if has_pt30 != 0 {
                totais.pt2030_entidades += 1;
                totais.pt2030_fundo_aprovado_eur += pt30_v;
            }
            if has_pt20 != 0 {
                totais.pt2020_entidades += 1;
                totais.pt2020_quota_estimada_eur += pt20_v;
            }
            if has_fts != 0 {
                totais.eu_fts_entidades += 1;
                totais.eu_fts_contratado_eur += fts_v;
            }
            if has_bf != 0 {
                totais.bf_entidades += 1;
                totais.bf_total_eur += bf_v;
            }
            if has_igf != 0 {
                totais.igf_entidades += 1;
                totais.igf_recebido_eur += igf_v;
            }

            if collect_top_sedes
                && let Some(raw_s) = sede.as_deref().map(str::trim).filter(|s| !s.is_empty())
            {
                let key = fold_pt_text(raw_s);
                let entry = sedes_map
                    .entry(key)
                    .or_insert_with(|| (0, raw_s.to_string()));
                entry.0 += 1;
                if raw_s > entry.1.as_str() {
                    entry.1 = raw_s.to_string();
                }
            }
            if collect_top_caes {
                if let Some(raw_s) = sede.filter(|s| !s.trim().is_empty()) {
                    *raw_sedes_count.entry(raw_s).or_insert(0) += 1;
                }
                if let Some(c_str) = cae.as_deref() {
                    let div: String = c_str.chars().take(2).collect();
                    if div.chars().count() == 2 {
                        *caes_map.entry(div).or_insert(0) += 1;
                    }
                }
            }

            let score = b_adj_eur + prr_v + pt30_v + pt20_v + fts_v + bf_v + igf_v;
            scored.push((score, nif));
        }
        drop(rows);
        drop(stmt);

        if totais.total_entidades == 0 {
            return Ok(CohortAggregation {
                totais,
                top_entidades: Vec::new(),
                top_sedes: Vec::new(),
                top_caes: Vec::new(),
                sede_canonica: None,
            });
        }

        // Top entidades da coorte (score DESC, nif ASC)
        let take_n = top_limit.min(scored.len());
        if take_n < scored.len() {
            scored.select_nth_unstable_by(take_n, |a, b| {
                b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1))
            });
            scored.truncate(take_n);
        }
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

        let mut top_entidades = Vec::with_capacity(scored.len());
        for (_, nif) in scored {
            if let Some(summary) = self.load_compact_summary(&nif)? {
                top_entidades.push(summary);
            }
        }

        let mut top_sedes: Vec<BucketCount> = sedes_map
            .into_values()
            .map(|(contagem, nome)| BucketCount {
                chave: nome.clone(),
                designacao: nome,
                contagem,
            })
            .collect();
        top_sedes.sort_by(|a, b| {
            b.contagem
                .cmp(&a.contagem)
                .then_with(|| a.designacao.cmp(&b.designacao))
        });
        top_sedes.truncate(10);

        let mut top_caes: Vec<BucketCount> = caes_map
            .into_iter()
            .map(|(div, contagem)| BucketCount {
                designacao: cae_division_label_pt(&div).to_string(),
                chave: div,
                contagem,
            })
            .collect();
        top_caes.sort_by(|a, b| {
            b.contagem
                .cmp(&a.contagem)
                .then_with(|| a.chave.cmp(&b.chave))
        });
        top_caes.truncate(10);

        let sede_canonica = raw_sedes_count
            .into_iter()
            .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
            .map(|(s, _)| s);

        Ok(CohortAggregation {
            totais,
            top_entidades,
            top_sedes,
            top_caes,
            sede_canonica,
        })
    }
}

struct CohortAggregation {
    totais: CohortTotals,
    top_entidades: Vec<EntityCompactSummary>,
    top_sedes: Vec<BucketCount>,
    top_caes: Vec<BucketCount>,
    sede_canonica: Option<String>,
}

/// Rótulo legível em português para uma divisão CAE de 2 dígitos.
pub fn cae_division_label_pt(div: &str) -> &'static str {
    match div {
        "01" => "Agricultura, produção animal, caça e serviços relacionados",
        "02" => "Silvicultura e exploração florestal",
        "03" => "Pesca e aquicultura",
        "05" | "06" | "07" | "08" | "09" => "Indústrias extrativas",
        "10" => "Indústrias alimentares",
        "11" => "Indústria das bebidas",
        "12" => "Indústria do tabaco",
        "13" => "Fabricação de têxteis",
        "14" => "Indústria do vestuário",
        "15" => "Indústria do couro e calçado",
        "16" => "Indústrias da madeira e da cortiça",
        "17" => "Fabricação de pasta, papel e cartão",
        "18" => "Impressão e reprodução de suportes gravados",
        "19" => "Fabricação de coque e produtos petrolíferos refinados",
        "20" => "Fabricação de produtos químicos",
        "21" => "Fabricação de produtos farmacêuticos",
        "22" => "Fabricação de artigos de borracha e matérias plásticas",
        "23" => "Fabricação de outros produtos minerais não metálicos",
        "24" => "Indústrias metalúrgicas de base",
        "25" => "Fabricação de produtos metálicos",
        "26" => "Fabricação de equipamentos informáticos e eletrónicos",
        "27" => "Fabricação de equipamento elétrico",
        "28" => "Fabricação de máquinas e equipamentos",
        "29" => "Fabricação de veículos automóveis e componentes",
        "30" => "Fabricação de outro equipamento de transporte",
        "31" => "Fabricação de mobiliário e colchões",
        "32" => "Outras indústrias transformadoras",
        "33" => "Reparação, manutenção e instalação de máquinas",
        "35" => "Eletricidade, gás, vapor e água quente/fria",
        "36" => "Captação, tratamento e distribuição de água",
        "37" => "Recolha, drenagem e tratamento de águas residuais",
        "38" => "Recolha, tratamento e eliminação de resíduos",
        "39" => "Descontaminação e gestão de resíduos",
        "41" => "Promoção imobiliária e construção de edifícios",
        "42" => "Engenharia civil",
        "43" => "Atividades especializadas de construção",
        "45" => "Comércio, manutenção e reparação de veículos automóveis",
        "46" => "Comércio por grosso",
        "47" => "Comércio a retalho",
        "49" => "Transportes terrestres e por oleodutos/gasodutos",
        "50" => "Transportes por água",
        "51" => "Transportes aéreos",
        "52" => "Armazenagem e atividades auxiliares dos transportes",
        "53" => "Atividades postais e de courier",
        "55" => "Alojamento",
        "56" => "Restauração e similares",
        "58" => "Atividades de edição",
        "59" => "Cinema, vídeo, televisão e gravação de som",
        "60" => "Atividades de rádio e televisão",
        "61" => "Telecomunicações",
        "62" => "Consultoria e programação informática",
        "63" => "Atividades dos serviços de informação",
        "64" => "Atividades de serviços financeiros",
        "65" => "Seguros, resseguros e fundos de pensões",
        "66" => "Atividades auxiliares de serviços financeiros e seguros",
        "68" => "Atividades imobiliárias",
        "69" => "Atividades jurídicas e de contabilidade",
        "70" => "Atividades das sedes sociais e consultoria de gestão",
        "71" => "Arquitetura, engenharia e ensaios técnicos",
        "72" => "Investigação científica e desenvolvimento",
        "73" => "Publicidade, estudos de mercado e sondagens",
        "74" => "Outras atividades de consultoria, científicas e técnicas",
        "75" => "Atividades veterinárias",
        "77" => "Atividades de aluguer",
        "78" => "Atividades de emprego",
        "79" => "Agências de viagem e operadores turísticos",
        "80" => "Atividades de investigação e segurança",
        "81" => "Atividades relacionadas com edifícios e plantação",
        "82" => "Atividades administrativas e apoio prestados às empresas",
        "84" => "Administração Pública e Defesa; Segurança Social Obrigatória",
        "85" => "Educação",
        "86" => "Atividades de saúde humana",
        "87" => "Atividades de apoio social com alojamento",
        "88" => "Atividades de apoio social sem alojamento",
        "90" => "Atividades de teatro, música, dança e artísticas",
        "91" => "Bibliotecas, arquivos, museus e atividades culturais",
        "92" => "Lotarias e outros jogos de aposta",
        "93" => "Atividades desportivas, de diversão e recreativas",
        "94" => "Atividades das organizações associativas",
        "95" => "Reparação de computadores e bens de uso pessoal",
        "96" => "Outras atividades de serviços pessoais",
        "97" | "98" => "Atividades das famílias empregadoras",
        "99" => "Organismos internacionais e instituições extraterritoriais",
        _ => "Outras atividades económicas",
    }
}
