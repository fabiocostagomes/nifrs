// Definidas antes dos módulos para substituírem as macros da biblioteca padrão,
// que entram em pânico quando o leitor fecha o pipe (por exemplo, com `head`).
macro_rules! print {
    ($($arg:tt)*) => { crate::emit(format_args!($($arg)*), "") };
}
macro_rules! println {
    () => { crate::emit(format_args!(""), "\n") };
    ($($arg:tt)*) => { crate::emit(format_args!($($arg)*), "\n") };
}

#[cfg(test)]
mod contrato;
mod format;
mod mcp;
mod serve;
mod tui;
mod watch;

use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use nifrs_core::bundle::{
    DEFAULT_RELEASE_BASE_URL, FULL_RELEASE_BASE_URL, create_bundle, update_from_release,
};
use nifrs_core::ingest::{BuildOptions, build_database, build_if_changed};
use nifrs_core::paths::{default_cache_dir, default_db_path};
use nifrs_core::query::{
    Database, FonteAviso, RankingFilter, RankingSource, SearchFilter, SearchSourceFilter,
    normalizar_aviso,
};
use nifrs_core::report::{ReportFormat, render_database_report};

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

    /// Consulta opcional em tempo real do estado de IVA intracomunitário na API EU VIES (requer rede)
    #[arg(long)]
    vies: bool,

    /// Consulta individual de CAE Rev. 4 no WebInq do INE (opcional, requer rede)
    #[arg(long, global = true)]
    ine_cae: bool,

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
        /// Consulta opcional em tempo real do estado de IVA intracomunitário na API EU VIES (requer rede)
        #[arg(long)]
        vies: bool,
    },
    /// Analisa indicadores de contratação pública (BASE) e a rede de parceiros de uma entidade
    Analyze {
        /// NIF português de 9 dígitos
        nif: String,
        /// Número máximo de parceiros por categoria (predefinido: 10, máximo: 50)
        #[arg(long, default_value_t = 10)]
        top: usize,
    },
    /// Gera um dossiê completo exportável para uma entidade (Markdown ou HTML imprimível em PDF)
    Report {
        /// NIF português de 9 dígitos
        nif: String,
        /// Formato de saída: md | html (predefinido: md)
        #[arg(long, default_value = "md")]
        format: String,
        /// Máximo de registos detalhados incluídos por fonte (predefinido: 15)
        #[arg(long, default_value_t = 15)]
        limit: usize,
        /// Ficheiro de destino opcional (omite para escrever em stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Análise agregada por setor económico (prefixo CAE de 2 a 5 dígitos); sem argumento lista os maiores setores
    Sector {
        /// Prefixo CAE (ex.: 62, 620, 11071). Se omitido, lista as maiores divisões CAE
        cae: Option<String>,
        /// Consulta as correspondências do INE para um CAE de cinco dígitos na revisão indicada (3 ou 4)
        #[arg(long, requires="cae", value_parser=clap::value_parser!(u8).range(3..=4))]
        ine_revisao: Option<u8>,
        /// Número máximo de setores ou entidades de topo (predefinido: 15)
        #[arg(long, default_value_t = 15)]
        top: usize,
    },
    /// Análise agregada por concelho/sede (incluindo Finanças Municipais INE); sem argumento lista os maiores concelhos
    Region {
        /// Nome do concelho ou sede (ex.: Lisboa, Porto, Braga). Se omitido, lista os maiores concelhos
        sede: Option<String>,
        /// Número máximo de concelhos ou entidades de topo (predefinido: 15)
        #[arg(long, default_value_t = 15)]
        top: usize,
    },
    /// Pesquisa entidades por nome (full-text tolerante a acentos) e/ou filtros estruturados
    Search {
        /// Termo de pesquisa (opcional se forem indicados filtros como --sede, --cae, --cpv, --pme, --startup ou --fonte)
        query: Option<String>,
        /// Filtrar por sede (contém). Com --fonte freguesias, nome exato ou NIF do município
        #[arg(long)]
        sede: Option<String>,
        /// Filtrar por prefixo de CAE (ex.: 620)
        #[arg(long)]
        cae: Option<String>,
        /// Categoria de fornecimento BASE, por prefixo de código CPV ou descrição
        #[arg(long)]
        cpv: Option<String>,
        /// Filtrar por estatuto PME (`true` ou `false`)
        #[arg(long)]
        pme: Option<bool>,
        /// Incluir apenas empresas com Estatuto Startup Portugal
        #[arg(long)]
        startup: bool,
        /// Filtrar por presença numa fonte oficial (prr, pt2030, pt2020, eu-fts, base, base-mod, base-anuncios, igf, bf, startup, consignacao, gleif, municipios, freguesias, base-convites)
        #[arg(long)]
        fonte: Option<String>,
        /// Número máximo de resultados
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Compara 2 a 10 entidades coletivas lado-a-lado através de todas as fontes oficiais
    Compare {
        /// Lista de 2 a 10 NIFs portugueses de pessoas coletivas/públicas
        #[arg(required = true, num_args = 2..=10)]
        nifs: Vec<String>,
    },
    /// Enriquece em lote uma lista de NIFs (a partir de ficheiro .txt/.csv ou stdin)
    Batch {
        /// Ficheiro .txt/.csv com NIFs (omite ou usa '-' para ler do stdin)
        input: Option<PathBuf>,
        /// Formato de saída: table | csv | json (sobreposto por --json)
        #[arg(long, default_value = "csv")]
        format: String,
    },
    /// Rankings agregados por fonte oficial (bf, base, base-mod, base-anuncios, prr, pt2030, pt2020, eu-fts, igf)
    Top {
        /// Fonte a agregar: bf | base | base-mod | base-anuncios | prr | pt2030 | pt2020 | eu-fts | igf
        fonte: String,
        /// Filtrar por ano (aplicável a bf, base, base-mod, base-anuncios, eu-fts, igf)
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
    /// Mostra séries anuais, prazos de contratação, ACSS, CORDIS, TED e indicadores locais
    Indicators { nif: String },
    /// Mostra a concentração por ano e compara com entidades semelhantes na mesma categoria
    Market {
        /// NIF português de 9 dígitos
        nif: String,
        /// Categoria CPV com 2 a 8 algarismos (predefinido: a de maior valor com pelo menos três contratos)
        #[arg(long)]
        cpv: Option<String>,
    },
    /// Mostra o que foi aprovado num aviso do Portugal 2030 ou do PRR ou pesquisa avisos por texto
    Aviso {
        /// Código (ex.: MPr-2024-2 ou 01/C05-i14.01/2025) ou texto (ex.: "inovação produtiva"). Por omissão, lista os avisos mais recentes
        aviso: Option<String>,
        /// Número máximo de entidades do aviso ou de avisos encontrados
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Acompanha entidades entre atualizações, com histórico privado e local
    Watch {
        #[command(subcommand)]
        action: watch::Action,
    },
    /// Compara a edição atual com a última observação e mostra as novidades
    Changes {
        /// Restringe a uma entidade da lista
        #[arg(long)]
        nif: Option<String>,
        /// Dias desde a deteção da alteração
        #[arg(long, default_value_t=30, value_parser=clap::value_parser!(u32).range(1..=36500))]
        days: u32,
        /// Número máximo de novidades a apresentar
        #[arg(long, default_value_t=100, value_parser=clap::value_parser!(u32).range(1..=10000))]
        limit: u32,
    },
    /// Mostra o estado da base de dados local, licenças e proveniência das fontes
    Status,
    /// Verifica a instalação e a base local sem aceder à rede
    Doctor {
        /// Executa também a verificação física do SQLite (pode demorar)
        #[arg(long)]
        deep: bool,
    },
    /// Descarrega o snapshot pré-compilado mais recente a partir das GitHub Releases
    Update {
        /// Descarrega a variante completa com todo o histórico do Portal BASE desde 2012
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
        /// Inclui BASE desde 2012, benefícios fiscais desde 2015 e EU FTS desde 2007
        #[arg(long)]
        full: bool,
        /// Compara as entradas com este manifesto e só gera ficheiros se houver alterações
        #[arg(long)]
        if_changed_from: Option<PathBuf>,
        /// Anos do Portal BASE separados por vírgula (por omissão desde 2024)
        #[arg(long, value_delimiter = ',')]
        base_years: Option<Vec<u16>>,
        /// Anos da IGF separados por vírgula (por omissão desde 2020)
        #[arg(long, value_delimiter = ',')]
        igf_years: Option<Vec<u16>>,
        /// Anos de benefícios fiscais separados por vírgula (por omissão desde 2019)
        #[arg(long, value_delimiter = ',')]
        bf_years: Option<Vec<u16>>,
        /// Anos do EU FTS separados por vírgula (por omissão desde 2019)
        #[arg(long, value_delimiter = ',')]
        eu_fts_years: Option<Vec<u16>>,
        /// Anos da consignação IRS/IVA separados por vírgula (por omissão desde 2015)
        #[arg(long, value_delimiter = ',')]
        consignacao_years: Option<Vec<u16>>,
        /// Omite o dataset GLEIF Golden Copy (LEI Level 1 + Level 2) durante a construção
        #[arg(long)]
        skip_gleif: bool,
        /// Omite os benchmarks financeiros setoriais do Banco de Portugal (BPstat Domain 169)
        #[arg(long)]
        skip_bpstat: bool,
        /// Omite as séries de Finanças Municipais do INE (NUTS 2024)
        #[arg(long)]
        skip_ine_municipais: bool,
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
        /// Mostra o histórico privado na Web com uma ligação de sessão (apenas loopback)
        #[arg(long)]
        watch: bool,
        /// Permite gerir entidades e avisos na sessão privada local
        #[arg(long)]
        watch_edit: bool,
    },
}

fn emit(args: std::fmt::Arguments<'_>, end: &str) {
    let mut out = io::stdout().lock();
    if let Err(e) = out
        .write_fmt(args)
        .and_then(|()| out.write_all(end.as_bytes()))
    {
        if e.kind() == io::ErrorKind::BrokenPipe {
            // Mesmo código que um programa Unix terminado por SIGPIPE.
            std::process::exit(141);
        }
        panic!("Falha ao escrever no stdout: {e}");
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let as_json = cli.json;
    let db_path = cli.db.unwrap_or_else(default_db_path);

    let result = match cli.command {
        Some(Commands::Lookup { nif, limit, vies }) => cmd_lookup(
            &db_path,
            &nif,
            limit,
            cli.json,
            vies || cli.vies,
            cli.ine_cae,
        ),
        Some(Commands::Analyze { nif, top }) => cmd_analyze(&db_path, &nif, top, cli.json),
        Some(Commands::Report {
            nif,
            format,
            limit,
            output,
        }) => cmd_report(&db_path, &nif, &format, limit, output),
        Some(Commands::Sector {
            cae,
            top,
            ine_revisao,
        }) => cmd_sector(&db_path, cae, top, cli.json, ine_revisao),
        Some(Commands::Region { sede, top }) => cmd_region(&db_path, sede, top, cli.json),
        Some(Commands::Search {
            query,
            cpv,
            sede,
            cae,
            pme,
            startup,
            fonte,
            limit,
        }) => cmd_search(
            &db_path, query, sede, cae, cpv, pme, startup, fonte, limit, cli.json,
        ),
        Some(Commands::Compare { nifs }) => cmd_compare(&db_path, &nifs, cli.json),
        Some(Commands::Batch { input, format }) => cmd_batch(&db_path, input, &format, cli.json),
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
        Some(Commands::Indicators { nif }) => cmd_indicators(&db_path, &nif, cli.json),
        Some(Commands::Market { nif, cpv }) => cmd_market(&db_path, &nif, cpv.as_deref(), cli.json),
        Some(Commands::Aviso { aviso, limit }) => {
            cmd_aviso(&db_path, aviso.as_deref(), limit, cli.json)
        }
        Some(Commands::Watch { action }) => watch::run(&db_path, action, cli.json),
        Some(Commands::Changes { nif, days, limit }) => {
            watch::changes(&db_path, nif.as_deref(), days, limit as usize, cli.json)
        }
        Some(Commands::Doctor { deep }) => return cmd_doctor(&db_path, deep, cli.json),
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
            full,
            if_changed_from,
            from_source,
            cache_dir,
            output,
            base_years,
            igf_years,
            bf_years,
            eu_fts_years,
            consignacao_years,
            skip_gleif,
            skip_bpstat,
            skip_ine_municipais,
            only_explicit_licenses,
            bundle_dir,
        }) => {
            let defaults = BuildOptions::for_snapshot(full);
            let opts = BuildOptions {
                output_db: output.unwrap_or(db_path),
                cache_dir: cache_dir.unwrap_or_else(default_cache_dir),
                from_source,
                base_years: base_years.unwrap_or(defaults.base_years),
                igf_years: igf_years.unwrap_or(defaults.igf_years),
                bf_years: bf_years.unwrap_or(defaults.bf_years),
                eu_fts_years: eu_fts_years.unwrap_or(defaults.eu_fts_years),
                consignacao_years: consignacao_years.unwrap_or(defaults.consignacao_years),
                include_gleif: !skip_gleif,
                include_bpstat: !skip_bpstat,
                include_ine_municipais: !skip_ine_municipais,
                only_explicit_licenses,
            };
            cmd_build(&opts, bundle_dir, if_changed_from, cli.json)
        }
        Some(Commands::Mcp) => mcp::run_mcp_stdio(&db_path),
        Some(Commands::Tui { query }) => tui::run_tui(&db_path, query),
        Some(Commands::Serve {
            host,
            port,
            watch,
            watch_edit,
        }) => serve::run_serve(&db_path, &host, port, watch, watch_edit),
        None => {
            if let Some(nif) = cli.nif_shortcut {
                cmd_lookup(&db_path, &nif, cli.limit, cli.json, cli.vies, cli.ine_cae)
            } else {
                eprintln!(
                    "Uso: nifrs <NIF> | nifrs analyze <NIF> | nifrs report <NIF> | nifrs sector [CAE] | nifrs region [CONCELHO] | nifrs tui [pesquisa] | nifrs search [nome] | nifrs compare <NIF1> <NIF2> | nifrs batch [ficheiro] | nifrs top <fonte> | nifrs serve | nifrs status | nifrs doctor | nifrs watch | nifrs changes | nifrs update | nifrs build | nifrs mcp"
                );
                eprintln!("Executa `nifrs --help` para ver todas as opções.");
                Ok(())
            }
        }
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if as_json {
                eprintln!("{}", serde_json::json!({"error": e.to_string()}));
            } else {
                eprintln!("Erro: {e}");
            }
            ExitCode::FAILURE
        }
    }
}

fn cmd_lookup(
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

fn cmd_analyze(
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

fn cmd_report(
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

fn cmd_sector(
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

fn cmd_region(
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
fn cmd_search(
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

fn cmd_compare(db_path: &Path, nifs: &[String], as_json: bool) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    let items = db.compare_nifs(nifs)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&items)?);
    } else {
        format::print_comparison(&items);
    }
    Ok(())
}

fn cmd_batch(
    db_path: &Path,
    input: Option<PathBuf>,
    out_format: &str,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let content = match input {
        Some(path) if path.as_os_str() != "-" => fs::read_to_string(&path)?,
        _ => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf)?;
            buf
        }
    };
    let raw_nifs = parse_batch_input(&content);
    if raw_nifs.is_empty() {
        return Err(nifrs_core::error::NifrsError::Other(
            "Nenhum NIF encontrado na entrada.".into(),
        ));
    }

    let db = Database::open_readonly(db_path)?;
    let rows = db.batch_summaries(&raw_nifs)?;

    let effective_fmt = if as_json { "json" } else { out_format.trim() };
    match effective_fmt.to_lowercase().as_str() {
        "json" => println!("{}", serde_json::to_string_pretty(&rows)?),
        "table" => format::print_batch_table(&rows),
        "csv" => print!("{}", format::format_batch_csv(&rows)),
        other => {
            return Err(nifrs_core::error::NifrsError::Other(format!(
                "Formato inválido '{other}'. Valores válidos: csv, table, json"
            )));
        }
    }
    Ok(())
}

/// Extrai NIFs de texto livre (um por linha) ou CSV RFC 4180 (respeita aspas, separadores dentro
/// de campos entre aspas e registos multilinha; deteta cabeçalho `nif`/`nipc`).
fn parse_batch_input(raw: &str) -> Vec<String> {
    let cleaned = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let first_non_empty = cleaned.lines().map(str::trim).find(|l| !l.is_empty());
    let Some(first_line) = first_non_empty else {
        return Vec::new();
    };

    let sep = detect_csv_delimiter(first_line);
    let records = parse_csv_records(cleaned, sep);
    let mut iter = records
        .into_iter()
        .filter(|row| row.iter().any(|c| !c.trim().is_empty()));
    let Some(first_cols) = iter.next() else {
        return Vec::new();
    };

    let mut nif_col_idx: Option<usize> = None;
    let is_header = first_cols.iter().enumerate().any(|(idx, col)| {
        let low = col.trim().to_lowercase();
        if matches!(
            low.as_str(),
            "nif" | "nipc" | "nif_entidade" | "entidade_nif" | "tax_id"
        ) {
            nif_col_idx = Some(idx);
            true
        } else {
            false
        }
    });

    let mut out = Vec::new();
    if !is_header && let Some(tok) = extract_row_nif(&first_cols, nif_col_idx) {
        out.push(tok);
    }
    for cols in iter {
        if let Some(tok) = extract_row_nif(&cols, nif_col_idx) {
            out.push(tok);
        }
    }
    out
}

/// Deteta o separador provável fora de aspas na primeira linha (prioridade `;`, `,`, `\t`).
fn detect_csv_delimiter(line: &str) -> char {
    let (mut semi, mut comma, mut tab) = (0usize, 0usize, 0usize);
    let mut in_quotes = false;
    for ch in line.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ';' if !in_quotes => semi += 1,
            ',' if !in_quotes => comma += 1,
            '\t' if !in_quotes => tab += 1,
            _ => {}
        }
    }
    if semi >= comma && semi >= tab && semi > 0 {
        ';'
    } else if tab > comma && tab > 0 {
        '\t'
    } else {
        ','
    }
}

