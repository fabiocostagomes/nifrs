use crate::format;
use nifrs_core::query::{
    BeneficiariosPlano, Database, FonteAviso, RankingFilter, RankingSource, SearchFilter,
    SearchSourceFilter, normalizar_aviso,
};
use nifrs_core::report::{ReportFormat, render_database_report};
use std::fs;
use std::path::{Path, PathBuf};

pub(super) fn cmd_lookup(
    db_path: &Path,
    nif: &str,
    limit: usize,
    as_json: bool,
    check_vies: bool,
    check_cae: bool,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    let profile_opt = db.lookup_nif(nif, limit)?;
    let vies_res = if check_vies {
        Some(nifrs_core::vies::check_pt_vat(nif)?)
    } else {
        None
    };

    let ine = check_cae.then(|| nifrs_core::ine_cae::consultar(nif));
    if as_json {
        let mut val = match profile_opt {
            Some(p) => serde_json::to_value(p)?,
            None => serde_json::json!({"found":false,"nif":nif}),
        };
        if let Some(v) = vies_res {
            val["vies"] = serde_json::to_value(v)?;
        }
        if let Some(r) = ine {
            val["ine_cae"] = match r {
                Ok(c) => serde_json::to_value(c)?,
                Err(e) => serde_json::json!({"erro":e.to_string()}),
            };
        }
        println!("{}", serde_json::to_string_pretty(&val)?);
    } else {
        match profile_opt {
            Some(p) => format::print_profile(&p),
            None => println!("Nenhum registo local para o NIF {nif}."),
        }
        if let Some(v) = vies_res {
            format::print_vies_result(&v);
        }
        if let Some(r) = ine {
            match r {
                Ok(c) => println!(
                    "INE · {} · CAE Rev. 4 {} · {}",
                    c.nome,
                    c.cae,
                    c.designacao.as_deref().unwrap_or("")
                ),
                Err(e) => eprintln!("INE · {e}"),
            }
            println!(
                "Consulta para efeitos legais · {}",
                nifrs_core::ine_cae::SICAE
            );
        }
    }
    Ok(())
}

pub(super) fn cmd_analyze(
    db_path: &Path,
    nif: &str,
    top: usize,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    match db.entity_analytics(nif, top)? {
        Some(report) => {
            if as_json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                format::print_analytics_report(&report);
            }
            Ok(())
        }
        None => {
            if as_json {
                println!("{}", serde_json::json!({ "found": false, "nif": nif }));
            } else {
                println!("Nenhum registo encontrado para o NIF {nif}.");
            }
            Ok(())
        }
    }
}

pub(super) fn cmd_report(
    db_path: &Path,
    nif: &str,
    format_raw: &str,
    limit: usize,
    output: Option<PathBuf>,
) -> nifrs_core::error::Result<()> {
    let fmt = ReportFormat::parse(format_raw)?;
    let db = Database::open_readonly(db_path)?;
    let Some(profile) = db.lookup_nif(nif, limit.clamp(1, 200))? else {
        return Err(nifrs_core::error::NifrsError::Other(format!(
            "Nenhum registo encontrado para o NIF {nif}."
        )));
    };
    let rendered = render_database_report(&db, &profile, fmt);
    match output {
        Some(path) => {
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent)?;
            }
            fs::write(&path, rendered)?;
            eprintln!("Relatório gravado em {}", path.display());
        }
        None => {
            print!("{rendered}");
        }
    }
    Ok(())
}

pub(super) fn cmd_group(
    db_path: &Path,
    cae: Option<&str>,
    region: Option<&str>,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let group = Database::open_readonly(db_path)?.cohort_members(cae, region)?;
    if as_json {
        println!("{}", serde_json::to_string(&group)?);
    } else {
        println!(
            "{} entidades · NIF · CAE · {} · Nome",
            group.entidades.len(),
            if group.concelhos_normalizados {
                "Concelho"
            } else {
                "Sede"
            }
        );
        for r in group.entidades {
            println!(
                "{}  {}  {}  {}",
                r.nif,
                r.cae.as_deref().unwrap_or("—"),
                r.sede.as_deref().unwrap_or("—"),
                r.nome_principal
            );
        }
    }
    Ok(())
}

