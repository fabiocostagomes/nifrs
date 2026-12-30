//! Resumos de entidades para comparação, consulta em lote e agregações por setor ou região.
use std::collections::HashSet;

use rusqlite::OptionalExtension;

use super::{
    BatchEntityRow, BatchStatus, CompareEntityItem, ComparisonCoverage, Database,
    EntityCompactSummary,
};
use crate::error::{NifrsError, Result};
use crate::nif::{
    EntityKind, NifParseOutcome, parse_collective_nif, redact_personal_nifs_in_text,
    sanitize_cp1252_control_chars,
};

impl Database {
    /// Calcula um resumo numérico compacto das 9 fontes oficiais para uma entidade coletiva já validada.
    pub(super) fn load_compact_summary(&self, nif: &str) -> Result<Option<EntityCompactSummary>> {
        Ok(self.summary_and_coverage(nif)?.map(|(summary, _)| summary))
    }

    fn summary_and_coverage(
        &self,
        nif: &str,
    ) -> Result<Option<(EntityCompactSummary, ComparisonCoverage)>> {
        struct CompactHeader {
            kind_str: String,
            nome_principal: String,
            sede: Option<String>,
            cae: Option<String>,
            pme_i: Option<i64>,
            is_startup: bool,
            is_consignacao_irs: bool,
            base_hist_adjudicatario_count: i64,
            base_hist_adjudicatario_eur: f64,
            base_hist_adjudicante_count: i64,
            base_hist_adjudicante_eur: f64,
        }

        let header_sql = if self.caps.has_at_consignacao {
            r#"
            SELECT e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                   EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                   EXISTS(SELECT 1 FROM at_consignacao ac WHERE ac.nif = e.nif),
                   COALESCE(b.tot_adjudicatario, 0),
                   COALESCE(b.tot_valor_adjudicatario, 0.0),
                   COALESCE(b.tot_adjudicante, 0),
                   COALESCE(b.tot_valor_adjudicante, 0.0)
            FROM entidades e
            LEFT JOIN base_entidades_resumo b ON b.nif = e.nif
            WHERE e.nif = ?1
            "#
        } else {
            r#"
            SELECT e.kind, e.nome_principal, e.sede, e.cae, e.pme,
                   EXISTS(SELECT 1 FROM startups s WHERE s.nif = e.nif),
                   0,
                   COALESCE(b.tot_adjudicatario, 0),
                   COALESCE(b.tot_valor_adjudicatario, 0.0),
                   COALESCE(b.tot_adjudicante, 0),
                   COALESCE(b.tot_valor_adjudicante, 0.0)
            FROM entidades e
            LEFT JOIN base_entidades_resumo b ON b.nif = e.nif
            WHERE e.nif = ?1
            "#
        };

        let header = self
            .conn
            .prepare_cached(header_sql)?
            .query_row([nif], |r| {
                Ok(CompactHeader {
                    kind_str: r.get(0)?,
                    nome_principal: r.get(1)?,
                    sede: r.get(2)?,
                    cae: r.get(3)?,
                    pme_i: r.get(4)?,
                    is_startup: r.get::<_, i64>(5)? != 0,
                    is_consignacao_irs: r.get::<_, i64>(6)? != 0,
                    base_hist_adjudicatario_count: r.get(7)?,
                    base_hist_adjudicatario_eur: r.get(8)?,
                    base_hist_adjudicante_count: r.get(9)?,
                    base_hist_adjudicante_eur: r.get(10)?,
                })
            })
            .optional()?;

        let Some(CompactHeader {
            kind_str,
            nome_principal,
            sede,
            cae,
            pme_i,
            is_startup,
            is_consignacao_irs,
            base_hist_adjudicatario_count,
            base_hist_adjudicatario_eur,
            base_hist_adjudicante_count,
            base_hist_adjudicante_eur,
        }) = header
        else {
            return Ok(None);
        };

        let (prr_projetos_count, prr_beneficiario_final_eur): (i64, f64) = self
            .conn
            .prepare_cached(
                r#"
                SELECT COUNT(DISTINCT cd_projeto), COALESCE(SUM(valor_contratado), 0.0)
                FROM prr_entidades
                WHERE nif = ?1 AND papel_entidade = 'Beneficiário Final'
                "#,
            )?
            .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?)))?;

        let (pt2030_operacoes_count, pt2030_fundo_aprovado_eur): (i64, f64) = self
            .conn
            .prepare_cached(
                "SELECT COUNT(*), COALESCE(SUM(fundo_aprovado), 0.0) FROM pt2030_entidades WHERE nif = ?1",
            )?
            .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?)))?;

        let pt2020 = self.load_pt2020(nif, 0)?;

        let (base_mod_count, base_mod_delta_preco_eur) = if self.caps.has_base_modificacoes {
            self.load_base_modificacoes_totals(nif)?
        } else {
            (0, 0.0)
        };

        let notices = if self.caps.has_base_anuncios {
            self.load_base_anuncios(nif, 0)?
        } else {
            super::BaseAnunciosSummary::default()
        };

        let (igf_recebido_count, igf_recebido_eur): (i64, f64) = self
            .conn
            .prepare_cached(
                "SELECT COUNT(*), COALESCE(SUM(valor), 0.0) FROM subvencoes WHERE nif_beneficiario = ?1",
            )?
            .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?)))?;

        let (bf_registos_count, bf_total_eur): (i64, f64) = if self.caps.has_beneficios_fiscais {
            self.conn
                .prepare_cached(
                    "SELECT COUNT(*), COALESCE(SUM(valor), 0.0) FROM beneficios_fiscais WHERE nif = ?1",
                )?
                .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?)))?
        } else {
            (0, 0.0)
        };

        let (
            eu_fts_registos_count,
            eu_fts_contratado_eur,
            eu_fts_consumido_eur,
            eu_fts_sem_contratado_ou_estimado,
            eu_fts_sem_consumido,
        ): (i64, f64, f64, u64, u64) = if self.caps.has_eu_fts_grants {
            self.conn
                    .prepare_cached(
                        r#"
                        SELECT COUNT(*),
                               COALESCE(SUM(COALESCE(montante_contratado, montante_estimado, 0.0)), 0.0),
                               COALESCE(SUM(COALESCE(montante_consumido, 0.0)), 0.0),
                               COUNT(*)-COUNT(COALESCE(montante_contratado,montante_estimado)),
                               COUNT(*)-COUNT(montante_consumido)
                        FROM eu_fts_grants
                        WHERE nif = ?1
                        "#,
                    )?
                    .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?,r.get(3)?,r.get(4)?)))?
        } else {
            (0, 0.0, 0.0, 0, 0)
        };

        let lei = self.load_gleif_lei(nif)?;

        Ok(Some((
            EntityCompactSummary {
                nif: nif.to_string(),
                kind: EntityKind::from_db_str(&kind_str),
                nome_principal: sanitize_cp1252_control_chars(&nome_principal),
                sede,
                cae,
                pme: pme_i.map(|v| v != 0),
                is_startup,
                is_consignacao_irs,
                lei,
                prr_projetos_count: prr_projetos_count as u64,
                prr_beneficiario_final_eur,
                pt2030_operacoes_count: pt2030_operacoes_count as u64,
                pt2030_fundo_aprovado_eur,
                pt2020_operacoes_count: pt2020.total_operacoes,
                pt2020_sem_estimativa_count: pt2020.operacoes_sem_aprovado_estimado,
                pt2020_quota_estimada_eur: pt2020.apoio_aprovado_proporcional_estimado,
                eu_fts_registos_count: eu_fts_registos_count as u64,
                eu_fts_contratado_eur,
                eu_fts_consumido_eur,
                base_hist_adjudicatario_count: base_hist_adjudicatario_count as u64,
                base_hist_adjudicatario_eur,
                base_hist_adjudicante_count: base_hist_adjudicante_count as u64,
                base_hist_adjudicante_eur,
                base_mod_count,
                base_mod_delta_preco_eur,
                base_anuncios_count: notices.total_anuncios,
                base_anuncios_preco_base_eur: notices.preco_base_total,
                igf_recebido_count: igf_recebido_count as u64,
                igf_recebido_eur,
                bf_registos_count: bf_registos_count as u64,
                bf_total_eur,
            },
            ComparisonCoverage {
                anuncios_sem_preco_base: notices.sem_preco_base,
                eu_fts_sem_contratado_ou_estimado,
                eu_fts_sem_consumido,
            },
        )))
    }

    /// Compara entre 2 e 10 entidades coletivas lado-a-lado através de todas as fontes oficiais.
    pub fn compare_nifs(&self, raw_nifs: &[String]) -> Result<Vec<CompareEntityItem>> {
        self.compare_with_coverage(raw_nifs, false)
    }

    pub fn compare_with_coverage(
        &self,
        raw_nifs: &[String],
        coverage: bool,
    ) -> Result<Vec<CompareEntityItem>> {
        let mut unique_nifs = Vec::new();
        for raw in raw_nifs {
            let nif = match parse_collective_nif(raw) {
                NifParseOutcome::Accepted { nif, .. } => nif,
                NifParseOutcome::FilteredPersonal | NifParseOutcome::InvalidOrNonPt => {
                    return Err(NifrsError::InvalidOrFilteredNif(raw.clone()));
                }
            };
            if !unique_nifs.contains(&nif) {
                unique_nifs.push(nif);
            }
        }
        if unique_nifs.len() < 2 {
            return Err(NifrsError::Other(
                "Indica pelo menos 2 NIFs coletivos distintos para comparar.".into(),
            ));
        }
        if unique_nifs.len() > 10 {
            return Err(NifrsError::Other(
                "A comparação suporta no máximo 10 NIFs de cada vez.".into(),
            ));
        }

        let mut out = Vec::with_capacity(unique_nifs.len());
        for nif in unique_nifs {
            let (summary, measures) = self.summary_and_coverage(&nif)?.unzip();
            out.push(CompareEntityItem {
                cobertura: measures.filter(|_| coverage),
                found: summary.is_some(),
                nif,
                summary,
            });
        }
        Ok(out)
    }

    /// Enriquece em lote uma lista de NIFs (respeitando estritamente o filtro RGPD — NIFs pessoais são mascarados).
    pub fn batch_summaries(&self, raw_nifs: &[String]) -> Result<Vec<BatchEntityRow>> {
        let mut seen_collective: HashSet<String> = HashSet::new();
        let mut out = Vec::with_capacity(raw_nifs.len());

        for raw in raw_nifs {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                continue;
            }
            match parse_collective_nif(trimmed) {
                NifParseOutcome::Accepted { nif, .. } => {
                    if !seen_collective.insert(nif.clone()) {
                        continue;
                    }
                    match self.load_compact_summary(&nif)? {
                        Some(summary) => out.push(BatchEntityRow {
                            nif,
                            status: BatchStatus::Ok,
                            summary: Some(summary),
                        }),
                        None => out.push(BatchEntityRow {
                            nif,
                            status: BatchStatus::NotFound,
                            summary: None,
                        }),
                    }
                }
                NifParseOutcome::FilteredPersonal => {
                    out.push(BatchEntityRow {
                        nif: "[NIF-RGPD]".to_string(),
                        status: BatchStatus::FilteredRgpd,
                        summary: None,
                    });
                }
                NifParseOutcome::InvalidOrNonPt => {
                    out.push(BatchEntityRow {
                        nif: redact_personal_nifs_in_text(trimmed),
                        status: BatchStatus::Invalid,
                        summary: None,
                    });
                }
            }
        }
        Ok(out)
    }
}
