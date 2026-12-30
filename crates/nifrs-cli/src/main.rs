// Definidas antes dos módulos para substituírem as macros da biblioteca padrão,
// que entram em pânico quando o leitor fecha o pipe (por exemplo, com `head`).
macro_rules! print {
    ($($arg:tt)*) => { crate::emit(format_args!($($arg)*), "") };
}
macro_rules! println {
    () => { crate::emit(format_args!(""), "\n") };
    ($($arg:tt)*) => { crate::emit(format_args!($($arg)*), "\n") };
}

mod batch;
mod commands;
#[cfg(test)]
mod contrato;
mod format;
mod mcp;
mod serve;
mod tui;
mod watch;

use batch::cmd_batch;
use commands::{
    cmd_analyze, cmd_aviso, cmd_compare, cmd_indicators, cmd_lookup, cmd_market, cmd_operacao,
    cmd_region, cmd_report, cmd_search, cmd_sector, cmd_top,
};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use nifrs_core::bundle::{
    DEFAULT_RELEASE_BASE_URL, FULL_RELEASE_BASE_URL, create_bundle, update_from_release,
};
use nifrs_core::ingest::{BuildOptions, build_database, build_if_changed};
use nifrs_core::paths::{default_cache_dir, default_db_path};
use nifrs_core::query::{BeneficiariosPlano, Database};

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
    /// Lista todas as entidades de um setor, de um concelho ou de ambos, com valores por fonte em JSON
    Grupo {
        /// Prefixo CAE literal, com dois a cinco algarismos
        #[arg(long, required_unless_present = "concelho")]
        cae: Option<String>,
        /// Nome completo do concelho, sem distinguir maiúsculas ou acentos
        #[arg(long)]
        concelho: Option<String>,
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
        /// Inclui contagens de montantes em falta nos anúncios do BASE e nos fundos EU FTS
        #[arg(long)]
        cobertura: bool,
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
    /// Abre uma operação de financiamento e os montantes de cada participante identificado
    Operacao {
        /// Código completo da operação ou do projeto, incluindo sinais + e barras
        codigo: String,
    },
    /// Consulta aprovações do Portugal 2030 e PRR ou o plano do Portugal 2030 com --previstos
    Aviso {
        /// Código (ex.: MPr-2024-2 ou 01/C05-i14.01/2025) ou texto (ex.: "inovação produtiva"). Por omissão, lista os avisos mais recentes
        aviso: Option<String>,
        /// Pesquisa o Plano Anual de Avisos por ID, tema, programa ou região e compara aprovações anteriores
        #[arg(long)]
        previstos: bool,
        /// Início previsto a partir desta data, inclusive
        #[arg(long, requires = "previstos", value_name = "AAAA-MM-DD")]
        desde: Option<String>,
        /// Só previsões com participação deste NIF em edições com a mesma designação e os mesmos programas
        #[arg(long, requires = "previstos", value_name = "NIF")]
        beneficiario: Option<String>,
        /// Inclui a lista completa de beneficiários de cada edição em vez de três exemplos
        #[arg(long, requires = "previstos", conflicts_with = "beneficiario")]
        todos_beneficiarios: bool,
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
    /// Consulta entidades, avisos previstos (F2) e operações (F4) no terminal
    Tui {
        /// NIF ou pesquisa inicial. Com --previstos, ID, tema, programa ou região
        query: Option<String>,
        /// Começar no Plano Anual de Avisos do Portugal 2030
        #[arg(long)]
        previstos: bool,
        /// Início previsto a partir desta data, inclusive
        #[arg(long, requires = "previstos", value_name = "AAAA-MM-DD")]
        desde: Option<String>,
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
        Some(Commands::Grupo { cae, concelho }) => {
            commands::cmd_group(&db_path, cae.as_deref(), concelho.as_deref(), cli.json)
        }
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
        Some(Commands::Compare { nifs, cobertura }) => {
            cmd_compare(&db_path, &nifs, cli.json, cobertura)
        }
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
        Some(Commands::Operacao { codigo }) => cmd_operacao(&db_path, &codigo, cli.json),
        Some(Commands::Aviso {
            aviso,
            previstos,
            desde,
            beneficiario,
            todos_beneficiarios,
            limit,
        }) => cmd_aviso(
            &db_path,
            aviso.as_deref(),
            previstos,
            desde.as_deref(),
            if todos_beneficiarios {
                BeneficiariosPlano::Todos
            } else {
                beneficiario.as_deref().into()
            },
            limit,
            cli.json,
        ),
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
        Some(Commands::Tui {
            query,
            previstos,
            desde,
        }) => tui::run_tui(&db_path, query, previstos, desde),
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
