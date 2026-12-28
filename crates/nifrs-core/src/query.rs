mod avisos;
pub use avisos::{
    AtividadeAviso, Aviso, AvisoRelacionado, AvisoResumo, DistribuicaoAviso, EdicoesAvisos,
    EntidadeAviso, EstadoAviso, FonteAviso, PesquisaAvisos, normalizar_aviso,
};
mod indicators;
pub use indicators::{
    ContratosAno, IndicadorFonte, Indicadores, IndicatorCoverage, PrazoAssinatura,
};
mod market;
pub use market::{
    CategoriaMercado, Comparacao, Concentracao, ConcentracaoPapel, EntidadeSemelhante, Mercado,
    Metrica, ParceiroPrincipal, normalizar_cpv,
};
mod watch;
pub use watch::{
    Change, ChangeGroup, MAX_WATCH_CENTS, WatchFilter, WatchList, WatchSummary, Watched, watch_path,
};
mod health;
pub use health::{Diagnosis, StatusReport};
mod base_fast;
mod enriquecimento;
pub use enriquecimento::*;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params, params_from_iter};
use serde::{Deserialize, Serialize};

use crate::error::{NifrsError, Result};
use crate::ingest::bpstat::{BPSTAT_TOTAL_SNF_CAT_ID, map_cae_to_bpstat_sector, normalize_cae5};
use crate::nif::{
    EntityKind, NifParseOutcome, fold_pt_text, parse_collective_nif, redact_personal_nifs_in_text,
    sanitize_cp1252_control_chars, sanitize_opt_text,
};

/// Capacidades do esquema SQLite detetadas uma única vez ao abrir a ligação,
/// garantindo retrocompatibilidade total com snapshots `v1`–`v8` e uso automático
/// das otimizações `v9` (`sede_fold` + índices parciais/de cobertura).
#[derive(Debug, Clone)]
struct SchemaCaps {
    v10: bool,
    has_ine_setor: bool,
    use_concelho: bool,
    has_base_modificacoes: bool,
    has_base_anuncios: bool,
    has_beneficios_fiscais: bool,
    has_eu_fts_grants: bool,
    has_at_consignacao: bool,
    has_gleif_entidades: bool,
    has_gleif_relacoes: bool,
    has_bpstat: bool,
    has_ine_municipais: bool,
    has_base_v4_preco_base: bool,
    has_base_v4_num_concorrentes: bool,
    has_base_v4_criterios_materiais: bool,
    has_base_v4_tipo_contrato: bool,
    has_base_mod_subcontratados: bool,
    has_pt2030_cofin: bool,
    has_pt2020_natureza: bool,
    has_prr_nota: bool,
    use_sede_fold: bool,
    has_base_resumo_table: bool,
    has_igf_top: bool,
    has_public_indicators: bool,
    has_contratos_resumo: bool,
}

impl SchemaCaps {
    fn detect(conn: &Connection) -> Result<Self> {
        let mut tables = HashSet::new();
        {
            let mut stmt = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table'")?;
            let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
            for name in rows {
                tables.insert(name?);
            }
        }

        let mut col_cache: HashMap<&'static str, HashSet<String>> = HashMap::new();
        let mut has_col = |table: &'static str, col: &str| -> Result<bool> {
            if !tables.contains(table) {
                return Ok(false);
            }
            if !col_cache.contains_key(table) {
                let sql = format!("PRAGMA table_info({table})");
                let mut stmt = conn.prepare(&sql)?;
                let cols = stmt
                    .query_map([], |r| r.get::<_, String>(1))?
                    .collect::<std::result::Result<HashSet<_>, _>>()?;
                col_cache.insert(table, cols);
            }
            Ok(col_cache.get(table).is_some_and(|cols| cols.contains(col)))
        };

        let has_base_modificacoes = tables.contains("base_modificacoes");
        let has_base_anuncios = tables.contains("base_anuncios");
        let has_beneficios_fiscais = tables.contains("beneficios_fiscais");
        let has_eu_fts_grants = tables.contains("eu_fts_grants");
        let has_at_consignacao = tables.contains("at_consignacao");
        let has_gleif_entidades = tables.contains("gleif_entidades");
        let has_gleif_relacoes = tables.contains("gleif_relacoes");
        let has_bpstat = tables.contains("bpstat_setor_benchmarks");
        let has_ine_municipais = tables.contains("ine_financas_municipais");

        let has_sede_fold_col = has_col("entidades", "sede_fold")?;
        let sede_fold_ready = if has_sede_fold_col && tables.contains("meta") {
            conn.query_row(
                "SELECT value FROM meta WHERE key = 'sede_fold_ready'",
                [],
                |r| r.get::<_, String>(0),
            )
            .optional()?
            .as_deref()
                == Some("1")
        } else {
            false
        };

        let v10 = has_col("entidades", "pme_ano")?
            && tables.contains("dgal_freguesias")
            && tables.contains("base_cpv")
            && tables.contains("base_compradores_procedimento")
            && tables.contains("gleif_formas")
            && tables.contains("base_convites")
            && tables.contains("base_contrato_cpv");
        let use_concelho = v10
            && sede_fold_ready
            && conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM meta WHERE key='concelho_ready' AND value='1')",
                [],
                |r| r.get(0),
            )?;
        let has_base_resumo_table =
            tables.contains("base_nif_papel_ano_resumo") && tables.contains("meta");
        Ok(Self {
            v10,
            has_ine_setor: tables.contains("ine_setor_cae"),
            use_concelho,
            has_base_modificacoes,
            has_base_anuncios,
            has_beneficios_fiscais,
            has_eu_fts_grants,
            has_at_consignacao,
            has_gleif_entidades,
            has_gleif_relacoes,
            has_bpstat,
            has_ine_municipais,
            has_base_v4_preco_base: has_col("base_contratos", "preco_base")?,
            has_base_v4_num_concorrentes: has_col("base_contratos", "num_concorrentes")?,
            has_base_v4_criterios_materiais: has_col("base_contratos", "criterios_materiais")?,
            has_base_v4_tipo_contrato: has_col("base_contratos", "tipo_contrato")?,
            has_base_mod_subcontratados: has_col("base_modificacoes", "subcontratados")?,
            has_pt2030_cofin: has_col("pt2030_operacoes", "cofinanciamento_pct")?,
            has_pt2020_natureza: has_col("pt2020_operacoes", "natureza_investimento")?,
            has_prr_nota: has_col("prr_projetos", "nota_final_candidatura")?,
            use_sede_fold: has_sede_fold_col && sede_fold_ready,
            has_base_resumo_table,
            has_igf_top: tables.contains("igf_top"),
            has_public_indicators: tables.contains("public_indicators")
                && tables.contains("indicator_coverage"),
            has_contratos_resumo: conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master
                 WHERE type='index' AND name='idx_base_contratos_resumo')",
                [],
                |r| r.get(0),
            )?,
        })
    }
}

/// Guarda RAII para uma transação de leitura SQLite (`BEGIN` / `COMMIT`), garantindo um
/// snapshot consistente entre a validação de marcadores em `meta` e as consultas subsequentes.
pub(crate) struct ReadSnapshotGuard<'a> {
    conn: &'a Connection,
    started_tx: bool,
}

impl Drop for ReadSnapshotGuard<'_> {
    fn drop(&mut self) {
        if self.started_tx {
            let _ = self.conn.execute_batch("COMMIT");
        }
    }
}

pub struct Database {
    conn: Connection,
    path: String,
    caps: SchemaCaps,
}