/// Parser CSV compatível com RFC 4180 (aspas, aspas duplas escapadas `""` e quebras de linha entre aspas).
fn parse_csv_records(input: &str, sep: char) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else {
            match ch {
                '"' if field.trim().is_empty() => {
                    field.clear();
                    in_quotes = true;
                }
                c if c == sep => {
                    row.push(field.trim().to_string());
                    field.clear();
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(field.trim().to_string());
                    field.clear();
                    rows.push(std::mem::take(&mut row));
                }
                '\n' => {
                    row.push(field.trim().to_string());
                    field.clear();
                    rows.push(std::mem::take(&mut row));
                }
                other => field.push(other),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field.trim().to_string());
        rows.push(row);
    }
    rows
}

fn extract_row_nif(cols: &[String], preferred_idx: Option<usize>) -> Option<String> {
    if let Some(idx) = preferred_idx {
        return cols
            .get(idx)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
    }
    // Prefere primeira coluna que contenha 9 dígitos (ex.: "500391670" ou "PT500391670")
    for col in cols {
        let digits: String = col.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() == 9 {
            return Some(col.clone());
        }
    }
    cols.first()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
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

fn cmd_market(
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

fn cmd_aviso(
    path: &Path,
    text: Option<&str>,
    limit: usize,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(path)?;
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

fn cmd_indicators(path: &Path, nif: &str, as_json: bool) -> nifrs_core::error::Result<()> {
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

fn cmd_doctor(path: &Path, deep: bool, as_json: bool) -> ExitCode {
    let checked = Database::open_readonly(path).and_then(|db| db.diagnose(deep));
    let version = nifrs_core::VERSION;
    match checked {
        Ok(report) => {
            if as_json {
                println!("{}", serde_json::json!(report));
            } else {
                println!(
                    "nifrs {version} · {} · SQLite v{} · {}",
                    report.variant,
                    report.schema_version.unwrap_or_default(),
                    path.display()
                );
                println!(
                    "OK · {} entidades · {} fontes · pesquisa FTS5",
                    report.total_entities, report.sources
                );
                if deep {
                    println!("OK · PRAGMA quick_check");
                }
                for w in report.warnings {
                    println!("Aviso · {w}");
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            if as_json {
                println!(
                    "{}",
                    serde_json::json!({"ok":false,"version":version,"deep":deep,
                    "db_path":path,"error":e.to_string()})
                );
            } else {
                eprintln!("nifrs {version} · {}\nFalha · {e}", path.display());
            }
            ExitCode::FAILURE
        }
    }
}

fn cmd_status(db_path: &Path, as_json: bool) -> nifrs_core::error::Result<()> {
    let db = Database::open_readonly(db_path)?;
    let st = db.status_report()?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&st)?);
    } else {
        format::print_status(&st);
    }
    Ok(())
}

fn cmd_update(release_url: &str, db_path: &Path, as_json: bool) -> nifrs_core::error::Result<()> {
    let res = update_from_release(release_url, db_path)?;
    watch::after_update(db_path);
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
    if_changed_from: Option<PathBuf>,
    as_json: bool,
) -> nifrs_core::error::Result<()> {
    let report = if let Some(path) = if_changed_from {
        let previous = serde_json::from_slice(&fs::read(path)?)?;
        let Some(report) = build_if_changed(opts, &previous)? else {
            if as_json {
                println!("{}", serde_json::json!({"unchanged": true}));
            } else {
                println!("Sem alterações nas fontes. Mantidos os ficheiros existentes.");
            }
            return Ok(());
        };
        report
    } else {
        build_database(opts)?
    };
    watch::after_update(&opts.output_db);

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_batch_csv_with_header_and_plain_lines() {
        let csv = "\u{FEFF}empresa;nif;notas\nAlfa;500391670;ok\nBeta;PT 504615947;teste\n";
        assert_eq!(parse_batch_input(csv), vec!["500391670", "PT 504615947"]);

        // Respeita vírgulas e quebras de linha dentro de campos entre aspas
        let quoted_csv = "empresa,nif,notas\n\"Alfa, SA\",501373357,\"nota\nmultilinha\"\n\"Beta \"\"PT\"\", Lda\",500391670,ok\n";
        assert_eq!(
            parse_batch_input(quoted_csv),
            vec!["501373357", "500391670"]
        );

        let plain = "500391670\n\n504615947\n";
        assert_eq!(parse_batch_input(plain), vec!["500391670", "504615947"]);
    }
}
