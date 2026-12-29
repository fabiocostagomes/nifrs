use std::path::{Path, PathBuf};

use super::{BuildOptions, PlannedFile, SourceJob, dedup_years, ine_setores, referencias};
use crate::catalog::{
    BPSTAT_D169_INDICATORS_URL, GLEIF_LATEST_URL, INE_FINANCAS_MUNICIPAIS_SERIES, ResolvedResource,
    at_bf_url_and_filename, at_consignacao_url_and_filename, eu_fts_url_and_filename,
    ine_json_indicator_url, is_explicit_open_license, slugs,
};
use crate::error::Result;
use crate::http::sha256_file;

/// Resolve ficheiros já existentes em `cache_dir` (modo offline / reprodutível sem rede).
pub(super) fn resolve_from_local_cache(opts: &BuildOptions) -> Result<Vec<PlannedFile>> {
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