impl Database {
    /// Abre um snapshot de leitura consistente (transação `BEGIN` se a ligação estiver em autocommit).
    pub(crate) fn read_snapshot(&self) -> Result<ReadSnapshotGuard<'_>> {
        if self.conn.is_autocommit() {
            self.conn.execute_batch("BEGIN")?;
            Ok(ReadSnapshotGuard {
                conn: &self.conn,
                started_tx: true,
            })
        } else {
            Ok(ReadSnapshotGuard {
                conn: &self.conn,
                started_tx: false,
            })
        }
    }

    /// Revalida em tempo real se `base_nif_papel_ano_resumo` está pronto e consistente nesta geração.
    pub(crate) fn is_base_resumo_ready(&self) -> Result<bool> {
        if !self.caps.has_base_resumo_table {
            return Ok(false);
        }
        let val = self
            .conn
            .prepare_cached("SELECT value FROM meta WHERE key = 'base_resumo_ready'")?
            .query_row([], |r| r.get::<_, String>(0))
            .optional()?;
        Ok(val.as_deref() == Some("1"))
    }
    pub fn open_readonly(path: &Path) -> Result<Self> {
        if !path.is_file() {
            return Err(NifrsError::DatabaseNotFound(path.display().to_string()));
        }
        let conn = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        // PRAGMAs read-only para maximizar page cache, temporários em RAM e leitura mmap
        let _ = conn.execute_batch(
            "PRAGMA query_only = ON;
             PRAGMA temp_store = MEMORY;
             PRAGMA cache_size = -65536;
             PRAGMA mmap_size = 536870912;",
        );
        Self::from_connection(conn, path.display().to_string())
    }

    fn from_connection(conn: Connection, path: String) -> Result<Self> {
        register_sql_helpers(&conn)?;
        let caps = SchemaCaps::detect(&conn)?;
        Ok(Self { conn, path, caps })
    }

    pub fn lookup_nif(&self, raw_nif: &str, limit: usize) -> Result<Option<EntityProfile>> {
        let nif = match parse_collective_nif(raw_nif) {
            NifParseOutcome::Accepted { nif, .. } => nif,
            NifParseOutcome::FilteredPersonal | NifParseOutcome::InvalidOrNonPt => {
                return Err(NifrsError::InvalidOrFilteredNif(raw_nif.to_string()));
            }
        };

        struct EntityHeaderRow {
            kind_str: String,
            nome_principal: String,
            cae: Option<String>,
            sede: Option<String>,
            pme_i: Option<i64>,
            pais: Option<String>,
        }

        let header = self
            .conn
            .prepare_cached(
                "SELECT kind, nome_principal, cae, sede, pme, pais FROM entidades WHERE nif = ?1",
            )?
            .query_row([&nif], |r| {
                Ok(EntityHeaderRow {
                    kind_str: r.get(0)?,
                    nome_principal: r.get(1)?,
                    cae: r.get(2)?,
                    sede: r.get(3)?,
                    pme_i: r.get(4)?,
                    pais: r.get(5)?,
                })
            })
            .optional()?;

        let Some(EntityHeaderRow {
            kind_str,
            nome_principal,
            cae,
            sede,
            pme_i,
            pais,
        }) = header
        else {
            return Ok(None);
        };

        let nome_principal = sanitize_cp1252_control_chars(&nome_principal);
        let nomes_alternativos = self.load_alt_names(&nif, &nome_principal)?;
        let startup = self.load_startup(&nif)?;
        let consignacao_irs = self.load_consignacao_irs(&nif)?;
        let contexto = self.contexto(&nif)?;
        let mut gleif = self.load_gleif(&nif)?;
        if self.caps.v10
            && let Some(g) = gleif.as_mut()
            && let Some(code) = &g.legal_form_elf
        {
            g.forma_juridica = self
                .conn
                .prepare_cached("SELECT designacao FROM gleif_formas WHERE codigo=?1")?
                .query_row([code], |r| r.get(0))
                .optional()?;
        }
        let financas_municipais = self.load_financas_municipais(&nif)?;
        let pt2030 = self.load_pt2030(&nif, limit)?;
        let pt2020 = self.load_pt2020(&nif, limit)?;
        let prr = self.load_prr(&nif, limit)?;
        let eu_fts = self.load_eu_fts(&nif, limit)?;
        let subvencoes = self.load_subvencoes(&nif, limit)?;
        let beneficios_fiscais = self.load_beneficios_fiscais(&nif, limit)?;
        let mut base_bundle =
            self.load_base_and_analytics_unified(&nif, limit, limit, 8, 8, true)?;
        let portal_base = base_bundle.portal_base.take().unwrap_or_default();
        let analise = self.finish_analytics(
            &nif,
            cae.as_deref(),
            gleif.as_ref().map(|g| g.lei.as_str()),
            8,
            limit.max(20),
            base_bundle,
        )?;
        let built_at = self.built_at()?;

        Ok(Some(EntityProfile {
            contexto,
            nif,
            kind: EntityKind::from_db_str(&kind_str),
            nome_principal,
            nomes_alternativos,
            cae,
            sede,
            pme: pme_i.map(|v| v != 0),
            pais,
            startup,
            consignacao_irs,
            gleif,
            financas_municipais,
            pt2030,
            pt2020,
            prr,
            eu_fts,
            portal_base,
            subvencoes,
            beneficios_fiscais,
            analise,
            built_at,
        }))
    }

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

    fn finish_analytics(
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

    /// Calcula um resumo numérico compacto das 9 fontes oficiais para uma entidade coletiva já validada.
    fn load_compact_summary(&self, nif: &str) -> Result<Option<EntityCompactSummary>> {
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
                SELECT COUNT(*), COALESCE(SUM(valor_contratado), 0.0)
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

        let (pt2020_operacoes_count, pt2020_quota_estimada_eur): (i64, f64) = self
            .conn
            .prepare_cached(
                r#"
                SELECT COUNT(*),
                       COALESCE(SUM(COALESCE(o.apoio_aprovado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0), 0.0)
                FROM pt2020_beneficiarios b
                LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = b.codigo_operacao
                WHERE b.nif = ?1
                "#,
            )?
            .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?)))?;

        let (base_mod_count, base_mod_delta_preco_eur) = if self.caps.has_base_modificacoes {
            self.load_base_modificacoes_totals(nif)?
        } else {
            (0, 0.0)
        };

        let (base_anuncios_count, base_anuncios_preco_base_eur): (i64, f64) = if self
            .caps
            .has_base_anuncios
        {
            self.conn
                .prepare_cached(
                    "SELECT COUNT(*), COALESCE(SUM(preco_base), 0.0) FROM base_anuncios WHERE nif_entidade = ?1",
                )?
                .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?)))?
        } else {
            (0, 0.0)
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

        let (eu_fts_registos_count, eu_fts_contratado_eur, eu_fts_consumido_eur): (i64, f64, f64) =
            if self.caps.has_eu_fts_grants {
                self.conn
                    .prepare_cached(
                        r#"
                        SELECT COUNT(*),
                               COALESCE(SUM(COALESCE(montante_contratado, montante_estimado, 0.0)), 0.0),
                               COALESCE(SUM(COALESCE(montante_consumido, 0.0)), 0.0)
                        FROM eu_fts_grants
                        WHERE nif = ?1
                        "#,
                    )?
                    .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            } else {
                (0, 0.0, 0.0)
            };

        let lei = self.load_gleif_lei(nif)?;

        Ok(Some(EntityCompactSummary {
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
            pt2020_operacoes_count: pt2020_operacoes_count as u64,
            pt2020_quota_estimada_eur,
            eu_fts_registos_count: eu_fts_registos_count as u64,
            eu_fts_contratado_eur,
            eu_fts_consumido_eur,
            base_hist_adjudicatario_count: base_hist_adjudicatario_count as u64,
            base_hist_adjudicatario_eur,
            base_hist_adjudicante_count: base_hist_adjudicante_count as u64,
            base_hist_adjudicante_eur,
            base_mod_count,
            base_mod_delta_preco_eur,
            base_anuncios_count: base_anuncios_count as u64,
            base_anuncios_preco_base_eur,
            igf_recebido_count: igf_recebido_count as u64,
            igf_recebido_eur,
            bf_registos_count: bf_registos_count as u64,
            bf_total_eur,
        }))
    }

    /// Compara entre 2 e 10 entidades coletivas lado-a-lado através de todas as fontes oficiais.
    pub fn compare_nifs(&self, raw_nifs: &[String]) -> Result<Vec<CompareEntityItem>> {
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
            let summary = self.load_compact_summary(&nif)?;
            out.push(CompareEntityItem {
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

    /// Devolve a versão de esquema efetivamente gravada na tabela `meta` da base de dados aberta.
    pub fn schema_version(&self) -> Result<Option<u32>> {
        let raw: Option<String> = self
            .conn
            .prepare_cached("SELECT value FROM meta WHERE key = 'schema_version'")?
            .query_row([], |r| r.get(0))
            .optional()?;
        Ok(raw.and_then(|s| s.trim().parse::<u32>().ok()))
    }

    pub(crate) fn inputs_sha256(&self) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT value FROM meta WHERE key = 'inputs_sha256'",
                [],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn sources_status(&self) -> Result<DatabaseStatus> {
        let db_size_bytes = fs::metadata(&self.path).map(|m| m.len()).unwrap_or(0);
        let built_at = self.built_at()?;
        let total_entities: i64 =
            self.conn
                .query_row("SELECT COUNT(*) FROM entidades", [], |r| r.get(0))?;

        let mut stmt = self.conn.prepare_cached(
            r#"
            SELECT fonte, entidade_oficial, dataset_slug, resource_title, resource_url,
                   license, last_modified, sha256, rows_total, rows_kept,
                   rows_filtered_rgpd, orphans, synced_at
            FROM fontes_sync
            ORDER BY fonte ASC
            "#,
        )?;
        let sources = stmt
            .query_map([], |r| {
                Ok(SourceSyncInfo {
                    fonte: r.get(0)?,
                    entidade_oficial: r.get(1)?,
                    dataset_slug: r.get(2)?,
                    resource_title: r.get(3)?,
                    resource_url: r.get(4)?,
                    license: r.get(5)?,
                    last_modified: r.get(6)?,
                    sha256: r.get(7)?,
                    rows_total: r.get::<_, i64>(8)? as u64,
                    rows_kept: r.get::<_, i64>(9)? as u64,
                    rows_filtered_rgpd: r.get::<_, i64>(10)? as u64,
                    orphans: r.get::<_, i64>(11)? as u64,
                    synced_at: r.get(12)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(DatabaseStatus {
            db_path: self.path.clone(),
            db_size_bytes,
            built_at,
            total_entities: total_entities as u64,
            sources,
        })
    }

    fn load_alt_names(&self, nif: &str, main: &str) -> Result<Vec<String>> {
        // `GROUP BY nome` + `MIN(prioridade)` garante ordem determinística independentemente de
        // `entidade_nomes` usar rowid (v1–v10) ou `WITHOUT ROWID` (v11), usando sempre a melhor prioridade.
        let mut stmt = self.conn.prepare_cached(
            "SELECT nome FROM entidade_nomes WHERE nif = ?1 GROUP BY nome ORDER BY MIN(prioridade) ASC, length(nome) DESC, nome ASC LIMIT 60",
        )?;
        let rows = stmt
            .query_map(params![nif], |r| r.get(0))?
            .collect::<std::result::Result<Vec<String>, _>>()?;

        Ok(dedup_alt_names(main, rows, 8))
    }

    fn load_startup(&self, nif: &str) -> Result<Option<StartupInfo>> {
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

    fn load_consignacao_irs(&self, nif: &str) -> Result<Option<ConsignacaoIrsInfo>> {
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

    fn load_gleif_lei(&self, nif: &str) -> Result<Option<String>> {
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

    fn load_gleif(&self, nif: &str) -> Result<Option<GleifInfo>> {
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

    fn load_gleif_group(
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

    fn load_bpstat_benchmark(&self, raw_cae: &str) -> Result<Option<BpstatBenchmarkInfo>> {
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

    fn load_financas_municipais(&self, nif: &str) -> Result<Option<IneFinancasMunicipaisSummary>> {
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

    fn load_eu_fts(&self, nif: &str, limit: usize) -> Result<EuFtsSummary> {
        if !self.caps.has_eu_fts_grants {
            return Ok(EuFtsSummary::default());
        }

        let (total_registos, total_projetos, montante_contratado_total, montante_consumido_total): (
            i64,
            i64,
            f64,
            f64,
        ) = self.conn.query_row(
            r#"
            SELECT COUNT(*),
                   COUNT(DISTINCT COALESCE(NULLIF(project_id, ''), NULLIF(ref_compromisso_legal, ''), CAST(id AS TEXT))),
                   COALESCE(SUM(COALESCE(montante_contratado, montante_estimado, 0.0)), 0.0),
                   COALESCE(SUM(COALESCE(montante_consumido, 0.0)), 0.0)
            FROM eu_fts_grants
            WHERE nif = ?1
            "#,
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;

        if total_registos == 0 {
            return Ok(EuFtsSummary::default());
        }

        let mut stmt_anos = self.conn.prepare_cached(
            "SELECT DISTINCT ano FROM eu_fts_grants WHERE nif = ?1 ORDER BY ano DESC",
        )?;
        let anos_abrangidos = stmt_anos
            .query_map([nif], |r| r.get(0))?
            .collect::<std::result::Result<Vec<i64>, _>>()?;

        let mut stmt_prog = self.conn.prepare_cached(
            r#"
            SELECT COALESCE(programa, 'Outro'),
                   COUNT(*),
                   COALESCE(SUM(COALESCE(montante_contratado, montante_estimado, 0.0)), 0.0),
                   COALESCE(SUM(COALESCE(montante_consumido, 0.0)), 0.0)
            FROM eu_fts_grants
            WHERE nif = ?1
            GROUP BY COALESCE(programa, 'Outro')
            ORDER BY COALESCE(SUM(COALESCE(montante_contratado, montante_estimado, 0.0)), 0.0) DESC, COUNT(*) DESC
            LIMIT 15
            "#,
        )?;
        let totais_por_programa = stmt_prog
            .query_map([nif], |r| {
                Ok(EuFtsProgramaTotal {
                    programa: r.get(0)?,
                    num_registos: r.get::<_, i64>(1)? as u64,
                    montante_contratado: r.get(2)?,
                    montante_consumido: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut stmt_items = self.conn.prepare_cached(
            r#"
            SELECT ano, ref_compromisso_legal, programa, departamento, tipo_contrato,
                   tipo_gestao, tipo_beneficiario, nfpo, ngo, coordenador,
                   call_id, project_id, acronimo, assunto, data_inicio, data_fim,
                   montante_contratado, montante_estimado, montante_consumido,
                   compromisso_total, morada, cidade, codigo_postal, nuts2
            FROM eu_fts_grants
            WHERE nif = ?1
            ORDER BY ano DESC, COALESCE(montante_contratado, montante_estimado, 0.0) DESC
            LIMIT ?2
            "#,
        )?;
        let registos = stmt_items
            .query_map(params![nif, limit as i64], |r| {
                Ok(EuFtsGrantItem {
                    ano: r.get(0)?,
                    ref_compromisso_legal: r.get(1)?,
                    programa: r.get(2)?,
                    departamento: r.get(3)?,
                    tipo_contrato: r.get(4)?,
                    tipo_gestao: r.get(5)?,
                    tipo_beneficiario: r.get(6)?,
                    nfpo: r.get::<_, Option<i64>>(7)?.map(|v| v != 0),
                    ngo: r.get::<_, Option<i64>>(8)?.map(|v| v != 0),
                    coordenador: r.get::<_, Option<i64>>(9)?.map(|v| v != 0),
                    call_id: r.get(10)?,
                    project_id: r.get(11)?,
                    acronimo: r.get(12)?,
                    assunto: r.get(13)?,
                    data_inicio: r.get(14)?,
                    data_fim: r.get(15)?,
                    montante_contratado: r.get(16)?,
                    montante_estimado: r.get(17)?,
                    montante_consumido: r.get(18)?,
                    compromisso_total: r.get(19)?,
                    morada: r.get(20)?,
                    cidade: r.get(21)?,
                    codigo_postal: r.get(22)?,
                    nuts2: r.get(23)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(EuFtsSummary {
            total_registos: total_registos as u64,
            total_projetos_distintos: total_projetos as u64,
            montante_contratado_total,
            montante_consumido_total,
            anos_abrangidos,
            totais_por_programa,
            registos,
        })
    }

    fn load_pt2030(&self, nif: &str, limit: usize) -> Result<Pt2030Summary> {
        let (count, val_contr, fundo_apr, fundo_exe, fundo_pag): (i64, f64, f64, f64, f64) =
            self.conn.query_row(
                r#"
                SELECT COUNT(*),
                       COALESCE(SUM(valor_contratualizado), 0.0),
                       COALESCE(SUM(fundo_aprovado), 0.0),
                       COALESCE(SUM(fundo_executado), 0.0),
                       COALESCE(SUM(fundo_pago), 0.0)
                FROM pt2030_entidades
                WHERE nif = ?1
                "#,
                [nif],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )?;

        if count == 0 || limit == 0 {
            return Ok(Pt2030Summary {
                total_operacoes: count as u64,
                entidade_valor_contratualizado_total: val_contr,
                entidade_fundo_aprovado_total: fundo_apr,
                entidade_fundo_executado_total: fundo_exe,
                entidade_fundo_pago_total: fundo_pag,
                operacoes: Vec::new(),
            });
        }

        let has_v4 = self.caps.has_pt2030_cofin;
        let sql = if has_v4 {
            r#"
            SELECT e.codigo_operacao, o.nome, o.programa, o.fundo_sigla, o.estado,
                   e.papel, e.percentagem, e.valor_contratualizado, e.fundo_aprovado,
                   e.fundo_executado, e.fundo_pago, o.fundo_aprovado, o.data_inicio,
                   o.data_inicio_prevista, o.data_conclusao_prevista,
                   o.custo_elegivel_executado, o.cofinanciamento_pct,
                   o.objetivo_estrategico, o.objetivo_especifico,
                   o.aviso_designacao, o.nota_candidatura, nullif(o.aviso_codigo, '')
            FROM pt2030_entidades e
            LEFT JOIN pt2030_operacoes o ON o.codigo_operacao = e.codigo_operacao
            WHERE e.nif = ?1
            ORDER BY COALESCE(e.fundo_aprovado, 0.0) DESC
            LIMIT ?2
            "#
        } else {
            r#"
            SELECT e.codigo_operacao, o.nome, o.programa, o.fundo_sigla, o.estado,
                   e.papel, e.percentagem, e.valor_contratualizado, e.fundo_aprovado,
                   e.fundo_executado, e.fundo_pago, o.fundo_aprovado, o.data_inicio,
                   NULL, o.data_conclusao_prevista,
                   NULL, NULL, NULL, NULL, NULL, NULL, NULL
            FROM pt2030_entidades e
            LEFT JOIN pt2030_operacoes o ON o.codigo_operacao = e.codigo_operacao
            WHERE e.nif = ?1
            ORDER BY COALESCE(e.fundo_aprovado, 0.0) DESC
            LIMIT ?2
            "#
        };
        let mut stmt = self.conn.prepare_cached(sql)?;
        let items = stmt
            .query_map(params![nif, limit as i64], |r| {
                Ok(Pt2030Operation {
                    codigo_operacao: r.get(0)?,
                    nome: r.get(1)?,
                    programa: r.get(2)?,
                    fundo_sigla: r.get(3)?,
                    estado: r.get(4)?,
                    papel: r.get(5)?,
                    percentagem: r.get(6)?,
                    entidade_valor_contratualizado: r.get(7)?,
                    entidade_fundo_aprovado: r.get(8)?,
                    entidade_fundo_executado: r.get(9)?,
                    entidade_fundo_pago: r.get(10)?,
                    operacao_fundo_aprovado_total: r.get(11)?,
                    data_inicio: r.get(12)?,
                    data_inicio_prevista: r.get(13)?,
                    data_conclusao_prevista: r.get(14)?,
                    custo_elegivel_executado: r.get(15)?,
                    cofinanciamento_pct: r.get(16)?,
                    objetivo_estrategico: r.get(17)?,
                    objetivo_especifico: r.get(18)?,
                    aviso_designacao: r.get(19)?,
                    nota_candidatura: r.get(20)?,
                    aviso_codigo: r.get(21)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(Pt2030Summary {
            total_operacoes: count as u64,
            entidade_valor_contratualizado_total: val_contr,
            entidade_fundo_aprovado_total: fundo_apr,
            entidade_fundo_executado_total: fundo_exe,
            entidade_fundo_pago_total: fundo_pag,
            operacoes: items,
        })
    }

    fn load_pt2020(&self, nif: &str, limit: usize) -> Result<Pt2020Summary> {
        // Calcula quota proporcional da entidade (apoio * percentagem / 100) sem inflacionar consórcios
        let (count, est_apr, est_exe): (i64, f64, f64) = self.conn.query_row(
            r#"
            SELECT COUNT(*),
                   COALESCE(SUM(COALESCE(o.apoio_aprovado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0), 0.0),
                   COALESCE(SUM(COALESCE(o.apoio_executado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0), 0.0)
            FROM pt2020_beneficiarios b
            LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = b.codigo_operacao
            WHERE b.nif = ?1
            "#,
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;

        if count == 0 || limit == 0 {
            return Ok(Pt2020Summary {
                total_operacoes: count as u64,
                apoio_aprovado_proporcional_estimado: est_apr,
                apoio_executado_proporcional_estimado: est_exe,
                operacoes: Vec::new(),
            });
        }

        let has_v4 = self.caps.has_pt2020_natureza;
        let sql = if has_v4 {
            r#"
            SELECT b.codigo_operacao, COALESCE(o.programa_fonte, 'PT2020'), o.designacao,
                   o.programa_operacional, o.fundo_sigla, o.estado, b.percentagem, b.principal,
                   o.apoio_aprovado, o.apoio_executado, o.data_conclusao_efetiva,
                   o.natureza_investimento, o.nuts2, o.distrito, o.concelho
            FROM pt2020_beneficiarios b
            LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = b.codigo_operacao
            WHERE b.nif = ?1
            ORDER BY COALESCE(o.apoio_aprovado, 0.0) DESC
            LIMIT ?2
            "#
        } else {
            r#"
            SELECT b.codigo_operacao, COALESCE(o.programa_fonte, 'PT2020'), o.designacao,
                   o.programa_operacional, o.fundo_sigla, o.estado, b.percentagem, b.principal,
                   o.apoio_aprovado, o.apoio_executado, o.data_conclusao_efetiva,
                   NULL, NULL, NULL, NULL
            FROM pt2020_beneficiarios b
            LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = b.codigo_operacao
            WHERE b.nif = ?1
            ORDER BY COALESCE(o.apoio_aprovado, 0.0) DESC
            LIMIT ?2
            "#
        };
        let mut stmt = self.conn.prepare_cached(sql)?;
        let items = stmt
            .query_map(params![nif, limit as i64], |r| {
                Ok(Pt2020Operation {
                    codigo_operacao: r.get(0)?,
                    programa_fonte: r.get(1)?,
                    designacao: r.get(2)?,
                    programa_operacional: r.get(3)?,
                    fundo_sigla: r.get(4)?,
                    estado: r.get(5)?,
                    percentagem: r.get(6)?,
                    principal: r.get::<_, Option<i64>>(7)?.map(|v| v != 0),
                    operacao_apoio_aprovado: r.get(8)?,
                    operacao_apoio_executado: r.get(9)?,
                    data_conclusao_efetiva: r.get(10)?,
                    natureza_investimento: r.get(11)?,
                    nuts2: r.get(12)?,
                    distrito: r.get(13)?,
                    concelho: r.get(14)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(Pt2020Summary {
            total_operacoes: count as u64,
            apoio_aprovado_proporcional_estimado: est_apr,
            apoio_executado_proporcional_estimado: est_exe,
            operacoes: items,
        })
    }

    fn load_prr(&self, nif: &str, limit: usize) -> Result<PrrSummary> {
        let mut stmt_roles = self.conn.prepare_cached(
            r#"
            SELECT COALESCE(papel_entidade, 'Outro'), COUNT(*),
                   COALESCE(SUM(valor_contratado), 0.0),
                   COALESCE(SUM(valor_pago), 0.0)
            FROM prr_entidades
            WHERE nif = ?1
            GROUP BY papel_entidade
            ORDER BY COUNT(*) DESC
            "#,
        )?;
        let totais_por_papel = stmt_roles
            .query_map([nif], |r| {
                Ok(PrrRoleTotal {
                    papel: r.get(0)?,
                    num_projetos: r.get::<_, i64>(1)? as u64,
                    valor_contratado: r.get(2)?,
                    valor_pago: r.get(3)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let has_prr_v4 = self.caps.has_prr_nota;
        let projetos = if totais_por_papel.is_empty() || limit == 0 {
            Vec::new()
        } else {
            let sql_proj = if has_prr_v4 {
                r#"
                SELECT e.cd_projeto, p.ds_projeto, p.cd_investimento, e.papel_entidade,
                       e.valor_contratado, e.valor_pago, p.valor_aprovado, p.valor_pago,
                       p.dt_inicio, p.dt_efetiva_conclusao, p.nota_final_candidatura, p.cd_projeto
                FROM prr_entidades e
                LEFT JOIN prr_projetos p ON p.cd_projeto = e.cd_projeto
                WHERE e.nif = ?1
                ORDER BY CASE WHEN e.papel_entidade = 'Beneficiário Final' THEN 0 ELSE 1 END,
                         COALESCE(e.valor_contratado, 0.0) DESC
                LIMIT ?2
                "#
            } else {
                r#"
                SELECT e.cd_projeto, p.ds_projeto, p.cd_investimento, e.papel_entidade,
                       e.valor_contratado, e.valor_pago, p.valor_aprovado, p.valor_pago,
                       p.dt_inicio, p.dt_efetiva_conclusao, NULL, p.cd_projeto
                FROM prr_entidades e
                LEFT JOIN prr_projetos p ON p.cd_projeto = e.cd_projeto
                WHERE e.nif = ?1
                ORDER BY CASE WHEN e.papel_entidade = 'Beneficiário Final' THEN 0 ELSE 1 END,
                         COALESCE(e.valor_contratado, 0.0) DESC
                LIMIT ?2
                "#
            };
            let mut stmt_proj = self.conn.prepare_cached(sql_proj)?;
            stmt_proj
                .query_map(params![nif, limit as i64], |r| {
                    // A importação aceita entidades cujo projeto não consta da base.
                    let project: Option<String> = r.get(11)?;
                    Ok(PrrProjectItem {
                        aviso_codigo: project
                            .as_deref()
                            .and_then(avisos::aviso_do_projeto)
                            .map(str::to_owned),
                        cd_projeto: r.get(0)?,
                        ds_projeto: sanitize_opt_text(r.get(1)?),
                        cd_investimento: r.get(2)?,
                        papel_entidade: r.get(3)?,
                        entidade_valor_contratado: r.get(4)?,
                        entidade_valor_pago: r.get(5)?,
                        projeto_valor_aprovado_total: r.get(6)?,
                        projeto_valor_pago_total: r.get(7)?,
                        dt_inicio: r.get(8)?,
                        dt_efetiva_conclusao: r.get(9)?,
                        nota_final_candidatura: r.get(10)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?
        };

        let mut stmt_c = self.conn.prepare_cached(
            r#"
            SELECT cd_contrato, ds_contrato, cd_investimento, dt_assinatura,
                   montante_contratualizado, valor_transferido, valor_pago, estado
            FROM prr_contratualizacao
            WHERE nif = ?1
            ORDER BY COALESCE(montante_contratualizado, 0.0) DESC
            LIMIT ?2
            "#,
        )?;
        let contratualizacao = stmt_c
            .query_map(params![nif, limit as i64], |r| {
                Ok(PrrContratualizacaoItem {
                    cd_contrato: r.get(0)?,
                    ds_contrato: r.get(1)?,
                    cd_investimento: r.get(2)?,
                    dt_assinatura: r.get(3)?,
                    montante_contratualizado: r.get(4)?,
                    valor_transferido: r.get(5)?,
                    valor_pago: r.get(6)?,
                    estado: r.get(7)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(PrrSummary {
            totais_por_papel,
            projetos,
            contratualizacao,
        })
    }

    pub(super) fn load_base_anuncios(
        &self,
        nif: &str,
        limit: usize,
    ) -> Result<BaseAnunciosSummary> {
        let (total_anuncios, preco_base_total): (i64, f64) = self
            .conn
            .prepare_cached(
                "SELECT COUNT(*), COALESCE(SUM(preco_base), 0.0) FROM base_anuncios WHERE nif_entidade = ?1",
            )?
            .query_row([nif], |r| Ok((r.get(0)?, r.get(1)?)))?;

        if total_anuncios == 0 || limit == 0 {
            return Ok(BaseAnunciosSummary {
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
            total_anuncios: total_anuncios as u64,
            preco_base_total,
            registos,
        })
    }

    fn load_subvencoes(&self, nif: &str, limit: usize) -> Result<SubvencoesSummary> {
        let (rec_count, rec_total): (i64, f64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(valor), 0.0) FROM subvencoes WHERE nif_beneficiario = ?1",
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let (con_count, con_total): (i64, f64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(valor), 0.0) FROM subvencoes WHERE nif_concedente = ?1",
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        let recebidas = if rec_count == 0 || limit == 0 {
            Vec::new()
        } else {
            let mut stmt = self.conn.prepare_cached(
                r#"
                SELECT ano, tipo, nif_concedente, nome_concedente, valor, data_decisao, finalidade
                FROM subvencoes
                WHERE nif_beneficiario = ?1
                ORDER BY ano DESC, COALESCE(valor, 0.0) DESC
                LIMIT ?2
                "#,
            )?;
            stmt.query_map(params![nif, limit as i64], |r| {
                Ok(SubvencaoItem {
                    ano: r.get(0)?,
                    tipo: r.get(1)?,
                    contraparte_nif: r.get(2)?,
                    contraparte_nome: sanitize_opt_text(r.get(3)?),
                    valor: r.get(4)?,
                    data_decisao: r.get(5)?,
                    finalidade: sanitize_opt_text(r.get(6)?),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?
        };

        Ok(SubvencoesSummary {
            total_recebidas: rec_count as u64,
            valor_total_recebido: rec_total,
            total_concedidas: con_count as u64,
            valor_total_concedido: con_total,
            recebidas,
        })
    }

    fn load_beneficios_fiscais(&self, nif: &str, limit: usize) -> Result<BeneficiosFiscaisSummary> {
        // Compatibilidade graciosa com bases de dados schema v1 (sem tabela beneficios_fiscais)
        if !self.caps.has_beneficios_fiscais {
            return Ok(BeneficiosFiscaisSummary::default());
        }

        let (total_registos, valor_total): (i64, f64) = self.conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(valor), 0.0) FROM beneficios_fiscais WHERE nif = ?1",
            [nif],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;

        if total_registos == 0 {
            return Ok(BeneficiosFiscaisSummary::default());
        }

        let mut stmt_ano = self.conn.prepare_cached(
            r#"
            SELECT ano, COUNT(*), COALESCE(SUM(valor), 0.0), MAX(retgs)
            FROM beneficios_fiscais
            WHERE nif = ?1
            GROUP BY ano
            ORDER BY ano DESC
            "#,
        )?;
        let totais_por_ano = stmt_ano
            .query_map([nif], |r| {
                Ok(BeneficioFiscalAnoTotal {
                    ano: r.get(0)?,
                    num_registos: r.get::<_, i64>(1)? as u64,
                    valor_total: r.get(2)?,
                    retgs: r.get::<_, Option<i64>>(3)?.map(|v| v != 0),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let anos_abrangidos = totais_por_ano.iter().map(|a| a.ano).collect();

        let mut stmt_imp = self.conn.prepare_cached(
            r#"
            SELECT t.imposto, COUNT(*), COALESCE(SUM(b.valor), 0.0)
            FROM beneficios_fiscais b
            JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
            WHERE b.nif = ?1
            GROUP BY t.imposto
            ORDER BY COALESCE(SUM(b.valor), 0.0) DESC, t.imposto ASC
            "#,
        )?;
        let totais_por_imposto = stmt_imp
            .query_map([nif], |r| {
                Ok(BeneficioFiscalImpostoTotal {
                    imposto: r.get(0)?,
                    num_registos: r.get::<_, i64>(1)? as u64,
                    valor_total: r.get(2)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        let mut stmt_items = self.conn.prepare_cached(
            r#"
            SELECT b.ano, t.imposto, t.sub_imposto, t.categoria, t.beneficio, b.valor, b.retgs
            FROM beneficios_fiscais b
            JOIN beneficios_fiscais_tipos t ON t.id = b.tipo_id
            WHERE b.nif = ?1
            ORDER BY b.ano DESC, ABS(b.valor) DESC, t.imposto ASC
            LIMIT ?2
            "#,
        )?;
        let registos = stmt_items
            .query_map(params![nif, limit as i64], |r| {
                Ok(BeneficioFiscalItem {
                    ano: r.get(0)?,
                    imposto: r.get(1)?,
                    sub_imposto: r.get(2)?,
                    categoria: r.get(3)?,
                    beneficio: r.get(4)?,
                    valor: r.get(5)?,
                    retgs: r.get::<_, Option<i64>>(6)?.map(|v| v != 0),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;

        Ok(BeneficiosFiscaisSummary {
            total_registos: total_registos as u64,
            valor_total,
            anos_abrangidos,
            totais_por_ano,
            totais_por_imposto,
            registos,
        })
    }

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
                            SELECT p.nif, COUNT(*) AS cnt,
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
                               COUNT(*),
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
                let sql_body = if defer_ent_join {
                    format!(
                        r#"
                        WITH top_nifs AS (
                            SELECT b.nif, COUNT(*) AS cnt,
                                   COALESCE(SUM(COALESCE(o.apoio_aprovado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0), 0.0) AS val,
                                   COALESCE(SUM(COALESCE(o.apoio_executado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0), 0.0) AS val2
                            FROM pt2020_beneficiarios b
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
                               COALESCE(SUM(COALESCE(o.apoio_aprovado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0), 0.0),
                               COALESCE(SUM(COALESCE(o.apoio_executado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0), 0.0)
                        FROM pt2020_beneficiarios b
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
        let limit = limit.clamp(1, 200) as i64;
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
            WHERE {filter} GROUP BY {group} ORDER BY total_entidades DESC, base_adj_eur DESC LIMIT ?1");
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

    fn built_at(&self) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'built_at'", [], |r| {
                r.get(0)
            })
            .optional()?)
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
            "SELECT c.nif, SUM(COALESCE(f.montante_contratado, f.montante_estimado, 0.0)) AS v FROM cohort c CROSS JOIN eu_fts_grants f ON f.nif = c.nif GROUP BY c.nif"
        } else {
            "SELECT '' AS nif, 0.0 AS v WHERE 0"
        };
        let bf_cte = if self.caps.has_beneficios_fiscais {
            "SELECT c.nif, SUM(COALESCE(bf.valor, 0.0)) AS v FROM cohort c CROSS JOIN beneficios_fiscais bf ON bf.nif = c.nif GROUP BY c.nif"
        } else {
            "SELECT '' AS nif, 0.0 AS v WHERE 0"
        };

        let location = if self.caps.use_concelho {
            "e.concelho"
        } else {
            "e.sede"
        };
        let sql = format!(
            r#"
            WITH cohort AS MATERIALIZED (
                SELECT e.nif, e.pme, {location} AS sede, e.cae
                FROM entidades e
                WHERE {where_sql}
            ),
            prr_t AS (
                SELECT c.nif,
                       SUM(COALESCE(p.valor_contratado, 0.0)) AS v,
                       SUM(COALESCE(p.valor_pago, 0.0)) AS vp
                FROM cohort c
                CROSS JOIN prr_entidades p ON p.nif = c.nif
                WHERE p.papel_entidade = 'Beneficiário Final'
                GROUP BY c.nif
            ),
            pt30_t AS (
                SELECT c.nif,
                       SUM(COALESCE(p.fundo_aprovado, 0.0)) AS v
                FROM cohort c
                CROSS JOIN pt2030_entidades p ON p.nif = c.nif
                GROUP BY c.nif
            ),
            pt20_t AS (
                SELECT c.nif,
                       SUM(COALESCE(o.apoio_aprovado, 0.0) * COALESCE(b.percentagem, 100.0) / 100.0) AS v
                FROM cohort c
                CROSS JOIN pt2020_beneficiarios b ON b.nif = c.nif
                LEFT JOIN pt2020_operacoes o ON o.codigo_operacao = b.codigo_operacao
                GROUP BY c.nif
            ),
            fts_t AS ({eu_fts_cte}),
            bf_t AS ({bf_cte}),
            igf_t AS (
                SELECT c.nif,
                       SUM(COALESCE(s.valor, 0.0)) AS v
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
                COALESCE(igf_t.v, 0.0)
            FROM cohort c
            LEFT JOIN base_entidades_resumo b ON b.nif = c.nif
            LEFT JOIN prr_t ON prr_t.nif = c.nif
            LEFT JOIN pt30_t ON pt30_t.nif = c.nif
            LEFT JOIN pt20_t ON pt20_t.nif = c.nif
            LEFT JOIN fts_t ON fts_t.nif = c.nif
            LEFT JOIN bf_t ON bf_t.nif = c.nif
            LEFT JOIN igf_t ON igf_t.nif = c.nif
            "#
        );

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

/// Calcula o limite superior exclusivo para buscas por prefixo ASCII em índices B-tree
/// (`col >= prefix AND col < upper_bound`), permitindo `INDEX RANGE SCAN` sem depender de `LIKE`.
fn ascii_prefix_upper_bound(prefix: &str) -> Option<String> {
    if prefix.is_empty() || !prefix.is_ascii() {
        return None;
    }
    let mut bytes = prefix.as_bytes().to_vec();
    let last = bytes.last_mut()?;
    if *last >= 0x7E {
        return None;
    }
    *last += 1;
    String::from_utf8(bytes).ok()
}

fn escape_sql_like(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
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

fn join_where(conds: &[String]) -> String {
    if conds.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", conds.join(" AND "))
    }
}

/// Regista a função SQLite `nifrs_fold(text)` (lowercase Unicode + remoção de diacríticos PT).
pub(crate) fn register_sql_helpers(conn: &Connection) -> Result<()> {
    conn.create_scalar_function(
        "nifrs_fold",
        1,
        FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC,
        |ctx| {
            let raw: String = ctx.get(0)?;
            Ok(fold_pt_text(&raw))
        },
    )?;
    Ok(())
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn compute_price_delta(initial: Option<f64>, altered: Option<f64>) -> (Option<f64>, Option<f64>) {
    match (initial, altered) {
        (Some(ini), Some(fin)) if (fin - ini).abs() >= 0.005 => {
            let delta = ((fin - ini) * 100.0).round() / 100.0;
            let pct = if ini.abs() > 0.005 {
                Some(((delta / ini) * 1000.0).round() / 10.0)
            } else {
                None
            };
            (Some(delta), pct)
        }
        _ => (None, None),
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

/// Chave canónica para deduplicar nomes alternativos ignorando maiúsculas, pontuação e espaços.
fn name_dedup_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn dedup_alt_names(main: &str, candidates: Vec<String>, max_items: usize) -> Vec<String> {
    let mut seen = HashSet::new();
    seen.insert(name_dedup_key(main));
    let mut out = Vec::new();
    for name in candidates {
        let key = name_dedup_key(&name);
        if !key.is_empty() && seen.insert(key) {
            out.push(name);
            if out.len() >= max_items {
                break;
            }
        }
    }
    out
}

// =====================================================
// DTOs PÚBLICOS (CLI + JSON + MCP)
// =====================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SearchHit {
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub is_startup: bool,
    #[serde(default)]
    pub is_consignacao_irs: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntityProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contexto: Option<ContextoEntidade>,
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub nomes_alternativos: Vec<String>,
    pub cae: Option<String>,
    pub sede: Option<String>,
    pub pme: Option<bool>,
    pub pais: Option<String>,
    pub startup: Option<StartupInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub consignacao_irs: Option<ConsignacaoIrsInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gleif: Option<GleifInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub financas_municipais: Option<IneFinancasMunicipaisSummary>,
    pub pt2030: Pt2030Summary,
    pub pt2020: Pt2020Summary,
    pub prr: PrrSummary,
    #[serde(default)]
    pub eu_fts: EuFtsSummary,
    pub portal_base: PortalBaseSummary,
    pub subvencoes: SubvencoesSummary,
    #[serde(default)]
    pub beneficios_fiscais: BeneficiosFiscaisSummary,
    #[serde(default)]
    pub analise: EntityAnalytics,
    pub built_at: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntityAnalytics {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub categorias_cpv: Vec<CategoriaCpv>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub convites_base: Option<ConvitesBase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_como_adjudicatario: Option<BaseProcurementSignals>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_como_adjudicante: Option<BaseProcurementSignals>,
    #[serde(default)]
    pub top_compradores_base: Vec<PartnerSummary>,
    #[serde(default)]
    pub top_fornecedores_base: Vec<PartnerSummary>,
    #[serde(default)]
    pub top_parceiros_consorcio: Vec<PartnerSummary>,
    #[serde(default)]
    pub top_concedentes_igf: Vec<PartnerSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grupo_economico: Option<GleifGroupInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark_setor: Option<BpstatBenchmarkInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indicadores_contratacao: Option<ProcurementIndicators>,
}

impl EntityAnalytics {
    pub fn is_empty(&self) -> bool {
        self.categorias_cpv.is_empty()
            && self.convites_base.is_none()
            && self.base_como_adjudicatario.is_none()
            && self.base_como_adjudicante.is_none()
            && self.top_compradores_base.is_empty()
            && self.top_fornecedores_base.is_empty()
            && self.top_parceiros_consorcio.is_empty()
            && self.top_concedentes_igf.is_empty()
            && self.grupo_economico.is_none()
            && self.benchmark_setor.is_none()
            && self
                .indicadores_contratacao
                .as_ref()
                .is_none_or(ProcurementIndicators::is_empty)
    }
}

/// Indicadores factuais e objetivos sobre padrões de contratação pública no Portal BASE.
/// Não constituem juízo de ilegalidade ou irregularidade.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ProcurementIndicators {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ajustes_diretos_acima_limiar: Vec<DirectAwardThresholdCluster>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub derrapagens_relevantes: Vec<SignificantModificationAlert>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concursos_concorrente_unico_adjudicatario: Option<SingleBidderStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concursos_concorrente_unico_adjudicante: Option<SingleBidderStats>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub concentracoes_elevadas: Vec<ConcentrationAlert>,
}

impl ProcurementIndicators {
    pub fn is_empty(&self) -> bool {
        self.ajustes_diretos_acima_limiar.is_empty()
            && self.derrapagens_relevantes.is_empty()
            && self.concursos_concorrente_unico_adjudicatario.is_none()
            && self.concursos_concorrente_unico_adjudicante.is_none()
            && self.concentracoes_elevadas.is_empty()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct DirectAwardThresholdCluster {
    pub papel_entidade: String,
    pub contraparte_nif: String,
    pub contraparte_nome: String,
    pub ano: i64,
    pub categoria: String,
    pub limiar_ccp_eur: f64,
    pub num_contratos: u64,
    pub valor_total: f64,
    pub valor_medio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SignificantModificationAlert {
    pub id_contrato: String,
    pub papel_entidade: String,
    pub ano: Option<i64>,
    pub objeto: Option<String>,
    pub preco_inicial: Option<f64>,
    pub preco_alterado: Option<f64>,
    pub delta_preco: Option<f64>,
    pub delta_preco_pct: Option<f64>,
    pub prazo_inicial: Option<i64>,
    pub prazo_alterado: Option<i64>,
    pub delta_prazo_dias: Option<i64>,
    pub num_modificacoes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SingleBidderStats {
    pub total_concursos_com_dados: u64,
    pub concursos_1_concorrente: u64,
    pub pct_1_concorrente: f64,
    pub valor_1_concorrente: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ConcentrationAlert {
    pub papel_entidade: String,
    pub contraparte_nif: String,
    pub contraparte_nome: String,
    pub num_contratos_parceiro: u64,
    pub total_contratos_papel: u64,
    pub valor_parceiro: f64,
    pub quota_valor_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntityAnalyticsReport {
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub analise: EntityAnalytics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseProcurementSignals {
    pub total_contratos: u64,
    pub valor_total: f64,
    pub ajustes_diretos_count: u64,
    pub ajustes_diretos_pct: f64,
    pub ajustes_diretos_valor_pct: f64,
    pub consultas_previas_count: u64,
    pub consultas_previas_pct: f64,
    pub consultas_previas_valor_pct: f64,
    pub concursos_count: u64,
    pub concursos_pct: f64,
    pub concursos_valor_pct: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variacao_media_vs_base_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_concorrentes: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_convidados: Option<f64>,
    pub contratos_modificados_count: u64,
    pub contratos_modificados_pct: f64,
    pub contratos_ecologicos_count: u64,
    pub contratos_ecologicos_pct: f64,
    pub contratos_regime_especial_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentracao_top1_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concentracao_top3_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PartnerSummary {
    pub nif: String,
    pub nome: String,
    pub contagem: u64,
    pub valor_total: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quota_valor_pct: Option<f64>,
    #[serde(default)]
    pub fontes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct StartupInfo {
    pub firma: String,
    pub estatuto: String,
    pub file_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ConsignacaoIrsInfo {
    pub designacao: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub localidade: Option<String>,
    pub anos_autorizados: Vec<i64>,
    pub ultimo_ano: i64,
    pub ativo_ultimo_ano_disponivel: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ultima_atualizacao: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct GleifInfo {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forma_juridica: Option<String>,
    pub lei: String,
    pub legal_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub registration_status: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_category: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_form_elf: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_city: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub legal_postal_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hq_address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hq_city: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hq_postal_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hq_country: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creation_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_update_date: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bic: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct GleifGroupInfo {
    pub lei: String,
    #[serde(default)]
    pub empresa_mae_direta: Vec<GleifRelationNode>,
    #[serde(default)]
    pub empresa_mae_ultima: Vec<GleifRelationNode>,
    pub total_subsidiarias: u64,
    #[serde(default)]
    pub subsidiarias: Vec<GleifRelationNode>,
    #[serde(default)]
    pub outras_relacoes: Vec<GleifRelationNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct GleifRelationNode {
    pub lei: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nif: Option<String>,
    pub nome: String,
    pub pais: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entity_status: Option<String>,
    pub rel_type: String,
    pub rel_label_pt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ownership_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BpstatBenchmarkInfo {
    pub cae_entidade: String,
    pub cae_cat_id: String,
    pub setor_nome: String,
    pub ano: i64,
    pub setor: BpstatSectorMetrics,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media_nacional_snf: Option<BpstatSectorMetrics>,
    #[serde(default)]
    pub serie_historica: Vec<BpstatYearPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BpstatSectorMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_empresas: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_pessoas: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margem_ebitda_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margem_liquida_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomia_financeira_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endividamento_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendibilidade_cp_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendibilidade_ativo_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peso_gastos_pessoal_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cobertura_gastos_fin: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custo_financiamento_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub financiamentos_ativo_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prazo_medio_receb_dias: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prazo_medio_pag_dias: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct_cp_negativo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct_rl_negativo: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pct_gastos_fin_gt_ebitda: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume_negocios_medio_eur: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BpstatYearPoint {
    pub ano: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margem_ebitda_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomia_financeira_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendibilidade_cp_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endividamento_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct IneFinancasMunicipaisSummary {
    pub dico: String,
    pub municipio_nome: String,
    pub ultimo_ano: i64,
    pub ultimo: IneFinancasMunicipaisAno,
    pub evolucao_anual: Vec<IneFinancasMunicipaisAno>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct IneFinancasMunicipaisAno {
    pub ano: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receitas_total_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receitas_correntes_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receitas_capital_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imi_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imt_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iuc_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derrama_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_total_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_correntes_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_pessoal_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_capital_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub investimento_bens_cap_eur: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receitas_proprias_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub despesas_pessoal_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub racio_rec_desp_nf_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub peso_impostos_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receita_nf_por_habitante_eur: Option<f64>,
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

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EuFtsSummary {
    pub total_registos: u64,
    pub total_projetos_distintos: u64,
    pub montante_contratado_total: f64,
    pub montante_consumido_total: f64,
    pub anos_abrangidos: Vec<i64>,
    pub totais_por_programa: Vec<EuFtsProgramaTotal>,
    pub registos: Vec<EuFtsGrantItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EuFtsProgramaTotal {
    pub programa: String,
    pub num_registos: u64,
    pub montante_contratado: f64,
    pub montante_consumido: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EuFtsGrantItem {
    pub ano: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ref_compromisso_legal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub programa: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub departamento: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_contrato: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_gestao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_beneficiario: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nfpo: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ngo: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coordenador: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acronimo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assunto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_inicio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_fim: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub montante_contratado: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub montante_estimado: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub montante_consumido: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compromisso_total: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub morada: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cidade: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codigo_postal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nuts2: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Pt2030Summary {
    pub total_operacoes: u64,
    pub entidade_valor_contratualizado_total: f64,
    pub entidade_fundo_aprovado_total: f64,
    pub entidade_fundo_executado_total: f64,
    pub entidade_fundo_pago_total: f64,
    pub operacoes: Vec<Pt2030Operation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Pt2030Operation {
    pub codigo_operacao: String,
    pub nome: Option<String>,
    pub programa: Option<String>,
    pub fundo_sigla: Option<String>,
    pub estado: Option<String>,
    pub papel: Option<String>,
    pub percentagem: Option<f64>,
    pub entidade_valor_contratualizado: Option<f64>,
    pub entidade_fundo_aprovado: Option<f64>,
    pub entidade_fundo_executado: Option<f64>,
    pub entidade_fundo_pago: Option<f64>,
    pub operacao_fundo_aprovado_total: Option<f64>,
    pub data_inicio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_inicio_prevista: Option<String>,
    pub data_conclusao_prevista: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custo_elegivel_executado: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cofinanciamento_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objetivo_estrategico: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objetivo_especifico: Option<String>,
    /// Aviso em que a operação foi aprovada.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso_codigo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso_designacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nota_candidatura: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Pt2020Summary {
    pub total_operacoes: u64,
    pub apoio_aprovado_proporcional_estimado: f64,
    pub apoio_executado_proporcional_estimado: f64,
    pub operacoes: Vec<Pt2020Operation>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Pt2020Operation {
    pub codigo_operacao: String,
    pub programa_fonte: String,
    pub designacao: Option<String>,
    pub programa_operacional: Option<String>,
    pub fundo_sigla: Option<String>,
    pub estado: Option<String>,
    pub percentagem: Option<f64>,
    pub principal: Option<bool>,
    pub operacao_apoio_aprovado: Option<f64>,
    pub operacao_apoio_executado: Option<f64>,
    pub data_conclusao_efetiva: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub natureza_investimento: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nuts2: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distrito: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concelho: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PrrSummary {
    pub totais_por_papel: Vec<PrrRoleTotal>,
    pub projetos: Vec<PrrProjectItem>,
    pub contratualizacao: Vec<PrrContratualizacaoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PrrRoleTotal {
    pub papel: String,
    pub num_projetos: u64,
    pub valor_contratado: f64,
    pub valor_pago: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PrrProjectItem {
    pub cd_projeto: String,
    /// Aviso em que o projeto foi aprovado. Falta nos contratos diretos.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aviso_codigo: Option<String>,
    pub ds_projeto: Option<String>,
    pub cd_investimento: Option<String>,
    pub papel_entidade: Option<String>,
    pub entidade_valor_contratado: Option<f64>,
    pub entidade_valor_pago: Option<f64>,
    pub projeto_valor_aprovado_total: Option<f64>,
    pub projeto_valor_pago_total: Option<f64>,
    pub dt_inicio: Option<String>,
    pub dt_efetiva_conclusao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nota_final_candidatura: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PrrContratualizacaoItem {
    pub cd_contrato: Option<String>,
    pub ds_contrato: Option<String>,
    pub cd_investimento: Option<String>,
    pub dt_assinatura: Option<String>,
    pub montante_contratualizado: Option<f64>,
    pub valor_transferido: Option<f64>,
    pub valor_pago: Option<f64>,
    pub estado: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct PortalBaseSummary {
    pub resumo_historico: Option<BaseHistoricalTotals>,
    pub como_adjudicatario: BaseRoleContracts,
    pub como_adjudicante: BaseRoleContracts,
    #[serde(default)]
    pub modificacoes: BaseModificacoesSummary,
    #[serde(default)]
    pub anuncios: BaseAnunciosSummary,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseAnunciosSummary {
    pub total_anuncios: u64,
    pub preco_base_total: f64,
    pub registos: Vec<BaseAnuncioItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseAnuncioItem {
    pub id_anuncio: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n_anuncio: Option<String>,
    pub ano: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modelo_anuncio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_ato: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipos_contrato: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub descricao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_publicacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_limite_propostas: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prazo_propostas: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preco_base: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cpv: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acordo_quadro: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub criterio_ambiental: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sistema_dinamico: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_dr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_pecas: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseModificacoesSummary {
    pub total_modificacoes: u64,
    pub total_contratos_modificados: u64,
    pub delta_preco_total: f64,
    pub delta_prazo_dias_total: i64,
    pub registos: Vec<BaseModificacaoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseModificacaoItem {
    pub id_contrato: String,
    pub papel: String,
    pub objeto: Option<String>,
    pub data_modificacao: Option<String>,
    pub tipo_ato: Option<String>,
    pub fundamento: Option<String>,
    pub preco_inicial: Option<f64>,
    pub preco_alterado: Option<f64>,
    pub delta_preco: Option<f64>,
    pub delta_preco_pct: Option<f64>,
    pub prazo_inicial: Option<i64>,
    pub prazo_alterado: Option<i64>,
    pub delta_prazo_dias: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subcontratados: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub justif_nao_escrito: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseHistoricalTotals {
    pub num_contratos: u64,
    pub tot_adjudicatario: u64,
    pub tot_valor_adjudicatario: f64,
    pub tot_adjudicante: u64,
    pub tot_valor_adjudicante: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseRoleContracts {
    pub total_no_periodo: u64,
    pub valor_total_contratos_no_periodo: f64,
    pub contratos: Vec<BaseContractItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BaseContractItem {
    pub id_contrato: String,
    pub ano: Option<i64>,
    pub tipo_procedimento: Option<String>,
    pub objeto: Option<String>,
    pub data_celebracao: Option<String>,
    pub preco_contratual: Option<f64>,
    pub preco_total_efetivo: Option<f64>,
    pub estado: Option<String>,
    pub cpv: Option<String>,
    pub prr_linked: bool,
    pub num_adjudicatarios: u64,
    #[serde(default)]
    pub num_modificacoes: u64,
    #[serde(default)]
    pub preco_alterado_final: Option<f64>,
    #[serde(default)]
    pub delta_preco: Option<f64>,
    #[serde(default)]
    pub delta_preco_pct: Option<f64>,
    #[serde(default)]
    pub prazo_alterado_final: Option<i64>,
    #[serde(default)]
    pub delta_prazo_dias: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preco_base: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preco_estimado: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variacao_vs_base_pct: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_decisao_adjudicacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_fecho: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_fim_contrato: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fundamentacao: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fundamento_ajuste_direto: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub criterios_materiais: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regime: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tipo_mec: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_anuncio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub n_anuncio: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acordo_quadro: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub centralizado: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compra_conjunta: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ecologico: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_concorrentes: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub num_convidados: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub causas_altera_preco: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub causas_altera_prazo: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_pecas: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SubvencoesSummary {
    pub total_recebidas: u64,
    pub valor_total_recebido: f64,
    pub total_concedidas: u64,
    pub valor_total_concedido: f64,
    pub recebidas: Vec<SubvencaoItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SubvencaoItem {
    pub ano: i64,
    pub tipo: String,
    pub contraparte_nif: Option<String>,
    pub contraparte_nome: Option<String>,
    pub valor: Option<f64>,
    pub data_decisao: Option<String>,
    pub finalidade: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BeneficiosFiscaisSummary {
    pub total_registos: u64,
    pub valor_total: f64,
    pub anos_abrangidos: Vec<i64>,
    pub totais_por_ano: Vec<BeneficioFiscalAnoTotal>,
    pub totais_por_imposto: Vec<BeneficioFiscalImpostoTotal>,
    pub registos: Vec<BeneficioFiscalItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BeneficioFiscalAnoTotal {
    pub ano: i64,
    pub num_registos: u64,
    pub valor_total: f64,
    pub retgs: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BeneficioFiscalImpostoTotal {
    pub imposto: String,
    pub num_registos: u64,
    pub valor_total: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BeneficioFiscalItem {
    pub ano: i64,
    pub imposto: String,
    pub sub_imposto: Option<String>,
    pub categoria: Option<String>,
    pub beneficio: String,
    pub valor: f64,
    pub retgs: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct DatabaseStatus {
    pub db_path: String,
    pub db_size_bytes: u64,
    pub built_at: Option<String>,
    pub total_entities: u64,
    pub sources: Vec<SourceSyncInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SourceSyncInfo {
    pub fonte: String,
    pub entidade_oficial: String,
    pub dataset_slug: String,
    pub resource_title: String,
    pub resource_url: String,
    pub license: String,
    pub last_modified: Option<String>,
    // A importação preenche sempre este campo, embora a coluna admita nulos.
    #[cfg_attr(test, schemars(with = "String"))]
    pub sha256: Option<String>,
    pub rows_total: u64,
    pub rows_kept: u64,
    pub rows_filtered_rgpd: u64,
    pub orphans: u64,
    pub synced_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum SearchSourceFilter {
    Prr,
    Pt2030,
    Pt2020,
    EuFts,
    Base,
    BaseModificacoes,
    BaseAnuncios,
    Igf,
    Bf,
    Startup,
    Consignacao,
    Gleif,
    Municipios,
    Freguesias,
    BaseConvites,
}

impl SearchSourceFilter {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "prr" => Some(Self::Prr),
            "pt2030" => Some(Self::Pt2030),
            "pt2020" | "mar2020" => Some(Self::Pt2020),
            "eu-fts" | "fts" | "fundos-ue" | "ue" => Some(Self::EuFts),
            "base" | "portal-base" | "contratos" => Some(Self::Base),
            "base-mod" | "modificacoes" | "derrapagens" | "base-modificacoes" => {
                Some(Self::BaseModificacoes)
            }
            "base-anuncios" | "anuncios" => Some(Self::BaseAnuncios),
            "igf" | "subvencoes" => Some(Self::Igf),
            "bf" | "beneficios" | "beneficios-fiscais" | "at" => Some(Self::Bf),
            "startup" | "startups" => Some(Self::Startup),
            "consignacao" | "consignacao-irs" | "irs" => Some(Self::Consignacao),
            "gleif" | "lei" => Some(Self::Gleif),
            "freguesias" | "dgal" => Some(Self::Freguesias),
            "base-convites" | "convites" => Some(Self::BaseConvites),
            "municipios" | "ine" | "financas-municipais" => Some(Self::Municipios),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct SearchFilter {
    pub cpv: Option<String>,
    pub query: Option<String>,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub pme: Option<bool>,
    pub only_startup: bool,
    pub fonte: Option<SearchSourceFilter>,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct EntityCompactSummary {
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub pme: Option<bool>,
    pub is_startup: bool,
    #[serde(default)]
    pub is_consignacao_irs: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lei: Option<String>,
    pub prr_projetos_count: u64,
    pub prr_beneficiario_final_eur: f64,
    pub pt2030_operacoes_count: u64,
    pub pt2030_fundo_aprovado_eur: f64,
    pub pt2020_operacoes_count: u64,
    pub pt2020_quota_estimada_eur: f64,
    #[serde(default)]
    pub eu_fts_registos_count: u64,
    #[serde(default)]
    pub eu_fts_contratado_eur: f64,
    #[serde(default)]
    pub eu_fts_consumido_eur: f64,
    pub base_hist_adjudicatario_count: u64,
    pub base_hist_adjudicatario_eur: f64,
    pub base_hist_adjudicante_count: u64,
    pub base_hist_adjudicante_eur: f64,
    pub base_mod_count: u64,
    pub base_mod_delta_preco_eur: f64,
    pub base_anuncios_count: u64,
    pub base_anuncios_preco_base_eur: f64,
    pub igf_recebido_count: u64,
    pub igf_recebido_eur: f64,
    pub bf_registos_count: u64,
    pub bf_total_eur: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CompareEntityItem {
    pub nif: String,
    pub found: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<EntityCompactSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BatchStatus {
    Ok,
    NotFound,
    FilteredRgpd,
    Invalid,
}

impl BatchStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::NotFound => "not_found",
            Self::FilteredRgpd => "filtered_rgpd",
            Self::Invalid => "invalid",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BatchEntityRow {
    pub nif: String,
    pub status: BatchStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<EntityCompactSummary>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum RankingSource {
    Bf,
    Base,
    BaseModificacoes,
    BaseAnuncios,
    Prr,
    Pt2030,
    Pt2020,
    EuFts,
    Igf,
}

impl RankingSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bf => "bf",
            Self::Base => "base",
            Self::BaseModificacoes => "base-mod",
            Self::BaseAnuncios => "base-anuncios",
            Self::Prr => "prr",
            Self::Pt2030 => "pt2030",
            Self::Pt2020 => "pt2020",
            Self::EuFts => "eu-fts",
            Self::Igf => "igf",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "bf" | "beneficios" | "beneficios-fiscais" | "at" => Some(Self::Bf),
            "base" | "portal-base" | "contratos" => Some(Self::Base),
            "base-mod" | "modificacoes" | "derrapagens" | "base-modificacoes" => {
                Some(Self::BaseModificacoes)
            }
            "base-anuncios" | "anuncios" => Some(Self::BaseAnuncios),
            "prr" => Some(Self::Prr),
            "pt2030" => Some(Self::Pt2030),
            "pt2020" | "mar2020" => Some(Self::Pt2020),
            "eu-fts" | "fts" | "fundos-ue" | "ue" => Some(Self::EuFts),
            "igf" | "subvencoes" => Some(Self::Igf),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct RankingFilter {
    pub source: RankingSource,
    pub ano: Option<i64>,
    pub imposto: Option<String>,
    pub papel: Option<String>,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub pme: Option<bool>,
    pub only_startup: bool,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct RankingResult {
    pub fonte: String,
    pub metrica: String,
    pub entries: Vec<RankingEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct RankingEntry {
    pub rank: usize,
    pub nif: String,
    pub kind: EntityKind,
    pub nome_principal: String,
    pub sede: Option<String>,
    pub cae: Option<String>,
    pub pme: Option<bool>,
    pub is_startup: bool,
    pub registos: u64,
    pub valor_principal: f64,
    pub valor_secundario: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CohortTotals {
    pub total_entidades: u64,
    pub entidades_pme: u64,
    pub entidades_nao_pme: u64,
    pub entidades_startup: u64,
    pub entidades_consignacao_irs: u64,
    pub entidades_gleif: u64,
    pub base_adjudicatario_contratos: u64,
    pub base_adjudicatario_eur: f64,
    pub base_adjudicante_contratos: u64,
    pub base_adjudicante_eur: f64,
    pub prr_entidades: u64,
    pub prr_contratado_eur: f64,
    pub prr_pago_eur: f64,
    pub pt2030_entidades: u64,
    pub pt2030_fundo_aprovado_eur: f64,
    pub pt2020_entidades: u64,
    pub pt2020_quota_estimada_eur: f64,
    pub eu_fts_entidades: u64,
    pub eu_fts_contratado_eur: f64,
    pub bf_entidades: u64,
    pub bf_total_eur: f64,
    pub igf_entidades: u64,
    pub igf_recebido_eur: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BucketCount {
    pub chave: String,
    pub designacao: String,
    pub contagem: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SectorRankEntry {
    pub cae_divisao: String,
    pub designacao: String,
    pub total_entidades: u64,
    pub entidades_pme: u64,
    pub base_adjudicatario_eur: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct RegionRankEntry {
    pub sede: String,
    pub total_entidades: u64,
    pub entidades_pme: u64,
    pub base_adjudicatario_eur: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct SectorSummary {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ine_portugal: Vec<SetorIne>,
    pub cae_prefixo: String,
    pub designacao_divisao: String,
    pub totais: CohortTotals,
    #[serde(default)]
    pub top_sedes: Vec<BucketCount>,
    #[serde(default)]
    pub top_entidades: Vec<EntityCompactSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benchmark_setor: Option<BpstatBenchmarkInfo>,
    pub built_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct RegionSummary {
    pub sede_pesquisada: String,
    pub sede_canonica: String,
    pub correspondencia: String,
    pub totais: CohortTotals,
    #[serde(default)]
    pub top_caes: Vec<BucketCount>,
    #[serde(default)]
    pub top_entidades: Vec<EntityCompactSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub financas_municipais: Option<IneFinancasMunicipaisSummary>,
    pub built_at: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::init_schema;

    #[test]
    fn igf_top_matches_direct_query_and_invalidates_after_edits() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        conn.execute_batch(
            "
            INSERT INTO entidades(nif,kind,nome_principal) VALUES
              ('500391670','pessoa_coletiva','A'),('501373357','pessoa_coletiva','B');
            INSERT INTO subvencoes(ano,tipo,nif_concedente,nif_beneficiario,valor) VALUES
              (2024,'s','500391670','501373357',1.25),(2025,'s','500391670','501373357',8.75),
              (2025,'s','501373357','500391670',10.0),(2025,'s',NULL,NULL,50.0);
        ",
        )
        .unwrap();
        let db = Database::from_connection(conn, ":memory:".into()).unwrap();
        let mut filter = RankingFilter {
            source: RankingSource::Igf,
            ano: None,
            imposto: None,
            papel: None,
            sede: None,
            cae: None,
            pme: None,
            only_startup: false,
            limit: 200,
        };
        let direct = db.top_entities(&filter).unwrap();
        db.conn
            .execute_batch(include_str!("igf_ranking.sql"))
            .unwrap();
        let db = Database::from_connection(db.conn, ":memory:".into()).unwrap();
        assert_eq!(
            serde_json::to_value(&direct).unwrap(),
            serde_json::to_value(db.top_entities(&filter).unwrap()).unwrap()
        );
        assert_eq!(direct.entries[0].nif, "500391670");
        filter.papel = Some("concedente".into());
        assert_eq!(db.top_entities(&filter).unwrap().entries[0].registos, 2);
        filter.ano = Some(2024);
        assert_eq!(
            db.top_entities(&filter).unwrap().entries[0].valor_principal,
            1.25
        );
        filter.ano = None;
        db.conn
            .execute_batch("UPDATE subvencoes SET valor=99.0 WHERE ano=2024;")
            .unwrap();
        assert_eq!(
            db.top_entities(&filter).unwrap().entries[0].valor_principal,
            107.75
        );
    }

    #[test]
    fn deduplicates_alt_names_case_and_punctuation_insensitively() {
        let main = "MEO - SERVIÇOS DE COMUNICAÇÕES E MULTIMÉDIA, S.A.";
        let candidates = vec![
            "Meo-Serviços de Comunicações e Multimédia, S.A".into(),
            "MEO – Serviços de Comunicações e Multimédia, S.A.".into(),
            "Meo - Comunicações e Multimédia, SA".into(),
            "MEO - COMUNICAÇÕES E MULTIMÉDIA, S.A.".into(),
            "Meo".into(),
        ];
        let deduped = dedup_alt_names(main, candidates, 8);
        assert_eq!(deduped, vec!["Meo - Comunicações e Multimédia, SA", "Meo"]);
    }

    #[test]
    fn computes_modifications_and_rankings_without_double_counting() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        register_sql_helpers(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('501373357', 'pessoa_coletiva', 'EMPRESA ALFA SA', '62010', 'Évora', 1, 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'EMPRESA BETA SA', '61100', 'Porto', 0, 'Portugal');
            INSERT INTO startups (nif, firma, estatuto, file_date)
            VALUES ('501373357', 'EMPRESA ALFA SA', 'StartUp', '2025-01-01');
            INSERT INTO base_contratos (id_contrato, ano, objeto, preco_contratual, prazo_execucao)
            VALUES ('100', 2026, 'Obra A', 100000.0, 100);
            INSERT INTO base_contrato_partes (id_contrato, nif, papel, designacao, pme)
            VALUES
                ('100', '501373357', 'adjudicatario', 'EMPRESA ALFA SA', 1),
                ('100', '501373357', 'adjudicatario', 'EMPRESA ALFA SA', 1);
            INSERT INTO base_modificacoes (id_contrato, ano, data_modificacao, tipo_ato, fundamento, preco_alterado, prazo_alterado)
            VALUES
                ('100', 2026, '2026-03-01', 'Acordo', 'Adenda 1', 120000.0, 130),
                ('100', 2026, '2026-06-01', 'Acordo', 'Adenda 2', 150000.0, 180);
            INSERT INTO beneficios_fiscais_tipos (id, imposto, sub_imposto, categoria, beneficio)
            VALUES (1, 'IRC', NULL, 'Deduções à Coleta', 'SIFIDE II');
            INSERT INTO beneficios_fiscais (ano, nif, tipo_id, valor, retgs)
            VALUES (2025, '501373357', 1, 50000.0, 0), (2025, '504615947', 1, 200000.0, 1);
            "#,
        )
        .unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        let prof = db.lookup_nif("501373357", 10).unwrap().unwrap();
        assert_eq!(prof.portal_base.modificacoes.total_modificacoes, 2);
        assert_eq!(prof.portal_base.modificacoes.total_contratos_modificados, 1);
        // Usa a última modificação (150k - 100k = 50k, 180 - 100 = 80 dias), não soma 20k+50k
        assert!((prof.portal_base.modificacoes.delta_preco_total - 50000.0).abs() < 1e-6);
        assert_eq!(prof.portal_base.modificacoes.delta_prazo_dias_total, 80);
        let c0 = &prof.portal_base.como_adjudicatario.contratos[0];
        assert_eq!(c0.num_modificacoes, 2);
        assert_eq!(c0.delta_preco, Some(50000.0));
        assert_eq!(c0.delta_preco_pct, Some(50.0));
        assert_eq!(c0.delta_prazo_dias, Some(80));

        // Ranking BF 2025 IRC sem filtro PME
        let r_all = db
            .top_entities(&RankingFilter {
                source: RankingSource::Bf,
                ano: Some(2025),
                imposto: Some("IRC".into()),
                papel: None,
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            })
            .unwrap();
        assert_eq!(r_all.entries.len(), 2);
        assert_eq!(r_all.entries[0].nif, "504615947");

        // Ranking BF 2025 apenas Startups + PME + Évora (testa normalização Unicode/acentos)
        let r_filtered = db
            .top_entities(&RankingFilter {
                source: RankingSource::Bf,
                ano: Some(2025),
                imposto: Some("IRC".into()),
                papel: None,
                sede: Some("evora".into()),
                cae: Some("620".into()),
                pme: Some(true),
                only_startup: true,
                limit: 10,
            })
            .unwrap();
        assert_eq!(r_filtered.entries.len(), 1);
        assert_eq!(r_filtered.entries[0].nif, "501373357");

        // Ranking BASE deduplica contratos repetidos em base_contrato_partes (100k, não 200k)
        let r_base = db
            .top_entities(&RankingFilter {
                source: RankingSource::Base,
                ano: Some(2026),
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            })
            .unwrap();
        assert_eq!(r_base.entries.len(), 1);
        assert!((r_base.entries[0].valor_principal - 100000.0).abs() < 1e-6);

        // Ranking derrapagens BASE
        let r_mod = db
            .top_entities(&RankingFilter {
                source: RankingSource::BaseModificacoes,
                ano: Some(2026),
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            })
            .unwrap();
        assert_eq!(r_mod.entries.len(), 1);
        assert!((r_mod.entries[0].valor_principal - 50000.0).abs() < 1e-6);
    }

    #[test]
    fn loads_nivel1_fields_without_treating_execution_or_nuts_as_seat() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        register_sql_helpers(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal)
            VALUES
                ('501373357', 'pessoa_coletiva', 'EMPRESA ALFA SA'),
                ('504615947', 'pessoa_coletiva', 'EMPRESA BETA SA');
            INSERT INTO entidade_nomes (nif, nome, fonte, prioridade)
            VALUES
                ('501373357', 'EMPRESA ALFA SA', 'base', 15),
                ('504615947', 'EMPRESA BETA SA', 'pt2020', 30);
            INSERT INTO prr_projetos (cd_projeto, ds_projeto, valor_aprovado, nota_final_candidatura)
            VALUES ('PRR-1', 'Projeto Verde', 100000.0, 4.65);
            INSERT INTO prr_entidades (cd_projeto, nif, ds_entidade, papel_entidade, valor_contratado)
            VALUES ('PRR-1', '501373357', 'EMPRESA ALFA SA', 'Beneficiário Final', 100000.0);
            INSERT INTO pt2030_operacoes (
                codigo_operacao, nome, cofinanciamento_pct, custo_elegivel_executado,
                objetivo_estrategico, objetivo_especifico, aviso_designacao, nota_candidatura,
                data_inicio, data_inicio_prevista, fundo_aprovado
            ) VALUES (
                'PT2030-1', 'Inovação', 60.0, 45000.0, 'Europa mais competitiva',
                'PMEs inovadoras', 'Aviso SI Inovação', 4.8, '2025-02-01', '2025-01-15', 60000.0
            );
            INSERT INTO pt2030_entidades (codigo_operacao, nif, designacao, papel, percentagem, fundo_aprovado)
            VALUES ('PT2030-1', '501373357', 'EMPRESA ALFA SA', 'Beneficiário Principal', 100.0, 60000.0);
            INSERT INTO pt2020_operacoes (
                codigo_operacao, programa_fonte, designacao, natureza_investimento,
                nif_principal, apoio_aprovado, nuts2, distrito, concelho
            ) VALUES (
                'PT2020-1', 'PT2020', 'Qualificação', 'Investimento produtivo',
                '504615947', 50000.0, 'Norte', 'Braga', 'Guimarães'
            );
            INSERT INTO pt2020_beneficiarios (codigo_operacao, nif, designacao, percentagem, principal)
            VALUES ('PT2020-1', '504615947', 'EMPRESA BETA SA', 100.0, 1);
            INSERT INTO base_contratos (
                id_contrato, ano, objeto, preco_base, preco_contratual,
                data_decisao_adjudicacao, data_fecho, tipo_fim_contrato,
                fundamentacao, fundamento_ajuste_direto, criterios_materiais,
                regime, tipo_mec, id_anuncio, n_anuncio, acordo_quadro,
                centralizado, compra_conjunta, ecologico, num_concorrentes, num_convidados,
                causas_altera_preco, causas_altera_prazo, link_pecas
            ) VALUES (
                '200', 2025, 'Serviços Cloud', 100000.0, 80000.0,
                '2025-01-10', '2025-12-31', 'Cumprimento integral',
                'Art. 20.º CCP', 'Ausência recursos', 0,
                'Regime geral', 'PRR Lei 30/2021', '999', '123/2025', 'AQ-1 - TI',
                1, 0, 1, 4, 5, 'Revisão', 'Prorrogação', 'https://base.gov.pt/pecas'
            );
            INSERT INTO base_contrato_partes (id_contrato, nif, papel, designacao, pme, nuts_desc)
            VALUES ('200', '501373357', 'adjudicatario', 'EMPRESA ALFA SA', 1, 'Grande Lisboa');
            INSERT INTO base_modificacoes (
                id_contrato, ano, data_modificacao, tipo_ato, fundamento,
                preco_alterado, prazo_alterado, subcontratados, justif_nao_escrito
            ) VALUES (
                '200', 2025, '2025-06-01', 'Acordo', 'Adenda',
                88000.0, 400, '509257585 - Subcontratada SA', 'Art. 95.º'
            );
            "#,
        )
        .unwrap();

        crate::schema::finalize_canonical_and_fts(&conn).unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        // A região NUTS do BASE é contexto territorial, não uma sede.
        let p1 = db.lookup_nif("501373357", 10).unwrap().unwrap();
        assert_eq!(p1.sede, None);
        assert_eq!(
            p1.contexto.as_ref().unwrap().regioes_base,
            ["Grande Lisboa"]
        );
        assert_eq!(p1.prr.projetos[0].nota_final_candidatura, Some(4.65));
        let op30 = &p1.pt2030.operacoes[0];
        assert_eq!(op30.cofinanciamento_pct, Some(60.0));
        assert_eq!(op30.custo_elegivel_executado, Some(45000.0));
        assert_eq!(op30.nota_candidatura, Some(4.8));
        assert_eq!(op30.aviso_designacao.as_deref(), Some("Aviso SI Inovação"));
        let c = &p1.portal_base.como_adjudicatario.contratos[0];
        assert_eq!(c.preco_base, Some(100000.0));
        assert_eq!(c.variacao_vs_base_pct, Some(-20.0));
        assert_eq!(c.num_concorrentes, Some(4));
        assert_eq!(c.num_convidados, Some(5));
        assert_eq!(c.ecologico, Some(true));
        assert_eq!(c.centralizado, Some(true));
        assert_eq!(c.n_anuncio.as_deref(), Some("123/2025"));
        let m = &p1.portal_base.modificacoes.registos[0];
        assert_eq!(
            m.subcontratados.as_deref(),
            Some("509257585 - Subcontratada SA")
        );
        assert_eq!(m.justif_nao_escrito.as_deref(), Some("Art. 95.º"));

        // 504615947 mantém a localização na operação PT2020 sem a confundir com a sede canónica
        let p2 = db.lookup_nif("504615947", 10).unwrap().unwrap();
        assert_eq!(p2.sede, None);
        assert_eq!(
            p2.pt2020.operacoes[0].concelho.as_deref(),
            Some("Guimarães")
        );
        assert_eq!(p2.pt2020.operacoes[0].distrito.as_deref(), Some("Braga"));
        assert_eq!(
            p2.pt2020.operacoes[0].natureza_investimento.as_deref(),
            Some("Investimento produtivo")
        );
    }

    #[test]
    fn reads_legacy_v3_database_without_nivel1_columns() {
        let conn = Connection::open_in_memory().unwrap();
        register_sql_helpers(&conn).unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE entidades (nif TEXT PRIMARY KEY, kind TEXT NOT NULL, nome_principal TEXT NOT NULL, cae TEXT, sede TEXT, pme INTEGER, pais TEXT);
            CREATE TABLE entidade_nomes (nif TEXT NOT NULL, nome TEXT NOT NULL, fonte TEXT NOT NULL, prioridade INTEGER NOT NULL DEFAULT 50);
            CREATE TABLE startups (nif TEXT PRIMARY KEY, firma TEXT NOT NULL, estatuto TEXT NOT NULL, file_date TEXT);
            CREATE TABLE pt2030_operacoes (codigo_operacao TEXT PRIMARY KEY, nome TEXT, programa TEXT, fundo_sigla TEXT, estado TEXT, data_inicio TEXT, data_conclusao_prevista TEXT, fundo_aprovado REAL);
            CREATE TABLE pt2030_entidades (id INTEGER PRIMARY KEY, codigo_operacao TEXT NOT NULL, nif TEXT NOT NULL, papel TEXT, percentagem REAL, valor_contratualizado REAL, fundo_aprovado REAL, fundo_executado REAL, fundo_pago REAL);
            CREATE TABLE pt2020_operacoes (codigo_operacao TEXT PRIMARY KEY, programa_fonte TEXT NOT NULL, designacao TEXT, programa_operacional TEXT, fundo_sigla TEXT, estado TEXT, apoio_aprovado REAL, apoio_executado REAL, data_conclusao_efetiva TEXT);
            CREATE TABLE pt2020_beneficiarios (id INTEGER PRIMARY KEY, codigo_operacao TEXT NOT NULL, nif TEXT NOT NULL, percentagem REAL, principal INTEGER);
            CREATE TABLE prr_projetos (cd_projeto TEXT PRIMARY KEY, ds_projeto TEXT, cd_investimento TEXT, valor_aprovado REAL, valor_pago REAL, dt_inicio TEXT, dt_efetiva_conclusao TEXT);
            CREATE TABLE prr_entidades (id INTEGER PRIMARY KEY, cd_projeto TEXT NOT NULL, nif TEXT NOT NULL, papel_entidade TEXT, valor_contratado REAL, valor_pago REAL);
            CREATE TABLE prr_contratualizacao (id INTEGER PRIMARY KEY, cd_contrato TEXT, ds_contrato TEXT, cd_investimento TEXT, nif TEXT NOT NULL, dt_assinatura TEXT, montante_contratualizado REAL, valor_transferido REAL, valor_pago REAL, estado TEXT);
            CREATE TABLE base_entidades_resumo (nif TEXT PRIMARY KEY, num_contratos INTEGER, tot_adjudicatario INTEGER, tot_valor_adjudicatario REAL, tot_adjudicante INTEGER, tot_valor_adjudicante REAL);
            CREATE TABLE base_contratos (id_contrato TEXT PRIMARY KEY, ano INTEGER, tipo_procedimento TEXT, objeto TEXT, data_celebracao TEXT, data_publicacao TEXT, preco_contratual REAL, preco_total_efetivo REAL, estado TEXT, cpv TEXT, prazo_execucao INTEGER, prr_linked INTEGER NOT NULL DEFAULT 0);
            CREATE TABLE base_contrato_partes (id INTEGER PRIMARY KEY, id_contrato TEXT NOT NULL, nif TEXT NOT NULL, papel TEXT NOT NULL);
            CREATE TABLE base_modificacoes (id INTEGER PRIMARY KEY, id_contrato TEXT NOT NULL, ano INTEGER, data_modificacao TEXT, data_publicacao TEXT, tipo_ato TEXT, fundamento TEXT, preco_alterado REAL, prazo_alterado INTEGER);
            CREATE TABLE subvencoes (id INTEGER PRIMARY KEY, ano INTEGER NOT NULL, tipo TEXT NOT NULL, nif_concedente TEXT, nome_concedente TEXT, nif_beneficiario TEXT, valor REAL, data_decisao TEXT, finalidade TEXT);
            CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
            INSERT INTO entidades VALUES ('501373357', 'pessoa_coletiva', 'EMPRESA LEGACY', NULL, NULL, NULL, 'Portugal');
            INSERT INTO base_contratos VALUES ('1', 2025, 'Ajuste direto', 'Serviço', '2025-01-01', '2025-01-02', 5000.0, NULL, NULL, NULL, 30, 0);
            INSERT INTO base_contrato_partes VALUES (1, '1', '501373357', 'adjudicatario');
            "#,
        )
        .unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();
        let prof = db.lookup_nif("501373357", 10).unwrap().unwrap();
        assert_eq!(prof.portal_base.como_adjudicatario.contratos.len(), 1);
        assert_eq!(
            prof.portal_base.como_adjudicatario.contratos[0].preco_base,
            None
        );
    }

    #[test]
    fn filtered_search_compare_batch_and_anuncios_work_together() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        register_sql_helpers(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('501373357', 'pessoa_coletiva', 'EMPRESA ALFA SA', '62010', 'Évora', 1, 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'MUNICÍPIO BETA', '84113', 'Porto', 0, 'Portugal');
            INSERT INTO entidade_nomes (nif, nome, fonte, prioridade)
            VALUES
                ('501373357', 'EMPRESA ALFA SA', 'startup', 10),
                ('504615947', 'MUNICÍPIO BETA', 'base', 15);
            INSERT INTO startups (nif, firma, estatuto, file_date)
            VALUES ('501373357', 'EMPRESA ALFA SA', 'StartUp', '2025-01-01');
            INSERT INTO base_anuncios (
                id_anuncio, n_anuncio, ano, nif_entidade, designacao_entidade,
                modelo_anuncio, descricao, data_publicacao, preco_base
            ) VALUES (
                '404565', '9969/2026', 2026, '504615947', 'MUNICÍPIO BETA',
                'Concurso público', 'Obra municipal', '2026-04-17', 250000.0
            );
            "#,
        )
        .unwrap();
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        // Pesquisa só por filtros (sem query textual): startup em Évora
        let hits = db
            .search_entities_filtered(&SearchFilter {
                query: None,
                cpv: None,
                sede: Some("evora".into()),
                cae: Some("620".into()),
                pme: Some(true),
                only_startup: true,
                fonte: Some(SearchSourceFilter::Startup),
                limit: 10,
            })
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].nif, "501373357");

        // Pesquisa filtrada por fonte base-anuncios
        let an_hits = db
            .search_entities_filtered(&SearchFilter {
                fonte: Some(SearchSourceFilter::BaseAnuncios),
                limit: 10,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(an_hits.len(), 1);
        assert_eq!(an_hits[0].nif, "504615947");

        // Lookup inclui anúncios BASE
        let p_mun = db.lookup_nif("504615947", 10).unwrap().unwrap();
        assert_eq!(p_mun.portal_base.anuncios.total_anuncios, 1);
        assert!((p_mun.portal_base.anuncios.preco_base_total - 250000.0).abs() < 1e-6);

        // Ranking de anúncios BASE
        let rk = db
            .top_entities(&RankingFilter {
                source: RankingSource::BaseAnuncios,
                ano: Some(2026),
                imposto: None,
                papel: None,
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            })
            .unwrap();
        assert_eq!(rk.entries.len(), 1);
        assert_eq!(rk.entries[0].nif, "504615947");

        // Comparação entre 2 NIFs
        let cmp = db
            .compare_nifs(&["501373357".into(), "504615947".into()])
            .unwrap();
        assert_eq!(cmp.len(), 2);
        assert!(cmp[0].found && cmp[1].found);
        assert_eq!(cmp[1].summary.as_ref().unwrap().base_anuncios_count, 1);

        // Batch com NIF válido, inexistente, singular (mascarado RGPD) e inválido com NIF pessoal em texto
        let batch = db
            .batch_summaries(&[
                "501373357".into(),
                "500391670".into(),
                "215123140".into(),
                "NIF 215 123 140".into(),
            ])
            .unwrap();
        assert_eq!(batch.len(), 4);
        assert_eq!(batch[0].status, BatchStatus::Ok);
        assert_eq!(batch[1].status, BatchStatus::NotFound);
        assert_eq!(batch[2].status, BatchStatus::FilteredRgpd);
        assert_eq!(batch[2].nif, "[NIF-RGPD]");
        assert_eq!(batch[3].status, BatchStatus::Invalid);
        assert_eq!(batch[3].nif, "NIF [NIF-RGPD]");
    }

    #[test]
    fn computes_procurement_signals_and_partner_network_accurately() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        register_sql_helpers(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('501373357', 'pessoa_coletiva', 'FORNECEDOR ALFA SA', '62010', 'Lisboa', 1, 'Portugal'),
                ('500051054', 'administracao_publica', 'MUNICIPIO COMPRADOR A', NULL, 'Almada', 0, 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'PARCEIRO CONSORCIO B', '61100', 'Porto', 0, 'Portugal'),
                ('600052737', 'administracao_publica', 'INTERMEDIARIO PRR', NULL, 'Lisboa', 0, 'Portugal');
            -- 2 contratos BASE como adjudicatário: 1 Ajuste Direto (100k, base 100k, modificado) + 1 Concurso Público (100k, base 125k -> -20%, 5 conc., ecológico)
            INSERT INTO base_contratos (
                id_contrato, ano, tipo_procedimento, objeto, preco_base, preco_contratual,
                num_concorrentes, num_convidados, ecologico, tipo_mec
            ) VALUES
                ('C1', 2026, 'Ajuste Direto Regime Geral', 'Serviço A', 100000.0, 100000.0, NULL, 1, 0, NULL),
                ('C2', 2026, 'Concurso público', 'Serviço B', 125000.0, 100000.0, 5, NULL, 1, 'PRR Lei 30/2021');
            -- Duplicação propositada em C1 para verificar deduplicação
            INSERT INTO base_contrato_partes (id_contrato, nif, papel, designacao)
            VALUES
                ('C1', '501373357', 'adjudicatario', 'FORNECEDOR ALFA SA'),
                ('C1', '501373357', 'adjudicatario', 'FORNECEDOR ALFA SA'),
                ('C1', '500051054', 'adjudicante', 'MUNICIPIO COMPRADOR A'),
                ('C2', '501373357', 'adjudicatario', 'FORNECEDOR ALFA SA'),
                ('C2', '500051054', 'adjudicante', 'MUNICIPIO COMPRADOR A');
            INSERT INTO base_modificacoes (id_contrato, ano, data_modificacao, preco_alterado)
            VALUES ('C1', 2026, '2026-06-01', 110000.0);
            -- PRR consórcio: 501373357 e 504615947 são Beneficiário Final; 600052737 é Beneficiário Intermediário (deve ser excluído!)
            INSERT INTO prr_projetos (cd_projeto, ds_projeto, valor_aprovado)
            VALUES ('PRR-X', 'Agenda Conjunta', 500000.0);
            INSERT INTO prr_entidades (cd_projeto, nif, ds_entidade, papel_entidade, valor_contratado)
            VALUES
                ('PRR-X', '501373357', 'FORNECEDOR ALFA SA', 'Beneficiário Final', 200000.0),
                ('PRR-X', '504615947', 'PARCEIRO CONSORCIO B', 'Beneficiário Final', 300000.0),
                ('PRR-X', '600052737', 'INTERMEDIARIO PRR', 'Beneficiário Intermediário', 500000.0);
            -- PT2030 consórcio partilhado com o mesmo parceiro B
            INSERT INTO pt2030_operacoes (codigo_operacao, nome, fundo_aprovado)
            VALUES ('PT30-X', 'Op Conjunta', 300000.0);
            INSERT INTO pt2030_entidades (codigo_operacao, nif, designacao, fundo_aprovado)
            VALUES
                ('PT30-X', '501373357', 'FORNECEDOR ALFA SA', 150000.0),
                ('PT30-X', '504615947', 'PARCEIRO CONSORCIO B', 150000.0);
            -- Subvenção IGF concedida pelo Município A
            INSERT INTO subvencoes (ano, tipo, nif_concedente, nome_concedente, nif_beneficiario, nome_beneficiario, valor)
            VALUES (2025, 'subvencao', '500051054', 'MUNICIPIO COMPRADOR A', '501373357', 'FORNECEDOR ALFA SA', 25000.0);
            "#,
        )
        .unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        let report = db.entity_analytics("501373357", 10).unwrap().unwrap();
        let sig = report.analise.base_como_adjudicatario.as_ref().unwrap();
        assert_eq!(sig.total_contratos, 2);
        assert!((sig.valor_total - 200000.0).abs() < 1e-6);
        assert_eq!(sig.ajustes_diretos_count, 1);
        assert_eq!(sig.ajustes_diretos_pct, 50.0);
        assert_eq!(sig.concursos_count, 1);
        assert_eq!(sig.concursos_pct, 50.0);
        // Média entre 0% (C1) e -20% (C2) = -10.0%
        assert_eq!(sig.variacao_media_vs_base_pct, Some(-10.0));
        assert_eq!(sig.media_concorrentes, Some(5.0));
        assert_eq!(sig.media_convidados, Some(1.0));
        assert_eq!(sig.contratos_modificados_count, 1);
        assert_eq!(sig.contratos_modificados_pct, 50.0);
        assert_eq!(sig.contratos_ecologicos_count, 1);
        assert_eq!(sig.contratos_regime_especial_count, 1);
        assert_eq!(sig.concentracao_top1_pct, Some(100.0));
        assert_eq!(sig.concentracao_top3_pct, Some(100.0));

        // Top comprador BASE = 500051054 (2 contratos, 200k, 100%)
        assert_eq!(report.analise.top_compradores_base.len(), 1);
        assert_eq!(report.analise.top_compradores_base[0].nif, "500051054");
        assert_eq!(report.analise.top_compradores_base[0].contagem, 2);

        // Parceiros consórcio: apenas 504615947 (PRR + PT2030 = 2 projetos), nunca o intermediário 600052737!
        assert_eq!(report.analise.top_parceiros_consorcio.len(), 1);
        let cp = &report.analise.top_parceiros_consorcio[0];
        assert_eq!(cp.nif, "504615947");
        assert_eq!(cp.contagem, 2);
        assert_eq!(cp.fontes, vec!["PRR", "PT2030"]);

        // Concedentes IGF
        assert_eq!(report.analise.top_concedentes_igf.len(), 1);
        assert_eq!(report.analise.top_concedentes_igf[0].nif, "500051054");
        assert_eq!(
            report.analise.top_concedentes_igf[0].quota_valor_pct,
            Some(100.0)
        );
    }

    #[test]
    fn computes_top3_concentration_union_independently_of_top_limit() {
        let conn = Connection::open_in_memory().unwrap();
        register_sql_helpers(&conn).unwrap();
        crate::schema::init_schema(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal) VALUES
                ('501373357', 'pessoa_coletiva', 'FORNECEDOR ALFA SA'),
                ('500051054', 'entidade_publica', 'COMPRADOR A'),
                ('504615947', 'pessoa_coletiva', 'COMPRADOR B'),
                ('500391670', 'pessoa_coletiva', 'COMPRADOR C'),
                ('516010085', 'pessoa_coletiva', 'COMPRADOR D');

            -- C1 (60€) tem dois compradores em conjunto (A + B), C2 (30€) tem C, C3 (10€) tem D. Total = 100€.
            INSERT INTO base_contratos (id_contrato, ano, tipo_procedimento, preco_contratual)
            VALUES
                ('C1', 2026, 'Concurso público', 60.0),
                ('C2', 2026, 'Concurso limitado por prévia qualificação', 30.0),
                ('C3', 2026, 'Ajuste Direto', 10.0);

            INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                ('C1', '501373357', 'adjudicatario'),
                ('C1', '500051054', 'adjudicante'),
                ('C1', '504615947', 'adjudicante'),
                ('C2', '501373357', 'adjudicatario'),
                ('C2', '500391670', 'adjudicante'),
                ('C3', '501373357', 'adjudicatario'),
                ('C3', '516010085', 'adjudicante');
            "#,
        )
        .unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        // Com top = 1, a lista visível devolve apenas 1 comprador, mas Top-3 deve continuar a ser
        // a união exata de {A, B, C} sobre C1 + C2 = 90% (nunca 100% por dupla contagem nem 60% por truncar a top=1).
        let report = db.entity_analytics("501373357", 1).unwrap().unwrap();
        assert_eq!(report.analise.top_compradores_base.len(), 1);
        let sig = report.analise.base_como_adjudicatario.as_ref().unwrap();
        assert_eq!(sig.concursos_count, 2);
        assert_eq!(sig.concentracao_top1_pct, Some(60.0));
        assert_eq!(sig.concentracao_top3_pct, Some(90.0));
    }

    #[test]
    fn loads_eu_fts_and_at_consignacao_across_lookup_search_rankings_and_compare() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        register_sql_helpers(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('508633346', 'pessoa_coletiva', 'INL - LABORATORIO IBERICO', '72190', NULL, 0, 'Portugal'),
                ('501461108', 'administracao_publica', 'UNIVERSIDADE DE AVEIRO', '85420', 'Aveiro', 0, 'Portugal'),
                ('504152971', 'pessoa_coletiva', '31 DE MAIO ASSOC EDUCAÇÃO', NULL, NULL, NULL, 'Portugal');
            INSERT INTO entidade_nomes (nif, nome, fonte, prioridade)
            VALUES
                ('508633346', 'INL - LABORATORIO IBERICO', 'base', 15),
                ('501461108', 'UNIVERSIDADE DE AVEIRO', 'base', 15),
                ('504152971', '31 DE MAIO ASSOC EDUCAÇÃO', 'at_consignacao', 35);
            INSERT INTO eu_fts_grants (
                ano, nif, nome_beneficiario, ref_compromisso_legal, programa,
                coordenador, nfpo, ngo, project_id, acronimo, assunto,
                montante_contratado, montante_consumido, compromisso_total, cidade
            ) VALUES
                (2025, '508633346', 'INL', 'LC.100', 'Horizon Europe', 1, 1, 0, '101218811', 'DECIDE', 'Chip Innovation', 2000000.0, 800000.0, 5000000.0, 'Braga'),
                (2025, '501461108', 'UA',  'LC.100', 'Horizon Europe', 0, 1, 0, '101218811', 'DECIDE', 'Chip Innovation', 500000.0,  200000.0, 5000000.0, 'Aveiro');
            INSERT INTO at_consignacao (nif, ano, designacao, localidade, data_lista)
            VALUES
                ('504152971', 2024, '31 DE MAIO ASSOC', 'LISBOA', '2026-04-24'),
                ('504152971', 2025, '31 DE MAIO ASSOC', 'LISBOA', '2026-10-01'),
                ('501461108', 2023, 'UNIVERSIDADE DE AVEIRO', 'AVEIRO', '2026-04-24');
            "#,
        )
        .unwrap();
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        // 508633346: EU FTS + parceiro de consórcio EU FTS (501461108)
        let p_inl = db.lookup_nif("508633346", 10).unwrap().unwrap();
        assert_eq!(p_inl.eu_fts.total_registos, 1);
        assert_eq!(p_inl.eu_fts.total_projetos_distintos, 1);
        assert!((p_inl.eu_fts.montante_contratado_total - 2_000_000.0).abs() < 1e-6);
        assert!((p_inl.eu_fts.montante_consumido_total - 800_000.0).abs() < 1e-6);
        assert!(p_inl.consignacao_irs.is_none());
        assert_eq!(p_inl.analise.top_parceiros_consorcio.len(), 1);
        assert_eq!(p_inl.analise.top_parceiros_consorcio[0].nif, "501461108");
        assert_eq!(
            p_inl.analise.top_parceiros_consorcio[0].fontes,
            vec!["EU FTS"]
        );

        // A localidade da lista de consignação não identifica uma sede.
        let p_assoc = db.lookup_nif("504152971", 10).unwrap().unwrap();
        assert_eq!(p_assoc.sede, None);
        assert_eq!(p_inl.sede, None);
        let cons = p_assoc.consignacao_irs.as_ref().unwrap();
        assert_eq!(cons.localidade.as_deref(), Some("LISBOA"));
        assert_eq!(cons.ultimo_ano, 2025);
        assert!(cons.ativo_ultimo_ano_disponivel);
        assert_eq!(cons.anos_autorizados, vec![2025, 2024]);

        // 501461108: Consignação só até 2023 (não ativo em 2025)
        let p_ua = db.lookup_nif("501461108", 10).unwrap().unwrap();
        let cons_ua = p_ua.consignacao_irs.as_ref().unwrap();
        assert_eq!(cons_ua.ultimo_ano, 2023);
        assert!(!cons_ua.ativo_ultimo_ano_disponivel);

        // Ranking EU FTS
        let rk = db
            .top_entities(&RankingFilter {
                source: RankingSource::EuFts,
                ano: Some(2025),
                imposto: None,
                papel: None,
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            })
            .unwrap();
        assert_eq!(rk.entries.len(), 2);
        assert_eq!(rk.entries[0].nif, "508633346");
        assert!((rk.entries[0].valor_principal - 2_000_000.0).abs() < 1e-6);

        // Filtro de pesquisa por fonte eu-fts e consignacao
        let fts_hits = db
            .search_entities_filtered(&SearchFilter {
                fonte: Some(SearchSourceFilter::EuFts),
                limit: 10,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(fts_hits.len(), 2);

        let cons_hits = db
            .search_entities_filtered(&SearchFilter {
                fonte: Some(SearchSourceFilter::Consignacao),
                limit: 10,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(cons_hits.len(), 2);
        assert!(cons_hits.iter().all(|h| h.is_consignacao_irs));

        // Compare inclui eu_fts e is_consignacao_irs
        let cmp = db
            .compare_nifs(&["508633346".into(), "504152971".into()])
            .unwrap();
        assert_eq!(cmp[0].summary.as_ref().unwrap().eu_fts_registos_count, 1);
        assert!(cmp[1].summary.as_ref().unwrap().is_consignacao_irs);
    }

    #[test]
    fn loads_gleif_level1_tiebreak_and_level2_corporate_group() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        register_sql_helpers(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal, pais)
            VALUES
                ('500100144', 'pessoa_coletiva', 'JERONIMO MARTINS SGPS SA', 'Portugal'),
                ('503215058', 'pessoa_coletiva', 'SUBSIDIARIA PT SA', 'Portugal');
            INSERT INTO gleif_entidades (
                lei, nif, legal_name, country, entity_status, registration_status,
                entity_category, legal_form_elf, legal_address, legal_city, legal_postal_code,
                last_update_date, bic, is_pt
            ) VALUES
                -- Duplicado mais antigo para testar desempate (deve escolher ISSUED em vez de DUPLICATE)
                ('213800DUPLICATE00001', '500100144', 'JM OLD DUP', 'PT', NULL, 'DUPLICATE', 'GENERAL', 'DFE5', NULL, 'LISBOA', NULL, '2026-12-01', NULL, 1),
                ('213800PARENTPT000001', '500100144', 'JERONIMO MARTINS SGPS SA', 'PT', 'ACTIVE', 'ISSUED', 'GENERAL', 'DFE5', 'RUA ACTOR ANTONIO SILVA 7', 'LISBOA', '1649-033', '2026-10-01', 'JMPTPTPLXXX', 1),
                ('213800CHILDPT0000002', '503215058', 'SUBSIDIARIA PT SA', 'PT', 'ACTIVE', 'ISSUED', 'GENERAL', 'DFE5', 'AV LIBERDADE 1', 'PORTO', '4000-001', '2026-09-01', NULL, 1),
                ('549300HOLDINGNL00003', NULL, 'HOLDING EUROPE B.V.', 'NL', 'ACTIVE', 'ISSUED', 'GENERAL', '54M6', NULL, 'AMSTERDAM', NULL, '2026-08-01', NULL, 0);
            INSERT INTO gleif_relacoes (child_lei, parent_lei, rel_type, rel_status, reg_status, start_date, ownership_pct)
            VALUES
                ('213800PARENTPT000001', '549300HOLDINGNL00003', 'IS_ULTIMATELY_CONSOLIDATED_BY', 'ACTIVE', 'PUBLISHED', '2019-01-01', 56.1),
                ('213800CHILDPT0000002', '213800PARENTPT000001', 'IS_DIRECTLY_CONSOLIDATED_BY', 'ACTIVE', 'PUBLISHED', '2020-01-01', 100.0);
            "#,
        )
        .unwrap();
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        let p = db.lookup_nif("500100144", 10).unwrap().unwrap();
        let g = p.gleif.as_ref().unwrap();
        assert_eq!(g.lei, "213800PARENTPT000001");
        assert_eq!(g.bic.as_deref(), Some("JMPTPTPLXXX"));
        assert_eq!(p.sede.as_deref(), Some("LISBOA"));

        let grp = p.analise.grupo_economico.as_ref().unwrap();
        assert_eq!(grp.empresa_mae_ultima.len(), 1);
        assert_eq!(grp.empresa_mae_ultima[0].pais, "NL");
        assert_eq!(grp.empresa_mae_ultima[0].ownership_pct, Some(56.1));
        assert_eq!(grp.total_subsidiarias, 1);
        assert_eq!(grp.subsidiarias[0].nif.as_deref(), Some("503215058"));

        let gleif_hits = db
            .search_entities_filtered(&SearchFilter {
                fonte: Some(SearchSourceFilter::Gleif),
                limit: 10,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(gleif_hits.len(), 2);
    }

    #[test]
    fn loads_bpstat_sector_benchmark_and_ine_municipal_finances() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        register_sql_helpers(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pais)
            VALUES
                ('500391670', 'pessoa_coletiva', 'EMPRESA AGRO SA', '1111', 'Braga', 'Portugal'),
                ('506609553', 'pessoa_coletiva', 'MUNICÍPIO DE MONTEMOR-O-NOVO', '84113', 'Montemor-o-Novo', 'Portugal');
            INSERT INTO bpstat_setor_benchmarks (
                cae_cat_id, setor_nome, ano, num_empresas, margem_ebitda_pct,
                autonomia_financeira_pct, rendibilidade_cp_pct, endividamento_pct
            ) VALUES
                ('7638', 'Agricultura, floresta e pesca', 2025, 18000, 19.5, 44.2, 11.3, 55.8),
                ('7588', 'Total SNF', 2025, 490000, 13.8, 41.0, 10.5, 59.0);
            INSERT INTO ine_financas_municipais (
                nif, dico, municipio_nome, ano, receitas_total_eur, despesas_total_eur,
                receitas_proprias_pct, despesas_pessoal_pct, racio_rec_desp_nf_pct,
                peso_impostos_pct, receita_nf_por_habitante_eur
            ) VALUES
                ('506609553', '0706', 'Montemor-o-Novo', 2025, 25000000.0, 23500000.0, 38.4, 40.0, 106.4, 24.1, 1580.0);
            "#,
        )
        .unwrap();
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        // Empresa com CAE '1111' -> normalizado para '01111' -> setor 7638 + sem finanças municipais
        let p_emp = db.lookup_nif("500391670", 10).unwrap().unwrap();
        assert_eq!(p_emp.cae.as_deref(), Some("01111"));
        assert!(p_emp.financas_municipais.is_none());
        let bm = p_emp.analise.benchmark_setor.as_ref().unwrap();
        assert_eq!(bm.cae_cat_id, "7638");
        assert_eq!(bm.setor.margem_ebitda_pct, Some(19.5));
        assert_eq!(
            bm.media_nacional_snf
                .as_ref()
                .and_then(|m| m.margem_ebitda_pct),
            Some(13.8)
        );

        // Município (CAE 84113 fora SNF -> sem benchmark BPstat, mas com Finanças Municipais INE)
        let p_mun = db.lookup_nif("506609553", 10).unwrap().unwrap();
        assert!(p_mun.analise.benchmark_setor.is_none());
        let fm = p_mun.financas_municipais.as_ref().unwrap();
        assert_eq!(fm.dico, "0706");
        assert_eq!(fm.ultimo_ano, 2025);
        assert_eq!(fm.ultimo.receitas_total_eur, Some(25_000_000.0));
        assert_eq!(fm.ultimo.receitas_proprias_pct, Some(38.4));

        // Filtro de pesquisa por fonte `municipios`
        let mun_hits = db
            .search_entities_filtered(&SearchFilter {
                fonte: Some(SearchSourceFilter::Municipios),
                limit: 10,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(mun_hits.len(), 1);
        assert_eq!(mun_hits[0].nif, "506609553");
    }

    #[test]
    fn computes_procurement_indicators_for_split_direct_awards_modifications_single_bidder_and_concentration()
     {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        register_sql_helpers(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pais)
            VALUES
                ('500051070', 'pessoa_coletiva', 'MUNICÍPIO TESTE', '84113', 'Lisboa', 'Portugal'),
                ('500391670', 'pessoa_coletiva', 'FORNECEDOR SERVIÇOS LDA', '62010', 'Lisboa', 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'CONSTRUTORA OBRAS SA', '41200', 'Porto', 'Portugal');

            -- 3 ajustes diretos de serviços abaixo de 20k€ no mesmo ano com o mesmo fornecedor (soma 46k€ > 20k€)
            -- + 1 ajuste direto com criterios_materiais = 1 (deve ser excluído do cluster)
            -- + 2 empreitadas abaixo de 30k€ no mesmo ano com outro fornecedor (soma 46k€ > 30k€)
            -- + 2 concursos públicos (1 com concorrente único, 1 com 3 concorrentes)
            INSERT INTO base_contratos (
                id_contrato, ano, tipo_procedimento, tipo_contrato, objeto,
                preco_contratual, prazo_execucao, criterios_materiais, num_concorrentes
            ) VALUES
                ('AD1', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 'Consultoria A', 18000.0, 90, 0, 1),
                ('AD2', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 'Consultoria B', 15000.0, 90, 0, 1),
                ('AD3', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 'Consultoria C', 13000.0, 90, 0, 1),
                ('AD_MAT', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 'Exclusivo', 19000.0, 90, 1, 1),
                ('EMP1', 2025, 'Ajuste Direto Regime Geral', 'Empreitadas de obras públicas', 'Obra 1', 24000.0, 60, 0, 1),
                ('EMP2', 2025, 'Ajuste Direto Regime Geral', 'Empreitadas de obras públicas', 'Obra 2', 22000.0, 60, 0, 1),
                ('CP1', 2025, 'Concurso público', 'Aquisição de serviços', 'Concurso Único', 200000.0, 365, 0, 1),
                ('CP2', 2025, 'Concurso público', 'Aquisição de serviços', 'Concurso Normal', 100000.0, 100, 0, 3);

            INSERT INTO base_contrato_partes (id_contrato, nif, papel, designacao) VALUES
                ('AD1', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('AD1', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('AD2', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('AD2', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('AD3', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('AD3', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('AD_MAT', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('AD_MAT', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('EMP1', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('EMP1', '504615947', 'adjudicatario', 'CONSTRUTORA OBRAS SA'),
                ('EMP2', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('EMP2', '504615947', 'adjudicatario', 'CONSTRUTORA OBRAS SA'),
                ('CP1', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('CP1', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA'),
                ('CP2', '500051070', 'adjudicante', 'MUNICÍPIO TESTE'),
                ('CP2', '500391670', 'adjudicatario', 'FORNECEDOR SERVIÇOS LDA');

            -- Modificações: CP1 sobe +30% (último preço = 260k); CP2 estende prazo em +200d
            INSERT INTO base_modificacoes (id_contrato, ano, data_modificacao, preco_alterado, prazo_alterado) VALUES
                ('CP1', 2025, '2025-05-01', 220000.0, 365),
                ('CP1', 2025, '2025-09-01', 260000.0, 365),
                ('CP2', 2025, '2025-08-01', 100000.0, 300);
            "#,
        )
        .unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        let report = db.entity_analytics("500051070", 10).unwrap().unwrap();
        let ind = report.analise.indicadores_contratacao.as_ref().unwrap();

        // 2 clusters de ajustes diretos acima do limiar: 3 serviços (46k, excluindo AD_MAT) + 2 empreitadas (46k)
        assert_eq!(ind.ajustes_diretos_acima_limiar.len(), 2);
        let serv = ind
            .ajustes_diretos_acima_limiar
            .iter()
            .find(|c| c.categoria == "bens_servicos")
            .unwrap();
        assert_eq!(serv.num_contratos, 3);
        assert!((serv.valor_total - 46_000.0).abs() < 1e-6);
        assert_eq!(serv.limiar_ccp_eur, 20_000.0);

        let emp = ind
            .ajustes_diretos_acima_limiar
            .iter()
            .find(|c| c.categoria == "empreitada")
            .unwrap();
        assert_eq!(emp.num_contratos, 2);
        assert!((emp.valor_total - 46_000.0).abs() < 1e-6);
        assert_eq!(emp.limiar_ccp_eur, 30_000.0);

        // 2 derrapagens relevantes (CP1 +30% preço, CP2 +200d prazo)
        assert_eq!(ind.derrapagens_relevantes.len(), 2);
        let d_cp1 = ind
            .derrapagens_relevantes
            .iter()
            .find(|d| d.id_contrato == "CP1")
            .unwrap();
        assert_eq!(d_cp1.delta_preco_pct, Some(30.0));
        assert_eq!(d_cp1.num_modificacoes, 2);
        let d_cp2 = ind
            .derrapagens_relevantes
            .iter()
            .find(|d| d.id_contrato == "CP2")
            .unwrap();
        assert_eq!(d_cp2.delta_prazo_dias, Some(200));

        // Concursos com concorrente único: 1 de 2 (50.0%, 200k€)
        let sb = ind
            .concursos_concorrente_unico_adjudicante
            .as_ref()
            .unwrap();
        assert_eq!(sb.total_concursos_com_dados, 2);
        assert_eq!(sb.concursos_1_concorrente, 1);
        assert_eq!(sb.pct_1_concorrente, 50.0);
        assert!((sb.valor_1_concorrente - 200_000.0).abs() < 1e-6);

        // Concentração elevada no fornecedor 500391670 (> 80% do valor total)
        assert_eq!(ind.concentracoes_elevadas.len(), 1);
        assert_eq!(ind.concentracoes_elevadas[0].contraparte_nif, "500391670");
        assert!(ind.concentracoes_elevadas[0].quota_valor_pct >= 70.0);

        // Testa que 69,96% (que arredonda para 70,0%) NÃO dispara alerta de concentração (>= 70% bruto)
        let conn2 = Connection::open_in_memory().unwrap();
        init_schema(&conn2).unwrap();
        register_sql_helpers(&conn2).unwrap();
        conn2
            .execute_batch(
                r#"
                INSERT INTO entidades (nif, kind, nome_principal, pais) VALUES
                    ('500051070', 'pessoa_coletiva', 'COMPRADOR', 'Portugal'),
                    ('500391670', 'pessoa_coletiva', 'PARCEIRO A', 'Portugal'),
                    ('504615947', 'pessoa_coletiva', 'PARCEIRO B', 'Portugal');
                INSERT INTO base_contratos (id_contrato, ano, tipo_procedimento, preco_contratual) VALUES
                    ('C1', 2025, 'Consulta Prévia', 23320.0),
                    ('C2', 2025, 'Consulta Prévia', 23320.0),
                    ('C3', 2025, 'Consulta Prévia', 23320.0),
                    ('C4', 2025, 'Consulta Prévia', 15020.0),
                    ('C5', 2025, 'Consulta Prévia', 15020.0);
                INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                    ('C1', '500051070', 'adjudicante'), ('C1', '500391670', 'adjudicatario'),
                    ('C2', '500051070', 'adjudicante'), ('C2', '500391670', 'adjudicatario'),
                    ('C3', '500051070', 'adjudicante'), ('C3', '500391670', 'adjudicatario'),
                    ('C4', '500051070', 'adjudicante'), ('C4', '504615947', 'adjudicatario'),
                    ('C5', '500051070', 'adjudicante'), ('C5', '504615947', 'adjudicatario');
                "#,
            )
            .unwrap();
        let db2 = Database::from_connection(conn2, ":memory:".into()).unwrap();
        let rep2 = db2.entity_analytics("500051070", 5).unwrap().unwrap();
        assert!(
            rep2.analise
                .indicadores_contratacao
                .as_ref()
                .is_none_or(|i| i.concentracoes_elevadas.is_empty()),
            "69.96% bruto não deve disparar alerta de concentração >= 70%"
        );
    }

    #[test]
    fn aggregates_sector_and_region_summaries_with_bpstat_and_ine_finances() {
        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        register_sql_helpers(&conn).unwrap();

        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('500391670', 'pessoa_coletiva', 'TECH ALPHA SA', '62010', 'Lisboa', 1, 'Portugal'),
                ('501373357', 'pessoa_coletiva', 'TECH BETA LDA', '62020', 'LISBOA', 1, 'Portugal'),
                ('504615947', 'pessoa_coletiva', 'METRO GRANDE SA', '62010', 'Grande Lisboa', 0, 'Portugal'),
                ('516010085', 'pessoa_coletiva', 'GAIA SOFT LDA', '62010', 'Vila Nova de Gaia', 1, 'Portugal');
            INSERT INTO startups (nif, firma, estatuto, file_date)
            VALUES ('500391670', 'TECH ALPHA SA', 'StartUp', '2025-01-01');
            INSERT INTO base_entidades_resumo (nif, designacao, num_contratos, tot_adjudicatario, tot_valor_adjudicatario, tot_adjudicante, tot_valor_adjudicante)
            VALUES
                ('500391670', 'TECH ALPHA SA', 5, 5, 500000.0, 0, 0.0),
                ('501373357', 'TECH BETA LDA', 2, 2, 120000.0, 0, 0.0);
            INSERT INTO pt2020_operacoes (codigo_operacao, programa_fonte, apoio_aprovado)
            VALUES ('POCI-01-TESTE', 'PT2020', 1000000.0);
            INSERT INTO pt2020_beneficiarios (codigo_operacao, nif, percentagem, principal)
            VALUES ('POCI-01-TESTE', '516010085', 80.0, 1);
            INSERT INTO bpstat_setor_benchmarks (
                cae_cat_id, setor_nome, ano, num_empresas, margem_ebitda_pct, autonomia_financeira_pct
            ) VALUES
                ('7584', 'Informação e comunicação (rev 4)', 2025, 21000, 19.6, 40.5);
            INSERT INTO ine_financas_municipais (
                nif, dico, municipio_nome, ano, receitas_total_eur, despesas_total_eur, receitas_proprias_pct
            ) VALUES
                ('500051070', '1106', 'Lisboa', 2025, 1261654000.0, 1143894000.0, 74.9);
            "#,
        )
        .unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();

        // Listagens globais
        let sectors = db.list_sectors(10).unwrap();
        assert_eq!(sectors.len(), 1);
        assert_eq!(sectors[0].cae_divisao, "62");
        assert_eq!(sectors[0].total_entidades, 4);

        let regions = db.list_regions(10).unwrap();
        assert_eq!(regions[0].total_entidades, 2); // Lisboa + LISBOA agrupados

        // Sector summary `62`
        let sec = db.sector_summary("62", 5).unwrap();
        assert_eq!(sec.cae_prefixo, "62");
        assert_eq!(sec.totais.total_entidades, 4);
        assert_eq!(sec.totais.entidades_pme, 3);
        assert_eq!(sec.totais.entidades_startup, 1);
        assert!((sec.totais.base_adjudicatario_eur - 620_000.0).abs() < 1e-6);
        assert_eq!(sec.totais.pt2020_entidades, 1);
        assert!((sec.totais.pt2020_quota_estimada_eur - 800_000.0).abs() < 1e-6);
        // 516010085 tem 800k€ de PT2020 > 500k€ BASE de 500391670 -> deve ser #1!
        assert_eq!(sec.top_entidades[0].nif, "516010085");
        assert_eq!(sec.top_entidades[1].nif, "500391670");
        assert_eq!(
            sec.benchmark_setor.as_ref().map(|b| b.cae_cat_id.as_str()),
            Some("7584")
        );

        // Region summary exata `Lisboa` (junta Lisboa + LISBOA, NÃO mistura Grande Lisboa, e carrega INE Lisboa)
        let reg = db.region_summary("Lisboa", 5).unwrap();
        assert_eq!(reg.correspondencia, "exata");
        assert_eq!(reg.totais.total_entidades, 2);
        assert_eq!(
            reg.financas_municipais.as_ref().map(|f| f.dico.as_str()),
            Some("1106")
        );

        // Region summary parcial `Gaia` -> Vila Nova de Gaia
        let reg_p = db.region_summary("Gaia", 5).unwrap();
        assert_eq!(reg_p.correspondencia, "parcial");
        assert_eq!(reg_p.totais.total_entidades, 1);
        assert_eq!(reg_p.sede_canonica, "Vila Nova de Gaia");

        // Garante ausência de panic quando `entidades.cae` contém texto UTF-8 multi-byte (ex.: "Não aplicável")
        db.conn
            .execute(
                "INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais) VALUES ('500100144', 'pessoa_coletiva', 'UTF8 CAE SA', 'Não aplicável', 'Vila Nova de Gaia', 0, 'Portugal')",
                [],
            )
            .unwrap();
        let reg_utf8 = db.region_summary("Gaia", 5).unwrap();
        assert_eq!(reg_utf8.totais.total_entidades, 2);
        assert!(reg_utf8.top_caes.iter().any(|c| c.chave == "Nã"));
    }

    #[test]
    fn schema_v9_populates_sede_fold_and_preserves_cp1252_sanitization_and_base_mod_parity() {
        assert_eq!(ascii_prefix_upper_bound("62").as_deref(), Some("63"));
        assert_eq!(ascii_prefix_upper_bound("69").as_deref(), Some("6:"));
        assert_eq!(ascii_prefix_upper_bound(""), None);
        assert_eq!(ascii_prefix_upper_bound("Évora"), None);

        let conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        conn.execute_batch(
            r#"
            INSERT INTO entidades (nif, kind, nome_principal, cae, sede, pme, pais)
            VALUES
                ('500391670', 'pessoa_coletiva', 'EMPRESA \u0093ALFA\u0094 SA', '62010', 'Évora', 1, 'Portugal'),
                ('501373357', 'pessoa_coletiva', 'BETA TECH LDA', '62020', 'EVORA', 1, 'Portugal');
            INSERT INTO base_contratos (id_contrato, ano, tipo_procedimento, objeto, preco_contratual, prazo_execucao)
            VALUES
                ('C1', 2025, 'Concurso público', 'Obra 1', 100000.0, 100),
                ('C2', 2025, 'Ajuste direto', 'Obra 2', 50000.0, 60);
            INSERT INTO base_contrato_partes (id_contrato, nif, papel)
            VALUES
                ('C1', '500391670', 'adjudicatario'),
                ('C2', '500391670', 'adjudicatario');
            INSERT INTO base_modificacoes (id_contrato, ano, data_modificacao, preco_alterado, prazo_alterado)
            VALUES
                ('C1', 2025, '2025-05-01', 130000.0, 150),
                ('C2', 2025, '2025-06-01', NULL, NULL);
            "#,
        )
        .unwrap();
        // Usa finalize_canonical_and_fts para preencher `sede_fold` + `meta.sede_fold_ready`
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();

        let db = Database::from_connection(conn, ":memory:".into()).unwrap();
        assert!(
            db.caps.use_sede_fold,
            "v9 após finalize deve ativar o caminho indexado sede_fold"
        );

        let reg = db.region_summary("Evora", 10).unwrap();
        assert_eq!(reg.correspondencia, "exata");
        assert_eq!(reg.totais.total_entidades, 2);

        let regions = db.list_regions(10).unwrap();
        assert_eq!(regions.len(), 1);
        assert_eq!(regions[0].total_entidades, 2);

        // Ranking base-mod deve contar ambos os contratos modificados (incluindo C2 com delta 0)
        // e somar a derrapagem líquida de +30 000 € / +50 dias.
        let rk = db
            .top_entities(&RankingFilter {
                source: RankingSource::BaseModificacoes,
                ano: Some(2025),
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: Some("Evora".into()),
                cae: Some("62".into()),
                pme: Some(true),
                only_startup: false,
                limit: 10,
            })
            .unwrap();
        assert_eq!(rk.entries.len(), 1);
        assert_eq!(rk.entries[0].nif, "500391670");
        assert_eq!(rk.entries[0].registos, 2);
        assert!((rk.entries[0].valor_principal - 30000.0).abs() < 1e-6);
        assert_eq!(rk.entries[0].valor_secundario, Some(50.0));

        // Pesquisa filter-only por base-mod (caminho rápido a partir de base_modificacoes)
        let hits = db
            .search_entities_filtered(&SearchFilter {
                cpv: None,
                query: None,
                sede: Some("evora".into()),
                cae: Some("62".into()),
                pme: Some(true),
                only_startup: false,
                fonte: Some(SearchSourceFilter::BaseModificacoes),
                limit: 10,
            })
            .unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].nif, "500391670");
    }

    #[test]
    fn phase1_kahan_ccp_threshold_dedup_adjudicatarios_and_orphan_rankings() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-phase1-edge-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("edge.sqlite");
        {
            let conn = Connection::open(&db_path).unwrap();
            crate::schema::init_schema(&conn).unwrap();
            conn.execute_batch(
                r#"
                INSERT INTO entidades (nif, kind, nome_principal) VALUES
                    ('500391670', 'pessoa_coletiva', 'FORNECEDOR EXATO SA'),
                    ('501373357', 'pessoa_coletiva', 'CO-ADJUDICATARIO SA'),
                    ('600000001', 'administracao_publica', 'ENTIDADE PUBLICA');

                -- 1) Contraexemplos exatos de soma f64 (ambos somam exatamente 20000.00 EUR):
                --    2025: 16358.37 + 2857.25 + 784.38 == 20000.00
                --    2024: 2364.78 + 16652.33 + 982.89 == 20000.00 (em f64 compensado dá 20000.000000000004!)
                -- Nenhum dos dois deve disparar alerta CCP (limiar é estritamente > 20000.00).
                INSERT INTO base_contratos (id_contrato, ano, tipo_procedimento, tipo_contrato, preco_contratual, criterios_materiais) VALUES
                    ('EX1', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 16358.37, 0),
                    ('EX2', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 2857.25, 0),
                    ('EX3', 2025, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 784.38, 0),
                    ('EX4', 2024, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 2364.78, 0),
                    ('EX5', 2024, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 16652.33, 0),
                    ('EX6', 2024, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 982.89, 0),
                    -- 2) Contrato com adjudicatário duplicado em base_contrato_partes + co-adjudicatário
                    ('DUP1', 2025, 'Concurso público', 'Aquisição de serviços', 10000.0, 0),
                    -- 3) Frações de cêntimo e sub-micro-euro:
                    --    2023: 10000.004 + 10000.004 = 20000.008 > 20000.0 (deve disparar alerta CCP)
                    --    2022: 19999.996 (< 20000.0, elegível) + 1.0 = 20000.996 > 20000.0 (deve disparar alerta CCP)
                    --    2021: 10000.0000004 + 10000.0000004 = 20000.0000008 > 20000.0 (deve disparar alerta CCP)
                    --    2020: 10000.0 + 10000.0 + 1e-25 > 20000.0 (resíduo sub-10^-18 deve disparar alerta CCP)
                    ('FR1', 2023, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.004, 0),
                    ('FR2', 2023, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.004, 0),
                    ('FR3', 2022, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 19999.996, 0),
                    ('FR4', 2022, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 1.0, 0),
                    ('FR5', 2021, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.0000004, 0),
                    ('FR6', 2021, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.0000004, 0),
                    ('FR7', 2020, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.0, 0),
                    ('FR8', 2020, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 10000.0, 0),
                    ('FR9', 2020, 'Ajuste Direto Regime Geral', 'Aquisição de serviços', 1e-25, 0);

                INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                    ('EX1', '500391670', 'adjudicatario'), ('EX1', '600000001', 'adjudicante'),
                    ('EX2', '500391670', 'adjudicatario'), ('EX2', '600000001', 'adjudicante'),
                    ('EX3', '500391670', 'adjudicatario'), ('EX3', '600000001', 'adjudicante'),
                    ('EX4', '500391670', 'adjudicatario'), ('EX4', '600000001', 'adjudicante'),
                    ('EX5', '500391670', 'adjudicatario'), ('EX5', '600000001', 'adjudicante'),
                    ('EX6', '500391670', 'adjudicatario'), ('EX6', '600000001', 'adjudicante'),
                    -- DUP1 repete 500391670 duas vezes + 501373357 uma vez -> 2 adjudicatários distintos
                    ('DUP1', '500391670', 'adjudicatario'),
                    ('DUP1', '500391670', 'adjudicatario'),
                    ('DUP1', '501373357', 'adjudicatario'),
                    ('DUP1', '600000001', 'adjudicante'),
                    ('DUP1', '600000001', 'adjudicante'),
                    ('FR1', '501373357', 'adjudicatario'), ('FR1', '600000001', 'adjudicante'),
                    ('FR2', '501373357', 'adjudicatario'), ('FR2', '600000001', 'adjudicante'),
                    ('FR3', '501373357', 'adjudicatario'), ('FR3', '600000001', 'adjudicante'),
                    ('FR4', '501373357', 'adjudicatario'), ('FR4', '600000001', 'adjudicante'),
                    ('FR5', '501373357', 'adjudicatario'), ('FR5', '600000001', 'adjudicante'),
                    ('FR6', '501373357', 'adjudicatario'), ('FR6', '600000001', 'adjudicante'),
                    ('FR7', '501373357', 'adjudicatario'), ('FR7', '600000001', 'adjudicante'),
                    ('FR8', '501373357', 'adjudicatario'), ('FR8', '600000001', 'adjudicante'),
                    ('FR9', '501373357', 'adjudicatario'), ('FR9', '600000001', 'adjudicante');

                -- 3) NIF órfão em subvencoes (valor 100 > entidade válida 50) + papel com espaços
                INSERT INTO subvencoes (ano, tipo, nif_concedente, nif_beneficiario, valor) VALUES
                    (2025, 'subvencao', '999999990', '999999990', 100.0),
                    (2025, 'subvencao', '600000001', '500391670', 50.0);

                -- 4) tipo_id órfão em beneficios_fiscais + NIF órfão
                INSERT INTO beneficios_fiscais_tipos (id, imposto, beneficio) VALUES (1, 'IRC', 'SIFIDE');
                INSERT INTO beneficios_fiscais (ano, nif, tipo_id, valor) VALUES
                    (2025, '999999990', 1, 500.0),
                    (2025, '500391670', 999, 1000.0),
                    (2025, '500391670', 1, 200.0);
                "#,
            )
            .unwrap();
        }

        let db = Database::open_readonly(&db_path).unwrap();
        let prof = db.lookup_nif("500391670", 10).unwrap().unwrap();
        // Total deduplicado: 20000 (2025) + 20000 (2024) + 10000 (DUP1) = 50000 (não 60000)
        assert_eq!(prof.portal_base.como_adjudicatario.total_no_periodo, 7);
        assert!(
            (prof
                .portal_base
                .como_adjudicatario
                .valor_total_contratos_no_periodo
                - 50_000.0)
                .abs()
                < 1e-9
        );
        // DUP1 tem 2 adjudicatários distintos (não 3 linhas brutas)
        let dup1 = prof
            .portal_base
            .como_adjudicatario
            .contratos
            .iter()
            .find(|c| c.id_contrato == "DUP1")
            .unwrap();
        assert_eq!(dup1.num_adjudicatarios, 2);
        // A repetição do comprador volta a produzir o par de fornecedores,
        // mesmo quando as duas ocorrências de um NIF não são adjacentes.
        let buyer = db
            .load_base_and_analytics_unified("600000001", 0, 0, 5, 5, false)
            .unwrap();
        let vendor = buyer
            .top_fornecedores_base
            .iter()
            .find(|p| p.nif == "500391670")
            .unwrap();
        assert_eq!(vendor.contagem, 7);
        assert_eq!(vendor.valor_total, 50_000.0);
        // 16358.37 + 2857.25 + 784.38 == 20000.00 e 2364.78 + 16652.33 + 982.89 == 20000.00 -> zero alertas CCP
        let ad_alerts = prof
            .analise
            .indicadores_contratacao
            .as_ref()
            .map(|i| i.ajustes_diretos_acima_limiar.len())
            .unwrap_or(0);
        assert_eq!(ad_alerts, 0);

        // Frações de cêntimo e sub-micro-euro preservadas:
        // 2023: 10000.004 + 10000.004 = 20000.008 (apresentado 20000.01)
        // 2022: 19999.996 (< 20000.0, elegível) + 1.0 = 20000.996 (apresentado 20001.00)
        // 2021: 10000.0000004 + 10000.0000004 = 20000.0000008 (alerta mesmo abaixo do micro-euro)
        // 2020: 10000.0 + 10000.0 + 1e-25 > 20000.0 (alerta preservando resíduo sub-10^-18)
        let prof_frac = db.lookup_nif("501373357", 10).unwrap().unwrap();
        let frac_alerts = &prof_frac
            .analise
            .indicadores_contratacao
            .as_ref()
            .expect("esperava indicadores de contratação")
            .ajustes_diretos_acima_limiar;
        assert_eq!(
            frac_alerts.len(),
            4,
            "todos os 4 clusters com frações decimais acima do limiar devem alertar"
        );
        assert!(
            frac_alerts
                .iter()
                .any(|c| c.ano == 2023 && (c.valor_total - 20000.01).abs() < 1e-6)
        );
        assert!(
            frac_alerts
                .iter()
                .any(|c| c.ano == 2022 && (c.valor_total - 20001.00).abs() < 1e-6)
        );
        assert!(frac_alerts.iter().any(|c| c.ano == 2021));
        assert!(frac_alerts.iter().any(|c| c.ano == 2020));

        // Ranking IGF com limit=1 e NIF órfão de maior valor deve devolver a entidade válida
        let rk_igf = db
            .top_entities(&RankingFilter {
                source: RankingSource::Igf,
                ano: Some(2025),
                imposto: None,
                papel: Some("concedente ".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 1,
            })
            .unwrap();
        assert_eq!(rk_igf.entries.len(), 1);
        assert_eq!(rk_igf.entries[0].nif, "600000001");
        assert!((rk_igf.entries[0].valor_principal - 50.0).abs() < 1e-6);

        // Ranking BF com limit=1 exclui tanto o NIF órfão (500) como o tipo_id órfão (1000)
        let rk_bf = db
            .top_entities(&RankingFilter {
                source: RankingSource::Bf,
                ano: Some(2025),
                imposto: None,
                papel: None,
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 1,
            })
            .unwrap();
        assert_eq!(rk_bf.entries.len(), 1);
        assert_eq!(rk_bf.entries[0].nif, "500391670");
        assert!((rk_bf.entries[0].valor_principal - 200.0).abs() < 1e-6);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn phase2_base_resumo_parity_orphans_null_years_and_legacy_fallback() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-phase2-resumo-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("p2.sqlite");
        {
            let conn = Connection::open(&db_path).unwrap();
            crate::schema::init_schema(&conn).unwrap();
            conn.execute_batch(
                r#"
                INSERT INTO entidades (nif, kind, nome_principal, sede, cae, pme) VALUES
                    ('500391670', 'pessoa_coletiva', 'ALFA LISBOA SA', 'Lisboa', '62010', 1),
                    ('501373357', 'pessoa_coletiva', 'BETA PORTO SA', 'Porto', '47110', 0),
                    ('600000001', 'administracao_publica', 'MINISTERIO TESTE', 'Lisboa', '84110', 0);

                INSERT INTO entidade_nomes (nif, nome, fonte, prioridade) VALUES
                    ('500391670', 'ALFA LISBOA SA', 'startup', 10),
                    ('500391670', 'Alfa Lisboa Consultoria', 'base_contratos', 45),
                    ('500391670', 'Alfa Lisboa Consultoria', 'prr', 20),
                    ('500391670', 'Alfa Lisboa Engenharia', 'pt2020', 30),
                    ('501373357', 'BETA PORTO SA', 'base', 15),
                    ('600000001', 'MINISTERIO TESTE', 'base', 15);

                INSERT INTO base_contratos (id_contrato, ano, preco_contratual) VALUES
                    ('C1', 2025, 100000.0),
                    ('C2', 2024, 50000.0),
                    ('C3', NULL, 25000.0),
                    ('C4', 2025, 80000.0),
                    ('C_ORPHAN', 2025, 999999.0);

                -- C1 duplica 500391670 em base_contrato_partes (deve deduplicar!)
                -- C_ORPHAN pertence a um NIF que não existe em `entidades` (999999990)
                INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                    ('C1', '500391670', 'adjudicatario'),
                    ('C1', '500391670', 'adjudicatario'),
                    ('C1', '600000001', 'adjudicante'),
                    ('C2', '500391670', 'adjudicatario'),
                    ('C2', '600000001', 'adjudicante'),
                    ('C3', '500391670', 'adjudicatario'),
                    ('C3', '600000001', 'adjudicante'),
                    ('C4', '501373357', 'adjudicatario'),
                    ('C4', '600000001', 'adjudicante'),
                    ('C_ORPHAN', '999999990', 'adjudicatario');
                "#,
            )
            .unwrap();
            crate::schema::finalize_canonical_and_fts(&conn).unwrap();
        }

        let db_v11 = Database::open_readonly(&db_path).unwrap();
        assert!(db_v11.is_base_resumo_ready().unwrap());

        // Cria uma segunda ligação simulando snapshot v10 (sem base_resumo_ready) para provar paridade 100%
        let legacy_path = dir.join("p2_legacy.sqlite");
        std::fs::copy(&db_path, &legacy_path).unwrap();
        {
            let conn = Connection::open(&legacy_path).unwrap();
            conn.execute("DELETE FROM meta WHERE key = 'base_resumo_ready'", [])
                .unwrap();
            conn.execute("DROP TABLE base_nif_papel_ano_resumo", [])
                .unwrap();
        }
        let db_v10 = Database::open_readonly(&legacy_path).unwrap();
        assert!(!db_v10.is_base_resumo_ready().unwrap());

        let filters = vec![
            // Sem ano (deve incluir C3 com ano = NULL -> 175k para 500391670) + limit=1 com NIF órfão de 999k
            RankingFilter {
                source: RankingSource::Base,
                ano: None,
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 1,
            },
            // Todos sem ano
            RankingFilter {
                source: RankingSource::Base,
                ano: None,
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            },
            // Ano 2025 (exclui C2 e C3)
            RankingFilter {
                source: RankingSource::Base,
                ano: Some(2025),
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            },
            // Filtrado por sede + CAE + PME
            RankingFilter {
                source: RankingSource::Base,
                ano: None,
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: Some("Lisboa".into()),
                cae: Some("62".into()),
                pme: Some(true),
                only_startup: false,
                limit: 10,
            },
            // Papel adjudicante
            RankingFilter {
                source: RankingSource::Base,
                ano: None,
                imposto: None,
                papel: Some("adjudicante".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            },
        ];

        for flt in &filters {
            let fast = db_v11.top_entities(flt).unwrap();
            let legacy = db_v10.top_entities(flt).unwrap();
            assert_eq!(fast.entries.len(), legacy.entries.len());
            for (a, b) in fast.entries.iter().zip(legacy.entries.iter()) {
                assert_eq!(a.nif, b.nif);
                assert_eq!(a.registos, b.registos);
                assert!((a.valor_principal - b.valor_principal).abs() < 1e-6);
            }
        }

        // Verifica explicitamente que limit=1 ignorou o órfão (999k) e incluiu C3 (ano NULL) -> 175k
        let top1 = db_v11.top_entities(&filters[0]).unwrap();
        assert_eq!(top1.entries.len(), 1);
        assert_eq!(top1.entries[0].nif, "500391670");
        assert_eq!(top1.entries[0].registos, 3);
        assert!((top1.entries[0].valor_principal - 175_000.0).abs() < 1e-6);

        // Verifica que `entidade_nomes` WITHOUT ROWID serve nomes alternativos por MIN(prioridade)
        // (mesmo quando o nome aparece em múltiplas fontes) e pesquisa FTS normalmente
        let prof = db_v11.lookup_nif("500391670", 5).unwrap().unwrap();
        assert_eq!(prof.nome_principal, "ALFA LISBOA SA");
        assert_eq!(
            prof.nomes_alternativos,
            vec!["Alfa Lisboa Consultoria", "Alfa Lisboa Engenharia"]
        );
        let hits = db_v11.search_entities("alfa lisboa", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].nif, "500391670");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn phase2_ties_multiyear_decimals_atomicity_invalidation_and_bundle_version() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-phase2-deep-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("deep.sqlite");
        {
            let conn = Connection::open(&db_path).unwrap();
            crate::schema::init_schema(&conn).unwrap();
            conn.execute_batch(
                r#"
                INSERT INTO entidades (nif, kind, nome_principal, sede, cae, pme) VALUES
                    ('500391670', 'pessoa_coletiva', 'TMP1', 'Lisboa', '62010', 1),
                    ('501373357', 'pessoa_coletiva', 'TMP2', 'Lisboa', '62010', 1),
                    ('504615947', 'pessoa_coletiva', 'TMP3', 'Lisboa', '62010', 1),
                    ('509257585', 'pessoa_coletiva', 'TMP4', 'Porto',  '47110', 0);

                INSERT INTO startups (nif, firma, estatuto) VALUES
                    ('500391670', 'ALPHA EMPRESA', 'StartUp'),
                    ('501373357', 'BETA EMPRESA', 'StartUp');

                -- Empate de prioridade (30) e comprimento (14) -> `nome ASC` escolhe 'ALPHA EMPRESA!'
                INSERT INTO entidade_nomes (nif, nome, fonte, prioridade) VALUES
                    ('500391670', 'ZEBRA EMPRESA!', 'pt2020_b', 30),
                    ('500391670', 'ALPHA EMPRESA!', 'pt2020_a', 30),
                    ('501373357', 'BETA EMPRESA', 'base', 15),
                    ('504615947', 'GAMA EMPRESA', 'base', 15),
                    ('509257585', 'DELTA EMPRESA', 'base', 15);

                -- Empates de valor na fronteira do LIMIT (1000.00):
                -- 501373357: 2 contratos = 1000.00 (ganha por num_contratos DESC!)
                -- 500391670: 1 contrato  = 1000.00 (ganha a 504615947 por nif ASC!)
                -- 504615947: 1 contrato  = 1000.00
                -- 509257585: decimais multi-ano (10.10 + 20.20 + 30.30) + ano=0 + ano=-1 + preco NULL + negativo
                INSERT INTO base_contratos (id_contrato, ano, preco_contratual) VALUES
                    ('T1', 2025, 600.0),
                    ('T2', 2025, 400.0),
                    ('T3', 2025, 1000.0),
                    ('T4', 2025, 1000.0),
                    ('D1', 2024, 16358.37),
                    ('D2', 2025, 2857.25),
                    ('D3', 2026, 784.38),
                    ('Z0', 0,    50.0),
                    ('ZN', -1,   25.0),
                    ('PN', 2025, NULL),
                    ('PG', 2025, -75.0);

                INSERT INTO base_contrato_partes (id_contrato, nif, papel) VALUES
                    ('T1', '501373357', 'adjudicatario'),
                    ('T2', '501373357', 'adjudicatario'),
                    ('T3', '500391670', 'adjudicatario'),
                    ('T4', '504615947', 'adjudicatario'),
                    ('D1', '509257585', 'adjudicatario'),
                    ('D2', '509257585', 'adjudicatario'),
                    ('D3', '509257585', 'adjudicatario'),
                    ('Z0', '509257585', 'adjudicatario'),
                    ('ZN', '509257585', 'adjudicatario'),
                    ('PN', '509257585', 'adjudicatario'),
                    ('PG', '509257585', 'adjudicatario');
                "#,
            )
            .unwrap();
            crate::schema::finalize_canonical_and_fts(&conn).unwrap();
            // Idempotência: 2.ª finalização deve funcionar sem erros
            crate::schema::finalize_canonical_and_fts(&conn).unwrap();
        }

        // Prepara cópia legada (sem resumo, e com tabela rowid `entidade_nomes`)
        let legacy_path = dir.join("deep_legacy.sqlite");
        std::fs::copy(&db_path, &legacy_path).unwrap();
        {
            let conn = Connection::open(&legacy_path).unwrap();
            conn.execute_batch(
                r#"
                DELETE FROM meta WHERE key = 'base_resumo_ready';
                DROP TABLE base_nif_papel_ano_resumo;
                UPDATE meta SET value = '10' WHERE key = 'schema_version';
                CREATE TABLE entidade_nomes_rowid (
                    nif TEXT NOT NULL, nome TEXT NOT NULL, fonte TEXT NOT NULL, prioridade INTEGER NOT NULL DEFAULT 50,
                    PRIMARY KEY (nif, nome, fonte)
                );
                INSERT INTO entidade_nomes_rowid SELECT * FROM entidade_nomes ORDER BY nome DESC;
                DROP TABLE entidade_nomes;
                ALTER TABLE entidade_nomes_rowid RENAME TO entidade_nomes;
                "#,
            )
            .unwrap();
        }

        let db_v11 = Database::open_readonly(&db_path).unwrap();
        let db_v10 = Database::open_readonly(&legacy_path).unwrap();
        assert_eq!(db_v11.schema_version().unwrap(), Some(11));
        assert_eq!(db_v10.schema_version().unwrap(), Some(10));

        // A1: desempate determinístico por `nome ASC` produz 'ALPHA EMPRESA!'
        assert_eq!(
            db_v11
                .lookup_nif("500391670", 5)
                .unwrap()
                .unwrap()
                .nome_principal,
            "ALPHA EMPRESA!"
        );

        // A2 + M1 + anos 0/-1 + preços NULL/negativos + only_startup: paridade exata v10 == v11
        let check_filters = vec![
            // Empate de valor (1000 €) na fronteira LIMIT=2: 509257585 (20k) -> 501373357 (2x, 1k) -> 500391670 (1x, 1k)
            RankingFilter {
                source: RankingSource::Base,
                ano: Some(2025),
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 3,
            },
            RankingFilter {
                source: RankingSource::Base,
                ano: None,
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: Some("Lisboa".into()),
                cae: Some("620".into()),
                pme: Some(true),
                only_startup: false,
                limit: 2,
            },
            RankingFilter {
                source: RankingSource::Base,
                ano: None,
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: true,
                limit: 1,
            },
            RankingFilter {
                source: RankingSource::Base,
                ano: None,
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            },
            // Filtro explícito por ano = 0 (deve cair no fallback e devolver apenas Z0 = 50 €)
            RankingFilter {
                source: RankingSource::Base,
                ano: Some(0),
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            },
            // Filtro explícito por ano = -1 (deve cair no fallback e devolver apenas ZN = 25 €)
            RankingFilter {
                source: RankingSource::Base,
                ano: Some(-1),
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            },
        ];

        for flt in &check_filters {
            let r11 = db_v11.top_entities(flt).unwrap();
            let r10 = db_v10.top_entities(flt).unwrap();
            assert_eq!(r11.entries.len(), r10.entries.len());
            for (a, b) in r11.entries.iter().zip(r10.entries.iter()) {
                assert_eq!(a.nif, b.nif);
                assert_eq!(a.registos, b.registos);
                assert!(
                    (a.valor_principal - b.valor_principal).abs() <= 1e-12,
                    "valor diferiu para {}: v11={} vs v10={}",
                    a.nif,
                    a.valor_principal,
                    b.valor_principal
                );
            }
        }
        // Verifica ordem de desempate explícita (501373357 com 2 contratos antes de 500391670 com 1)
        let r_lisboa = db_v11.top_entities(&check_filters[1]).unwrap();
        assert_eq!(r_lisboa.entries[0].nif, "501373357");
        assert_eq!(r_lisboa.entries[1].nif, "500391670");
        // Verifica only_startup limit=1
        let r_startup = db_v11.top_entities(&check_filters[2]).unwrap();
        assert_eq!(r_startup.entries.len(), 1);
        assert_eq!(r_startup.entries[0].nif, "501373357");

        // M2: falha simulada durante a reconstrução do resumo faz rollback atómico e permite retry limpo
        {
            let conn = Connection::open(&db_path).unwrap();
            conn.execute_batch(
                r#"
                CREATE TRIGGER fail_rollup BEFORE INSERT ON base_nif_papel_ano_resumo
                WHEN NEW.ano = 0
                BEGIN
                    SELECT RAISE(ABORT, 'falha simulada no rollup');
                END;
                "#,
            )
            .unwrap();
            assert!(crate::schema::finalize_canonical_and_fts(&conn).is_err());
            // Rollback preservou o resumo válido anterior (incl. ano = 0) e o marcador
            let ready: String = conn
                .query_row(
                    "SELECT value FROM meta WHERE key = 'base_resumo_ready'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(ready, "1");
            let rollup_cnt: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM base_nif_papel_ano_resumo WHERE ano = 0",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(rollup_cnt, 4);
            // Remover trigger e repetir finalização deve funcionar sem erro `tmp table already exists`
            conn.execute_batch("DROP TRIGGER fail_rollup;").unwrap();
            crate::schema::finalize_canonical_and_fts(&conn).unwrap();
        }

        // M3: `create_bundle` sobre snapshot v10 grava `schema_version = 10` no manifesto
        let bundle_dir = dir.join("bundle_v10");
        let (_, _, manifest) = crate::bundle::create_bundle(&legacy_path, &bundle_dir).unwrap();
        assert_eq!(manifest.schema_version, 10);

        // M4 + revalidação em leitores já abertos: nova ingestão de contratos BASE invalida `base_resumo_ready`
        // e uma `Database` aberta ANTES da ingestão passa imediatamente a usar o caminho direto (vendo o novo contrato).
        {
            let ranking_all = RankingFilter {
                source: RankingSource::Base,
                ano: None,
                imposto: None,
                papel: Some("adjudicatario".into()),
                sede: None,
                cae: None,
                pme: None,
                only_startup: false,
                limit: 10,
            };
            let before_val = db_v11
                .top_entities(&ranking_all)
                .unwrap()
                .entries
                .into_iter()
                .find(|e| e.nif == "500391670")
                .unwrap()
                .valor_principal;

            let zip_path = dir.join("extra_2026.zip");
            let f = std::fs::File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file("contratos.json", zip::write::SimpleFileOptions::default())
                .unwrap();
            use std::io::Write;
            zw.write_all(
                br#"[{
                    "idcontrato": "EXTRA50",
                    "Ano": 2026,
                    "precoContratual": 50.0,
                    "adjudicante": [{"nifEntContrato": "600000001", "descEntContrato": "MUNICIPIO"}],
                    "adjudicatarios": [{"nifEntContrato": "500391670", "descEntContrato": "ALFA"}]
                }]"#,
            )
            .unwrap();
            zw.finish().unwrap();

            let mut conn = Connection::open(&db_path).unwrap();
            crate::ingest::base::ingest_base_contratos_zip(&mut conn, &zip_path, 2026).unwrap();

            // A instância `db_v11` já aberta tem de detetar a invalidação e refletir os +50 EUR imediatamente
            assert!(!db_v11.is_base_resumo_ready().unwrap());
            let after_val_open_reader = db_v11
                .top_entities(&ranking_all)
                .unwrap()
                .entries
                .into_iter()
                .find(|e| e.nif == "500391670")
                .unwrap()
                .valor_principal;
            assert!(
                (after_val_open_reader - (before_val + 50.0)).abs() < 1e-9,
                "leitor já aberto devolveu valor obsoleto: antes={before_val}, depois={after_val_open_reader}"
            );

            let db_after = Database::open_readonly(&db_path).unwrap();
            assert!(!db_after.is_base_resumo_ready().unwrap());
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
