pub mod at_bf;
pub mod base;
pub mod common;
pub mod igf;
pub mod prr;
pub mod pt2020;
pub mod pt2030;
pub mod startup;

use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::catalog::{
    ResolvedResource, at_bf_url_and_filename, build_resolved, fetch_dataset,
    is_explicit_open_license, pick_resource, slugs,
};
use crate::error::Result;
use crate::http::{DadosGovClient, sha256_file};
use crate::ingest::common::{IngestStats, record_source_sync};
use crate::schema::{compact_database, finalize_canonical_and_fts, init_schema};

#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub output_db: PathBuf,
    pub cache_dir: PathBuf,
    /// Se `true`, consulta a API do `dados.gov.pt` e descarrega ficheiros em falta/atualizados.
    /// Se `false`, usa apenas os ficheiros já presentes em `cache_dir` (modo offline/local).
    pub from_source: bool,
    /// Anos do Portal BASE a incluir no detalhe de contratos (default MVP: 2024..=2026).
    pub base_years: Vec<u16>,
    /// Anos de Subvenções & Doações da IGF a incluir (default: 2020..=2025).
    pub igf_years: Vec<u16>,
    /// Anos de Benefícios Fiscais da AT a incluir (default: 2019..=2025; suporta também 2015..=2018).
    pub bf_years: Vec<u16>,
    /// Se `true`, exclui datasets cuja licença na API seja `notspecified`.
    pub only_explicit_licenses: bool,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            output_db: crate::paths::default_db_path(),
            cache_dir: crate::paths::default_cache_dir(),
            from_source: true,
            base_years: vec![2024, 2025, 2026],
            igf_years: vec![2020, 2021, 2022, 2023, 2024, 2025],
            bf_years: vec![2019, 2020, 2021, 2022, 2023, 2024, 2025],
            only_explicit_licenses: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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
}

struct PlannedFile {
    job: SourceJob,
    meta: ResolvedResource,
    path: PathBuf,
    sha256: String,
}

/// Constrói de raiz uma base de dados SQLite limpa e indexada a partir das fontes oficiais.
pub fn build_database(opts: &BuildOptions) -> Result<BuildReport> {
    fs::create_dir_all(&opts.cache_dir)?;
    if let Some(parent) = opts.output_db.parent() {
        fs::create_dir_all(parent)?;
    }

    let planned = if opts.from_source {
        resolve_and_download(opts)?
    } else {
        resolve_from_local_cache(opts)?
    };

    // Constrói num ficheiro temporário e substitui atomicamente no fim
    let tmp_db = opts.output_db.with_extension("sqlite.build.tmp");
    let _ = fs::remove_file(&tmp_db);
    let _ = fs::remove_file(tmp_db.with_extension("tmp-wal"));
    let _ = fs::remove_file(tmp_db.with_extension("tmp-shm"));

    let mut conn = Connection::open(&tmp_db)?;
    init_schema(&conn)?;

    let mut total_kept = 0u64;
    let mut total_rgpd = 0u64;
    let mut total_orphans = 0u64;
    let mut sources_ingested = 0usize;

    for item in &planned {
        eprintln!(
            "==> Ingerindo [{}] ({})...",
            item.meta.fonte_key,
            item.path.file_name().and_then(|n| n.to_str()).unwrap_or("")
        );
        let stats: IngestStats = match item.job {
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

    let built_at = Utc::now().to_rfc3339();
    conn.execute(
        "INSERT OR REPLACE INTO meta (key, value) VALUES ('built_at', ?1)",
        [&built_at],
    )?;

    eprintln!("==> A compactar base de dados SQLite (VACUUM)...");
    compact_database(&conn)?;
    drop(conn);

    fs::rename(&tmp_db, &opts.output_db)?;
    let db_size_bytes = fs::metadata(&opts.output_db)?.len();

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
        let size_ok = meta
            .filesize
            .and_then(|sz| fs::metadata(&dest).ok().map(|m| m.len() == sz))
            .unwrap_or(false);
        let version_ok = match meta.last_modified.as_deref() {
            Some(remote_lm) => fs::read_to_string(&meta_path)
                .ok()
                .map(|saved| saved.trim() == remote_lm.trim())
                .unwrap_or(false),
            None => true,
        };
        let cache_hit = size_ok && version_ok;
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
            if let Some(remote_lm) = meta.last_modified.as_deref() {
                let _ = fs::write(&meta_path, remote_lm.trim());
            } else {
                let _ = fs::remove_file(&meta_path);
            }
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

    let ds_base = fetch_dataset(&client, slugs::BASE_CONTRATOS)?;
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
    let ds_mod = fetch_dataset(&client, slugs::BASE_MODIFICACOES)?;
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
    let ds_an = fetch_dataset(&client, slugs::BASE_ANUNCIOS)?;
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
        if let Ok(ds) = fetch_dataset(&client, &slug) {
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

    // 7. Benefícios Fiscais — Autoridade Tributária e Aduaneira (Art.º 15.º-A do EBF)
    for year in dedup_years(&opts.bf_years) {
        let Some((url, local_filename)) = at_bf_url_and_filename(year) else {
            eprintln!("==> Aviso: ano {year} não suportado para Benefícios Fiscais da AT.");
            continue;
        };
        let (filesize, last_modified) = client.head_metadata(&url).unwrap_or((None, None));
        let remote_title = url
            .rsplit('/')
            .next()
            .unwrap_or(&local_filename)
            .to_string();
        push_res(
            SourceJob::AtBeneficiosFiscais(year),
            ResolvedResource {
                fonte_key: format!("at_beneficios_fiscais_{year}"),
                entidade_oficial: "Autoridade Tributária e Aduaneira (AT)".to_string(),
                dataset_slug: slugs::at_beneficios_fiscais_slug(year),
                resource_title: remote_title,
                resource_url: url,
                license: "cc-by".to_string(),
                last_modified,
                filesize,
                local_filename,
            },
        )?;
    }

    Ok(out)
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
                filesize: None,
                local_filename: chosen_filename,
            },
            path,
            sha256,
        });
    }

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

/// Caminho do ficheiro sidecar `.meta` que guarda o validador remoto (`Last-Modified`) da cache local.
fn cache_validator_path(dest: &Path) -> PathBuf {
    let mut os = dest.as_os_str().to_os_string();
    os.push(".meta");
    PathBuf::from(os)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dedup_years_preserves_order_and_removes_duplicates() {
        assert_eq!(
            dedup_years(&[2025, 2024, 2025, 2023, 2024]),
            vec![2025, 2024, 2023]
        );
    }
}
