//! Descrição dos comandos e opções, comparada entre versões por `scripts/contract.py`.

use std::fs;
use std::path::Path;

use clap::{Arg, Command, CommandFactory};
use serde_json::{Map, Value, json};

const CONTRACT: &str = "src/cli.json";

fn argument(arg: &Arg) -> Value {
    // Antes de `Command::build`, `num_args` só existe quando foi indicado.
    let values = arg
        .get_num_args()
        .unwrap_or_else(|| usize::from(arg.get_action().takes_values()).into());
    let long: Vec<_> = arg.get_long_and_visible_aliases().unwrap_or_default();
    let short: Vec<_> = arg.get_short_and_visible_aliases().unwrap_or_default();
    let default: Vec<_> = arg
        .get_default_values()
        .iter()
        .map(|value| value.to_string_lossy())
        .collect();
    let accepted: Vec<_> = arg
        .get_possible_values()
        .iter()
        .map(|value| value.get_name().to_owned())
        .collect();
    let mut item = Map::new();
    for (key, value, empty) in [
        ("long", json!(long), long.is_empty()),
        ("short", json!(short), short.is_empty()),
        ("default", json!(default), default.is_empty()),
        // `true` e `false` numa opção sem valor não são escolhas de quem a usa.
        (
            "values",
            json!(accepted),
            accepted.is_empty() || !values.takes_values(),
        ),
        (
            "delimiter",
            json!(arg.get_value_delimiter()),
            arg.get_value_delimiter().is_none(),
        ),
        ("required", json!(true), !arg.is_required_set()),
        ("global", json!(true), !arg.is_global_set()),
        ("hidden", json!(true), !arg.is_hide_set()),
    ] {
        if !empty {
            item.insert(key.into(), value);
        }
    }
    item.insert("min".into(), json!(values.min_values()));
    // Sem limite superior, o campo não aparece.
    if values.max_values() != usize::MAX {
        item.insert("max".into(), json!(values.max_values()));
    }
    Value::Object(item)
}

fn describe(command: &Command) -> Value {
    let (positionals, options): (Vec<&Arg>, Vec<&Arg>) =
        command.get_arguments().partition(|arg| arg.is_positional());
    let mut item = json!({
        "positionals": positionals.into_iter().map(argument).collect::<Vec<_>>(),
        "options": options.into_iter().map(argument).collect::<Vec<_>>(),
        "commands": command
            .get_subcommands()
            .map(|sub| (sub.get_name().to_owned(), describe(sub)))
            .collect::<Map<_, _>>(),
    });
    let aliases: Vec<_> = command.get_visible_aliases().collect();
    if !aliases.is_empty() {
        item["aliases"] = json!(aliases);
    }
    if command.is_hide_set() {
        item["hidden"] = json!(true);
    }
    item
}

#[test]
fn cli_matches_documented_commands() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(CONTRACT);
    let next = describe(&crate::Cli::command());
    let current = fs::read_to_string(&path)
        .ok()
        .map(|text| serde_json::from_str::<Value>(&text).unwrap());
    if current.as_ref() == Some(&next) {
        return;
    }
    if std::env::var_os("NIFRS_UPDATE_CONTRACT").is_some() {
        fs::write(&path, serde_json::to_string_pretty(&next).unwrap() + "\n").unwrap();
        return;
    }
    panic!(
        "Os comandos divergem de cli.json. Repete com NIFRS_UPDATE_CONTRACT=1 e revê as diferenças."
    );
}
