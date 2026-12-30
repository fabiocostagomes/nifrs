mod analytics;
mod avisos;
mod base_fast;
mod compare;
mod enriquecimento;
mod funding;
mod health;
mod indicators;
mod market;
mod members;
mod operacoes;
mod rankings;
mod search;
mod sectors;
mod source_types;
mod sources;
mod types;
mod watch;
// Contadores de lacunas só são serializados quando há dados em falta.
// O zero implícito conserva as respostas das edições com cobertura completa.
fn is_zero(count: &u64) -> bool {
    *count == 0
}

pub use avisos::{
    AtividadeAviso, Aviso, AvisoRelacionado, AvisoResumo, DistribuicaoAviso, EdicoesAvisos,
    EntidadeAviso, EstadoAviso, FonteAviso, PesquisaAvisos, normalizar_aviso,
    plano::{AvisoPrevisto, BeneficiariosPlano, CorrespondenciaAviso, HistoricoAviso, PlanoAvisos},
};
pub use enriquecimento::*;
pub use health::{Diagnosis, StatusReport};
pub use indicators::{
    ContratosAno, IndicadorFonte, Indicadores, IndicatorCoverage, PrazoAssinatura,
};
pub use market::{
    CategoriaMercado, Comparacao, Concentracao, ConcentracaoPapel, EntidadeSemelhante, Mercado,
    Metrica, ParceiroPrincipal, normalizar_cpv,
};
pub use operacoes::{FonteOperacao, Operacao, Participacao, codigo_operacao};
pub use sectors::cae_division_label_pt;
pub use source_types::{
    BaseAnuncioItem, BaseAnunciosSummary, BaseContractItem, BaseHistoricalTotals,
    BaseModificacaoItem, BaseModificacoesSummary, BaseRoleContracts, BeneficioFiscalAnoTotal,
    BeneficioFiscalImpostoTotal, BeneficioFiscalItem, BeneficiosFiscaisSummary,
    BpstatBenchmarkInfo, BpstatSectorMetrics, BpstatYearPoint, ConsignacaoIrsInfo, EuFtsGrantItem,
    EuFtsProgramaTotal, EuFtsSummary, GleifGroupInfo, GleifInfo, GleifRelationNode,
    IneFinancasMunicipaisAno, IneFinancasMunicipaisSummary, PortalBaseSummary,
    PrrContratualizacaoItem, PrrProjectItem, PrrRoleTotal, PrrSummary, Pt2020Operation,
    Pt2020Summary, Pt2030Operation, Pt2030Summary, StartupInfo, SubvencaoItem, SubvencoesSummary,
    covered_amount,
};
pub use types::{
    BaseProcurementSignals, BatchEntityRow, BatchStatus, BucketCount, CohortMeasure, CohortMember,
    CohortTotals, CompareEntityItem, ComparisonCoverage, ConcentrationAlert, DatabaseStatus,
    DirectAwardThresholdCluster, EntityAnalytics, EntityAnalyticsReport, EntityCohort,
    EntityCompactSummary, EntityProfile, PartnerSummary, ProcurementIndicators, RankingEntry,
    RankingFilter, RankingResult, RankingSource, RegionRankEntry, RegionSummary, SearchFilter,
    SearchHit, SearchSourceFilter, SectorRankEntry, SectorSummary, SignificantModificationAlert,
    SingleBidderStats, SourceSyncInfo,
};
pub use watch::{
    Change, ChangeGroup, MAX_WATCH_CENTS, WatchFilter, WatchList, WatchPage, WatchSummary, Watched,
    watch_path,
};

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use rusqlite::functions::FunctionFlags;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

use crate::error::{NifrsError, Result};
use crate::nif::{
    EntityKind, NifParseOutcome, fold_pt_text, parse_collective_nif, sanitize_cp1252_control_chars,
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
    has_pt2030_plano: bool,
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
            has_pt2030_plano: tables.contains("pt2030_plano"),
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
    avisos: Option<std::cell::RefCell<avisos::CacheAvisos>>,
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
        let avisos = conn
            .is_readonly(rusqlite::DatabaseName::Main)?
            .then(Default::default);
        Ok(Self {
            conn,
            path,
            caps,
            avisos,
        })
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

    fn built_at(&self) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM meta WHERE key = 'built_at'", [], |r| {
                r.get(0)
            })
            .optional()?)
    }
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

#[cfg(test)]
mod tests;
