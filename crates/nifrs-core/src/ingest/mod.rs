pub mod at_bf;
pub mod at_consignacao;
pub mod base;
pub mod bpstat;
pub mod common;
mod download;
pub mod eu_fts;
pub mod gleif;
pub mod igf;
pub mod ine_municipais;
mod ine_setores;
pub mod municipios_pt;
mod offline;
pub mod prr;
pub mod pt2020;
pub mod pt2030;
mod public_indicators;
mod referencias;
pub mod startup;

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{Datelike, Utc};
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::catalog::{ResolvedResource, is_explicit_open_license};
use crate::error::Result;
use crate::http::{create_unique_temp_file, parent_dir_or_dot, sha256_file};
use crate::ingest::common::{IngestStats, record_source_sync};
use crate::schema::{
    compact_database_into, configure_bulk_load_pragmas, create_indexes, finalize_canonical_and_fts,
    init_tables,
};
use download::resolve_and_download;
use offline::resolve_from_local_cache;

#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub output_db: PathBuf,
    pub cache_dir: PathBuf,
    /// Se `true`, consulta a API do `dados.gov.pt` e descarrega ficheiros em falta/atualizados.
    /// Se `false`, usa apenas os ficheiros já presentes em `cache_dir` (modo offline/local).
    pub from_source: bool,
    /// Anos candidatos. Cada família só inclui recursos encontrados no catálogo ou na cache.
    pub base_years: Vec<u16>,
    pub igf_years: Vec<u16>,
    pub bf_years: Vec<u16>,
    pub eu_fts_years: Vec<u16>,
    pub consignacao_years: Vec<u16>,
    /// Se `true`, inclui o dataset GLEIF Golden Copy (LEI Level 1 + Level 2 relações societárias).
    pub include_gleif: bool,
    /// Se `true`, inclui benchmarks financeiros setoriais do Banco de Portugal (BPstat Domain 169).
    pub include_bpstat: bool,
    /// Se `true`, inclui Finanças Municipais do INE (`2021–2025`, 308 municípios, `cc-by`).
    pub include_ine_municipais: bool,
    /// Se `true`, exclui datasets cuja licença na API seja `notspecified`.
    pub only_explicit_licenses: bool,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self::for_snapshot(false)
    }
}

impl BuildOptions {
    /// Mantém o histórico já publicado. Um ano candidato ainda sem ficheiros não
    /// desloca o primeiro ano da base compacta.
    pub fn for_snapshot(full: bool) -> Self {
        Self::through_year(full, Utc::now().year() as u16)
    }

