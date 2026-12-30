//! A especificação OpenAPI segue os tipos que o nifrs serializa. Se um campo
//! mudar, o teste falha até a especificação ser regenerada e revista.
use std::fs;
use std::path::Path;

use schemars::generate::{SchemaGenerator, SchemaSettings};
use schemars::{JsonSchema, Schema};
use serde_json::{Map, Value};

use crate::bundle::UpdateResult;
use crate::ine_cae::{ConversaoCae, IneCae};
use crate::ingest::BuildReport;
use crate::query::*;
use crate::vies::ViesCheckResult;

fn schemas() -> Map<String, Value> {
    fn root<T: JsonSchema>(g: &mut SchemaGenerator) -> Schema {
        g.subschema_for::<T>()
    }
    let mut g = SchemaSettings::draft2020_12()
        .for_serialize()
        .with(|s| s.definitions_path = "/components/schemas".into())
        .into_generator();
    let roots = [
        ("Entity", root::<EntityProfile>(&mut g)),
        ("Analytics", root::<EntityAnalyticsReport>(&mut g)),
        ("Market", root::<Mercado>(&mut g)),
        ("Indicators", root::<Indicadores>(&mut g)),
        ("Status", root::<StatusReport>(&mut g)),
        ("Hits", root::<Vec<SearchHit>>(&mut g)),
        ("Comparison", root::<Vec<CompareEntityItem>>(&mut g)),
        ("Rankings", root::<RankingResult>(&mut g)),
        ("Sector", root::<SectorSummary>(&mut g)),
        ("Sectors", root::<Vec<SectorRankEntry>>(&mut g)),
        ("Region", root::<RegionSummary>(&mut g)),
        ("Regions", root::<Vec<RegionRankEntry>>(&mut g)),
        ("Vies", root::<ViesCheckResult>(&mut g)),
        ("Ine", root::<IneCae>(&mut g)),
        ("Conversion", root::<ConversaoCae>(&mut g)),
        ("Batch", root::<Vec<BatchEntityRow>>(&mut g)),
        ("Doctor", root::<Diagnosis>(&mut g)),
        ("Update", root::<UpdateResult>(&mut g)),
        ("Build", root::<BuildReport>(&mut g)),
        ("WatchList", root::<Vec<Watched>>(&mut g)),
        ("Changes", root::<Vec<Change>>(&mut g)),
        ("EntityCohort", root::<EntityCohort>(&mut g)),
        ("WatchPage", root::<WatchPage>(&mut g)),
        ("WatchSummary", root::<WatchSummary>(&mut g)),
        ("Concentration", root::<Concentracao>(&mut g)),
        ("FundingCall", root::<Aviso>(&mut g)),
        ("FundingOperation", root::<Operacao>(&mut g)),
        ("FundingCalls", root::<PesquisaAvisos>(&mut g)),
        ("PlannedFundingCalls", root::<PlanoAvisos>(&mut g)),
    ];
    let mut all = g.take_definitions(true);
    for (name, schema) in roots {
        // Um nome já usado por um tipo Rust fica com a definição completa.
        let own = Value::from(format!("#/components/schemas/{name}"));
        if schema.get("$ref") != Some(&own) {
            assert!(
                all.insert(name.to_owned(), schema.to_value()).is_none(),
                "Nome repetido em {name}"
            );
        }
    }
    all.values_mut().for_each(omit_nulls);
    all
}

/// O serde omite estes campos quando não há valor, por isso nunca saem a nulo.
fn omit_nulls(schema: &mut Value) {
    if let Some(items) = schema.as_array_mut() {
        items.iter_mut().for_each(omit_nulls);
        return;
    }
    let Some(object) = schema.as_object_mut() else {
        return;
    };
    let required = object.get("required").cloned().unwrap_or_default();
    if let Some(fields) = object.get_mut("properties").and_then(Value::as_object_mut) {
        for (name, field) in fields {
            let optional = !required
                .as_array()
                .is_some_and(|r| r.contains(&Value::from(name.as_str())));
            let Some(field) = field.as_object_mut().filter(|_| optional) else {
                continue;
            };
            if let Some(kinds) = field.get_mut("type").and_then(Value::as_array_mut) {
                kinds.retain(|k| k != "null");
                if let [only] = kinds.as_slice() {
                    let only = only.clone();
                    field.insert("type".into(), only);
                }
            }
            if let Some(options) = field.get_mut("anyOf").and_then(Value::as_array_mut) {
                options.retain(|o| o["type"] != "null");
                if let [Value::Object(only)] = options.as_slice() {
                    let only = only.clone();
                    field.remove("anyOf");
                    field.extend(only);
                }
            }
        }
    }
    object.values_mut().for_each(omit_nulls);
}

#[test]
fn openapi_matches_serialized_types() {
    let cli = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nifrs-cli");
    // O pacote nifrs-core publicado no crates.io não inclui a CLI.
    if !cli.try_exists().unwrap() {
        return;
    }
    let path = cli.join("src/openapi.json");
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("Falha ao ler {}: {e}", path.display()));
    let mut spec: Value = serde_json::from_str(&text).unwrap();
    let current = spec["components"]["schemas"].as_object_mut().unwrap();
    let mut next = schemas();
    // Respostas próprias do servidor HTTP e do MCP, mantidas à mão.
    for name in [
        "Error",
        "FundingCallNotFound",
        "FundingOperationNotFound",
        "Health",
        "NotFound",
        "Specification",
    ] {
        next.insert(name.into(), current[name].clone());
    }
    if *current == next {
        return;
    }
    *current = next;
    if std::env::var_os("NIFRS_UPDATE_CONTRACT").is_some() {
        fs::write(&path, serde_json::to_string_pretty(&spec).unwrap() + "\n").unwrap();
        return;
    }
    panic!(
        "Os tipos divergem de openapi.json. Repete com NIFRS_UPDATE_CONTRACT=1 e revê as diferenças."
    );
}