pub(super) fn cmd_sector(
    db_path: &Path,
    cae: Option<String>,
    top: usize,
    as_json: bool,
    ine_revisao: Option<u8>,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    match cae.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(prefix) => {
            let summary = db.sector_summary(prefix, top)?;
            let ine = ine_revisao.map(|rev| nifrs_core::ine_cae::converter(prefix, rev));
            if as_json {
                let mut value = serde_json::to_value(&summary)?;
                if let Some(result) = ine {
                    value["ine_conversao"] = match result {
                        Ok(data) => serde_json::to_value(data)?,
                        Err(err) => serde_json::json!({"erro":err.to_string()}),
                    };
                }
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                format::print_sector_summary(&summary);
                match ine {
                    Some(Ok(c)) => {
                        println!(
                            "INE · CAE Rev. {} · {} · {}",
                            c.revisao, c.origem.codigo, c.origem.designacao
                        );
                        for d in c.correspondencias {
                            println!(
                                "  ↳ Rev. {} · {} · {}",
                                c.revisao_destino, d.codigo, d.designacao
                            );
                        }
                    }
                    Some(Err(e)) => eprintln!("INE · {e}"),
                    None => (),
                }
            }
        }
        None => {
            let list = db.list_sectors(top)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                format::print_sector_list(&list);
            }
        }
    }
    Ok(())
}

pub(super) fn cmd_region(
    db_path: &Path,
    sede: Option<String>,
    top: usize,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    match sede.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(name) => {
            let summary = db.region_summary(name, top)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                format::print_region_summary(&summary);
            }
        }
        None => {
            let list = db.list_regions(top)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&list)?);
            } else {
                format::print_region_list(&list);
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn cmd_search(
    db_path: &Path,
    query: Option<String>,
    sede: Option<String>,
    cae: Option<String>,
    cpv: Option<String>,
    pme: Option<bool>,
    only_startup: bool,
    fonte: Option<String>,
    limit: usize,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let parsed_fonte = match fonte {
        Some(raw) => Some(SearchSourceFilter::parse(&raw).ok_or_else(|| {
            nifrs_core::error::NifrsError::Other(format!(
                "Fonte inválida '{raw}'. Valores válidos: prr, pt2030, pt2020, eu-fts, base, base-mod, base-anuncios, igf, bf, startup, consignacao, gleif, municipios, freguesias, base-convites"
            ))
        })?),
        None => None,
    };
    let has_query = query
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let has_filter = sede
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty())
        || cae.as_deref().map(str::trim).is_some_and(|s| !s.is_empty())
        || cpv.as_deref().is_some_and(|s| !s.trim().is_empty())
        || pme.is_some()
        || only_startup
        || parsed_fonte.is_some();
    if !has_query && !has_filter {
        return Err(nifrs_core::error::NifrsError::Other(
            "Indica um termo de pesquisa ou pelo menos um filtro (--sede, --cae, --cpv, --pme, --startup, --fonte)."
                .into(),
        ));
    }

    let db = Database::open_readonly(db_path)?;
    let hits = db.search_entities_filtered(&SearchFilter {
        cpv,
        query,
        sede,
        cae,
        pme,
        only_startup,
        fonte: parsed_fonte,
        limit,
    })?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&hits)?);
    } else {
        format::print_search_hits(&hits);
    }
    Ok(())
}

pub(super) fn cmd_compare(
    db_path: &Path,
    nifs: &[String],
    as_json: bool,
    cobertura: bool,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    let items = db.compare_with_coverage(nifs, cobertura || !as_json)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&items)?);
    } else {
        format::print_comparison(&items);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn cmd_top(
    db_path: &Path,
    fonte: &str,
    ano: Option<i64>,
    imposto: Option<String>,
    papel: Option<String>,
    sede: Option<String>,
    cae: Option<String>,
    pme: Option<bool>,
    only_startup: bool,
    limit: usize,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let source = RankingSource::parse(fonte).ok_or_else(|| {
        nifrs_core::error::NifrsError::Other(format!(
            "Fonte desconhecida '{fonte}'. Valores válidos: bf, base, base-mod, base-anuncios, prr, pt2030, pt2020, eu-fts, igf"
        ))
    })?;
    let db = Database::open_readonly(db_path)?;
    let res = db.top_entities(&RankingFilter {
        source,
        ano,
        imposto,
        papel,
        sede,
        cae,
        pme,
        only_startup,
        limit,
    })?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&res)?);
    } else {
        format::print_ranking(&res);
    }
    Ok(())
}

/// `None` se a entidade não constar da base, depois de o comunicar.
fn found<T>(
    result: nifrs_core::error::Result<T>,
    nif: &str,
    as_json: bool,
) -> nifrs_core::error::Result<Option<T>> {
    match result {
        Err(nifrs_core::error::NifrsError::EntityNotFound) => {
            if as_json {
                println!("{}", serde_json::json!({ "found": false, "nif": nif }));
            } else {
                println!("Nenhum registo encontrado para o NIF {nif}.");
            }
            Ok(None)
        }
        other => other.map(Some),
    }
}

