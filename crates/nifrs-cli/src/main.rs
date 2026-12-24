mod format;
mod mcp;
mod serve;
mod tui;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use nifrs_core::bundle::{
    DEFAULT_RELEASE_BASE_URL, FULL_RELEASE_BASE_URL, create_bundle, update_from_release,
};
use nifrs_core::ingest::{BuildOptions, build_database};
use nifrs_core::paths::{default_cache_dir, default_db_path};
use nifrs_core::query::{Database, RankingFilter, RankingSource};

#[derive(Debug, Parser)]
#[command(
    name = "nifrs",
    version = nifrs_core::VERSION,
    about = "Consulta dados abertos oficiais de Portugal (dados.gov.pt) por NIF ou nome de entidade"
)]
struct Cli {
    /// Caminho da base de dados SQLite local (predefinido: ~/.local/share/nifrs/nifrs.sqlite ou $NIFRS_DB)
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    /// Devolve saída estruturada em JSON
    #[arg(long, global = true)]
    json: bool,

    /// Atalho: passa diretamente um NIF (ex.: `nifrs 501373357`)
    #[arg(value_name = "NIF")]
    nif_shortcut: Option<String>,

    /// Limite de itens por fonte quando usado com o atalho `nifrs <NIF>`
    #[arg(long, default_value_t = 10)]
    limit: usize,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Consulta uma entidade coletiva ou pública pelo seu NIF
    Lookup {
        /// NIF português de 9 dígitos
        nif: String,
        /// Máximo de itens detalhados mostrados por fonte
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Pesquisa entidades por nome (full-text tolerante a acentos)
    Search {
        /// Termo de pesquisa
        query: String,
        /// Número máximo de resultados
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Rankings agregados por fonte oficial (bf, base, base-mod, prr, pt2030, pt2020, igf)
    Top {
        /// Fonte a agregar: bf | base | base-mod | prr | pt2030 | pt2020 | igf
        fonte: String,
        /// Filtrar por ano (aplicável a bf, base, base-mod, igf)
        #[arg(long)]
        ano: Option<i64>,
        /// Filtrar por imposto em Benefícios Fiscais (IRC, IEC, ISV, IMT, IS, IUC, IVA, IMI)
        #[arg(long)]
        imposto: Option<String>,
        /// Filtrar por papel (ex.: adjudicatario/adjudicante no BASE, recebidas/concedidas na IGF)
        #[arg(long)]
        papel: Option<String>,
        /// Filtrar por sede/município (contém, insensível a maiúsculas)
        #[arg(long)]
        sede: Option<String>,
        /// Filtrar por prefixo de CAE (ex.: 620)
        #[arg(long)]
        cae: Option<String>,
        /// Filtrar por estatuto PME (`true` ou `false`)
        #[arg(long)]
        pme: Option<bool>,
        /// Incluir apenas empresas com Estatuto Startup Portugal
        #[arg(long)]
        startup: bool,
        /// Número máximo de entidades no ranking (predefinido: 20, máximo: 200)
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Mostra o estado da base de dados local, licenças e proveniência das fontes
    Status,
    /// Descarrega o snapshot pré-compilado mais recente a partir das GitHub Releases
    Update {
        /// Descarrega a variante completa com todo o histórico do Portal BASE (2012–2026, ~359 MB comprimido)
        #[arg(long)]
        full: bool,
        /// URL base da Release contendo manifest.json e nifrs.sqlite.zst
        #[arg(long)]
        release_url: Option<String>,
    },
    /// Constrói a base de dados SQLite a partir do dados.gov.pt ou de uma pasta de cache local
    Build {
        /// Descarrega os ficheiros diretamente da API do dados.gov.pt (TLS 1.2)
        #[arg(long)]
        from_source: bool,
        /// Pasta onde guardar/ler os ficheiros originais descarregados
        #[arg(long)]
        cache_dir: Option<PathBuf>,
        /// Caminho de saída do ficheiro SQLite (predefinido: --db)
        #[arg(long)]
        output: Option<PathBuf>,
        /// Anos de contratos detalhados do Portal BASE separados por vírgula (ex.: 2024,2025,2026)
        #[arg(long, value_delimiter = ',', default_values_t = vec![2024, 2025, 2026])]
        base_years: Vec<u16>,
        /// Anos de subvenções/doações da IGF separados por vírgula
        #[arg(long, value_delimiter = ',', default_values_t = vec![2020, 2021, 2022, 2023, 2024, 2025])]
        igf_years: Vec<u16>,
        /// Anos de Benefícios Fiscais da AT separados por vírgula (suporta 2015–2025; predefinido: 2019–2025)
        #[arg(long, value_delimiter = ',', default_values_t = vec![2019, 2020, 2021, 2022, 2023, 2024, 2025])]
        bf_years: Vec<u16>,
        /// Exclui datasets marcados como `notspecified` na API do dados.gov.pt
        #[arg(long)]
        only_explicit_licenses: bool,
        /// Se indicado, comprime também `nifrs.sqlite.zst` e gera `manifest.json` nesta pasta
        #[arg(long)]
        bundle_dir: Option<PathBuf>,
    },
    /// Arranca o servidor MCP (Model Context Protocol) via stdio
    Mcp,
    /// Abre a interface terminal interativa (TUI) para pesquisar e explorar entidades
    Tui {
        /// Termo de pesquisa ou NIF inicial opcional
        query: Option<String>,
    },
    /// Arranca uma API HTTP JSON local / self-hosted (axum)
    Serve {
        /// Endereço IP de escuta (predefinido: 127.0.0.1)
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Porta TCP de escuta (predefinido: 8080)
        #[arg(long, default_value_t = 8080)]
        port: u16,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let db_path = cli.db.unwrap_or_else(default_db_path);

    let result = match cli.command {
        Some(Commands::Lookup { nif, limit }) => cmd_lookup(&db_path, &nif, limit, cli.json),
        Some(Commands::Search { query, limit }) => cmd_search(&db_path, &query, limit, cli.json),
        Some(Commands::Top {
            fonte,
            ano,
            imposto,
            papel,
            sede,
            cae,
            pme,
            startup,
            limit,
        }) => cmd_top(
            &db_path, &fonte, ano, imposto, papel, sede, cae, pme, startup, limit, cli.json,
        ),
        Some(Commands::Status) => cmd_status(&db_path, cli.json),
        Some(Commands::Update { full, release_url }) => {
            let url = release_url.unwrap_or_else(|| {
                if full {
                    FULL_RELEASE_BASE_URL.to_string()
                } else {
                    DEFAULT_RELEASE_BASE_URL.to_string()
                }
            });
            cmd_update(&url, &db_path, cli.json)
        }
        Some(Commands::Build {
            from_source,
            cache_dir,
            output,
            base_years,
            igf_years,
            bf_years,
            only_explicit_licenses,
            bundle_dir,
        }) => {
            let out_db = output.unwrap_or(db_path);
            let opts = BuildOptions {
                output_db: out_db.clone(),
                cache_dir: cache_dir.unwrap_or_else(default_cache_dir),
                from_source,
                base_years,
                igf_years,
                bf_years,
                only_explicit_licenses,
            };
            cmd_build(&opts, bundle_dir, cli.json)
        }
        Some(Commands::Mcp) => mcp::run_mcp_stdio(&db_path),
        Some(Commands::Tui { query }) => tui::run_tui(&db_path, query),
        Some(Commands::Serve { host, port }) => serve::run_serve(&db_path, &host, port),
        None => {
            if let Some(nif) = cli.nif_shortcut {
                cmd_lookup(&db_path, &nif, cli.limit, cli.json)
            } else {
                eprintln!(
                    "Uso: nifrs <NIF> | nifrs tui [pesquisa] | nifrs search <nome> | nifrs top <fonte> | nifrs serve | nifrs status | nifrs update | nifrs build | nifrs mcp"
                );
                eprintln!("Executa `nifrs --help` para ver todas as opções.");
                Ok(())
            }
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Erro: {e}");
            ExitCode::FAILURE
        }
    }
}

fn cmd_lookup(
    db_path: &Path,
    nif: &str,
    limit: usize,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    match db.lookup_nif(nif, limit)? {
        Some(profile) => {
            if as_json {
                println!("{}", serde_json::to_string_pretty(&profile)?);
            } else {
                format::print_profile(&profile);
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

fn cmd_search(
    db_path: &Path,
    query: &str,
    limit: usize,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    let hits = db.search_entities(query, limit)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&hits)?);
    } else {
        format::print_search_hits(&hits);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cmd_top(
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
            "Fonte desconhecida '{fonte}'. Valores válidos: bf, base, base-mod, prr, pt2030, pt2020, igf"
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

fn cmd_status(db_path: &Path, as_json: bool) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    let st = db.sources_status()?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&st)?);
    } else {
        format::print_status(&st);
    }
    Ok(())
}

fn cmd_update(release_url: &str, db_path: &Path, as_json: bool) -> nifrs_core::error::Result<()> {
    let res = update_from_release(release_url, db_path)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&res)?);
    } else if res.updated {
        println!(
            "Base de dados atualizada em {} ({}, {} entidades, snapshot {}).",
            res.db_path,
            format::fmt_mb(res.sqlite_size_bytes),
            res.total_entities,
            res.built_at
        );
    } else {
        println!(
            "Base de dados já está atualizada ({}, snapshot {}).",
            res.db_path, res.built_at
        );
    }
    Ok(())
}

fn cmd_build(
    opts: &BuildOptions,
    bundle_dir: Option<PathBuf>,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let report = build_database(opts)?;

    if let Some(bdir) = bundle_dir {
        eprintln!(
            "==> A gerar bundle zstd e manifest.json em {}...",
            bdir.display()
        );
        let (zst_path, manifest_path, manifest) = create_bundle(&opts.output_db, &bdir)?;
        eprintln!(
            "    bundle: {} ({}) | manifest: {}",
            zst_path.display(),
            format::fmt_mb(manifest.zst_size_bytes),
            manifest_path.display()
        );
    }

    if as_json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "\nBuild concluído: {} ({})",
            report.output_db,
            format::fmt_mb(report.db_size_bytes)
        );
        println!(
            "Entidades canónicas: {} | Fontes: {} | Registos mantidos: {} | Filtrados RGPD: {} | Órfãos: {}",
            report.total_entities,
            report.sources_ingested,
            report.total_rows_kept,
            report.total_rows_filtered_rgpd,
            report.total_orphans
        );
    }
    Ok(())
}
