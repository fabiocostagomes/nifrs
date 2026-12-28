pub mod at_bf;
pub mod at_consignacao;
pub mod base;
pub mod bpstat;
pub mod common;
pub mod eu_fts;
pub mod gleif;
pub mod igf;
pub mod ine_municipais;
mod ine_setores;
pub mod municipios_pt;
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

use crate::catalog::{
    BPSTAT_D169_INDICATORS_URL, BPSTAT_D169_RUBRICAS_URL, BPSTAT_DOMAIN_169_META_URL,
    GLEIF_BIC_LEI_URL, GLEIF_LATEST_URL, INE_FINANCAS_MUNICIPAIS_SERIES, ResolvedResource,
    at_bf_url_and_filename, at_consignacao_url_and_filename, build_resolved,
    eu_fts_url_and_filename, fetch_dataset, fetch_gleif_latest, ine_json_indicator_url,
    is_explicit_open_license, pick_resource, slugs,
};
use crate::error::Result;
use crate::http::{
    DadosGovClient, RemoteMetadata, create_unique_temp_file, parent_dir_or_dot, sha256_file,
};
use crate::ingest::common::{IngestStats, record_source_sync};
use crate::schema::{
    compact_database_into, configure_bulk_load_pragmas, create_indexes, finalize_canonical_and_fts,
    init_tables,
};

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

