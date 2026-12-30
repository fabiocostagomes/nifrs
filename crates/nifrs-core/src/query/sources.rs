//! Dados de identificação, grupos económicos, indicadores do BdP e do INE e anúncios BASE.
use std::collections::HashSet;

use rusqlite::{OptionalExtension, params};

use super::{
    BaseAnuncioItem, BaseAnunciosSummary, BpstatBenchmarkInfo, BpstatSectorMetrics,
    BpstatYearPoint, ConsignacaoIrsInfo, Database, GleifGroupInfo, GleifInfo, GleifRelationNode,
    IneFinancasMunicipaisAno, IneFinancasMunicipaisSummary, StartupInfo,
};
use crate::error::Result;
use crate::ingest::bpstat::{BPSTAT_TOTAL_SNF_CAT_ID, map_cae_to_bpstat_sector, normalize_cae5};
use crate::nif::sanitize_opt_text;

impl Database {
    pub(super) fn load_startup(&self, nif: &str) -> Result<Option<StartupInfo>> {
        Ok(self
            .conn
            .query_row(
                "SELECT firma, estatuto, file_date FROM startups WHERE nif = ?1",
                [nif],
                |r| {
                    Ok(StartupInfo {
                        firma: r.get(0)?,
                        estatuto: r.get(1)?,
                        file_date: r.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    pub(super) fn load_consignacao_irs(&self, nif: &str) -> Result<Option<ConsignacaoIrsInfo>> {
        if !self.caps.has_at_consignacao {
            return Ok(None);
        }

        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT ano, designacao, localidade, data_lista
            FROM at_consignacao
            WHERE nif = ?1
            ORDER BY ano DESC
            "#,
        )?;
        let rows: Vec<(i64, String, Option<String>, Option<String>)> = stmt
            .query_map([nif], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let Some((ultimo_ano, designacao, localidade, ultima_atualizacao)) = rows.first().cloned()
        else {
            return Ok(None);
        };

        let max_db_ano: Option<i64> =
            self.conn
                .query_row("SELECT MAX(ano) FROM at_consignacao", [], |r| r.get(0))?;
        let ativo_ultimo_ano_disponivel = max_db_ano.is_some_and(|m| ultimo_ano >= m);
        let anos_autorizados = rows.into_iter().map(|(a, _, _, _)| a).collect();

        Ok(Some(ConsignacaoIrsInfo {
            designacao,
            localidade,
            anos_autorizados,
            ultimo_ano,
            ativo_ultimo_ano_disponivel,
            ultima_atualizacao,
        }))
    }

    pub(super) fn load_gleif_lei(&self, nif: &str) -> Result<Option<String>> {
        if !self.caps.has_gleif_entidades {
            return Ok(None);
        }
        Ok(self
            .conn
            .prepare_cached(
                r#"
                SELECT lei
                FROM gleif_entidades
                WHERE nif = ?1
                ORDER BY
                    CASE registration_status
                        WHEN 'ISSUED' THEN 0
                        WHEN 'PENDING_TRANSFER' THEN 1
                        WHEN 'LAPSED' THEN 2
                        WHEN 'PENDING_ARCHIVAL' THEN 3
                        WHEN 'RETIRED' THEN 4
                        WHEN 'DUPLICATE' THEN 5
                        WHEN 'ANNULLED' THEN 6
                        ELSE 7
                    END,
                    CASE entity_status WHEN 'ACTIVE' THEN 0 ELSE 1 END,
                    COALESCE(last_update_date, '') DESC
                LIMIT 1
                "#,
            )?
            .query_row([nif], |r| r.get(0))
            .optional()?)
    }

    pub(super) fn load_gleif(&self, nif: &str) -> Result<Option<GleifInfo>> {
        if !self.caps.has_gleif_entidades {
            return Ok(None);
        }

        Ok(self
            .conn
            .query_row(
                r#"
                SELECT lei, legal_name, entity_status, registration_status, entity_category,
                       legal_form_elf, legal_address, legal_city, legal_region, legal_postal_code,
                       hq_address, hq_city, hq_postal_code, hq_country,
                       creation_date, last_update_date, bic
                FROM gleif_entidades
                WHERE nif = ?1
                ORDER BY
                    CASE registration_status
                        WHEN 'ISSUED' THEN 0
                        WHEN 'PENDING_TRANSFER' THEN 1
                        WHEN 'LAPSED' THEN 2
                        WHEN 'PENDING_ARCHIVAL' THEN 3
                        WHEN 'RETIRED' THEN 4
                        WHEN 'DUPLICATE' THEN 5
                        WHEN 'ANNULLED' THEN 6
                        ELSE 7
                    END,
                    CASE entity_status WHEN 'ACTIVE' THEN 0 ELSE 1 END,
                    COALESCE(last_update_date, '') DESC
                LIMIT 1
                "#,
                [nif],
                |r| {
                    Ok(GleifInfo {
                        forma_juridica: None,
                        lei: r.get(0)?,
                        legal_name: r.get(1)?,
                        entity_status: r.get(2)?,
                        registration_status: r.get(3)?,
                        entity_category: r.get(4)?,
                        legal_form_elf: r.get(5)?,
                        legal_address: r.get(6)?,
                        legal_city: r.get(7)?,
                        legal_region: r.get(8)?,
                        legal_postal_code: r.get(9)?,
                        hq_address: r.get(10)?,
                        hq_city: r.get(11)?,
                        hq_postal_code: r.get(12)?,
                        hq_country: r.get(13)?,
                        creation_date: r.get(14)?,
                        last_update_date: r.get(15)?,
                        bic: r.get(16)?,
                    })
                },
            )
            .optional()?)
    }

    pub(super) fn load_gleif_group(
        &self,
        nif: &str,
        known_lei: Option<&str>,
        max_children: usize,
    ) -> Result<Option<GleifGroupInfo>> {
        if !self.caps.has_gleif_entidades || !self.caps.has_gleif_relacoes {
            return Ok(None);
        }

        let lei = match known_lei {
            Some(l) => l.to_string(),
            None => match self.load_gleif(nif)? {
                Some(g) => g.lei,
                None => return Ok(None),
            },
        };

        // Relações onde a entidade é filha (`child_lei = ?1`)
        let mut stmt_up = self.conn.prepare_cached(
            r#"
            SELECT r.parent_lei, g.nif, COALESCE(e.nome_principal, g.legal_name, r.parent_lei),
                   COALESCE(g.country, ''), g.entity_status, r.rel_type, r.ownership_pct, r.start_date
            FROM gleif_relacoes r
            LEFT JOIN gleif_entidades g ON g.lei = r.parent_lei
            LEFT JOIN entidades e ON e.nif = g.nif
            WHERE r.child_lei = ?1 AND r.rel_status = 'ACTIVE'
            ORDER BY r.rel_type ASC, COALESCE(r.ownership_pct, 0.0) DESC
            "#,
        )?;
        let up_rows = stmt_up
            .query_map([&lei], |r| {
                let rel_type: String = r.get(5)?;
                Ok(GleifRelationNode {
                    lei: r.get(0)?,
                    nif: r.get(1)?,
                    nome: r.get(2)?,
                    pais: r.get(3)?,
                    entity_status: r.get(4)?,
                    rel_label_pt: gleif_rel_label_pt(&rel_type, true).to_string(),
                    rel_type,
                    ownership_pct: r.get(6)?,
                    start_date: r.get(7)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut empresa_mae_direta = Vec::new();
        let mut empresa_mae_ultima = Vec::new();
        let mut outras_relacoes = Vec::new();

        for node in up_rows {
            match node.rel_type.as_str() {
                "IS_DIRECTLY_CONSOLIDATED_BY" => empresa_mae_direta.push(node),
                "IS_ULTIMATELY_CONSOLIDATED_BY" => empresa_mae_ultima.push(node),
                _ => outras_relacoes.push(node),
            }
        }

        // Relações onde a entidade é mãe / gestora (`parent_lei = ?1`)
        let total_subsidiarias: i64 = self.conn.query_row(
            r#"
            SELECT COUNT(DISTINCT child_lei)
            FROM gleif_relacoes
            WHERE parent_lei = ?1 AND rel_status = 'ACTIVE'
              AND rel_type IN ('IS_DIRECTLY_CONSOLIDATED_BY', 'IS_ULTIMATELY_CONSOLIDATED_BY')
            "#,
            [&lei],
            |r| r.get(0),
        )?;

        // 1) Subsidiárias de consolidação (com limite independente)
        let mut stmt_subs = self.conn.prepare_cached(
            r#"
            SELECT r.child_lei, g.nif, COALESCE(e.nome_principal, g.legal_name, r.child_lei),
                   COALESCE(g.country, ''), g.entity_status, r.rel_type, r.ownership_pct, r.start_date
            FROM gleif_relacoes r
            LEFT JOIN gleif_entidades g ON g.lei = r.child_lei
            LEFT JOIN entidades e ON e.nif = g.nif
            WHERE r.parent_lei = ?1 AND r.rel_status = 'ACTIVE'
              AND r.rel_type IN ('IS_DIRECTLY_CONSOLIDATED_BY', 'IS_ULTIMATELY_CONSOLIDATED_BY')
            ORDER BY CASE r.rel_type
                         WHEN 'IS_DIRECTLY_CONSOLIDATED_BY' THEN 0
                         ELSE 1
                     END,
                     CASE WHEN g.country = 'PT' THEN 0 ELSE 1 END,
                     COALESCE(e.nome_principal, g.legal_name, r.child_lei) ASC
            LIMIT ?2
            "#,
        )?;
        let sub_fetch_limit = max_children.saturating_mul(2).min(i64::MAX as usize) as i64;
        let sub_rows = stmt_subs
            .query_map(params![&lei, sub_fetch_limit], |r| {
                let rel_type: String = r.get(5)?;
                Ok(GleifRelationNode {
                    lei: r.get(0)?,
                    nif: r.get(1)?,
                    nome: r.get(2)?,
                    pais: r.get(3)?,
                    entity_status: r.get(4)?,
                    rel_label_pt: gleif_rel_label_pt(&rel_type, false).to_string(),
                    rel_type,
                    ownership_pct: r.get(6)?,
                    start_date: r.get(7)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut seen_sub = HashSet::new();
        let mut subsidiarias = Vec::new();
        for node in sub_rows {
            if seen_sub.insert(node.lei.clone()) {
                subsidiarias.push(node);
                if subsidiarias.len() >= max_children {
                    break;
                }
            }
        }

        // 2) Outras relações a jusante (fundos geridos, subfundos, sucursais) com limite próprio
        let mut stmt_other = self.conn.prepare_cached(
            r#"
            SELECT r.child_lei, g.nif, COALESCE(e.nome_principal, g.legal_name, r.child_lei),
                   COALESCE(g.country, ''), g.entity_status, r.rel_type, r.ownership_pct, r.start_date
            FROM gleif_relacoes r
            LEFT JOIN gleif_entidades g ON g.lei = r.child_lei
            LEFT JOIN entidades e ON e.nif = g.nif
            WHERE r.parent_lei = ?1 AND r.rel_status = 'ACTIVE'
              AND r.rel_type NOT IN ('IS_DIRECTLY_CONSOLIDATED_BY', 'IS_ULTIMATELY_CONSOLIDATED_BY')
            ORDER BY CASE WHEN g.country = 'PT' THEN 0 ELSE 1 END,
                     COALESCE(e.nome_principal, g.legal_name, r.child_lei) ASC
            LIMIT ?2
            "#,
        )?;
        let other_rows = stmt_other
            .query_map(
                params![&lei, max_children.min(i64::MAX as usize) as i64],
                |r| {
                    let rel_type: String = r.get(5)?;
                    Ok(GleifRelationNode {
                        lei: r.get(0)?,
                        nif: r.get(1)?,
                        nome: r.get(2)?,
                        pais: r.get(3)?,
                        entity_status: r.get(4)?,
                        rel_label_pt: gleif_rel_label_pt(&rel_type, false).to_string(),
                        rel_type,
                        ownership_pct: r.get(6)?,
                        start_date: r.get(7)?,
                    })
                },
            )?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for node in other_rows {
            if outras_relacoes.len() < max_children {
                outras_relacoes.push(node);
            }
        }

        if empresa_mae_direta.is_empty()
            && empresa_mae_ultima.is_empty()
            && subsidiarias.is_empty()
            && outras_relacoes.is_empty()
        {
            return Ok(None);
        }

        Ok(Some(GleifGroupInfo {
            lei,
            empresa_mae_direta,
            empresa_mae_ultima,
            total_subsidiarias: total_subsidiarias as u64,
            subsidiarias,
            outras_relacoes,
        }))
    }

    pub(super) fn load_bpstat_benchmark(
        &self,
        raw_cae: &str,
    ) -> Result<Option<BpstatBenchmarkInfo>> {
        if !self.caps.has_bpstat {
            return Ok(None);
        }
        let Some(cae_entidade) = normalize_cae5(raw_cae) else {
            return Ok(None);
        };
        let Some(cae_cat_id) = map_cae_to_bpstat_sector(&cae_entidade) else {
            return Ok(None);
        };

        let row_mapper =
            |r: &rusqlite::Row<'_>| -> rusqlite::Result<(String, i64, BpstatSectorMetrics)> {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    BpstatSectorMetrics {
                        num_empresas: r.get(2)?,
                        num_pessoas: r.get(3)?,
                        margem_ebitda_pct: r.get(4)?,
                        margem_liquida_pct: r.get(5)?,
                        autonomia_financeira_pct: r.get(6)?,
                        endividamento_pct: r.get(7)?,
                        rendibilidade_cp_pct: r.get(8)?,
                        rendibilidade_ativo_pct: r.get(9)?,
                        peso_gastos_pessoal_pct: r.get(10)?,
                        cobertura_gastos_fin: r.get(11)?,
                        custo_financiamento_pct: r.get(12)?,
                        financiamentos_ativo_pct: r.get(13)?,
                        prazo_medio_receb_dias: r.get(14)?,
                        prazo_medio_pag_dias: r.get(15)?,
                        pct_cp_negativo: r.get(16)?,
                        pct_rl_negativo: r.get(17)?,
                        pct_gastos_fin_gt_ebitda: r.get(18)?,
                        volume_negocios_medio_eur: r.get(19)?,
                    },
                ))
            };

        const SELECT_SQL: &str = r#"
            SELECT setor_nome, ano, num_empresas, num_pessoas,
                   margem_ebitda_pct, margem_liquida_pct, autonomia_financeira_pct,
                   endividamento_pct, rendibilidade_cp_pct, rendibilidade_ativo_pct,
                   peso_gastos_pessoal_pct, cobertura_gastos_fin, custo_financiamento_pct,
                   financiamentos_ativo_pct, prazo_medio_receb_dias, prazo_medio_pag_dias,
                   pct_cp_negativo, pct_rl_negativo, pct_gastos_fin_gt_ebitda,
                   volume_negocios_medio_eur
            FROM bpstat_setor_benchmarks
            WHERE cae_cat_id = ?1
            ORDER BY ano DESC
            LIMIT 1
        "#;

        let Some((setor_nome, ano, setor)) = self
            .conn
            .query_row(SELECT_SQL, [cae_cat_id], row_mapper)
            .optional()?
        else {
            return Ok(None);
        };

        let media_nacional_snf = self
            .conn
            .query_row(
                r#"
                SELECT setor_nome, ano, num_empresas, num_pessoas,
                       margem_ebitda_pct, margem_liquida_pct, autonomia_financeira_pct,
                       endividamento_pct, rendibilidade_cp_pct, rendibilidade_ativo_pct,
                       peso_gastos_pessoal_pct, cobertura_gastos_fin, custo_financiamento_pct,
                       financiamentos_ativo_pct, prazo_medio_receb_dias, prazo_medio_pag_dias,
                       pct_cp_negativo, pct_rl_negativo, pct_gastos_fin_gt_ebitda,
                       volume_negocios_medio_eur
                FROM bpstat_setor_benchmarks
                WHERE cae_cat_id = ?1 AND ano = ?2
                LIMIT 1
                "#,
                params![BPSTAT_TOTAL_SNF_CAT_ID, ano],
                row_mapper,
            )
            .optional()?
            .map(|(_, _, m)| m);

        let mut stmt_hist = self.conn.prepare_cached(
            r#"
            SELECT ano, margem_ebitda_pct, autonomia_financeira_pct, rendibilidade_cp_pct, endividamento_pct
            FROM bpstat_setor_benchmarks
            WHERE cae_cat_id = ?1
            ORDER BY ano DESC
            LIMIT 5
            "#,
        )?;
        let serie_historica = stmt_hist
            .query_map([cae_cat_id], |r| {
                Ok(BpstatYearPoint {
                    ano: r.get(0)?,
                    margem_ebitda_pct: r.get(1)?,
                    autonomia_financeira_pct: r.get(2)?,
                    rendibilidade_cp_pct: r.get(3)?,
                    endividamento_pct: r.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(Some(BpstatBenchmarkInfo {
            cae_entidade,
            cae_cat_id: cae_cat_id.to_string(),
            setor_nome,
            ano,
            setor,
            media_nacional_snf,
            serie_historica,
        }))
    }

    pub(super) fn load_financas_municipais(
        &self,
        nif: &str,
    ) -> Result<Option<IneFinancasMunicipaisSummary>> {
        if !self.caps.has_ine_municipais {
            return Ok(None);
        }

        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT dico, municipio_nome, ano,
                   receitas_total_eur, receitas_correntes_eur, receitas_capital_eur,
                   imi_eur, imt_eur, iuc_eur, derrama_eur,
                   despesas_total_eur, despesas_correntes_eur, despesas_pessoal_eur,
                   despesas_capital_eur, investimento_bens_cap_eur,
                   receitas_proprias_pct, despesas_pessoal_pct,
                   racio_rec_desp_nf_pct, peso_impostos_pct, receita_nf_por_habitante_eur
            FROM ine_financas_municipais
            WHERE nif = ?1
            ORDER BY ano DESC
            "#,
        )?;
        let rows: Vec<(String, String, IneFinancasMunicipaisAno)> = stmt
            .query_map([nif], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    IneFinancasMunicipaisAno {
                        ano: r.get(2)?,
                        receitas_total_eur: r.get(3)?,
                        receitas_correntes_eur: r.get(4)?,
                        receitas_capital_eur: r.get(5)?,
                        imi_eur: r.get(6)?,
                        imt_eur: r.get(7)?,
                        iuc_eur: r.get(8)?,
                        derrama_eur: r.get(9)?,
                        despesas_total_eur: r.get(10)?,
                        despesas_correntes_eur: r.get(11)?,
                        despesas_pessoal_eur: r.get(12)?,
                        despesas_capital_eur: r.get(13)?,
                        investimento_bens_cap_eur: r.get(14)?,
                        receitas_proprias_pct: r.get(15)?,
                        despesas_pessoal_pct: r.get(16)?,
                        racio_rec_desp_nf_pct: r.get(17)?,
                        peso_impostos_pct: r.get(18)?,
                        receita_nf_por_habitante_eur: r.get(19)?,
                    },
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let Some((dico, municipio_nome, ultimo)) = rows.first().cloned() else {
            return Ok(None);
        };
        let ultimo_ano = ultimo.ano;
        let evolucao_anual = rows.into_iter().map(|(_, _, a)| a).collect();

        Ok(Some(IneFinancasMunicipaisSummary {
            dico,
            municipio_nome,
            ultimo_ano,
            ultimo,
            evolucao_anual,
        }))
    }

    pub(super) fn load_base_anuncios(
        &self,
        nif: &str,
        limit: usize,
    ) -> Result<BaseAnunciosSummary> {
        let (total_anuncios, preco_base_total, sem_preco_base): (i64, f64, u64) = self
            .conn
            .prepare_cached(
                "SELECT COUNT(*), COALESCE(SUM(preco_base), 0.0), COUNT(*) - COUNT(preco_base) FROM base_anuncios WHERE nif_entidade = ?1",
            )?
            .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?,r.get(2)?)))?;

        if total_anuncios == 0 || limit == 0 {
            return Ok(BaseAnunciosSummary {
                sem_preco_base,
                total_anuncios: total_anuncios as u64,
                preco_base_total,
                registos: Vec::new(),
            });
        }

        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT id_anuncio, n_anuncio, ano, modelo_anuncio, tipo_ato, tipos_contrato,
                   descricao, data_publicacao, data_limite_propostas, prazo_propostas,
                   preco_base, cpv, acordo_quadro, criterio_ambiental, sistema_dinamico,
                   url_dr, link_pecas
            FROM base_anuncios
            WHERE nif_entidade = ?1
            ORDER BY COALESCE(data_publicacao, '') DESC, COALESCE(preco_base, 0.0) DESC
            LIMIT ?2
            "#,
        )?;
        let registos = stmt
            .query_map(params![nif, limit as i64], |r| {
                Ok(BaseAnuncioItem {
                    id_anuncio: r.get(0)?,
                    n_anuncio: r.get(1)?,
                    ano: r.get(2)?,
                    modelo_anuncio: r.get(3)?,
                    tipo_ato: r.get(4)?,
                    tipos_contrato: r.get(5)?,
                    descricao: sanitize_opt_text(r.get(6)?),
                    data_publicacao: r.get(7)?,
                    data_limite_propostas: r.get(8)?,
                    prazo_propostas: r.get(9)?,
                    preco_base: r.get(10)?,
                    cpv: r.get(11)?,
                    acordo_quadro: r.get::<_, Option<i64>>(12)?.map(|v| v != 0),
                    criterio_ambiental: r.get::<_, Option<i64>>(13)?.map(|v| v != 0),
                    sistema_dinamico: r.get::<_, Option<i64>>(14)?.map(|v| v != 0),
                    url_dr: r.get(15)?,
                    link_pecas: r.get(16)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(BaseAnunciosSummary {
            sem_preco_base,
            total_anuncios: total_anuncios as u64,
            preco_base_total,
            registos,
        })
    }
}

fn gleif_rel_label_pt(rel_type: &str, as_child: bool) -> &'static str {
    match (rel_type, as_child) {
        ("IS_DIRECTLY_CONSOLIDATED_BY", true) => "Empresa-mãe direta",
        ("IS_DIRECTLY_CONSOLIDATED_BY", false) => "Subsidiária direta",
        ("IS_ULTIMATELY_CONSOLIDATED_BY", true) => "Empresa-mãe última",
        ("IS_ULTIMATELY_CONSOLIDATED_BY", false) => "Subsidiária do grupo",
        ("IS_FUND-MANAGED_BY", true) => "Sociedade gestora",
        ("IS_FUND-MANAGED_BY", false) => "Fundo gerido",
        ("IS_SUBFUND_OF", true) => "Fundo principal",
        ("IS_SUBFUND_OF", false) => "Subfundo",
        ("IS_INTERNATIONAL_BRANCH_OF", true) => "Sede internacional",
        ("IS_INTERNATIONAL_BRANCH_OF", false) => "Sucursal internacional",
        ("IS_FEEDER_TO", true) => "Fundo master",
        ("IS_FEEDER_TO", false) => "Fundo feeder",
        _ => "Relação societária",
    }
}
