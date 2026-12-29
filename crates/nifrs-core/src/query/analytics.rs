//! Análise da contratação pública e das redes de parceiros de uma entidade.
use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};

use super::{Database, EntityAnalytics, EntityAnalyticsReport, PartnerSummary, base_fast, round1};
use crate::error::{NifrsError, Result};
use crate::nif::{
    EntityKind, NifParseOutcome, parse_collective_nif, sanitize_cp1252_control_chars,
};

impl Database {
    /// Calcula sinais analíticos de contratação pública e a rede de parceiros de uma entidade coletiva.
    pub fn entity_analytics(
        &self,
        raw_nif: &str,
        top_n: usize,
    ) -> Result<Option<EntityAnalyticsReport>> {
        let nif = match parse_collective_nif(raw_nif) {
            NifParseOutcome::Accepted { nif, .. } => nif,
            NifParseOutcome::FilteredPersonal | NifParseOutcome::InvalidOrNonPt => {
                return Err(NifrsError::InvalidOrFilteredNif(raw_nif.to_string()));
            }
        };

        let header: Option<(String, String, Option<String>, Option<String>)> = self
            .conn
            .prepare_cached("SELECT kind, nome_principal, sede, cae FROM entidades WHERE nif = ?1")?
            .query_row([&nif], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?;

        let Some((kind_str, nome_principal, sede, cae)) = header else {
            return Ok(None);
        };

        let top_n = top_n.clamp(1, 50);
        let nome_principal = sanitize_cp1252_control_chars(&nome_principal);
        let base_bundle =
            self.load_base_and_analytics_unified(&nif, 0, 0, top_n, top_n.clamp(5, 20), false)?;
        let analise = self.finish_analytics(
            &nif,
            cae.as_deref(),
            None,
            top_n,
            top_n.max(20),
            base_bundle,
        )?;
        Ok(Some(EntityAnalyticsReport {
            nif,
            kind: EntityKind::from_db_str(&kind_str),
            nome_principal,
            sede,
            cae,
            analise,
        }))
    }

    pub(super) fn finish_analytics(
        &self,
        nif: &str,
        cae: Option<&str>,
        known_gleif_lei: Option<&str>,
        top_n: usize,
        max_group_children: usize,
        base_bundle: base_fast::BaseEntityBundle,
    ) -> Result<EntityAnalytics> {
        let top_parceiros_consorcio = self.load_consortium_partners(nif, top_n)?;
        let top_concedentes_igf = self.load_igf_grantors(nif, top_n)?;
        let grupo_economico = self.load_gleif_group(nif, known_gleif_lei, max_group_children)?;
        let benchmark_setor = match cae {
            Some(c) => self.load_bpstat_benchmark(c)?,
            None => None,
        };

        Ok(EntityAnalytics {
            categorias_cpv: self.categorias_cpv(nif, top_n)?,
            convites_base: self.convites(nif, top_n)?,
            base_como_adjudicatario: base_bundle.base_como_adjudicatario,
            base_como_adjudicante: base_bundle.base_como_adjudicante,
            top_compradores_base: base_bundle.top_compradores_base,
            top_fornecedores_base: base_bundle.top_fornecedores_base,
            top_parceiros_consorcio,
            top_concedentes_igf,
            grupo_economico,
            benchmark_setor,
            indicadores_contratacao: base_bundle.indicadores_contratacao,
        })
    }

    /// Identifica os principais co-beneficiários recorrentes em consórcios PRR (apenas Beneficiário Final),
    /// PT2030 e PT2020/MAR2020.
    fn load_consortium_partners(&self, nif: &str, top_n: usize) -> Result<Vec<PartnerSummary>> {
        struct Acc {
            nome: String,
            contagem: u64,
            valor_total: f64,
            fontes: Vec<String>,
        }
        let mut map: HashMap<String, Acc> = HashMap::new();

        let mut merge =
            |partner_nif: String, nome: String, cnt: u64, val: f64, fonte: &'static str| {
                let entry = map.entry(partner_nif).or_insert_with(|| Acc {
                    nome: nome.clone(),
                    contagem: 0,
                    valor_total: 0.0,
                    fontes: Vec::new(),
                });
                entry.contagem += cnt;
                entry.valor_total += val;
                if !entry.fontes.iter().any(|f| f == fonte) {
                    entry.fontes.push(fonte.to_string());
                }
            };

        // 1. PRR (apenas Beneficiário Final para não emparelhar com organismos intermediários)
        {
            let mut stmt = self.conn.prepare_cached(
                r#"
                WITH shared AS (
                    SELECT DISTINCT p1.cd_projeto, p2.nif AS partner_nif
                    FROM prr_entidades p1
                    JOIN prr_entidades p2
                      ON p2.cd_projeto = p1.cd_projeto
                     AND p2.nif != ?1
                    WHERE p1.nif = ?1
                      AND p1.papel_entidade = 'Beneficiário Final'
                      AND p2.papel_entidade = 'Beneficiário Final'
                )
                SELECT s.partner_nif,
                       COALESCE(e.nome_principal, s.partner_nif),
                       COUNT(*),
                       COALESCE(SUM(pr.valor_aprovado), 0.0)
                FROM shared s
                LEFT JOIN prr_projetos pr ON pr.cd_projeto = s.cd_projeto
                LEFT JOIN entidades e ON e.nif = s.partner_nif
                GROUP BY s.partner_nif
                "#,
            )?;
            let rows = stmt
                .query_map([nif], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)? as u64,
                        r.get::<_, f64>(3)?,
                    ))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            for (pn, nome, cnt, val) in rows {
                merge(pn, nome, cnt, val, "PRR");
            }
        }

        // 2. PT2030
        {
            let mut stmt = self.conn.prepare_cached(
                r#"
                WITH shared AS (
                    SELECT DISTINCT p1.codigo_operacao, p2.nif AS partner_nif
                    FROM pt2030_entidades p1
                    JOIN pt2030_entidades p2
                      ON p2.codigo_operacao = p1.codigo_operacao
                     AND p2.nif != ?1
                    WHERE p1.nif = ?1
                )
                SELECT s.partner_nif,
                       COALESCE(e.nome_principal, s.partner_nif),
                       COUNT(*),
                       COALESCE(SUM(o.fundo_aprovado), 0.0)
                FROM shared s
                LEFT JOIN pt2030_operacoes o ON o.codigo_operacao = s.codigo_operacao
                LEFT JOIN entidades e ON e.nif = s.partner_nif
                GROUP BY s.partner_nif
                "#,
            )?;
            let rows = stmt
                .query_map([nif], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)? as u64,
                        r.get::<_, f64>(3)?,
                    ))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            for (pn, nome, cnt, val) in rows {
                merge(pn, nome, cnt, val, "PT2030");
            }
        }

        // 3. PT2020 / MAR2020
        {
            let mut stmt = self.conn.prepare_cached(
                r#"
                WITH shared AS (
                    SELECT DISTINCT b1.codigo_operacao, b2.nif AS partner_nif
                    FROM pt2020_beneficiarios b1
                    JOIN pt2020_beneficiarios b2
                      ON b2.codigo_operacao = b1.codigo_operacao
                     AND b2.nif != ?1
                    WHERE b1.nif = ?1
                )
                SELECT s.partner_nif,
                       COALESCE(e.nome_principal, s.partner_nif),
                       COUNT(*),
                       COALESCE(SUM(o.apoio_aprovado), 0.0)
                FROM shared s
                LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = s.codigo_operacao
                LEFT JOIN entidades e ON e.nif = s.partner_nif
                GROUP BY s.partner_nif
                "#,
            )?;
            let rows = stmt
                .query_map([nif], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)? as u64,
                        r.get::<_, f64>(3)?,
                    ))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            for (pn, nome, cnt, val) in rows {
                merge(pn, nome, cnt, val, "PT2020");
            }
        }

        // 4. EU FTS (co-beneficiários portugueses no mesmo compromisso legal LC)
        if self.caps.has_eu_fts_grants {
            let mut stmt = self.conn.prepare_cached(
                r#"
                WITH shared AS (
                    SELECT DISTINCT f1.ref_compromisso_legal, f2.nif AS partner_nif
                    FROM eu_fts_grants f1
                    JOIN eu_fts_grants f2
                      ON f2.ref_compromisso_legal = f1.ref_compromisso_legal
                     AND f2.nif != ?1
                    WHERE f1.nif = ?1
                      AND f1.ref_compromisso_legal IS NOT NULL
                      AND f1.ref_compromisso_legal != ''
                      AND f1.ref_compromisso_legal != '-'
                )
                SELECT s.partner_nif,
                       COALESCE(e.nome_principal, s.partner_nif),
                       COUNT(*),
                       COALESCE(SUM((
                           SELECT MAX(COALESCE(g.compromisso_total, g.montante_contratado, 0.0))
                           FROM eu_fts_grants g
                           WHERE g.ref_compromisso_legal = s.ref_compromisso_legal
                       )), 0.0)
                FROM shared s
                LEFT JOIN entidades e ON e.nif = s.partner_nif
                GROUP BY s.partner_nif
                "#,
            )?;
            let rows = stmt
                .query_map([nif], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)? as u64,
                        r.get::<_, f64>(3)?,
                    ))
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            for (pn, nome, cnt, val) in rows {
                merge(pn, nome, cnt, val, "EU FTS");
            }
        }

        let mut list: Vec<PartnerSummary> = map
            .into_iter()
            .map(|(partner_nif, acc)| PartnerSummary {
                nif: partner_nif,
                nome: acc.nome,
                contagem: acc.contagem,
                valor_total: acc.valor_total,
                quota_valor_pct: None,
                fontes: acc.fontes,
            })
            .collect();
        list.sort_by(|a, b| {
            b.contagem
                .cmp(&a.contagem)
                .then_with(|| b.valor_total.total_cmp(&a.valor_total))
                .then_with(|| a.nif.cmp(&b.nif))
        });
        list.truncate(top_n);
        Ok(list)
    }

    fn load_igf_grantors(&self, nif: &str, top_n: usize) -> Result<Vec<PartnerSummary>> {
        let total_rec: f64 = self.conn.query_row(
            "SELECT COALESCE(SUM(valor), 0.0) FROM subvencoes WHERE nif_beneficiario = ?1",
            [nif],
            |r| r.get(0),
        )?;

        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT s.nif_concedente,
                   COALESCE(e.nome_principal, MAX(s.nome_concedente), s.nif_concedente),
                   COUNT(*),
                   COALESCE(SUM(s.valor), 0.0)
            FROM subvencoes s
            LEFT JOIN entidades e ON e.nif = s.nif_concedente
            WHERE s.nif_beneficiario = ?1
              AND s.nif_concedente IS NOT NULL
              AND s.nif_concedente != ''
              AND s.nif_concedente != ?1
            GROUP BY s.nif_concedente
            ORDER BY COALESCE(SUM(s.valor), 0.0) DESC, COUNT(*) DESC
            LIMIT ?2
            "#,
        )?;
        let rows = stmt
            .query_map(params![nif, top_n as i64], |r| {
                let valor_total: f64 = r.get(3)?;
                let quota_valor_pct = if total_rec > 0.005 {
                    Some(round1(((valor_total / total_rec) * 100.0).min(100.0)))
                } else {
                    None
                };
                Ok(PartnerSummary {
                    nif: r.get(0)?,
                    nome: r.get(1)?,
                    contagem: r.get::<_, i64>(2)? as u64,
                    valor_total,
                    quota_valor_pct,
                    fontes: vec!["IGF".to_string()],
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(rows)
    }
}
