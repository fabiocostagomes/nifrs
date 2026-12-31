use clap::Subcommand;
use nifrs_core::error::{NifrsError, Result};
use nifrs_core::query::{Database, WatchFilter, WatchList, watch_path};
use serde_json::json;
use std::path::Path;
use std::process::{Command, Stdio};

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Começa a acompanhar uma entidade a partir da edição atual
    Add { nif: String },
    /// Lista as entidades acompanhadas
    List,
    /// Deixa de acompanhar a entidade e apaga o seu histórico local
    Remove { nif: String },
    /// Regista as diferenças em relação à última edição observada
    Sync,
    /// Resume todas as novidades por entidade, fonte e tipo nos últimos dias
    Summary {
        #[arg(long)]
        nif: Option<String>,
        #[arg(long, default_value_t = 7, value_parser = clap::value_parser!(u32).range(1..=36500))]
        days: u32,
    },
    /// Lê o histórico já registado, sem sincronizar. Aplica os filtros antes da paginação.
    History {
        #[arg(long)]
        nif: Option<String>,
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u32).range(1..=36500))]
        days: u32,
        /// Fonte observada (por exemplo base, prr ou pt2030)
        #[arg(long)]
        source: Option<String>,
        /// Tipo de novidade (por exemplo award, purchase ou changed)
        #[arg(long)]
        kind: Option<String>,
        /// Montante atual de referência mínimo, em cêntimos. Zero inclui registos sem valor.
        #[arg(long, default_value_t = 0)]
        min_cents: u64,
        /// Número de novidades iniciais a saltar
        #[arg(long, default_value_t = 0)]
        offset: usize,
        #[arg(long, default_value_t = 50, value_parser = clap::value_parser!(u32).range(1..=10000))]
        limit: u32,
    },
    /// Controla os avisos locais (por sincronização ou por semana UTC concluída)
    Notify {
        /// test envia um aviso de teste e deliver tenta entregar os avisos pendentes
        #[arg(default_value = "status", value_parser = ["status", "off", "on", "weekly", "test", "deliver"])]
        mode: String,
    },
}

pub fn run(db_path: &Path, action: Action, as_json: bool) -> Result<()> {
    if let Action::Notify { mode } = &action {
        match mode.as_str() {
            "test" => {
                send_notice("Teste local de notificações do nifrs")?;
                if as_json {
                    println!("{}", json!({"sent":true}));
                } else {
                    println!("Aviso de teste enviado ao sistema.");
                }
                return Ok(());
            }
            "deliver" => {
                let path = watch_path(db_path);
                let sent = path.try_exists()?
                    && WatchList::open(&path)?.deliver_pending(desktop_notice)?;
                if as_json {
                    println!("{}", json!({"sent":sent}));
                } else if sent {
                    println!("Aviso enviado ao sistema.");
                } else {
                    println!("Sem avisos a entregar agora.");
                }
                return Ok(());
            }
            _ => {}
        }
    }
    let path = watch_path(db_path);
    if matches!(action, Action::List) && !path.exists() {
        println!(
            "{}",
            if as_json {
                "[]"
            } else {
                "Sem entidades acompanhadas."
            }
        );
        return Ok(());
    }
    let create = matches!(&action, Action::Add { .. })
        || matches!(&action,Action::Notify {mode} if mode == "on" || mode == "weekly");
    let mut list = if !create && !path.try_exists()? {
        WatchList::open(Path::new(":memory:"))?
    } else if matches!(&action, Action::History { .. }) {
        WatchList::open_readonly(&path)?
    } else {
        WatchList::open(&path)?
    };
    match action {
        Action::Add { nif } => {
            let added = list.add(&Database::open_readonly(db_path)?, &nif)?;
            if as_json {
                println!("{}", json!({"added":added}));
            } else if added {
                println!("Entidade adicionada. A edição atual serve de referência.");
            } else {
                println!("A entidade já está na lista.");
            }
        }
        Action::Remove { nif } => {
            let removed = list.remove(&nif)?;
            if as_json {
                println!("{}", json!({"removed":removed}));
            } else if removed {
                println!("Entidade e histórico removidos.");
            } else {
                println!("A entidade não estava na lista.");
            }
        }
        Action::List => {
            let items = list.list()?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&items)?);
            } else if items.is_empty() {
                println!("Sem entidades acompanhadas.");
            } else {
                for item in items {
                    println!("{}  {}  ·  desde {}", item.nif, item.name, item.since);
                }
            }
        }
        Action::Notify { mode } => {
            configure(&mut list, db_path, &mode)?;
            let mode = list.notification_mode()?;
            if as_json {
                println!("{}", json!({"mode":mode}));
            } else {
                let description = match mode.as_str() {
                    "on" => "após cada sincronização com novidades",
                    "weekly" => {
                        "resumo semanal na primeira entrega ou sincronização após segunda-feira às 00h UTC"
                    }
                    _ => "desligadas",
                };
                println!("Notificações locais · {description}");
            }
        }
        Action::History {
            nif,
            days,
            source,
            kind,
            min_cents,
            offset,
            limit,
        } => {
            let page = list.page(
                &WatchFilter {
                    nif,
                    source,
                    kind,
                    days: Some(days),
                    min_cents: Some(min_cents),
                    offset: Some(offset),
                },
                limit as usize,
            )?;
            if as_json {
                println!("{}", serde_json::to_string(&page)?);
            } else {
                println!(
                    "Últimos {days} dias · {} novidades · {} nesta página",
                    page.summary.total,
                    page.changes.len()
                );
                for entry in page.changes {
                    println!(
                        "{}  {} · {} · {} · {}",
                        entry.detected_at,
                        entry.nif,
                        entry.source,
                        entry.key,
                        label(&entry.kind)
                    );
                }
            }
        }
        Action::Summary { nif, days } => {
            if path.exists() {
                sync(&mut list, db_path)?;
            }
            let report = list.summary(nif.as_deref(), days)?;
            if as_json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Últimos {days} dias · {} novidades", report.total);
                for group in report.groups {
                    println!(
                        "{}  {} · {} · {} · {}",
                        group.nif,
                        group.name,
                        group.source,
                        label(&group.kind),
                        group.count
                    );
                }
            }
        }
        Action::Sync => {
            let count = sync(&mut list, db_path)?;
            if as_json {
                println!("{}", json!({"changes":count}));
            } else {
                println!("{count} novidades registadas.");
            }
        }
    }
    Ok(())
}