    fn through_year(full: bool, year: u16) -> Self {
        Self {
            output_db: crate::paths::default_db_path(),
            cache_dir: crate::paths::default_cache_dir(),
            from_source: true,
            base_years: ((if full { 2012 } else { 2024 })..=year).collect(),
            igf_years: (2020..=year).collect(),
            bf_years: ((if full { 2015 } else { 2019 })..=year).collect(),
            eu_fts_years: ((if full { 2007 } else { 2019 })..=year).collect(),
            consignacao_years: (2015..=year).collect(),
            include_gleif: true,
            include_bpstat: true,
            include_ine_municipais: true,
            only_explicit_licenses: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct BuildReport {
    pub output_db: String,
    pub db_size_bytes: u64,
    pub total_entities: usize,
    pub sources_ingested: usize,
    pub total_rows_kept: u64,
    pub total_rows_filtered_rgpd: u64,
    pub total_orphans: u64,
    pub built_at: String,
}

enum SourceJob {
    PublicIndicators(Box<public_indicators::Edition>),
    IneSetor(ine_setores::Serie),
    Referencia(referencias::Referencia),
    Startup,
    Pt2030Operacoes,
    Pt2030Entidades,
    Pt2020Operacoes,
    Mar2020Operacoes,
    Pt2020Beneficiarios,
    Pt2020Regionalizadas,
    Mar2020Regionalizadas,
    PrrProjetos,
    PrrEntidades,
    PrrContratualizacao,
    PrrContratosPublicos,
    BaseEntidades,
    BaseContratos(u16),
    BaseModificacoes(u16),
    BaseAnuncios(u16),
    IgfSubvencoes(u16),
    IgfDoacoes(u16),
    AtBeneficiosFiscais(u16),
    EuFts(u16),
    AtConsignacao(u16),
    GleifGoldenCopy {
        rr_path: Option<PathBuf>,
        bic_lei_path: Option<PathBuf>,
    },
    BpstatDomain169 {
        rubricas_path: Option<PathBuf>,
    },
    IneFinancasMunicipais {
        series_paths: Vec<(String, PathBuf)>,
    },
}

struct PlannedFile {
    job: SourceJob,
    meta: ResolvedResource,
    path: PathBuf,
    sha256: String,
}

/// Constrói de raiz uma base de dados SQLite limpa e indexada a partir das fontes oficiais.
pub fn build_database(opts: &BuildOptions) -> Result<BuildReport> {
    let planned = resolve_inputs(opts)?;
    import_database(opts, &planned, &inputs_sha256(&planned)?)
}

/// Evita a importação, VACUUM e compressão quando o manifesto anterior descreve
/// as mesmas entradas. Um manifesto antigo sem assinatura requer uma construção.
pub fn build_if_changed(
    opts: &BuildOptions,
    previous: &crate::bundle::SnapshotManifest,
) -> Result<Option<BuildReport>> {
    let planned = resolve_inputs(opts)?;
    let hash = inputs_sha256(&planned)?;
    if previous.schema_version == crate::schema::SCHEMA_VERSION
        && previous.inputs_sha256.as_deref() == Some(&hash)
    {
        return Ok(None);
    }
    import_database(opts, &planned, &hash).map(Some)
}

// Incrementar a revisão quando mudarem as regras de importação sem mudar o esquema.
// A ordem de ingestão pode alterar o resultado. Datas da execução e caminhos locais
// não fazem parte do conteúdo. A proveniência e as licenças fazem.
fn inputs_sha256(planned: &[PlannedFile]) -> Result<String> {
    let mut hash = Sha256::new();
    hash.update(b"nifrs-inputs-v4");
    hash.update(crate::schema::SCHEMA_VERSION.to_be_bytes());
    for file in planned {
        let m = &file.meta;
        let mut extra = Vec::new();
        match &file.job {
            SourceJob::PublicIndicators(edition) => {
                // Incluir a transformação, mesmo quando o recurso oficial é o mesmo.
                extra.push(("public-v1", edition.fingerprint()?));
            }
            SourceJob::GleifGoldenCopy {
                rr_path,
                bic_lei_path,
            } => {
                for (key, path) in [("rr", rr_path), ("bic", bic_lei_path)] {
                    if let Some(path) = path {
                        extra.push((key, sha256_file(path)?));
                    }
                }
            }
            SourceJob::BpstatDomain169 {
                rubricas_path: Some(path),
            } => {
                extra.push(("rubricas", sha256_file(path)?));
            }
            SourceJob::IneFinancasMunicipais { series_paths } => {
                for (code, path) in series_paths {
                    extra.push((code.as_str(), sha256_file(path)?));
                }
            }
            _ => {}
        }
        hash.update(serde_json::to_vec(&(
            &m.fonte_key,
            &file.sha256,
            &m.license,
            &m.entidade_oficial,
            &m.dataset_slug,
            &m.resource_title,
            &m.resource_url,
            &m.last_modified,
            extra,
        ))?);
    }
    Ok(hex::encode(hash.finalize()))
}

fn resolve_inputs(opts: &BuildOptions) -> Result<Vec<PlannedFile>> {
    fs::create_dir_all(&opts.cache_dir)?;
    if let Some(parent) = opts.output_db.parent() {
        fs::create_dir_all(parent)?;
    }

    let mut planned = if opts.from_source {
        resolve_and_download(opts)?
    } else {
        let mut files = resolve_from_local_cache(opts)?;
        // Em reconstruções offline, preservar a proveniência dos ficheiros inalterados.
        // A ausência de uma base anterior válida não impede a reconstrução.
        if opts.output_db.is_file()
            && let Ok(status) = crate::query::Database::open_readonly(&opts.output_db)
                .and_then(|db| db.sources_status())
        {
            for file in &mut files {
                if file.meta.last_modified.is_some() {
                    continue;
                }
                if let Some(previous) = status.sources.iter().find(|source| {
                    source.fonte == file.meta.fonte_key
                        && source.sha256.as_ref() == Some(&file.sha256)
                        && (!opts.only_explicit_licenses
                            || is_explicit_open_license(&source.license))
                }) {
                    file.meta
                        .entidade_oficial
                        .clone_from(&previous.entidade_oficial);
                    file.meta.dataset_slug.clone_from(&previous.dataset_slug);
                    file.meta
                        .resource_title
                        .clone_from(&previous.resource_title);
                    file.meta.resource_url.clone_from(&previous.resource_url);
                    file.meta.license.clone_from(&previous.license);
                    file.meta.last_modified.clone_from(&previous.last_modified);
                }
            }
        }
        files
    };

    public_indicators::plan(opts, &mut planned)?;
    Ok(planned)
}

fn import_database(
    opts: &BuildOptions,
    planned: &[PlannedFile],
    input_hash: &str,
) -> Result<BuildReport> {
    // Cada construção tem ficheiros próprios, mesmo com o mesmo destino.
    let parent = parent_dir_or_dot(&opts.output_db);
    let (file, raw) = create_unique_temp_file(parent, "nifrs-build")?;
    drop(file);
    let mut conn = Connection::open(raw.path())?;
    configure_bulk_load_pragmas(&conn)?;
    init_tables(&conn)?;

    let mut total_kept = 0u64;
    let mut total_rgpd = 0u64;
    let mut total_orphans = 0u64;
    let mut sources_ingested = 0usize;

    for item in planned {
        eprintln!(
            "==> Ingerindo [{}] ({})...",
            item.meta.fonte_key,
            item.path.file_name().and_then(|n| n.to_str()).unwrap_or("")
        );
        let stats: IngestStats = match item.job {
            SourceJob::PublicIndicators(ref edition) => edition.ingest(&mut conn, &item.meta)?,
            SourceJob::IneSetor(ref serie) => serie.ingest(&mut conn)?,
            SourceJob::Referencia(r) => r.ingest(&mut conn, &item.path)?,
            SourceJob::Startup => startup::ingest_startup(&mut conn, &item.path)?,
            SourceJob::Pt2030Operacoes => pt2030::ingest_pt2030_operacoes(&mut conn, &item.path)?,
            SourceJob::Pt2030Entidades => pt2030::ingest_pt2030_entidades(&mut conn, &item.path)?,
            SourceJob::Pt2020Operacoes => {
                pt2020::ingest_pt2020_operacoes(&mut conn, &item.path, "PT2020")?
            }
            SourceJob::Mar2020Operacoes => {
                pt2020::ingest_pt2020_operacoes(&mut conn, &item.path, "MAR2020")?
            }
            SourceJob::Pt2020Beneficiarios => {
                pt2020::ingest_pt2020_beneficiarios(&mut conn, &item.path)?
            }
            SourceJob::Pt2020Regionalizadas => {
                pt2020::ingest_pt2020_regionalizadas(&mut conn, &item.path, "PT2020")?
            }
            SourceJob::Mar2020Regionalizadas => {
                pt2020::ingest_pt2020_regionalizadas(&mut conn, &item.path, "MAR2020")?
            }
            SourceJob::PrrProjetos => prr::ingest_prr_projetos(&mut conn, &item.path)?,
            SourceJob::PrrEntidades => prr::ingest_prr_entidades(&mut conn, &item.path)?,
            SourceJob::PrrContratualizacao => {
                prr::ingest_prr_contratualizacao(&mut conn, &item.path)?
            }
            SourceJob::PrrContratosPublicos => {
                prr::ingest_prr_contratos_publicos(&mut conn, &item.path)?
            }
            SourceJob::BaseEntidades => base::ingest_base_entidades(&mut conn, &item.path)?,
            SourceJob::BaseContratos(year) => {
                base::ingest_base_contratos_zip(&mut conn, &item.path, year)?
            }
            SourceJob::BaseModificacoes(year) => {
                base::ingest_base_modificacoes_json(&mut conn, &item.path, year)?
            }
            SourceJob::BaseAnuncios(year) => {
                base::ingest_base_anuncios_json(&mut conn, &item.path, year)?
            }
            SourceJob::IgfSubvencoes(year) => {
                igf::ingest_igf_ods(&mut conn, &item.path, year, "subvencao")?
            }
            SourceJob::IgfDoacoes(year) => {
                igf::ingest_igf_ods(&mut conn, &item.path, year, "doacao")?
            }
            SourceJob::AtBeneficiosFiscais(year) => {
                at_bf::ingest_at_beneficios_xlsx(&mut conn, &item.path, year)?
            }
            SourceJob::EuFts(year) => eu_fts::ingest_eu_fts_csv(&mut conn, &item.path, year)?,
            SourceJob::AtConsignacao(year) => {
                at_consignacao::ingest_at_consignacao_excel(&mut conn, &item.path, year)?
            }
            SourceJob::GleifGoldenCopy {
                ref rr_path,
                ref bic_lei_path,
            } => gleif::ingest_gleif_golden_copy(
                &mut conn,
                &item.path,
                rr_path.as_deref(),
                bic_lei_path.as_deref(),
            )?,
            SourceJob::BpstatDomain169 { ref rubricas_path } => {
                bpstat::ingest_bpstat_domain169(&mut conn, &item.path, rubricas_path.as_deref())?
            }
            SourceJob::IneFinancasMunicipais { ref series_paths } => {
                let refs: Vec<(&str, &Path)> = series_paths
                    .iter()
                    .map(|(v, p)| (v.as_str(), p.as_path()))
                    .collect();
                ine_municipais::ingest_ine_financas_municipais(&mut conn, &refs)?
            }
        };

        eprintln!(
            "    linhas={} mantidas={} filtradas_rgpd={} órfãos={}",
            stats.rows_total, stats.rows_kept, stats.rows_filtered_rgpd, stats.orphans
        );
        record_source_sync(&conn, &item.meta, &item.sha256, &stats)?;

        total_kept += stats.rows_kept;
        total_rgpd += stats.rows_filtered_rgpd;
        total_orphans += stats.orphans;
        sources_ingested += 1;
    }

    eprintln!("==> A consolidar entidades canónicas e índice FTS5...");
    let total_entities = finalize_canonical_and_fts(&conn)?;

    eprintln!("==> A criar índices secundários SQLite em lote...");
    create_indexes(&conn)?;
    conn.execute_batch(include_str!("../igf_ranking.sql"))?;

    conn.execute(
        "INSERT OR REPLACE INTO meta (key,value) VALUES ('inputs_sha256', ?1)",
        [input_hash],
    )?;
    let built_at = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES ('built_at', ?1)",
        [&built_at],
    )?;

    eprintln!("==> A compactar base de dados SQLite (VACUUM)...");
    let (file, compact) = create_unique_temp_file(parent, "nifrs-compact")?;
    drop(file);
    compact_database_into(&conn, compact.path())?;
    drop(conn);
    drop(raw);

    let db_size_bytes = fs::metadata(compact.path())?.len();
    crate::bundle::publish_database(compact, &opts.output_db)?;

    Ok(BuildReport {
        output_db: opts.output_db.display().to_string(),
        db_size_bytes,
        total_entities,
        sources_ingested,
        total_rows_kept: total_kept,
        total_rows_filtered_rgpd: total_rgpd,
        total_orphans,
        built_at,
    })
}

/// Remove anos duplicados preservando a ordem original de primeira ocorrência.
fn dedup_years(years: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(years.len());
    for &y in years {
        if !out.contains(&y) {
            out.push(y);
        }
    }
    out
}

/// Caminho do ficheiro sidecar `.meta` que guarda validadores remotos (`ETag` / `Last-Modified`).
fn cache_validator_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".meta");
    PathBuf::from(os)
}