fn resolve_and_download(opts: &BuildOptions) -> Result<Vec<PlannedFile>> {
    let client = DadosGovClient::new()?;
    let ext_client = DadosGovClient::new_external()?;
    let mut out = Vec::new();

    let mut push_res = |job: SourceJob, meta: ResolvedResource| -> Result<()> {
        if opts.only_explicit_licenses && !is_explicit_open_license(&meta.license) {
            eprintln!(
                "==> A ignorar [{}] (licença '{}' excluída por --only-explicit-licenses)",
                meta.fonte_key, meta.license
            );
            return Ok(());
        }
        let dest = opts.cache_dir.join(&meta.local_filename);
        let meta_path = cache_validator_path(&dest);
        let cache_hit = is_cache_valid(
            &dest,
            &meta_path,
            meta.filesize,
            meta.last_modified.as_deref(),
            meta.etag.as_deref(),
        );
        let sha256 = if cache_hit {
            eprintln!(
                "==> Cache válido [{}] -> {}",
                meta.fonte_key,
                dest.display()
            );
            sha256_file(&dest)?
        } else {
            eprintln!(
                "==> A descarregar [{}] -> {}",
                meta.fonte_key,
                dest.display()
            );
            let hash = client.download_file(&meta.resource_url, &dest)?;
            write_cache_validator(
                &meta_path,
                meta.last_modified.as_deref(),
                meta.etag.as_deref(),
            );
            hash
        };
        out.push(PlannedFile {
            job,
            meta,
            path: dest,
            sha256,
        });
        Ok(())
    };

    // 1. Startup Portugal
    let ds = fetch_dataset(&client, slugs::STARTUP)?;
    let r = pick_resource(&ds, Some("json"), None)?;
    push_res(
        SourceJob::Startup,
        build_resolved("startup", "Startup Portugal / ARTE", &ds, r, "startup.json"),
    )?;

    // 2. PT2030
    let ds = fetch_dataset(&client, slugs::PT2030_OPERACOES)?;
    let r = pick_resource(&ds, Some("xlsx"), None)?;
    push_res(
        SourceJob::Pt2030Operacoes,
        build_resolved("pt2030_operacoes", "AD&C", &ds, r, "pt2030_operacoes.xlsx"),
    )?;

    let ds = fetch_dataset(&client, slugs::PT2030_ENTIDADES)?;
    let r = pick_resource(&ds, Some("xlsx"), None)?;
    push_res(
        SourceJob::Pt2030Entidades,
        build_resolved("pt2030_entidades", "AD&C", &ds, r, "pt2030_entidades.xlsx"),
    )?;

    // 3. PT2020 + MAR2020
    let ds = fetch_dataset(&client, slugs::PT2020_ALL)?;
    let r_op = pick_resource(&ds, Some("xlsx"), Some("lista-de-operacoes-pt2020"))?;
    push_res(
        SourceJob::Pt2020Operacoes,
        build_resolved(
            "pt2020_operacoes",
            "AD&C",
            &ds,
            r_op,
            "pt2020_operacoes.xlsx",
        ),
    )?;
    let r_mar = pick_resource(&ds, Some("xlsx"), Some("lista-operacoes-mar2020"))?;
    push_res(
        SourceJob::Mar2020Operacoes,
        build_resolved(
            "mar2020_operacoes",
            "AD&C",
            &ds,
            r_mar,
            "mar2020_operacoes.xlsx",
        ),
    )?;
    let r_ben = pick_resource(&ds, Some("xlsx"), Some("beneficiarios"))?;
    push_res(
        SourceJob::Pt2020Beneficiarios,
        build_resolved(
            "pt2020_beneficiarios",
            "AD&C",
            &ds,
            r_ben,
            "pt2020_beneficiarios.xlsx",
        ),
    )?;
    if let Ok(r_reg) = pick_resource(&ds, Some("xlsx"), Some("regionalizadas-pt2020")) {
        push_res(
            SourceJob::Pt2020Regionalizadas,
            build_resolved(
                "pt2020_regionalizadas",
                "AD&C",
                &ds,
                r_reg,
                "pt2020_regionalizadas.xlsx",
            ),
        )?;
    }
    if let Ok(r_mreg) = pick_resource(&ds, Some("xlsx"), Some("regionalizadas-mar2020")) {
        push_res(
            SourceJob::Mar2020Regionalizadas,
            build_resolved(
                "mar2020_regionalizadas",
                "AD&C",
                &ds,
                r_mreg,
                "mar2020_regionalizadas.xlsx",
            ),
        )?;
    }

    // 4. PRR
    let ds = fetch_dataset(&client, slugs::PRR_PROJETOS)?;
    let r = pick_resource(&ds, Some("xlsx"), None)?;
    push_res(
        SourceJob::PrrProjetos,
        build_resolved(
            "prr_projetos",
            "Recuperar Portugal",
            &ds,
            r,
            "prr_projetos.xlsx",
        ),
    )?;
    let ds = fetch_dataset(&client, slugs::PRR_ENTIDADES)?;
    let r = pick_resource(&ds, Some("xlsx"), None)?;
    push_res(
        SourceJob::PrrEntidades,
        build_resolved(
            "prr_entidades",
            "Recuperar Portugal",
            &ds,
            r,
            "prr_entidades.xlsx",
        ),
    )?;
    let ds = fetch_dataset(&client, slugs::PRR_CONTRATUALIZACAO)?;
    let r = pick_resource(&ds, Some("xlsx"), None)?;
    push_res(
        SourceJob::PrrContratualizacao,
        build_resolved(
            "prr_contratualizacao",
            "Recuperar Portugal",
            &ds,
            r,
            "prr_contratualizacao.xlsx",
        ),
    )?;
    let ds = fetch_dataset(&client, slugs::PRR_CONTRATOS_PUBLICOS)?;
    let r = pick_resource(&ds, Some("xlsx"), None)?;
    push_res(
        SourceJob::PrrContratosPublicos,
        build_resolved(
            "prr_contratos_publicos",
            "Recuperar Portugal",
            &ds,
            r,
            "prr_contratos.xlsx",
        ),
    )?;

    // 5. Portal BASE
    let ds = fetch_dataset(&client, slugs::BASE_ENTIDADES)?;
    let r = pick_resource(&ds, Some("json"), Some("entidades"))?;
    push_res(
        SourceJob::BaseEntidades,
        build_resolved("base_entidades", "IMPIC", &ds, r, "base_entidades.json"),
    )?;

    let ds_base = fetch_dataset(&client, slugs::BASE_CONTRATOS_ID)?;
    for year in dedup_years(&opts.base_years) {
        let pat = format!("contratos{year}");
        if let Ok(r) = pick_resource(&ds_base, Some("zip"), Some(&pat)) {
            push_res(
                SourceJob::BaseContratos(year),
                build_resolved(
                    &format!("base_contratos_{year}"),
                    "IMPIC",
                    &ds_base,
                    r,
                    &format!("base_contratos{year}.zip"),
                ),
            )?;
        }
    }

    // 5b. Portal BASE — Modificações Contratuais (IMPIC)
    let ds_mod = fetch_dataset(&client, slugs::BASE_MODIFICACOES_ID)?;
    for year in dedup_years(&opts.base_years) {
        let pat = format!("modcontrats{year}");
        if let Ok(r) = pick_resource(&ds_mod, Some("json"), Some(&pat)) {
            push_res(
                SourceJob::BaseModificacoes(year),
                build_resolved(
                    &format!("base_modificacoes_{year}"),
                    "IMPIC",
                    &ds_mod,
                    r,
                    &format!("base_modificacoes{year}.json"),
                ),
            )?;
        }
    }

    // 5c. Portal BASE — Anúncios (IMPIC)
    let ds_an = fetch_dataset(&client, slugs::BASE_ANUNCIOS_ID)?;
    for year in dedup_years(&opts.base_years) {
        let pat = format!("anuncios{year}");
        if let Ok(r) = pick_resource(&ds_an, Some("json"), Some(&pat)) {
            push_res(
                SourceJob::BaseAnuncios(year),
                build_resolved(
                    &format!("base_anuncios_{year}"),
                    "IMPIC",
                    &ds_an,
                    r,
                    &format!("base_anuncios{year}.json"),
                ),
            )?;
        }
    }

    // 6. Subvenções & Doações IGF
    for year in dedup_years(&opts.igf_years) {
        let slug = slugs::igf_subvencoes(year);
        match fetch_dataset(&client, &slug) {
            Err(crate::error::NifrsError::ResourceNotFound(_)) => continue,
            Err(e) => eprintln!("==> Aviso [IGF {year}] {e}"),
            Ok(ds) => {
                if let Ok(r) = pick_resource(&ds, Some("ods"), Some("subv")) {
                    push_res(
                        SourceJob::IgfSubvencoes(year),
                        build_resolved(
                            &format!("igf_subvencoes_{year}"),
                            "IGF - Autoridade de Auditoria",
                            &ds,
                            r,
                            &format!("subv_{year}.ods"),
                        ),
                    )?;
                }
                if let Ok(r) = pick_resource(&ds, Some("ods"), Some("doacoes")) {
                    push_res(
                        SourceJob::IgfDoacoes(year),
                        build_resolved(
                            &format!("igf_doacoes_{year}"),
                            "IGF - Autoridade de Auditoria",
                            &ds,
                            r,
                            &format!("doacoes_{year}.ods"),
                        ),
                    )?;
                }
            }
        }
    }

    // 7. Benefícios Fiscais — Autoridade Tributária e Aduaneira (Art.º 15.º-A do EBF)
    for year in dedup_years(&opts.bf_years) {
        let Some((url, local_filename)) = at_bf_url_and_filename(year) else {
            eprintln!("==> Aviso: ano {year} não suportado para Benefícios Fiscais da AT.");
            continue;
        };
        let remote_title = url
            .rsplit('/')
            .next()
            .unwrap_or(&local_filename)
            .to_string();
        if let Some(planned) = resolve_secondary_url(
            &ext_client,
            opts,
            SourceJob::AtBeneficiosFiscais(year),
            ResolvedResource {
                fonte_key: format!("at_beneficios_fiscais_{year}"),
                entidade_oficial: "Autoridade Tributária e Aduaneira (AT)".to_string(),
                dataset_slug: slugs::at_beneficios_fiscais_slug(year),
                resource_title: remote_title,
                resource_url: url,
                license: "cc-by".to_string(),
                last_modified: None,
                etag: None,
                filesize: None,
                local_filename,
            },
        )? {
            out.push(planned);
        }
    }

    // 8. EU Financial Transparency System (FTS — Comissão Europeia)
    for year in dedup_years(&opts.eu_fts_years) {
        let Some((url, local_filename)) = eu_fts_url_and_filename(year) else {
            eprintln!("==> Aviso: ano {year} não suportado para EU FTS.");
            continue;
        };
        let remote_title = url
            .rsplit('/')
            .next()
            .unwrap_or(&local_filename)
            .to_string();
        if let Some(planned) = resolve_secondary_url(
            &ext_client,
            opts,
            SourceJob::EuFts(year),
            ResolvedResource {
                fonte_key: format!("eu_fts_{year}"),
                entidade_oficial: "Comissão Europeia (EU FTS)".to_string(),
                dataset_slug: format!("eu-fts-{year}"),
                resource_title: remote_title,
                resource_url: url,
                license: "cc-by-4.0".to_string(),
                last_modified: None,
                etag: None,
                filesize: None,
                local_filename,
            },
        )? {
            out.push(planned);
        }
    }

    // 9. AT — Entidades Autorizadas à Consignação de IRS/IVA
    for year in dedup_years(&opts.consignacao_years) {
        let Some((url, local_filename)) = at_consignacao_url_and_filename(year) else {
            eprintln!("==> Aviso: ano {year} não suportado para AT Consignação IRS/IVA.");
            continue;
        };
        let remote_title = url
            .rsplit('/')
            .next()
            .unwrap_or(&local_filename)
            .to_string();
        if let Some(planned) = resolve_secondary_url(
            &ext_client,
            opts,
            SourceJob::AtConsignacao(year),
            ResolvedResource {
                fonte_key: format!("at_consignacao_{year}"),
                entidade_oficial: "Autoridade Tributária e Aduaneira (AT)".to_string(),
                dataset_slug: format!("at-consignacao-irs-{year}"),
                resource_title: remote_title,
                resource_url: url,
                license: "other-pd".to_string(),
                last_modified: None,
                etag: None,
                filesize: None,
                local_filename,
            },
        )? {
            out.push(planned);
        }
    }

    // 10. GLEIF — Global Legal Entity Identifier (Golden Copy Level 1 + Level 2 + BIC-LEI)
    if opts.include_gleif
        && (!opts.only_explicit_licenses || is_explicit_open_license("cc0-1.0"))
        && let Some(planned) = resolve_gleif_golden_copy(&ext_client, opts)?
    {
        out.push(planned);
    }

    // 11. Banco de Portugal — BPstat Central de Balanços (Domain 169)
    if opts.include_bpstat
        && (!opts.only_explicit_licenses || is_explicit_open_license("other-at"))
        && let Some(planned) = resolve_bpstat_domain169(&ext_client, opts)?
    {
        out.push(planned);
    }

    // 12. INE — Finanças Municipais (NUTS 2024, 308 municípios, cc-by)
    // Nota: www.ine.pt exige TLS 1.2 explícito (client = DadosGovClient::new())
    if opts.include_ine_municipais
        && (!opts.only_explicit_licenses || is_explicit_open_license("cc-by"))
        && let Some(planned) = resolve_ine_financas_municipais(&client, opts)?
    {
        out.push(planned);
    }

    referencias::plan(opts, &mut out)?;
    ine_setores::plan(opts, &mut out)?;
    Ok(out)
}