pub(super) fn cmd_market(
    path: &Path,
    nif: &str,
    cpv: Option<&str>,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let result = Database::open_readonly(path)?.market(nif, cpv);
    let Some(report) = found(result, nif, as_json)? else {
        return Ok(());
    };
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        format::print_market(&report, cpv.is_some());
    }
    Ok(())
}

pub(super) fn cmd_operacao(
    path: &Path,
    codigo: &str,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(path)?;
    match (db.operacao(codigo)?, as_json) {
        (Some(operation), true) => println!("{}", serde_json::to_string_pretty(&operation)?),
        (Some(operation), false) => format::print_operacao(&operation),
        (None, true) => println!(
            "{}",
            serde_json::json!({"found":false,"operacao":codigo.trim()})
        ),
        (None, false) => println!("Sem operação com o código {} nesta edição.", codigo.trim()),
    }
    Ok(())
}

pub(super) fn cmd_aviso(
    path: &Path,
    text: Option<&str>,
    previstos: bool,
    desde: Option<&str>,
    beneficiarios: BeneficiariosPlano<'_>,
    limit: usize,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(path)?;
    if previstos {
        let plan = db.avisos_previstos_com_beneficiarios(text, desde, limit, beneficiarios)?;
        if as_json {
            println!("{}", serde_json::to_string_pretty(&plan)?);
        } else {
            format::print_plano(&plan, beneficiarios);
        }
        return Ok(());
    }
    let Some((text, code)) = text.and_then(|t| Some((t, normalizar_aviso(t)?))) else {
        let found = db.pesquisar_avisos(text, limit)?;
        if as_json {
            println!("{}", serde_json::to_string_pretty(&found)?);
        } else {
            format::print_avisos(&found, text.unwrap_or_default());
        }
        return Ok(());
    };
    match (db.aviso(text, limit)?, as_json) {
        (Some(report), true) => println!("{}", serde_json::to_string_pretty(&report)?),
        (Some(report), false) => format::print_aviso(&report),
        (None, true) => println!(
            "{}",
            serde_json::json!({ "found": false, "aviso": text.trim() })
        ),
        (None, false) => {
            let fonte = FonteAviso::do_codigo(&code);
            let edition = db.edicao_avisos(fonte)?;
            format::print_aviso_ausente(text.trim(), fonte, edition.as_deref());
        }
    }
    Ok(())
}

pub(super) fn cmd_indicators(
    path: &Path,
    nif: &str,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let result = Database::open_readonly(path)?.indicators(nif);
    let Some(report) = found(result, nif, as_json)? else {
        return Ok(());
    };
    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
        return Ok(());
    }
    println!("Portal BASE · {}", report.nif);
    for year in report.anos {
        println!(
            "{}  {:<16} {:>7} contratos  {:>18}",
            year.ano,
            year.papel,
            year.contratos,
            format::fmt_eur(year.valor_total)
        );
    }
    println!(
        "Prazo até à primeira assinatura · {} anúncios · {} excluídos",
        report.anuncios, report.anuncios_excluidos
    );
    for item in report.prazos_assinatura {
        println!(
            "{} · mediana de {:.1} dias · {} anúncios",
            item.procedimento, item.mediana_dias, item.anuncios
        );
    }
    for source in report.fontes {
        println!(
            "\n{} · {} · {}",
            source.fonte.to_uppercase(),
            source.edicao,
            source.url
        );
        if let (Some(credit), Some(terms)) = (&source.atribuicao, source.licenca_url) {
            println!("{credit}\n{terms}");
            if let Some(records) = source.valores.as_array() {
                for row in records {
                    print_public_indicator(&source.fonte, row);
                }
                continue;
            }
        } else {
            println!("Importação local");
        }
        println!("{}", serde_json::to_string_pretty(&source.valores)?);
    }
    Ok(())
}

fn print_public_indicator(source: &str, row: &serde_json::Value) {
    let field = |key: &str| row[key].as_str().unwrap_or("—");
    match source {
        "acss" => println!(
            "{} · {} · {} atos · {} requisições",
            field("ano"),
            field("area"),
            row["atos"],
            row["requisicoes"]
        ),
        "cordis" => {
            let role = match field("papel") {
                "coordinator" => "Coordenação",
                "participant" => "Participante",
                "thirdParty" => "Terceiro",
                "associatedPartner" => "Parceiro associado",
                other => other,
            };
            println!("Projeto {} · {role}", field("projeto"));
        }
        "ted" => println!(
            "{} · Anúncio {} · {} · {}",
            field("data"),
            field("anuncio"),
            field("pais_comprador"),
            field("contrato")
        ),
        _ => println!("{row}"),
    }
}