#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct CacheValidator {
    #[serde(default)]
    last_modified: Option<String>,
    #[serde(default)]
    etag: Option<String>,
}

/// Lê o ficheiro sidecar `.meta`, com retrocompatibilidade total para ficheiros legados em texto simples
/// (que guardavam apenas a string `Last-Modified`).
fn read_cache_validator(meta_path: &Path) -> Option<CacheValidator> {
    let raw = fs::read_to_string(meta_path).ok()?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{')
        && let Ok(parsed) = serde_json::from_str::<CacheValidator>(trimmed)
    {
        return Some(parsed);
    }
    Some(CacheValidator {
        last_modified: Some(trimmed.to_string()),
        etag: None,
    })
}

fn write_cache_validator(meta_path: &Path, last_modified: Option<&str>, etag: Option<&str>) {
    let lm = last_modified
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let et = etag
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    if lm.is_none() && et.is_none() {
        let _ = fs::remove_file(meta_path);
        return;
    }
    let val = CacheValidator {
        last_modified: lm,
        etag: et,
    };
    if let Ok(json) = serde_json::to_string(&val) {
        let _ = fs::write(meta_path, json);
    }
}

fn is_cache_valid(
    dest: &Path,
    meta_path: &Path,
    remote_size: Option<u64>,
    remote_lm: Option<&str>,
    remote_etag: Option<&str>,
) -> bool {
    let Ok(fmeta) = fs::metadata(dest) else {
        return false;
    };
    if fmeta.len() == 0 {
        return false;
    }
    if let Some(sz) = remote_size
        && fmeta.len() != sz
    {
        return false;
    }

    let remote_etag = remote_etag.map(str::trim).filter(|s| !s.is_empty());
    let remote_lm = remote_lm.map(str::trim).filter(|s| !s.is_empty());

    if remote_etag.is_none() && remote_lm.is_none() {
        return remote_size.is_some();
    }

    let Some(saved) = read_cache_validator(meta_path) else {
        return false;
    };

    let saved_etag = saved
        .etag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let (Some(re), Some(se)) = (remote_etag, saved_etag) {
        return re == se;
    }
    if let Some(rlm) = remote_lm
        && saved.last_modified.as_deref().map(str::trim) == Some(rlm)
    {
        return true;
    }
    false
}

#[cfg(test)]
mod tests;