/// Descarrega (ou reutiliza cache local de forma resiliente) os 2 datasets do Domain 169 da BPstat.
fn resolve_bpstat_domain169(
    client: &DadosGovClient,
    opts: &BuildOptions,
) -> Result<Option<PlannedFile>> {
    let ind_dest = opts.cache_dir.join("bpstat_d169_indicators.json");
    let rub_dest = opts.cache_dir.join("bpstat_d169_rubricas.json");
    let ind_meta = cache_validator_path(&ind_dest);
    let rub_meta = cache_validator_path(&rub_dest);

    let remote_updated = bpstat::fetch_bpstat_domain_updated_at(client, BPSTAT_DOMAIN_169_META_URL);
    let has_ind_cache = fs::metadata(&ind_dest).ok().is_some_and(|m| m.len() > 0);
    let has_rub_cache = fs::metadata(&rub_dest).ok().is_some_and(|m| m.len() > 0);

    let ind_hit = remote_updated
        .as_deref()
        .is_some_and(|lm| is_cache_valid(&ind_dest, &ind_meta, None, Some(lm), None));
    let rub_hit = remote_updated
        .as_deref()
        .is_some_and(|lm| is_cache_valid(&rub_dest, &rub_meta, None, Some(lm), None));

    let (ind_sha, final_lm) = if ind_hit {
        eprintln!(
            "==> Cache válido [bpstat_d169_indicators] -> {}",
            ind_dest.display()
        );
        (sha256_file(&ind_dest)?, remote_updated.clone())
    } else {
        eprintln!(
            "==> A descarregar [bpstat_d169_indicators] -> {}",
            ind_dest.display()
        );
        match bpstat::download_bpstat_dataset_pages(client, BPSTAT_D169_INDICATORS_URL, &ind_dest) {
            Ok(sha) => {
                write_cache_validator(&ind_meta, remote_updated.as_deref(), None);
                (sha, remote_updated.clone())
            }
            Err(err) if has_ind_cache => {
                eprintln!(
                    "==> Aviso: falha ao contactar BPstat ({err}) — a reutilizar cache local {}.",
                    ind_dest.display()
                );
                let saved = read_cache_validator(&ind_meta);
                (sha256_file(&ind_dest)?, saved.and_then(|s| s.last_modified))
            }
            Err(err) => {
                eprintln!(
                    "==> Aviso: falha ao contactar BPstat ({err}) e sem cache local — a ignorar."
                );
                return Ok(None);
            }
        }
    };

    let rubricas_path = if rub_hit {
        eprintln!(
            "==> Cache válido [bpstat_d169_rubricas] -> {}",
            rub_dest.display()
        );
        Some(rub_dest)
    } else {
        eprintln!(
            "==> A descarregar [bpstat_d169_rubricas] -> {}",
            rub_dest.display()
        );
        match bpstat::download_bpstat_dataset_pages(client, BPSTAT_D169_RUBRICAS_URL, &rub_dest) {
            Ok(_) => {
                write_cache_validator(&rub_meta, remote_updated.as_deref(), None);
                Some(rub_dest)
            }
            Err(err) if has_rub_cache => {
                eprintln!(
                    "==> Aviso: falha ao descarregar rubricas BPstat ({err}) — a reutilizar cache local."
                );
                Some(rub_dest)
            }
            Err(err) => {
                eprintln!(
                    "==> Aviso: falha ao descarregar rubricas BPstat ({err}) — a continuar apenas com indicadores."
                );
                None
            }
        }
    };

    Ok(Some(PlannedFile {
        job: SourceJob::BpstatDomain169 { rubricas_path },
        meta: ResolvedResource {
            fonte_key: "bpstat_central_balancos".to_string(),
            entidade_oficial: "Banco de Portugal (BPstat — Central de Balanços)".to_string(),
            dataset_slug: "bpstat-domain-169-empresas".to_string(),
            resource_title: "bpstat_d169_indicators.json".to_string(),
            resource_url: BPSTAT_D169_INDICATORS_URL.to_string(),
            license: "other-at".to_string(),
            last_modified: final_lm,
            etag: None,
            filesize: fs::metadata(&ind_dest).ok().map(|m| m.len()),
            local_filename: "bpstat_d169_indicators.json".to_string(),
        },
        path: ind_dest,
        sha256: ind_sha,
    }))
}