pub fn after_update(path: &Path) {
    if watch_path(path).is_file()
        && let Err(e) =
            WatchList::open(&watch_path(path)).and_then(|mut list| sync(&mut list, path))
    {
        eprintln!(
            "Aviso · Não foi possível atualizar o histórico ({e}). Repete com `nifrs watch sync`."
        );
    }
}

pub fn changes(
    path: &Path,
    nif: Option<&str>,
    days: u32,
    limit: usize,
    as_json: bool,
) -> Result<()> {
    let history = watch_path(path);
    let entries = if history.exists() {
        let mut list = WatchList::open(&history)?;
        sync(&mut list, path)?;
        list.changes(nif, days, limit)?
    } else {
        Vec::new()
    };
    if as_json {
        println!("{}", serde_json::to_string_pretty(&entries)?);
    } else if entries.is_empty() {
        println!(
            "Sem novidades neste período. Usa `nifrs watch add <NIF>` para acompanhar uma entidade."
        );
    } else {
        for entry in entries {
            let kind = label(&entry.kind);
            println!(
                "{}  {} · {} · {} · {}",
                entry.detected_at, entry.nif, entry.source, entry.key, kind
            );
            if let Some(before) = entry.previous {
                println!("  Antes  {before}");
            }
            println!("  Agora  {}", entry.current);
        }
    }
    Ok(())
}

fn label(kind: &str) -> &'static str {
    match kind {
        "award" => "nova adjudicação como fornecedor",
        "purchase" => "novo contrato como comprador",
        "contract" => "novo contrato",
        "contract_changed" => "contrato alterado",
        "amendment" => "modificação contratual",
        "indicator_added" => "novo indicador",
        "indicator_changed" => "indicador alterado",
        "changed" => "registo alterado",
        _ => "observado pela primeira vez",
    }
}

pub(crate) fn configure(list: &mut WatchList, db_path: &Path, mode: &str) -> Result<()> {
    if mode != "status" && mode != list.notification_mode()? {
        if mode != "off" {
            // Um aviso novo nunca inclui novidades anteriores à ativação.
            list.sync(&Database::open_readonly(db_path)?)?;
        }
        list.set_notifications(mode)?;
    }
    Ok(())
}

pub(crate) fn sync(list: &mut WatchList, path: &Path) -> Result<usize> {
    let count = list.sync(&Database::open_readonly(path)?)?;
    if let Err(e) = list.deliver_pending(desktop_notice) {
        eprintln!("Aviso · Notificação pendente ({e}). Nova tentativa na próxima sincronização.");
    }
    Ok(count)
}

// Apenas contagens. Não passar dados das entidades a processos externos.
fn desktop_notice(count: usize, entities: usize) -> Result<()> {
    send_notice(&format!("Novidades · {count}  |  Entidades · {entities}"))
}

fn send_notice(message: &str) -> Result<()> {
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut cmd = Command::new("osascript");
        cmd.args([
            "-e",
            &format!(r#"display notification "{message}" with title "nifrs""#),
        ]);
        cmd
    };
    #[cfg(target_os = "windows")]
    let mut command = {
        let mut cmd = Command::new("powershell.exe");
        cmd.args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &format!(
                "$ErrorActionPreference = 'Stop'; Add-Type -AssemblyName System.Windows.Forms; \
                 $n = New-Object System.Windows.Forms.NotifyIcon; try {{ \
                 $n.Icon = [System.Drawing.SystemIcons]::Information; $n.Visible = $true; \
                 $n.ShowBalloonTip(3000, 'nifrs', '{message}', 'Info'); Start-Sleep 3 \
                 }} finally {{ $n.Dispose() }}"
            ),
        ]);
        cmd
    };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut command = {
        let mut cmd = Command::new("notify-send");
        cmd.args(["--app-name=nifrs", "nifrs", message]);
        cmd
    };
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let start = std::time::Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return if status.success() {
                Ok(())
            } else {
                Err(NifrsError::Other(format!(
                    "serviço de notificações indisponível ({status})"
                )))
            };
        }
        if start.elapsed() >= std::time::Duration::from_secs(8) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(NifrsError::Other("tempo de espera excedido".into()));
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}
