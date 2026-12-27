use clap::Subcommand;
use nifrs_core::error::Result;
use nifrs_core::query::{Database, WatchList, watch_path};
use serde_json::json;
use std::path::Path;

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
}

pub fn run(db_path: &Path, action: Action, as_json: bool) -> Result<()> {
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
    let mut list = WatchList::open(&path)?;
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
        Action::Sync => {
            let count = list.sync(&Database::open_readonly(db_path)?)?;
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
        && let Err(e) = WatchList::open(&watch_path(path))
            .and_then(|mut list| list.sync(&Database::open_readonly(path)?))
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
        list.sync(&Database::open_readonly(path)?)?;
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
            let kind = if entry.previous.is_some() {
                "alterado"
            } else {
                "observado pela primeira vez"
            };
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