/// Descarrega (ou reutiliza cache local) os 7 indicadores NUTS 2024 de Finanças Municipais do INE.
fn resolve_ine_financas_municipais(
    client: &DadosGovClient,
    opts: &BuildOptions,
) -> Result<Option<PlannedFile>> {
    let mut series_paths: Vec<(String, PathBuf)> = Vec::new();
    let mut primary_path: Option<PathBuf> = None;
    let mut primary_sha: Option<String> = None;
    let mut primary_series: Option<(&'static str, &'static str, &'static str)> = None;
    let mut latest_lm: Option<String> = None;

    for (idx, &(varcd, slug, local_filename)) in INE_FINANCAS_MUNICIPAIS_SERIES.iter().enumerate() {
        let dest = opts.cache_dir.join(local_filename);
        let meta_path = cache_validator_path(&dest);
        let has_cache = fs::metadata(&dest).ok().is_some_and(|m| m.len() > 0);
        let remote_lm = fetch_dataset(client, slug)
            .ok()
            .and_then(|ds| ds.last_modified);

        let cache_hit = remote_lm
            .as_deref()
            .is_some_and(|lm| is_cache_valid(&dest, &meta_path, None, Some(lm), None));

        let url = ine_json_indicator_url(varcd);
        let used = if cache_hit {
            eprintln!("==> Cache válido [ine_{varcd}] -> {}", dest.display());
            if latest_lm.is_none() {
                latest_lm = remote_lm.clone();
            }
            true
        } else {
            if idx > 0 {
                // Pausa curta para respeitar o rate-limit do servidor www.ine.pt (HTTP 429)
                std::thread::sleep(std::time::Duration::from_millis(450));
            }
            eprintln!("==> A descarregar [ine_{varcd}] -> {}", dest.display());
            match client.download_file(&url, &dest) {
                Ok(_) => {
                    write_cache_validator(&meta_path, remote_lm.as_deref(), None);
                    if latest_lm.is_none() {
                        latest_lm = remote_lm.clone();
                    }
                    true
                }
                Err(err) if has_cache => {
                    eprintln!(
                        "==> Aviso: falha ao descarregar INE {varcd} ({err}) — a reutilizar cache local {}.",
                        dest.display()
                    );
                    if latest_lm.is_none() {
                        latest_lm = read_cache_validator(&meta_path).and_then(|s| s.last_modified);
                    }
                    true
                }
                Err(err) => {
                    eprintln!(
                        "==> Aviso: falha ao descarregar INE {varcd} ({err}) e sem cache local — a ignorar série."
                    );
                    false
                }
            }
        };

        if used {
            if primary_path.is_none() {
                primary_series = Some((varcd, slug, local_filename));
                primary_sha = Some(sha256_file(&dest)?);
                primary_path = Some(dest.clone());
            }
            series_paths.push((varcd.to_string(), dest));
        }
    }

    let (Some(path), Some(sha256), Some((p_varcd, p_slug, p_local))) =
        (primary_path, primary_sha, primary_series)
    else {
        return Ok(None);
    };

    Ok(Some(PlannedFile {
        job: SourceJob::IneFinancasMunicipais { series_paths },
        meta: ResolvedResource {
            fonte_key: "ine_financas_municipais".to_string(),
            entidade_oficial: "INE / DGAL (Finanças Municipais NUTS 2024)".to_string(),
            dataset_slug: p_slug.to_string(),
            resource_title: p_local.to_string(),
            resource_url: ine_json_indicator_url(p_varcd),
            license: "cc-by".to_string(),
            last_modified: latest_lm,
            etag: None,
            filesize: fs::metadata(&path).ok().map(|m| m.len()),
            local_filename: p_local.to_string(),
        },
        path,
        sha256,
    }))
}

/// Descarrega (ou reutiliza cache local de forma resiliente) os ficheiros GLEIF Golden Copy
/// (`lei2.csv.zip`, `rr.csv.zip` e `bic-lei.csv.zip`).
fn resolve_gleif_golden_copy(
    client: &DadosGovClient,
    opts: &BuildOptions,
) -> Result<Option<PlannedFile>> {
    let lei2_dest = opts.cache_dir.join("gleif_lei2.csv.zip");
    let rr_dest = opts.cache_dir.join("gleif_rr.csv.zip");
    let bic_dest = opts.cache_dir.join("gleif_bic_lei.csv.zip");

    let has_lei2_cache = fs::metadata(&lei2_dest).ok().is_some_and(|m| m.len() > 0);
    let has_rr_cache = fs::metadata(&rr_dest).ok().is_some_and(|m| m.len() > 0);
    let has_bic_cache = fs::metadata(&bic_dest).ok().is_some_and(|m| m.len() > 0);

    let info = match fetch_gleif_latest(client) {
        Ok(i) => i,
        Err(err) => {
            if has_lei2_cache {
                eprintln!(
                    "==> Aviso: falha ao consultar manifest GLEIF ({err}) — a reutilizar cache local {}.",
                    lei2_dest.display()
                );
                let saved = read_cache_validator(&cache_validator_path(&lei2_dest));
                let sha256 = sha256_file(&lei2_dest)?;
                return Ok(Some(PlannedFile {
                    job: SourceJob::GleifGoldenCopy {
                        rr_path: has_rr_cache.then_some(rr_dest),
                        bic_lei_path: has_bic_cache.then_some(bic_dest),
                    },
                    meta: ResolvedResource {
                        fonte_key: "gleif_lei".to_string(),
                        entidade_oficial: "GLEIF (Global Legal Entity Identifier Foundation)"
                            .to_string(),
                        dataset_slug: "gleif-golden-copy-lei2-rr".to_string(),
                        resource_title: "gleif_lei2.csv.zip".to_string(),
                        resource_url: GLEIF_LATEST_URL.to_string(),
                        license: "cc0-1.0".to_string(),
                        last_modified: saved.as_ref().and_then(|s| s.last_modified.clone()),
                        etag: saved.as_ref().and_then(|s| s.etag.clone()),
                        filesize: fs::metadata(&lei2_dest).ok().map(|m| m.len()),
                        local_filename: "gleif_lei2.csv.zip".to_string(),
                    },
                    path: lei2_dest,
                    sha256,
                }));
            }
            eprintln!(
                "==> Aviso: falha ao consultar manifest GLEIF ({err}) e sem cache local — a ignorar."
            );
            return Ok(None);
        }
    };

    let download_one = |label: &str,
                        url: &str,
                        dest: &Path|
     -> Result<Option<(String, ResolvedResource)>> {
        let meta_path = cache_validator_path(dest);
        let has_cache = fs::metadata(dest).ok().is_some_and(|m| m.len() > 0);
        let remote = match client.head_validators(url) {
            Ok(Some(r)) => Some(r),
            Ok(None) => return Ok(None),
            Err(err) => {
                if has_cache {
                    eprintln!(
                        "==> Aviso: falha HEAD [{label}] ({err}) — a reutilizar cache local {}.",
                        dest.display()
                    );
                    let saved = read_cache_validator(&meta_path);
                    let sha = sha256_file(dest)?;
                    return Ok(Some((
                        sha,
                        ResolvedResource {
                            fonte_key: label.to_string(),
                            entidade_oficial: "GLEIF (Global Legal Entity Identifier Foundation)"
                                .to_string(),
                            dataset_slug: "gleif-golden-copy-lei2-rr".to_string(),
                            resource_title: dest
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(label)
                                .to_string(),
                            resource_url: url.to_string(),
                            license: "cc0-1.0".to_string(),
                            last_modified: saved.as_ref().and_then(|s| s.last_modified.clone()),
                            etag: saved.as_ref().and_then(|s| s.etag.clone()),
                            filesize: fs::metadata(dest).ok().map(|m| m.len()),
                            local_filename: dest
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or(label)
                                .to_string(),
                        },
                    )));
                }
                None
            }
        };
        let remote_size = remote.as_ref().and_then(|r| r.content_length);
        let remote_lm = remote.as_ref().and_then(|r| r.last_modified.as_deref());
        let remote_etag = remote.as_ref().and_then(|r| r.etag.as_deref());
        let cache_hit = is_cache_valid(dest, &meta_path, remote_size, remote_lm, remote_etag);
        let (sha, lm, etag) = if cache_hit {
            eprintln!("==> Cache válido [{label}] -> {}", dest.display());
            (
                sha256_file(dest)?,
                remote_lm.map(str::to_string),
                remote_etag.map(str::to_string),
            )
        } else {
            eprintln!("==> A descarregar [{label}] -> {}", dest.display());
            match client.download_file(url, dest) {
                Ok(h) => {
                    write_cache_validator(&meta_path, remote_lm, remote_etag);
                    (
                        h,
                        remote_lm.map(str::to_string),
                        remote_etag.map(str::to_string),
                    )
                }
                Err(err) if has_cache => {
                    eprintln!(
                        "==> Aviso: download falhou [{label}] ({err}) — a reutilizar cache local {}.",
                        dest.display()
                    );
                    let saved = read_cache_validator(&meta_path);
                    (
                        sha256_file(dest)?,
                        saved.as_ref().and_then(|s| s.last_modified.clone()),
                        saved.as_ref().and_then(|s| s.etag.clone()),
                    )
                }
                Err(err) => {
                    eprintln!(
                        "==> Aviso: download falhou [{label}] ({err}) e sem cache local — a ignorar."
                    );
                    return Ok(None);
                }
            }
        };
        Ok(Some((
            sha,
            ResolvedResource {
                fonte_key: "gleif_lei".to_string(),
                entidade_oficial: "GLEIF (Global Legal Entity Identifier Foundation)".to_string(),
                dataset_slug: "gleif-golden-copy-lei2-rr".to_string(),
                resource_title: url
                    .rsplit('/')
                    .next()
                    .unwrap_or("gleif_lei2.csv.zip")
                    .to_string(),
                resource_url: url.to_string(),
                license: "cc0-1.0".to_string(),
                last_modified: lm.or_else(|| info.publish_date.clone()),
                etag,
                filesize: fs::metadata(dest).ok().map(|m| m.len()),
                local_filename: dest
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("gleif_lei2.csv.zip")
                    .to_string(),
            },
        )))
    };

    let Some((lei2_sha, lei2_meta)) = download_one("gleif_lei2", &info.lei2_csv_url, &lei2_dest)?
    else {
        return Ok(None);
    };

    let rr_path = match info.rr_csv_url.as_deref() {
        Some(rr_url) => download_one("gleif_rr", rr_url, &rr_dest)?
            .map(|_| rr_dest.clone())
            .or_else(|| has_rr_cache.then_some(rr_dest)),
        None => has_rr_cache.then_some(rr_dest),
    };

    let bic_lei_path = download_one("gleif_bic_lei", GLEIF_BIC_LEI_URL, &bic_dest)?
        .map(|_| bic_dest.clone())
        .or_else(|| has_bic_cache.then_some(bic_dest));

    Ok(Some(PlannedFile {
        job: SourceJob::GleifGoldenCopy {
            rr_path,
            bic_lei_path,
        },
        meta: lei2_meta,
        path: lei2_dest,
        sha256: lei2_sha,
    }))
}

/// Resolve uma fonte secundária externa via HTTP `HEAD` (`ETag` / `Last-Modified` / `Content-Length`)
/// com cache `.meta` incremental e fallback resiliente para o ficheiro local já em cache caso o portal
/// externo falhe temporariamente durante a sincronização.
fn resolve_secondary_url(
    client: &DadosGovClient,
    opts: &BuildOptions,
    job: SourceJob,
    mut meta: ResolvedResource,
) -> Result<Option<PlannedFile>> {
    if opts.only_explicit_licenses && !is_explicit_open_license(&meta.license) {
        eprintln!(
            "==> A ignorar [{}] (licença '{}' excluída por --only-explicit-licenses)",
            meta.fonte_key, meta.license
        );
        return Ok(None);
    }

    let dest = opts.cache_dir.join(&meta.local_filename);
    let meta_path = cache_validator_path(&dest);
    let has_non_empty_cache = fs::metadata(&dest).ok().is_some_and(|m| m.len() > 0);

    let restore_cached_meta = |meta: &mut ResolvedResource| {
        let saved = read_cache_validator(&meta_path);
        meta.last_modified = saved.as_ref().and_then(|s| s.last_modified.clone());
        meta.etag = saved.as_ref().and_then(|s| s.etag.clone());
        meta.filesize = fs::metadata(&dest).ok().map(|m| m.len());
    };

    let remote_opt: Option<RemoteMetadata> = match client.head_validators(&meta.resource_url) {
        Ok(Some(remote)) => Some(remote),
        Ok(None) => {
            eprintln!(
                "==> Recurso não disponível remotamente (404) [{}] — a ignorar.",
                meta.fonte_key
            );
            return Ok(None);
        }
        Err(err) => {
            if has_non_empty_cache {
                eprintln!(
                    "==> Aviso: falha ao contactar [{}] ({err}) — a reutilizar cache local {}.",
                    meta.fonte_key,
                    dest.display()
                );
                restore_cached_meta(&mut meta);
                let sha256 = sha256_file(&dest)?;
                return Ok(Some(PlannedFile {
                    job,
                    meta,
                    path: dest,
                    sha256,
                }));
            }
            eprintln!(
                "==> Aviso: HEAD falhou para [{}] ({err}) — a tentar descarregar diretamente.",
                meta.fonte_key
            );
            None
        }
    };

    if let Some(remote) = remote_opt {
        meta.filesize = remote.content_length;
        meta.last_modified = remote.last_modified;
        meta.etag = remote.etag;
    }

    let cache_hit = is_cache_valid(
        &dest,
        &meta_path,
        meta.filesize,
        meta.last_modified.as_deref(),
        meta.etag.as_deref(),
    );

    let sha256 = if cache_hit {
        eprintln!(
            "==> Cache válido [{}] -> {}",
            meta.fonte_key,
            dest.display()
        );
        sha256_file(&dest)?
    } else {
        eprintln!(
            "==> A descarregar [{}] -> {}",
            meta.fonte_key,
            dest.display()
        );
        match client.download_file(&meta.resource_url, &dest) {
            Ok(hash) => {
                write_cache_validator(
                    &meta_path,
                    meta.last_modified.as_deref(),
                    meta.etag.as_deref(),
                );
                hash
            }
            Err(err) if has_non_empty_cache => {
                eprintln!(
                    "==> Aviso: download falhou para [{}] ({err}) — a reutilizar cache local {}.",
                    meta.fonte_key,
                    dest.display()
                );
                restore_cached_meta(&mut meta);
                sha256_file(&dest)?
            }
            Err(err) => {
                eprintln!(
                    "==> Aviso: download falhou para fonte secundária [{}] ({err}) e sem cache local — a ignorar.",
                    meta.fonte_key
                );
                return Ok(None);
            }
        }
    };

    Ok(Some(PlannedFile {
        job,
        meta,
        path: dest,
        sha256,
    }))
}

/// Resolve ficheiros já existentes em `cache_dir` (modo offline / reprodutível sem rede).
fn resolve_from_local_cache(opts: &BuildOptions) -> Result<Vec<PlannedFile>> {
    let mut out = Vec::new();
    let dir = &opts.cache_dir;

    let mut try_add = |job: SourceJob,
                       fonte_key: &str,
                       org: &str,
                       slug: &str,
                       license: &str,
                       filename: &str|
     -> Result<()> {
        let path = dir.join(filename);
        if !path.is_file() {
            return Ok(());
        }
        if opts.only_explicit_licenses && !is_explicit_open_license(license) {
            return Ok(());
        }
        let sha256 = sha256_file(&path)?;
        out.push(PlannedFile {
            job,
            meta: ResolvedResource {
                fonte_key: fonte_key.to_string(),
                entidade_oficial: org.to_string(),
                dataset_slug: slug.to_string(),
                resource_title: filename.to_string(),
                resource_url: format!("https://dados.gov.pt/pt/datasets/{slug}/"),
                license: license.to_string(),
                last_modified: None,
                etag: None,
                filesize: None,
                local_filename: filename.to_string(),
            },
            path,
            sha256,
        });
        Ok(())
    };

    try_add(
        SourceJob::Startup,
        "startup",
        "Startup Portugal / ARTE",
        slugs::STARTUP,
        "notspecified",
        "startup.json",
    )?;
    try_add(
        SourceJob::Pt2030Operacoes,
        "pt2030_operacoes",
        "AD&C",
        slugs::PT2030_OPERACOES,
        "notspecified",
        "pt2030_operacoes.xlsx",
    )?;
    try_add(
        SourceJob::Pt2030Entidades,
        "pt2030_entidades",
        "AD&C",
        slugs::PT2030_ENTIDADES,
        "notspecified",
        "pt2030_entidades.xlsx",
    )?;
    try_add(
        SourceJob::Pt2020Operacoes,
        "pt2020_operacoes",
        "AD&C",
        slugs::PT2020_ALL,
        "cc-by",
        "pt2020_operacoes.xlsx",
    )?;
    try_add(
        SourceJob::Mar2020Operacoes,
        "mar2020_operacoes",
        "AD&C",
        slugs::PT2020_ALL,
        "cc-by",
        "mar2020_operacoes.xlsx",
    )?;
    try_add(
        SourceJob::Pt2020Beneficiarios,
        "pt2020_beneficiarios",
        "AD&C",
        slugs::PT2020_ALL,
        "cc-by",
        "pt2020_beneficiarios.xlsx",
    )?;
    try_add(
        SourceJob::Pt2020Regionalizadas,
        "pt2020_regionalizadas",
        "AD&C",
        slugs::PT2020_ALL,
        "cc-by",
        "pt2020_regionalizadas.xlsx",
    )?;
    try_add(
        SourceJob::Mar2020Regionalizadas,
        "mar2020_regionalizadas",
        "AD&C",
        slugs::PT2020_ALL,
        "cc-by",
        "mar2020_regionalizadas.xlsx",
    )?;
    try_add(
        SourceJob::PrrProjetos,
        "prr_projetos",
        "Recuperar Portugal",
        slugs::PRR_PROJETOS,
        "notspecified",
        "prr_projetos.xlsx",
    )?;
    try_add(
        SourceJob::PrrEntidades,
        "prr_entidades",
        "Recuperar Portugal",
        slugs::PRR_ENTIDADES,
        "notspecified",
        "prr_entidades.xlsx",
    )?;
    try_add(
        SourceJob::PrrContratualizacao,
        "prr_contratualizacao",
        "Recuperar Portugal",
        slugs::PRR_CONTRATUALIZACAO,
        "notspecified",
        "prr_contratualizacao.xlsx",
    )?;
    try_add(
        SourceJob::PrrContratosPublicos,
        "prr_contratos_publicos",
        "Recuperar Portugal",
        slugs::PRR_CONTRATOS_PUBLICOS,
        "notspecified",
        "prr_contratos.xlsx",
    )?;
    try_add(
        SourceJob::BaseEntidades,
        "base_entidades",
        "IMPIC",
        slugs::BASE_ENTIDADES,
        "other-pd",
        "base_entidades.json",
    )?;

    for year in dedup_years(&opts.base_years) {
        try_add(
            SourceJob::BaseContratos(year),
            &format!("base_contratos_{year}"),
            "IMPIC",
            slugs::BASE_CONTRATOS,
            "other-pd",
            &format!("base_contratos{year}.zip"),
        )?;
    }
    for year in dedup_years(&opts.base_years) {
        try_add(
            SourceJob::BaseModificacoes(year),
            &format!("base_modificacoes_{year}"),
            "IMPIC",
            slugs::BASE_MODIFICACOES,
            "other-pd",
            &format!("base_modificacoes{year}.json"),
        )?;
    }
    for year in dedup_years(&opts.base_years) {
        try_add(
            SourceJob::BaseAnuncios(year),
            &format!("base_anuncios_{year}"),
            "IMPIC",
            slugs::BASE_ANUNCIOS,
            "other-pd",
            &format!("base_anuncios{year}.json"),
        )?;
    }
    for year in dedup_years(&opts.igf_years) {
        let lic = if year == 2021 || year == 2022 {
            "other-at"
        } else {
            "other-pd"
        };
        let slug = slugs::igf_subvencoes(year);
        try_add(
            SourceJob::IgfSubvencoes(year),
            &format!("igf_subvencoes_{year}"),
            "IGF - Autoridade de Auditoria",
            &slug,
            lic,
            &format!("subv_{year}.ods"),
        )?;
        try_add(
            SourceJob::IgfDoacoes(year),
            &format!("igf_doacoes_{year}"),
            "IGF - Autoridade de Auditoria",
            &slug,
            lic,
            &format!("doacoes_{year}.ods"),
        )?;
    }

    for year in dedup_years(&opts.bf_years) {
        let Some((url, local_filename)) = at_bf_url_and_filename(year) else {
            continue;
        };
        let remote_name = url
            .rsplit('/')
            .next()
            .unwrap_or(&local_filename)
            .to_string();
        let chosen_filename = if dir.join(&local_filename).is_file() {
            local_filename
        } else if dir.join(&remote_name).is_file() {
            remote_name.clone()
        } else {
            continue;
        };
        if opts.only_explicit_licenses && !is_explicit_open_license("cc-by") {
            continue;
        }
        let path = dir.join(&chosen_filename);
        let sha256 = sha256_file(&path)?;
        out.push(PlannedFile {
            job: SourceJob::AtBeneficiosFiscais(year),
            meta: ResolvedResource {
                fonte_key: format!("at_beneficios_fiscais_{year}"),
                entidade_oficial: "Autoridade Tributária e Aduaneira (AT)".to_string(),
                dataset_slug: slugs::at_beneficios_fiscais_slug(year),
                resource_title: remote_name,
                resource_url: url,
                license: "cc-by".to_string(),
                last_modified: None,
                etag: None,
                filesize: None,
                local_filename: chosen_filename,
            },
            path,
            sha256,
        });
    }

    for year in dedup_years(&opts.eu_fts_years) {
        let Some((url, local_filename)) = eu_fts_url_and_filename(year) else {
            continue;
        };
        let remote_name = url
            .rsplit('/')
            .next()
            .unwrap_or(&local_filename)
            .to_string();
        let chosen_filename = if dir.join(&local_filename).is_file() {
            local_filename
        } else if dir.join(&remote_name).is_file() {
            remote_name.clone()
        } else {
            continue;
        };
        if opts.only_explicit_licenses && !is_explicit_open_license("cc-by-4.0") {
            continue;
        }
        let path = dir.join(&chosen_filename);
        let sha256 = sha256_file(&path)?;
        out.push(PlannedFile {
            job: SourceJob::EuFts(year),
            meta: ResolvedResource {
                fonte_key: format!("eu_fts_{year}"),
                entidade_oficial: "Comissão Europeia (EU FTS)".to_string(),
                dataset_slug: format!("eu-fts-{year}"),
                resource_title: remote_name,
                resource_url: url,
                license: "cc-by-4.0".to_string(),
                last_modified: None,
                etag: None,
                filesize: None,
                local_filename: chosen_filename,
            },
            path,
            sha256,
        });
    }

    for year in dedup_years(&opts.consignacao_years) {
        let Some((url, local_filename)) = at_consignacao_url_and_filename(year) else {
            continue;
        };
        let remote_name = url
            .rsplit('/')
            .next()
            .unwrap_or(&local_filename)
            .to_string();
        let chosen_filename = if dir.join(&local_filename).is_file() {
            local_filename
        } else if dir.join(&remote_name).is_file() {
            remote_name.clone()
        } else {
            continue;
        };
        if opts.only_explicit_licenses && !is_explicit_open_license("other-pd") {
            continue;
        }
        let path = dir.join(&chosen_filename);
        let sha256 = sha256_file(&path)?;
        out.push(PlannedFile {
            job: SourceJob::AtConsignacao(year),
            meta: ResolvedResource {
                fonte_key: format!("at_consignacao_{year}"),
                entidade_oficial: "Autoridade Tributária e Aduaneira (AT)".to_string(),
                dataset_slug: format!("at-consignacao-irs-{year}"),
                resource_title: remote_name,
                resource_url: url,
                license: "other-pd".to_string(),
                last_modified: None,
                etag: None,
                filesize: None,
                local_filename: chosen_filename,
            },
            path,
            sha256,
        });
    }

    if opts.include_gleif && (!opts.only_explicit_licenses || is_explicit_open_license("cc0-1.0")) {
        let lei2_path = dir.join("gleif_lei2.csv.zip");
        if lei2_path.is_file() {
            let rr_path = dir.join("gleif_rr.csv.zip");
            let bic_path = dir.join("gleif_bic_lei.csv.zip");
            let sha256 = sha256_file(&lei2_path)?;
            out.push(PlannedFile {
                job: SourceJob::GleifGoldenCopy {
                    rr_path: rr_path.is_file().then_some(rr_path),
                    bic_lei_path: bic_path.is_file().then_some(bic_path),
                },
                meta: ResolvedResource {
                    fonte_key: "gleif_lei".to_string(),
                    entidade_oficial: "GLEIF (Global Legal Entity Identifier Foundation)"
                        .to_string(),
                    dataset_slug: "gleif-golden-copy-lei2-rr".to_string(),
                    resource_title: "gleif_lei2.csv.zip".to_string(),
                    resource_url: GLEIF_LATEST_URL.to_string(),
                    license: "cc0-1.0".to_string(),
                    last_modified: None,
                    etag: None,
                    filesize: None,
                    local_filename: "gleif_lei2.csv.zip".to_string(),
                },
                path: lei2_path,
                sha256,
            });
        }
    }

    if opts.include_bpstat && (!opts.only_explicit_licenses || is_explicit_open_license("other-at"))
    {
        let ind_path = dir.join("bpstat_d169_indicators.json");
        if ind_path.is_file() {
            let rub_path = dir.join("bpstat_d169_rubricas.json");
            let sha256 = sha256_file(&ind_path)?;
            out.push(PlannedFile {
                job: SourceJob::BpstatDomain169 {
                    rubricas_path: rub_path.is_file().then_some(rub_path),
                },
                meta: ResolvedResource {
                    fonte_key: "bpstat_central_balancos".to_string(),
                    entidade_oficial: "Banco de Portugal (BPstat — Central de Balanços)"
                        .to_string(),
                    dataset_slug: "bpstat-domain-169-empresas".to_string(),
                    resource_title: "bpstat_d169_indicators.json".to_string(),
                    resource_url: BPSTAT_D169_INDICATORS_URL.to_string(),
                    license: "other-at".to_string(),
                    last_modified: None,
                    etag: None,
                    filesize: None,
                    local_filename: "bpstat_d169_indicators.json".to_string(),
                },
                path: ind_path,
                sha256,
            });
        }
    }

    if opts.include_ine_municipais
        && (!opts.only_explicit_licenses || is_explicit_open_license("cc-by"))
    {
        let mut series_paths = Vec::new();
        let mut primary_series: Option<(&'static str, &'static str, &'static str, PathBuf)> = None;
        for &(varcd, slug, local_filename) in INE_FINANCAS_MUNICIPAIS_SERIES {
            let p = dir.join(local_filename);
            if p.is_file() {
                if primary_series.is_none() {
                    primary_series = Some((varcd, slug, local_filename, p.clone()));
                }
                series_paths.push((varcd.to_string(), p));
            }
        }
        if let Some((p_varcd, p_slug, p_local, first_path)) = primary_series {
            let sha256 = sha256_file(&first_path)?;
            out.push(PlannedFile {
                job: SourceJob::IneFinancasMunicipais { series_paths },
                meta: ResolvedResource {
                    fonte_key: "ine_financas_municipais".to_string(),
                    entidade_oficial: "INE / DGAL (Finanças Municipais NUTS 2024)".to_string(),
                    dataset_slug: p_slug.to_string(),
                    resource_title: p_local.to_string(),
                    resource_url: ine_json_indicator_url(p_varcd),
                    license: "cc-by".to_string(),
                    last_modified: None,
                    etag: None,
                    filesize: None,
                    local_filename: p_local.to_string(),
                },
                path: first_path,
                sha256,
            });
        }
    }

    referencias::plan(opts, &mut out)?;
    ine_setores::plan(opts, &mut out)?;
    if out.is_empty() {
        return Err(crate::error::NifrsError::Other(format!(
            "Nenhum ficheiro de fonte encontrado em {}. Usa `--from-source` para descarregar do dados.gov.pt.",
            Path::new(dir).display()
        )));
    }
    Ok(out)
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
mod tests {
    use super::*;

    #[test]
    fn new_year_only_changes_the_snapshot_when_a_resource_arrives() {
        let dir = std::env::temp_dir().join(format!("nifrs-turn-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let families = [
            "base_contratos2026.zip",
            "base_modificacoes2026.json",
            "base_anuncios2026.json",
            "subv_2026.ods",
            "doacoes_2026.ods",
            "at_bf_2026.xlsx",
            "eu_fts_2026.csv",
            "at_consignacao_2026.xlsx",
        ];
        for name in families
            .into_iter()
            .chain(["base_contratos2012.zip", "base_contratos2028.zip"])
        {
            fs::write(dir.join(name), b"2026").unwrap();
        }
        for full in [false, true] {
            let plan = |year| {
                let mut opts = BuildOptions::through_year(full, year);
                opts.cache_dir = dir.clone();
                opts.from_source = false;
                resolve_from_local_cache(&opts).unwrap()
            };
            let previous = plan(2026);
            assert_eq!(previous.len(), families.len() + usize::from(full));
            let hash = inputs_sha256(&previous).unwrap();
            assert_eq!(inputs_sha256(&plan(2027)).unwrap(), hash);
            for name in families {
                let path = dir.join(name.replace("2026", "2027"));
                fs::write(&path, b"2027").unwrap();
                let current = plan(2027);
                assert_eq!(current.len(), previous.len() + 1);
                assert!(
                    previous
                        .iter()
                        .all(|p| current.iter().any(|c| c.meta.fonte_key == p.meta.fonte_key))
                );
                assert_ne!(inputs_sha256(&current).unwrap(), hash);
                assert_eq!(inputs_sha256(&plan(2026)).unwrap(), hash);
                fs::remove_file(path).unwrap();
            }
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn rollover_keeps_published_years_and_only_imports_available_files() {
        let dir = std::env::temp_dir().join(format!("nifrs-years-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut opts = BuildOptions::through_year(false, 2027);
        opts.from_source = false;
        opts.cache_dir = dir.clone();
        assert_eq!(opts.base_years, [2024, 2025, 2026, 2027]);
        let full = BuildOptions::through_year(true, 2027);
        assert_eq!(full.base_years, (2012..=2027).collect::<Vec<_>>());
        assert_eq!(full.eu_fts_years[0], 2007);
        assert_eq!(full.bf_years[0], 2015);
        for file in [
            "base_contratos2012.zip",
            "base_contratos2026.zip",
            "base_contratos2027.zip",
            "base_contratos2028.zip",
            "subv_2027.ods",
            "at_bf_2027.xlsx",
            "eu_fts_2027.csv",
            "at_consignacao_2027.xlsx",
        ] {
            fs::write(dir.join(file), b"test").unwrap();
        }
        let files = resolve_from_local_cache(&opts).unwrap();
        assert_eq!(files.len(), 6);
        assert_eq!(files[0].meta.fonte_key, "base_contratos_2026");
        assert_eq!(files[1].meta.fonte_key, "base_contratos_2027");
        opts.base_years = vec![2012];
        let files = resolve_from_local_cache(&opts).unwrap();
        assert_eq!(files[0].meta.fonte_key, "base_contratos_2012");
        assert_eq!(files.len(), 5);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn failed_build_preserves_previous_database_and_unrelated_files() {
        let root = std::env::temp_dir().join(format!("nifrs-recovery-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let opts = BuildOptions {
            cache_dir: root.clone(),
            output_db: root.join("db.sqlite"),
            from_source: false,
            ..Default::default()
        };
        let legacy = root.join("db.sqlite.build.tmp");
        fs::write(&legacy, "outra construção").unwrap();
        fs::write(
            root.join("startup.json"),
            br#"[{"titularNipc":"516010085","titularFirma":"A"}]"#,
        )
        .unwrap();
        build_database(&opts).unwrap();
        let previous = sha256_file(&opts.output_db).unwrap();

        // O erro acontece após a importação da primeira fonte.
        let broken = root.join("prr_entidades.xlsx");
        fs::write(&broken, b"zip truncado").unwrap();
        assert!(build_database(&opts).is_err());
        assert_eq!(sha256_file(&opts.output_db).unwrap(), previous);
        fs::remove_file(broken).unwrap();

        // A promoção também pode falhar após a compactação.
        let bad_dest = root.join("dir");
        fs::create_dir(&bad_dest).unwrap();
        assert!(
            build_database(&BuildOptions {
                output_db: bad_dest.clone(),
                ..opts.clone()
            })
            .is_err()
        );
        assert!(bad_dest.is_dir());
        for entry in fs::read_dir(&root).unwrap() {
            let path = entry.unwrap().path();
            assert!(path == legacy || path.extension().is_none_or(|ext| ext != "tmp"));
        }
        assert_eq!(fs::read_to_string(&legacy).unwrap(), "outra construção");
        build_database(&opts).unwrap();
        crate::query::Database::open_readonly(&opts.output_db)
            .unwrap()
            .diagnose(true)
            .unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn unchanged_manifest_skips_database_and_detects_revisions() {
        let root = std::env::temp_dir().join(format!("nifrs-inputs-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let opts = BuildOptions {
            cache_dir: root.clone(),
            output_db: root.join("db.sqlite"),
            from_source: false,
            ..Default::default()
        };
        let path = root.join("startup.json");
        fs::write(
            &path,
            br#"[{"titularNipc":"516010085","titularFirma":"A"}]"#,
        )
        .unwrap();
        build_database(&opts).unwrap();
        let (_, _, mut manifest) =
            crate::bundle::create_bundle(&opts.output_db, &root.join("bundle")).unwrap();
        assert!(manifest.inputs_sha256.is_some());
        // No destino do publicador ainda não há nenhum SQLite.
        fs::remove_file(&opts.output_db).unwrap();
        assert!(build_if_changed(&opts, &manifest).unwrap().is_none());
        assert!(!opts.output_db.exists());
        manifest.schema_version -= 1;
        assert!(build_if_changed(&opts, &manifest).unwrap().is_some());
        manifest.schema_version += 1;
        fs::write(
            &path,
            br#"[{"titularNipc":"516010085","titularFirma":"B"}]"#,
        )
        .unwrap();
        assert!(build_if_changed(&opts, &manifest).unwrap().is_some());
        manifest.inputs_sha256 = None;
        assert!(build_if_changed(&opts, &manifest).unwrap().is_some());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fingerprint_includes_auxiliary_inputs_and_license() {
        let dir = std::env::temp_dir().join(format!("nifrs-aux-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let opts = BuildOptions {
            cache_dir: dir.clone(),
            from_source: false,
            ..Default::default()
        };
        for file in [
            "gleif_lei2.csv.zip",
            "gleif_rr.csv.zip",
            "gleif_bic_lei.csv.zip",
            "bpstat_d169_indicators.json",
            "bpstat_d169_rubricas.json",
            "ine_financas_0013908.json",
            "ine_financas_0013909.json",
        ] {
            fs::write(dir.join(file), b"A").unwrap();
        }
        let mut files = resolve_from_local_cache(&opts).unwrap();
        let mut before = inputs_sha256(&files).unwrap();
        for file in [
            "gleif_rr.csv.zip",
            "gleif_bic_lei.csv.zip",
            "bpstat_d169_rubricas.json",
            "ine_financas_0013909.json",
        ] {
            fs::write(dir.join(file), b"B").unwrap();
            let after = inputs_sha256(&files).unwrap();
            assert_ne!(before, after, "{file}");
            before = after;
        }
        files[0].meta.license = "test".into();
        assert_ne!(before, inputs_sha256(&files).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn dedup_years_preserves_order_and_removes_duplicates() {
        assert_eq!(
            dedup_years(&[2025, 2024, 2025, 2023, 2024]),
            vec![2025, 2024, 2023]
        );
    }

    #[test]
    fn cache_validator_supports_etag_last_modified_and_legacy_plaintext() {
        let dir = std::env::temp_dir().join(format!("nifrs_meta_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sample.csv");
        let meta = cache_validator_path(&file);
        fs::write(&file, b"1234567890").unwrap();

        // Legado texto simples (apenas Last-Modified)
        fs::write(&meta, "Fri, 18 Dec 2026 14:08:05 GMT").unwrap();
        assert!(is_cache_valid(
            &file,
            &meta,
            Some(10),
            Some("Fri, 18 Dec 2026 14:08:05 GMT"),
            None
        ));
        assert!(!is_cache_valid(
            &file,
            &meta,
            Some(11),
            Some("Fri, 18 Dec 2026 14:08:05 GMT"),
            None
        ));

        // JSON com ETag + Last-Modified
        write_cache_validator(
            &meta,
            Some("Fri, 18 Dec 2026 14:08:05 GMT"),
            Some("\"abc-123\""),
        );
        assert!(is_cache_valid(
            &file,
            &meta,
            Some(10),
            None,
            Some("\"abc-123\"")
        ));
        assert!(!is_cache_valid(
            &file,
            &meta,
            Some(10),
            Some("Sat, 19 Dec 2026 00:00:00 GMT"),
            Some("\"def-456\"")
        ));
        // ETag divergente invalida mesmo quando Last-Modified e tamanho coincidem
        assert!(!is_cache_valid(
            &file,
            &meta,
            Some(10),
            Some("Fri, 18 Dec 2026 14:08:05 GMT"),
            Some("\"def-456\"")
        ));

        let _ = fs::remove_dir_all(&dir);
    }
}
