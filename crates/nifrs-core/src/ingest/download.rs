use std::fs;
use std::path::{Path, PathBuf};

use super::{
    BuildOptions, PlannedFile, SourceJob, bpstat, cache_validator_path, dedup_years, ine_setores,
    is_cache_valid, read_cache_validator, referencias, write_cache_validator,
};
use crate::catalog::{
    BPSTAT_D169_INDICATORS_URL, BPSTAT_D169_RUBRICAS_URL, BPSTAT_DOMAIN_169_META_URL,
    GLEIF_BIC_LEI_URL, GLEIF_LATEST_URL, INE_FINANCAS_MUNICIPAIS_SERIES, ResolvedResource,
    at_bf_url_and_filename, at_consignacao_url_and_filename, build_resolved,
    eu_fts_url_and_filename, fetch_dataset, fetch_gleif_latest, ine_json_indicator_url,
    is_explicit_open_license, pick_resource, slugs,
};
use crate::error::Result;
use crate::http::{DadosGovClient, RemoteMetadata, sha256_file};

pub(super) fn resolve_and_download(opts: &BuildOptions) -> Result<Vec<PlannedFile>> {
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
