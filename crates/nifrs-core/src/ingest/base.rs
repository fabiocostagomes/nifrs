use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use rusqlite::{Connection, Statement, params};
use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use zip::ZipArchive;

use crate::error::{NifrsError, Result};
use crate::ingest::common::{EntityUpsertCache, IngestStats};
use crate::nif::{
    NifParseOutcome, clean_entity_name, parse_collective_nif, redact_personal_nifs_cow,
    redact_personal_nifs_in_text,
};

#[derive(Debug, Deserialize)]
struct BaseEntidadeRaw {
    #[serde(rename = "nifEntidade")]
    nif_entidade: Option<String>,
    #[serde(rename = "desigEntidade")]
    desig_entidade: Option<String>,
    #[serde(rename = "numContratos")]
    num_contratos: Option<i64>,
    #[serde(rename = "totAdjudicatario")]
    tot_adjudicatario: Option<i64>,
    #[serde(rename = "totValorContratIni")]
    tot_valor_contrat_ini: Option<f64>,
    #[serde(rename = "totAdjudicante")]
    tot_adjudicante: Option<i64>,
    #[serde(rename = "totAdjudicanteValorContratIni")]
    tot_adjudicante_valor_contrat_ini: Option<f64>,
    #[serde(rename = "descPais")]
    desc_pais: Option<String>,
}

/// Faz ingestão em streaming do array JSON `entidades.json` do Portal BASE.
pub fn ingest_base_entidades(conn: &mut Connection, path: &Path) -> Result<IngestStats> {
    let file = File::open(path)?;
    let reader = BufReader::with_capacity(256 * 1024, file);
    let mut de = serde_json::Deserializer::from_reader(reader);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let mut entity_cache = EntityUpsertCache::new(&tx)?;
        let mut stmt_base = tx.prepare(
            r#"
            INSERT OR REPLACE INTO base_entidades_resumo (
                nif, designacao, num_contratos, tot_adjudicatario, tot_valor_adjudicatario,
                tot_adjudicante, tot_valor_adjudicante, pais
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
        )?;

        struct EntidadesVisitor<'a, 'b> {
            entity_cache: &'a mut EntityUpsertCache<'b>,
            stmt_base: &'a mut Statement<'b>,
            stats: &'a mut IngestStats,
            db_err: &'a mut Option<NifrsError>,
        }

        impl<'de> Visitor<'de> for EntidadesVisitor<'_, '_> {
            type Value = ();

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("array JSON de entidades do Portal BASE")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<(), A::Error> {
                while let Some(row) = seq.next_element::<BaseEntidadeRaw>()? {
                    self.stats.rows_total += 1;
                    let raw_nif = row.nif_entidade.as_deref().unwrap_or("");
                    match parse_collective_nif(raw_nif) {
                        NifParseOutcome::Accepted { nif, kind } => {
                            let desig =
                                clean_entity_name(row.desig_entidade.as_deref().unwrap_or(""));
                            let res = self
                                .stmt_base
                                .execute(params![
                                    &nif,
                                    &desig,
                                    row.num_contratos.unwrap_or(0),
                                    row.tot_adjudicatario.unwrap_or(0),
                                    row.tot_valor_contrat_ini.unwrap_or(0.0),
                                    row.tot_adjudicante.unwrap_or(0),
                                    row.tot_adjudicante_valor_contrat_ini.unwrap_or(0.0),
                                    row.desc_pais,
                                ])
                                .map_err(NifrsError::from)
                                .and_then(|_| {
                                    self.entity_cache.upsert_clean(
                                        &nif,
                                        kind,
                                        &desig,
                                        "base_entidades",
                                        15,
                                    )
                                });
                            if let Err(e) = res {
                                *self.db_err = Some(e);
                                return Ok(());
                            }
                            self.stats.rows_kept += 1;
                        }
                        NifParseOutcome::FilteredPersonal => self.stats.rows_filtered_rgpd += 1,
                        NifParseOutcome::InvalidOrNonPt => {}
                    }
                }
                Ok(())
            }
        }

        let mut db_err = None;
        let visitor = EntidadesVisitor {
            entity_cache: &mut entity_cache,
            stmt_base: &mut stmt_base,
            stats: &mut stats,
            db_err: &mut db_err,
        };
        de.deserialize_seq(visitor)?;
        if let Some(err) = db_err {
            return Err(err);
        }
    }
    tx.commit()?;
    Ok(stats)
}

#[derive(Debug, Deserialize)]
struct BasePartyRaw {
    #[serde(rename = "nifEntContrato")]
    nif_ent_contrato: Option<String>,
    #[serde(rename = "descEntContrato")]
    desc_ent_contrato: Option<String>,
    #[serde(rename = "adjudicatarioPME")]
    adjudicatario_pme: Option<String>,
    #[serde(rename = "NUTsDesc")]
    nuts_desc: Option<String>,
}

/// Desserializadores tipados sem `serde_json::Value` para os campos heterogéneos do Portal BASE.
#[derive(Debug, Default)]
struct FlexString(Option<String>);

impl<'de> Deserialize<'de> for FlexString {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct FlexStringVisitor;
        impl<'de> Visitor<'de> for FlexStringVisitor {
            type Value = FlexString;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("string, número ou nulo")
            }
            fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
                let t = v.trim();
                Ok(FlexString((!t.is_empty()).then(|| t.to_string())))
            }
            fn visit_i64<E>(self, v: i64) -> std::result::Result<Self::Value, E> {
                Ok(FlexString(Some(v.to_string())))
            }
            fn visit_u64<E>(self, v: u64) -> std::result::Result<Self::Value, E> {
                Ok(FlexString(Some(v.to_string())))
            }
            fn visit_f64<E>(self, v: f64) -> std::result::Result<Self::Value, E> {
                Ok(FlexString(
                    serde_json::Number::from_f64(v).map(|n| n.to_string()),
                ))
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(FlexString(None))
            }
            fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(FlexString(None))
            }
            fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(FlexString(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(FlexString(None))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(FlexString(None))
            }
        }
        deserializer.deserialize_any(FlexStringVisitor)
    }
}

#[derive(Debug, Default)]
struct FlexI64(Option<i64>);

impl<'de> Deserialize<'de> for FlexI64 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct FlexI64Visitor;
        impl<'de> Visitor<'de> for FlexI64Visitor {
            type Value = FlexI64;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("inteiro, string ou nulo")
            }
            fn visit_i64<E>(self, v: i64) -> std::result::Result<Self::Value, E> {
                Ok(FlexI64(Some(v)))
            }
            fn visit_u64<E>(self, v: u64) -> std::result::Result<Self::Value, E> {
                Ok(FlexI64(i64::try_from(v).ok()))
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                Ok(FlexI64(None))
            }
            fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
                Ok(FlexI64(v.trim().parse::<i64>().ok()))
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(FlexI64(None))
            }
            fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(FlexI64(None))
            }
            fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(FlexI64(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(FlexI64(None))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(FlexI64(None))
            }
        }
        deserializer.deserialize_any(FlexI64Visitor)
    }
}

#[derive(Debug, Default)]
struct FlexF64(Option<f64>);

impl<'de> Deserialize<'de> for FlexF64 {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct FlexF64Visitor;
        impl<'de> Visitor<'de> for FlexF64Visitor {
            type Value = FlexF64;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("número, string numérica PT ou nulo")
            }
            fn visit_f64<E>(self, v: f64) -> std::result::Result<Self::Value, E> {
                Ok(FlexF64(Some(v)))
            }
            fn visit_i64<E>(self, v: i64) -> std::result::Result<Self::Value, E> {
                Ok(FlexF64(Some(v as f64)))
            }
            fn visit_u64<E>(self, v: u64) -> std::result::Result<Self::Value, E> {
                Ok(FlexF64(Some(v as f64)))
            }
            fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
                Ok(FlexF64(crate::nif::parse_pt_number(v)))
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(FlexF64(None))
            }
            fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(FlexF64(None))
            }
            fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(FlexF64(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(FlexF64(None))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(FlexF64(None))
            }
        }
        deserializer.deserialize_any(FlexF64Visitor)
    }
}

/// Conta o comprimento de um array JSON sem alocar nem construir `serde_json::Value` para os elementos.
#[derive(Debug, Default)]
struct ArrayLenOpt(Option<i64>);

impl<'de> Deserialize<'de> for ArrayLenOpt {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct ArrayLenVisitor;
        impl<'de> Visitor<'de> for ArrayLenVisitor {
            type Value = ArrayLenOpt;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("array JSON opcional")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut count = 0i64;
                while seq.next_element::<IgnoredAny>()?.is_some() {
                    count += 1;
                }
                Ok(ArrayLenOpt((count > 0).then_some(count)))
            }
            fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(ArrayLenOpt(None))
            }
            fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(ArrayLenOpt(None))
            }
            fn visit_str<E>(self, _: &str) -> std::result::Result<Self::Value, E> {
                Ok(ArrayLenOpt(None))
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(ArrayLenOpt(None))
            }
            fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
                Ok(ArrayLenOpt(None))
            }
            fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
                Ok(ArrayLenOpt(None))
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                Ok(ArrayLenOpt(None))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(ArrayLenOpt(None))
            }
        }
        deserializer.deserialize_any(ArrayLenVisitor)
    }
}

/// String única ou lista JSON de strings (até 3 distintas unidas por `" ; "`), sem `serde_json::Value`.
#[derive(Debug, Default)]
struct FlexStringList(Option<String>);

impl<'de> Deserialize<'de> for FlexStringList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct ListItem(Option<String>);
        impl<'de> Deserialize<'de> for ListItem {
            fn deserialize<D: Deserializer<'de>>(
                deserializer: D,
            ) -> std::result::Result<Self, D::Error> {
                struct ItemVis;
                impl<'de> Visitor<'de> for ItemVis {
                    type Value = ListItem;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("string ou objeto CPV")
                    }
                    fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
                        let t = v.trim();
                        Ok(ListItem((!t.is_empty()).then(|| t.to_string())))
                    }
                    fn visit_map<A: MapAccess<'de>>(
                        self,
                        mut map: A,
                    ) -> std::result::Result<Self::Value, A::Error> {
                        let mut id: Option<String> = None;
                        let mut desc: Option<String> = None;
                        while let Some(k) = map.next_key::<String>()? {
                            match k.as_str() {
                                "cpvID" => id = map.next_value::<OptStrOnly>()?.0,
                                "cpvdescricao" => desc = map.next_value::<OptStrOnly>()?.0,
                                _ => {
                                    let _ = map.next_value::<IgnoredAny>()?;
                                }
                            }
                        }
                        let val = match (id, desc) {
                            (Some(i), Some(d)) => Some(format!("{i} - {d}")),
                            (Some(i), None) => Some(i),
                            (None, Some(d)) => Some(d),
                            (None, None) => None,
                        };
                        Ok(ListItem(val))
                    }
                    fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                        Ok(ListItem(None))
                    }
                    fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                        Ok(ListItem(None))
                    }
                    fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                        Ok(ListItem(None))
                    }
                    fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
                        Ok(ListItem(None))
                    }
                    fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
                        Ok(ListItem(None))
                    }
                    fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                        Ok(ListItem(None))
                    }
                    fn visit_seq<A: SeqAccess<'de>>(
                        self,
                        mut seq: A,
                    ) -> std::result::Result<Self::Value, A::Error> {
                        while seq.next_element::<IgnoredAny>()?.is_some() {}
                        Ok(ListItem(None))
                    }
                }
                deserializer.deserialize_any(ItemVis)
            }
        }

        struct ListVis;
        impl<'de> Visitor<'de> for ListVis {
            type Value = FlexStringList;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("string ou lista de strings")
            }
            fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
                let t = v.trim();
                Ok(FlexStringList((!t.is_empty()).then(|| t.to_string())))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut parts: Vec<String> = Vec::new();
                while let Some(item) = seq.next_element::<ListItem>()? {
                    if let Some(val) = item.0
                        && !parts.contains(&val)
                    {
                        parts.push(val);
                        if parts.len() >= 3 {
                            while seq.next_element::<IgnoredAny>()?.is_some() {}
                            break;
                        }
                    }
                }
                Ok(FlexStringList(
                    (!parts.is_empty()).then(|| parts.join(" ; ")),
                ))
            }
            fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(FlexStringList(None))
            }
            fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(FlexStringList(None))
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(FlexStringList(None))
            }
            fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
                Ok(FlexStringList(None))
            }
            fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
                Ok(FlexStringList(None))
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                Ok(FlexStringList(None))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(FlexStringList(None))
            }
        }
        deserializer.deserialize_any(ListVis)
    }
}

/// Aceita apenas string JSON (ignora qualquer outro tipo como `None`), replicando `.as_str()`.
#[derive(Debug, Default)]
struct OptStrOnly(Option<String>);

impl<'de> Deserialize<'de> for OptStrOnly {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct Vis;
        impl<'de> Visitor<'de> for Vis {
            type Value = OptStrOnly;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("string JSON opcional")
            }
            fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
                Ok(OptStrOnly(Some(v.to_string())))
            }
            fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(OptStrOnly(None))
            }
            fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(OptStrOnly(None))
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(OptStrOnly(None))
            }
            fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
                Ok(OptStrOnly(None))
            }
            fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
                Ok(OptStrOnly(None))
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                Ok(OptStrOnly(None))
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(OptStrOnly(None))
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(OptStrOnly(None))
            }
        }
        deserializer.deserialize_any(Vis)
    }
}

/// Representação tipada de `CPV` (string, objeto `{cpvID, cpvdescricao}` ou array de ambos),
/// servindo simultaneamente a ficha resumida (até 3 itens) e a indexação completa em `base_contrato_cpv`.
#[derive(Debug)]
enum CpvEntry {
    Text(String),
    Obj {
        id: Option<String>,
        desc: Option<String>,
    },
}

#[derive(Debug, Default)]
struct CpvField {
    is_array: bool,
    entries: Vec<CpvEntry>,
}

impl CpvField {
    fn to_summary_string(&self) -> Option<String> {
        if self.entries.is_empty() {
            return None;
        }
        if !self.is_array {
            return match &self.entries[0] {
                CpvEntry::Text(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                _ => None,
            };
        }
        let mut parts: Vec<String> = Vec::new();
        for entry in &self.entries {
            let candidate = match entry {
                CpvEntry::Text(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
                CpvEntry::Obj { id, desc } => match (id.as_deref(), desc.as_deref()) {
                    (Some(i), Some(d)) => Some(format!("{i} - {d}")),
                    (Some(i), None) => Some(i.to_string()),
                    (None, Some(d)) => Some(d.to_string()),
                    (None, None) => None,
                },
                _ => None,
            };
            if let Some(val) = candidate
                && !parts.contains(&val)
            {
                parts.push(val);
                if parts.len() >= 3 {
                    break;
                }
            }
        }
        (!parts.is_empty()).then(|| parts.join(" ; "))
    }
}

impl<'de> Deserialize<'de> for CpvField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct EntryWrap(Option<CpvEntry>);
        impl<'de> Deserialize<'de> for EntryWrap {
            fn deserialize<D: Deserializer<'de>>(
                deserializer: D,
            ) -> std::result::Result<Self, D::Error> {
                struct Vis;
                impl<'de> Visitor<'de> for Vis {
                    type Value = EntryWrap;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("string ou objeto CPV")
                    }
                    fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
                        Ok(EntryWrap(Some(CpvEntry::Text(v.to_string()))))
                    }
                    fn visit_map<A: MapAccess<'de>>(
                        self,
                        mut map: A,
                    ) -> std::result::Result<Self::Value, A::Error> {
                        let mut id = None;
                        let mut desc = None;
                        while let Some(k) = map.next_key::<String>()? {
                            match k.as_str() {
                                "cpvID" => id = map.next_value::<OptStrOnly>()?.0,
                                "cpvdescricao" => desc = map.next_value::<OptStrOnly>()?.0,
                                _ => {
                                    let _ = map.next_value::<IgnoredAny>()?;
                                }
                            }
                        }
                        Ok(EntryWrap(Some(CpvEntry::Obj { id, desc })))
                    }
                    fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                        Ok(EntryWrap(None))
                    }
                    fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                        Ok(EntryWrap(None))
                    }
                    fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                        Ok(EntryWrap(None))
                    }
                    fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
                        Ok(EntryWrap(None))
                    }
                    fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
                        Ok(EntryWrap(None))
                    }
                    fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                        Ok(EntryWrap(None))
                    }
                    fn visit_seq<A: SeqAccess<'de>>(
                        self,
                        mut seq: A,
                    ) -> std::result::Result<Self::Value, A::Error> {
                        while seq.next_element::<IgnoredAny>()?.is_some() {}
                        Ok(EntryWrap(None))
                    }
                }
                deserializer.deserialize_any(Vis)
            }
        }

        struct FieldVis;
        impl<'de> Visitor<'de> for FieldVis {
            type Value = CpvField;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("campo CPV (string, objeto ou array)")
            }
            fn visit_str<E>(self, v: &str) -> std::result::Result<Self::Value, E> {
                Ok(CpvField {
                    is_array: false,
                    entries: vec![CpvEntry::Text(v.to_string())],
                })
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut id = None;
                let mut desc = None;
                while let Some(k) = map.next_key::<String>()? {
                    match k.as_str() {
                        "cpvID" => id = map.next_value::<OptStrOnly>()?.0,
                        "cpvdescricao" => desc = map.next_value::<OptStrOnly>()?.0,
                        _ => {
                            let _ = map.next_value::<IgnoredAny>()?;
                        }
                    }
                }
                Ok(CpvField {
                    is_array: false,
                    entries: vec![CpvEntry::Obj { id, desc }],
                })
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut entries = Vec::new();
                while let Some(w) = seq.next_element::<EntryWrap>()? {
                    if let Some(e) = w.0 {
                        entries.push(e);
                    }
                }
                Ok(CpvField {
                    is_array: true,
                    entries,
                })
            }
            fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(CpvField::default())
            }
            fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(CpvField::default())
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(CpvField::default())
            }
            fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
                Ok(CpvField::default())
            }
            fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
                Ok(CpvField::default())
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                Ok(CpvField::default())
            }
        }
        deserializer.deserialize_any(FieldVis)
    }
}

/// Conta o total de entidades convidadas e extrai apenas as portuguesas (`AliasPais == "PRT"`)
/// sem alocar árvores `serde_json::Value`.
#[derive(Debug)]
struct ConvidadoPrt {
    nipc: String,
    entidade: Option<String>,
}

#[derive(Debug, Default)]
struct ConvidadosField {
    count: Option<i64>,
    prt: Vec<ConvidadoPrt>,
}

impl<'de> Deserialize<'de> for ConvidadosField {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        struct RawEntry(Option<ConvidadoPrt>);
        impl<'de> Deserialize<'de> for RawEntry {
            fn deserialize<D: Deserializer<'de>>(
                deserializer: D,
            ) -> std::result::Result<Self, D::Error> {
                struct EntryVis;
                impl<'de> Visitor<'de> for EntryVis {
                    type Value = RawEntry;
                    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                        f.write_str("objeto entidade convidada")
                    }
                    fn visit_map<A: MapAccess<'de>>(
                        self,
                        mut map: A,
                    ) -> std::result::Result<Self::Value, A::Error> {
                        let mut is_prt = false;
                        let mut nipc: Option<String> = None;
                        let mut entidade: Option<String> = None;
                        while let Some(k) = map.next_key::<String>()? {
                            match k.as_str() {
                                "AliasPais" => {
                                    is_prt =
                                        map.next_value::<OptStrOnly>()?.0.as_deref() == Some("PRT");
                                }
                                "NIPCEntidade" => {
                                    nipc = map.next_value::<FlexString>()?.0;
                                }
                                "Entidade" => {
                                    entidade = map.next_value::<OptStrOnly>()?.0;
                                }
                                _ => {
                                    let _ = map.next_value::<IgnoredAny>()?;
                                }
                            }
                        }
                        if is_prt {
                            Ok(RawEntry(Some(ConvidadoPrt {
                                nipc: nipc.unwrap_or_default(),
                                entidade,
                            })))
                        } else {
                            Ok(RawEntry(None))
                        }
                    }
                    fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                        Ok(RawEntry(None))
                    }
                    fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                        Ok(RawEntry(None))
                    }
                    fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                        Ok(RawEntry(None))
                    }
                    fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
                        Ok(RawEntry(None))
                    }
                    fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
                        Ok(RawEntry(None))
                    }
                    fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                        Ok(RawEntry(None))
                    }
                    fn visit_str<E>(self, _: &str) -> std::result::Result<Self::Value, E> {
                        Ok(RawEntry(None))
                    }
                    fn visit_seq<A: SeqAccess<'de>>(
                        self,
                        mut seq: A,
                    ) -> std::result::Result<Self::Value, A::Error> {
                        while seq.next_element::<IgnoredAny>()?.is_some() {}
                        Ok(RawEntry(None))
                    }
                }
                deserializer.deserialize_any(EntryVis)
            }
        }

        struct FieldVis;
        impl<'de> Visitor<'de> for FieldVis {
            type Value = ConvidadosField;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("array opcional de entidades convidadas")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                let mut count = 0i64;
                let mut prt = Vec::new();
                while let Some(entry) = seq.next_element::<RawEntry>()? {
                    count += 1;
                    if let Some(p) = entry.0 {
                        prt.push(p);
                    }
                }
                Ok(ConvidadosField {
                    count: (count > 0).then_some(count),
                    prt,
                })
            }
            fn visit_none<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(ConvidadosField::default())
            }
            fn visit_unit<E>(self) -> std::result::Result<Self::Value, E> {
                Ok(ConvidadosField::default())
            }
            fn visit_bool<E>(self, _: bool) -> std::result::Result<Self::Value, E> {
                Ok(ConvidadosField::default())
            }
            fn visit_i64<E>(self, _: i64) -> std::result::Result<Self::Value, E> {
                Ok(ConvidadosField::default())
            }
            fn visit_u64<E>(self, _: u64) -> std::result::Result<Self::Value, E> {
                Ok(ConvidadosField::default())
            }
            fn visit_f64<E>(self, _: f64) -> std::result::Result<Self::Value, E> {
                Ok(ConvidadosField::default())
            }
            fn visit_str<E>(self, _: &str) -> std::result::Result<Self::Value, E> {
                Ok(ConvidadosField::default())
            }
            fn visit_map<A: MapAccess<'de>>(
                self,
                mut map: A,
            ) -> std::result::Result<Self::Value, A::Error> {
                while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
                Ok(ConvidadosField::default())
            }
        }
        deserializer.deserialize_any(FieldVis)
    }
}

#[derive(Debug, Deserialize)]
struct BaseContratoRaw {
    #[serde(default)]
    idcontrato: FlexString,
    #[serde(default)]
    idprocedimento: FlexString,
    #[serde(rename = "Ano", default)]
    ano: FlexI64,
    tipoprocedimento: Option<String>,
    #[serde(rename = "tipoContrato", default)]
    tipo_contrato: FlexStringList,
    #[serde(rename = "objectoContrato")]
    objecto_contrato: Option<String>,
    #[serde(rename = "dataCelebracaoContrato")]
    data_celebracao: Option<String>,
    #[serde(rename = "dataPublicacao")]
    data_publicacao: Option<String>,
    #[serde(rename = "dataDecisaoAdjudicacao")]
    data_decisao_adjudicacao: Option<String>,
    #[serde(rename = "dataFechoContrato")]
    data_fecho_contrato: Option<String>,
    #[serde(rename = "tipoFimContrato")]
    tipo_fim_contrato: Option<String>,
    #[serde(rename = "precoBaseProcedimento", default)]
    preco_base_procedimento: FlexF64,
    #[serde(rename = "precoEstimadoProc", default)]
    preco_estimado_proc: FlexF64,
    #[serde(rename = "precoContratual", default)]
    preco_contratual: FlexF64,
    #[serde(rename = "PrecoTotalEfetivo", default)]
    preco_total_efetivo: FlexF64,
    #[serde(rename = "estadoContrato")]
    estado_contrato: Option<String>,
    #[serde(rename = "prazoExecucao", default)]
    prazo_execucao: FlexI64,
    #[serde(rename = "CPV", default)]
    cpv: CpvField,
    #[serde(rename = "localExecucao", default)]
    local_execucao: FlexStringList,
    fundamentacao: Option<String>,
    #[serde(rename = "fundamentAjusteDireto")]
    fundament_ajuste_direto: Option<String>,
    #[serde(rename = "CritMateriais")]
    crit_materiais: Option<String>,
    regime: Option<String>,
    #[serde(rename = "TipoMEC")]
    tipo_mec: Option<String>,
    #[serde(rename = "IDAnuncio", default)]
    id_anuncio: FlexString,
    #[serde(rename = "nAnuncio")]
    n_anuncio: Option<String>,
    #[serde(rename = "numAcordoQuadro")]
    num_acordo_quadro: Option<String>,
    #[serde(rename = "DescrAcordoQuadro")]
    descr_acordo_quadro: Option<String>,
    #[serde(rename = "ProcedimentoCentralizado")]
    procedimento_centralizado: Option<String>,
    #[serde(rename = "compraConjunta")]
    compra_conjunta: Option<String>,
    #[serde(rename = "ContratEcologico")]
    contrat_ecologico: Option<String>,
    #[serde(default)]
    concorrentes: ArrayLenOpt,
    #[serde(rename = "entidadesConvidadas", default)]
    entidades_convidadas: ConvidadosField,
    #[serde(rename = "CausasAlteraPreco")]
    causas_altera_preco: Option<String>,
    #[serde(rename = "CausasAlteraPrazo")]
    causas_altera_prazo: Option<String>,
    #[serde(rename = "linkPecasProc")]
    link_pecas_proc: Option<String>,
    #[serde(default)]
    adjudicante: Option<Vec<BasePartyRaw>>,
    #[serde(default)]
    adjudicatarios: Option<Vec<BasePartyRaw>>,
}

fn value_to_f64(v: &Option<serde_json::Value>) -> Option<f64> {
    match v {
        Some(serde_json::Value::Number(n)) => n.as_f64(),
        Some(serde_json::Value::String(s)) => crate::nif::parse_pt_number(s),
        _ => None,
    }
}

fn extract_string_list(v: &Option<serde_json::Value>) -> Option<String> {
    match v {
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Some(serde_json::Value::Array(arr)) => {
            let mut parts: Vec<String> = Vec::new();
            for item in arr {
                let candidate = match item {
                    serde_json::Value::String(s) if !s.trim().is_empty() => {
                        Some(s.trim().to_string())
                    }
                    serde_json::Value::Object(map) => {
                        let id = map.get("cpvID").and_then(|x| x.as_str());
                        let desc = map.get("cpvdescricao").and_then(|x| x.as_str());
                        match (id, desc) {
                            (Some(i), Some(d)) => Some(format!("{i} - {d}")),
                            (Some(i), None) => Some(i.to_string()),
                            (None, Some(d)) => Some(d.to_string()),
                            (None, None) => None,
                        }
                    }
                    _ => None,
                };
                if let Some(val) = candidate
                    && !parts.contains(&val)
                {
                    parts.push(val);
                    if parts.len() >= 3 {
                        break;
                    }
                }
            }
            if parts.is_empty() {
                None
            } else {
                Some(parts.join(" ; "))
            }
        }
        _ => None,
    }
}

fn value_to_string(v: &Option<serde_json::Value>) -> Option<String> {
    match v {
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Some(serde_json::Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn value_to_i64(v: &Option<serde_json::Value>) -> Option<i64> {
    match v {
        Some(serde_json::Value::Number(n)) => n.as_i64(),
        Some(serde_json::Value::String(s)) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn parse_pt_bool(raw: Option<&str>) -> Option<i32> {
    let s = raw?.trim();
    if s.eq_ignore_ascii_case("sim") {
        Some(1)
    } else if s.eq_ignore_ascii_case("não") || s.eq_ignore_ascii_case("nao") {
        Some(0)
    } else {
        None
    }
}

fn opt_clean_text(raw: Option<&str>) -> Option<String> {
    let s = redact_personal_nifs_in_text(&clean_entity_name(raw?));
    if s.is_empty() || s == "-" || s.eq_ignore_ascii_case("n/a") {
        None
    } else {
        Some(s)
    }
}

fn opt_positive_f64(v: &Option<serde_json::Value>) -> Option<f64> {
    value_to_f64(v).filter(|x| *x > 0.0)
}

fn build_acordo_quadro(num: Option<&str>, descr: Option<&str>) -> Option<String> {
    match (opt_clean_text(num), opt_clean_text(descr)) {
        (Some(n), Some(d)) => Some(format!("{n} - {d}")),
        (Some(n), None) => Some(n),
        (None, Some(d)) => Some(d),
        (None, None) => None,
    }
}

struct AcceptedParty {
    nif: String,
    kind: crate::nif::EntityKind,
    papel: &'static str,
    desig: String,
    pme: Option<i32>,
    nuts_desc: Option<String>,
}

struct ContractExtras<'a> {
    cpv: Statement<'a>,
    category: Statement<'a>,
    invitation: Statement<'a>,
    buyer: Statement<'a>,
    /// Cache em memória `codigo -> tem_descricao_nao_vazia` (universo fechado ~9,5k CPVs),
    /// evitando centenas de milhares de UPSERTs redundantes em `base_cpv`.
    cpv_seen: HashMap<String, bool>,
}

impl ContractExtras<'_> {
    // O texto da ficha de contrato é truncado a três itens. Indexar o array original inteiro.
    fn categories(&mut self, contract: &str, cpv: &CpvField) -> Result<()> {
        for item in &cpv.entries {
            let (text, explicit_desc) = match item {
                CpvEntry::Text(s) => (s.as_str(), None),
                CpvEntry::Obj { id, desc } => match id.as_deref() {
                    Some(i) => (i, desc.as_deref()),
                    None => continue,
                },
            };
            let (code, inline_desc) = text.split_once(" - ").unwrap_or((text, ""));
            let code = code.trim();
            if code.len() != 10
                || code.as_bytes()[8] != b'-'
                || !code
                    .bytes()
                    .enumerate()
                    .all(|(i, b)| i == 8 || b.is_ascii_digit())
            {
                continue;
            }
            let desc = explicit_desc.unwrap_or(inline_desc).trim();
            let has_desc = !desc.is_empty();
            let skip_cpv = match self.cpv_seen.get(code) {
                Some(&true) => true,
                Some(&false) => !has_desc,
                None => false,
            };
            if !skip_cpv {
                self.cpv.execute(params![code, desc])?;
                self.cpv_seen.insert(code.to_string(), has_desc);
            }
            self.category.execute(params![contract, code])?;
        }
        Ok(())
    }
}

/// Faz ingestão em **streaming puro** de `contratosYYYY.zip` (centenas de MB descomprimido, < 50 MB RAM).
pub fn ingest_base_contratos_zip(
    conn: &mut Connection,
    zip_path: &Path,
    fallback_year: u16,
) -> Result<IngestStats> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    let json_idx = (0..archive.len())
        .find(|&i| {
            archive
                .by_index(i)
                .ok()
                .map(|f| f.name().to_lowercase().ends_with(".json"))
                .unwrap_or(false)
        })
        .ok_or_else(|| {
            NifrsError::Other(format!("ZIP sem ficheiro .json: {}", zip_path.display()))
        })?;

    let zip_entry = archive.by_index(json_idx)?;
    let reader = BufReader::with_capacity(256 * 1024, zip_entry);
    let mut de = serde_json::Deserializer::from_reader(reader);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    // Qualquer nova ingestão de contratos BASE invalida um resumo materializado prévio até `finalize_canonical_and_fts`.
    tx.execute("DELETE FROM meta WHERE key = 'base_resumo_ready'", [])?;
    {
        let mut entity_cache = EntityUpsertCache::new(&tx)?;
        let mut stmt_c = tx.prepare(
            r#"
            INSERT OR REPLACE INTO base_contratos (
                id_contrato, ano, tipo_procedimento, tipo_contrato, objeto,
                data_celebracao, data_publicacao, data_decisao_adjudicacao, data_fecho,
                tipo_fim_contrato, preco_base, preco_estimado, preco_contratual,
                preco_total_efetivo, estado, cpv, local_execucao, prazo_execucao,
                fundamentacao, fundamento_ajuste_direto, criterios_materiais, regime,
                tipo_mec, id_anuncio, n_anuncio, acordo_quadro, centralizado,
                compra_conjunta, ecologico, num_concorrentes, num_convidados,
                causas_altera_preco, causas_altera_prazo, link_pecas
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27, ?28, ?29, ?30, ?31, ?32,
                ?33, ?34
            )
            "#,
        )?;
        // `designacao` fica NULL em `base_contrato_partes` (já é guardada em `entidades`/`entidade_nomes`
        // e nunca é lida desta tabela, poupando ~160–200 MB em disco sem quebrar o esquema).
        let mut stmt_p = tx.prepare(
            r#"
            INSERT INTO base_contrato_partes (
                id_contrato, nif, papel, pme, nuts_desc
            ) VALUES (?1, ?2, ?3, ?4, ?5)
            "#,
        )?;

        let mut extras = ContractExtras {
            cpv: tx.prepare("INSERT INTO base_cpv VALUES (?1,?2) ON CONFLICT(codigo) DO UPDATE SET descricao=excluded.descricao WHERE descricao=''")?,
            category: tx.prepare("INSERT OR IGNORE INTO base_contrato_cpv VALUES (?1,?2)")?,
            invitation: tx.prepare("INSERT OR IGNORE INTO base_convites VALUES (?1,?2)")?,
            buyer: tx.prepare("INSERT OR IGNORE INTO base_compradores_procedimento VALUES (?1,?2)")?,
            cpv_seen: HashMap::with_capacity(8192),
        };

        struct ContratosVisitor<'a, 'b> {
            entity_cache: &'a mut EntityUpsertCache<'b>,
            extras: &'a mut ContractExtras<'b>,
            stmt_c: &'a mut Statement<'b>,
            stmt_p: &'a mut Statement<'b>,
            fallback_year: u16,
            stats: &'a mut IngestStats,
            db_err: &'a mut Option<NifrsError>,
        }

        impl<'de> Visitor<'de> for ContratosVisitor<'_, '_> {
            type Value = ();

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("array JSON de contratos do Portal BASE")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<(), A::Error> {
                while let Some(c) = seq.next_element::<BaseContratoRaw>()? {
                    self.stats.rows_total += 1;
                    let Some(id_contrato) = c.idcontrato.0 else {
                        continue;
                    };

                    // Filtra partes aceites (pessoas coletivas e entidades públicas)
                    let mut accepted_parties: Vec<AcceptedParty> = Vec::new();
                    let mut had_personal = false;

                    for (papel, list) in [
                        ("adjudicante", c.adjudicante.as_deref().unwrap_or(&[])),
                        ("adjudicatario", c.adjudicatarios.as_deref().unwrap_or(&[])),
                    ] {
                        for party in list {
                            let raw_nif = party.nif_ent_contrato.as_deref().unwrap_or("");
                            match parse_collective_nif(raw_nif) {
                                NifParseOutcome::Accepted { nif, kind } => {
                                    let desig = clean_entity_name(
                                        party.desc_ent_contrato.as_deref().unwrap_or(""),
                                    );
                                    let pme = parse_pt_bool(party.adjudicatario_pme.as_deref());
                                    let nuts_desc = opt_clean_text(party.nuts_desc.as_deref());
                                    accepted_parties.push(AcceptedParty {
                                        nif,
                                        kind,
                                        papel,
                                        desig,
                                        pme,
                                        nuts_desc,
                                    });
                                }
                                NifParseOutcome::FilteredPersonal => {
                                    had_personal = true;
                                }
                                NifParseOutcome::InvalidOrNonPt => {}
                            }
                        }
                    }

                    if had_personal && accepted_parties.iter().all(|p| p.papel == "adjudicante") {
                        // Contrato cujo único adjudicatário é pessoa singular: regista estatística RGPD e não guarda
                        self.stats.rows_filtered_rgpd += 1;
                        continue;
                    }
                    if accepted_parties.is_empty() {
                        continue;
                    }

                    let ano = c.ano.0.unwrap_or(self.fallback_year as i64);
                    let tipo_contrato = c.tipo_contrato.0;
                    let cpv_summary = c.cpv.to_summary_string();
                    let local = c.local_execucao.0;
                    let objeto = c.objecto_contrato.as_deref().map(clean_entity_name);
                    let prazo = c.prazo_execucao.0;
                    let preco_base = c.preco_base_procedimento.0.filter(|x| *x > 0.0);
                    let preco_estimado = c.preco_estimado_proc.0.filter(|x| *x > 0.0);
                    let preco_contratual = c.preco_contratual.0;
                    let preco_total_efetivo = c.preco_total_efetivo.0;
                    let data_decisao = normalize_base_date(c.data_decisao_adjudicacao.as_deref());
                    let data_fecho = normalize_base_date(c.data_fecho_contrato.as_deref());
                    let tipo_fim = opt_clean_text(c.tipo_fim_contrato.as_deref());
                    let fundamentacao = opt_clean_text(c.fundamentacao.as_deref());
                    let fund_ajuste = opt_clean_text(c.fundament_ajuste_direto.as_deref());
                    let crit_mat = parse_pt_bool(c.crit_materiais.as_deref());
                    let regime = opt_clean_text(c.regime.as_deref());
                    let tipo_mec = opt_clean_text(c.tipo_mec.as_deref());
                    let id_anuncio = c.id_anuncio.0;
                    let n_anuncio = opt_clean_text(c.n_anuncio.as_deref());
                    let acordo_quadro = build_acordo_quadro(
                        c.num_acordo_quadro.as_deref(),
                        c.descr_acordo_quadro.as_deref(),
                    );
                    let centralizado = parse_pt_bool(c.procedimento_centralizado.as_deref());
                    let compra_conjunta = parse_pt_bool(c.compra_conjunta.as_deref());
                    let ecologico = parse_pt_bool(c.contrat_ecologico.as_deref());
                    let num_concorrentes = c.concorrentes.0;
                    let num_convidados = c.entidades_convidadas.count;
                    let causas_preco = opt_clean_text(c.causas_altera_preco.as_deref());
                    let causas_prazo = opt_clean_text(c.causas_altera_prazo.as_deref());
                    let link_pecas = c
                        .link_pecas_proc
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
                        .map(str::to_string);

                    let res = (|| -> Result<()> {
                        self.stmt_c.execute(params![
                            &id_contrato,
                            ano,
                            c.tipoprocedimento,
                            tipo_contrato,
                            objeto,
                            c.data_celebracao,
                            c.data_publicacao,
                            data_decisao,
                            data_fecho,
                            tipo_fim,
                            preco_base,
                            preco_estimado,
                            preco_contratual,
                            preco_total_efetivo,
                            c.estado_contrato,
                            cpv_summary,
                            local,
                            prazo,
                            fundamentacao,
                            fund_ajuste,
                            crit_mat,
                            regime,
                            tipo_mec,
                            id_anuncio,
                            n_anuncio,
                            acordo_quadro,
                            centralizado,
                            compra_conjunta,
                            ecologico,
                            num_concorrentes,
                            num_convidados,
                            causas_preco,
                            causas_prazo,
                            link_pecas,
                        ])?;

                        self.extras.categories(&id_contrato, &c.cpv)?;
                        if let Some(proc_id) = c.idprocedimento.0.as_deref()
                            && proc_id.parse::<u64>().is_ok_and(|n| n > 0)
                        {
                            let mut has_invites = false;
                            for entry in &c.entidades_convidadas.prt {
                                let (nif, kind) = match parse_collective_nif(&entry.nipc) {
                                    NifParseOutcome::Accepted { nif, kind } => (nif, kind),
                                    NifParseOutcome::FilteredPersonal => {
                                        self.stats.rows_filtered_rgpd += 1;
                                        continue;
                                    }
                                    _ => continue,
                                };
                                has_invites = true;
                                if self.extras.invitation.execute(params![&nif, proc_id])? > 0 {
                                    let cleaned =
                                        clean_entity_name(entry.entidade.as_deref().unwrap_or(""));
                                    let name = redact_personal_nifs_cow(&cleaned);
                                    self.entity_cache.upsert_clean(
                                        &nif,
                                        kind,
                                        &name,
                                        "base_convites",
                                        60,
                                    )?;
                                }
                            }
                            if has_invites {
                                for buyer in
                                    accepted_parties.iter().filter(|p| p.papel == "adjudicante")
                                {
                                    self.extras.buyer.execute(params![proc_id, buyer.nif])?;
                                }
                            }
                        }
                        for p in accepted_parties {
                            self.stmt_p.execute(params![
                                &id_contrato,
                                &p.nif,
                                p.papel,
                                p.pme,
                                p.nuts_desc
                            ])?;
                            self.entity_cache.upsert_clean(
                                &p.nif,
                                p.kind,
                                &p.desig,
                                "base_contratos",
                                45,
                            )?;
                        }
                        Ok(())
                    })();

                    if let Err(e) = res {
                        *self.db_err = Some(e);
                        return Ok(());
                    }
                    self.stats.rows_kept += 1;
                }
                Ok(())
            }
        }

        let mut db_err = None;
        let visitor = ContratosVisitor {
            entity_cache: &mut entity_cache,
            extras: &mut extras,
            stmt_c: &mut stmt_c,
            stmt_p: &mut stmt_p,
            fallback_year,
            stats: &mut stats,
            db_err: &mut db_err,
        };
        de.deserialize_seq(visitor)?;
        if let Some(err) = db_err {
            return Err(err);
        }
    }
    tx.commit()?;
    Ok(stats)
}

#[derive(Debug, Deserialize)]
struct BaseSubcontratadoRaw {
    #[serde(rename = "NIPCEntidade")]
    nipc_entidade: Option<String>,
    #[serde(rename = "Entidade")]
    entidade: Option<String>,
}

#[derive(Debug, Deserialize)]
struct BaseModificacaoRaw {
    idcontrato: Option<serde_json::Value>,
    #[serde(rename = "Ano")]
    ano: Option<serde_json::Value>,
    #[serde(rename = "modifContratoData")]
    modif_contrato_data: Option<String>,
    #[serde(rename = "modifDataPublicacao")]
    modif_data_publicacao: Option<String>,
    #[serde(rename = "modifContratoTipoAto")]
    modif_contrato_tipo_ato: Option<String>,
    #[serde(rename = "modifContratoFundamento")]
    modif_contrato_fundamento: Option<String>,
    #[serde(rename = "modifContratoPrecoAlterado")]
    modif_contrato_preco_alterado: Option<serde_json::Value>,
    #[serde(rename = "modifPrazoExecucao")]
    modif_prazo_execucao: Option<serde_json::Value>,
    #[serde(rename = "modifEntidadesSubcontrat", default)]
    modif_entidades_subcontrat: Option<Vec<BaseSubcontratadoRaw>>,
    #[serde(rename = "modifJustNContratEscrito")]
    modif_just_n_contrat_escrito: Option<String>,
}

/// Formata subcontratados de uma modificação BASE preservando estritamente a política RGPD
/// (apenas pessoas coletivas e entidades públicas válidas são mantidas).
fn format_collective_subcontratados(list: Option<&[BaseSubcontratadoRaw]>) -> Option<String> {
    let items = list?;
    let mut parts = Vec::new();
    for item in items {
        let raw_nif = item.nipc_entidade.as_deref().unwrap_or("");
        if let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(raw_nif) {
            let nome = opt_clean_text(item.entidade.as_deref());
            match nome {
                Some(n) => parts.push(format!("{nif} - {n}")),
                None => parts.push(nif),
            }
        }
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" ; "))
    }
}

/// Normaliza datas no formato `"dd/mm/yyyy HH:MM:SS"` ou `"yyyy-mm-dd..."` para `"YYYY-MM-DD"`.
fn normalize_base_date(raw: Option<&str>) -> Option<String> {
    let s = raw?.trim();
    if s.is_empty() || s == "-" {
        return None;
    }
    let date_part = s.split_whitespace().next().unwrap_or(s);
    if date_part.len() == 10 && date_part.as_bytes()[2] == b'/' && date_part.as_bytes()[5] == b'/' {
        let d = &date_part[0..2];
        let m = &date_part[3..5];
        let y = &date_part[6..10];
        if d.bytes().all(|b| b.is_ascii_digit())
            && m.bytes().all(|b| b.is_ascii_digit())
            && y.bytes().all(|b| b.is_ascii_digit())
        {
            return Some(format!("{y}-{m}-{d}"));
        }
    }
    if date_part.is_char_boundary(10)
        && date_part.len() >= 10
        && date_part.as_bytes()[4] == b'-'
        && date_part.as_bytes()[7] == b'-'
        && date_part[0..4].bytes().all(|b| b.is_ascii_digit())
        && date_part[5..7].bytes().all(|b| b.is_ascii_digit())
        && date_part[8..10].bytes().all(|b| b.is_ascii_digit())
    {
        return Some(date_part[..10].to_string());
    }
    Some(date_part.to_string())
}

/// Faz ingestão em streaming de `modcontrats<ANO>.json` (Modificações Contratuais do Portal BASE).
///
/// Liga apenas a contratos já presentes em `base_contratos`, preservando integralmente o filtro RGPD
/// aplicado na ingestão de contratos (contratos de pessoas singulares excluídos não recebem modificações).
pub fn ingest_base_modificacoes_json(
    conn: &mut Connection,
    json_path: &Path,
    fallback_year: u16,
) -> Result<IngestStats> {
    let file = File::open(json_path)?;
    let reader = BufReader::with_capacity(256 * 1024, file);
    let mut de = serde_json::Deserializer::from_reader(reader);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let mut stmt_exists =
            tx.prepare("SELECT 1 FROM base_contratos WHERE id_contrato = ?1 LIMIT 1")?;
        let mut stmt_mod = tx.prepare(
            r#"
            INSERT INTO base_modificacoes (
                id_contrato, ano, data_modificacao, data_publicacao,
                tipo_ato, fundamento, preco_alterado, prazo_alterado,
                subcontratados, justif_nao_escrito
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            "#,
        )?;

        struct ModificacoesVisitor<'a, 'b> {
            stmt_exists: &'a mut Statement<'b>,
            stmt_mod: &'a mut Statement<'b>,
            fallback_year: u16,
            stats: &'a mut IngestStats,
            db_err: &'a mut Option<NifrsError>,
        }

        impl<'de> Visitor<'de> for ModificacoesVisitor<'_, '_> {
            type Value = ();

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("array JSON de modificações contratuais do Portal BASE")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<(), A::Error> {
                while let Some(m) = seq.next_element::<BaseModificacaoRaw>()? {
                    self.stats.rows_total += 1;
                    let Some(id_contrato) = value_to_string(&m.idcontrato) else {
                        continue;
                    };

                    let exists_res = self
                        .stmt_exists
                        .exists([&id_contrato])
                        .map_err(NifrsError::from);
                    let exists = match exists_res {
                        Ok(v) => v,
                        Err(e) => {
                            *self.db_err = Some(e);
                            return Ok(());
                        }
                    };
                    if !exists {
                        continue;
                    }

                    let ano = value_to_i64(&m.ano).unwrap_or(self.fallback_year as i64);
                    let data_mod = normalize_base_date(m.modif_contrato_data.as_deref());
                    let data_pub = normalize_base_date(m.modif_data_publicacao.as_deref());
                    let tipo_ato = m
                        .modif_contrato_tipo_ato
                        .as_deref()
                        .map(clean_entity_name)
                        .filter(|s| !s.is_empty());
                    let fundamento = m
                        .modif_contrato_fundamento
                        .as_deref()
                        .map(clean_entity_name)
                        .filter(|s| !s.is_empty());
                    let preco_alterado = value_to_f64(&m.modif_contrato_preco_alterado);
                    let prazo_alterado = value_to_i64(&m.modif_prazo_execucao);
                    let subcontratados =
                        format_collective_subcontratados(m.modif_entidades_subcontrat.as_deref());
                    let justif_nao_escrito =
                        opt_clean_text(m.modif_just_n_contrat_escrito.as_deref());

                    if let Err(e) = self.stmt_mod.execute(params![
                        &id_contrato,
                        ano,
                        data_mod,
                        data_pub,
                        tipo_ato,
                        fundamento,
                        preco_alterado,
                        prazo_alterado,
                        subcontratados,
                        justif_nao_escrito,
                    ]) {
                        *self.db_err = Some(NifrsError::from(e));
                        return Ok(());
                    }
                    self.stats.rows_kept += 1;
                }
                Ok(())
            }
        }

        let mut db_err = None;
        let visitor = ModificacoesVisitor {
            stmt_exists: &mut stmt_exists,
            stmt_mod: &mut stmt_mod,
            fallback_year,
            stats: &mut stats,
            db_err: &mut db_err,
        };
        de.deserialize_seq(visitor)?;
        if let Some(err) = db_err {
            return Err(err);
        }
    }
    tx.commit()?;
    Ok(stats)
}

#[derive(Debug, Deserialize)]
struct BaseAnuncioRaw {
    #[serde(rename = "IDAnuncio")]
    id_anuncio: Option<serde_json::Value>,
    #[serde(rename = "nAnuncio")]
    n_anuncio: Option<String>,
    #[serde(rename = "Ano")]
    ano: Option<serde_json::Value>,
    #[serde(rename = "nifEntidade")]
    nif_entidade: Option<String>,
    #[serde(rename = "designacaoEntidade")]
    designacao_entidade: Option<String>,
    #[serde(rename = "modeloAnuncio")]
    modelo_anuncio: Option<String>,
    #[serde(rename = "tipoActo")]
    tipo_ato: Option<String>,
    #[serde(rename = "tiposContrato", default)]
    tipos_contrato: Option<serde_json::Value>,
    #[serde(rename = "descricaoAnuncio")]
    descricao_anuncio: Option<String>,
    #[serde(rename = "dataPublicacao")]
    data_publicacao: Option<String>,
    #[serde(rename = "DataLimitePropostas")]
    data_limite_propostas: Option<String>,
    #[serde(rename = "PrazoPropostas")]
    prazo_propostas: Option<serde_json::Value>,
    #[serde(rename = "PrecoBase")]
    preco_base: Option<serde_json::Value>,
    #[serde(rename = "CPVs", default)]
    cpvs: Option<serde_json::Value>,
    #[serde(rename = "AcordoQuadro")]
    acordo_quadro: Option<String>,
    #[serde(rename = "CriterAmbient")]
    criter_ambient: Option<String>,
    #[serde(rename = "sistemaAquisicaoDinamico")]
    sistema_aquisicao_dinamico: Option<String>,
    url: Option<String>,
    #[serde(rename = "PecasProcedimento")]
    pecas_procedimento: Option<String>,
}

fn opt_http_url(raw: Option<&str>) -> Option<String> {
    raw.map(str::trim)
        .filter(|s| s.starts_with("http://") || s.starts_with("https://"))
        .map(str::to_string)
}

/// Faz ingestão em **streaming JSON** de `anuncios<ANO>.json` (Anúncios de contratação pública do Portal BASE).
///
/// Aplica o filtro RGPD sobre `nifEntidade` e mascara eventuais NIFs pessoais em `descricaoAnuncio`.
pub fn ingest_base_anuncios_json(
    conn: &mut Connection,
    json_path: &Path,
    fallback_year: u16,
) -> Result<IngestStats> {
    let file = File::open(json_path)?;
    let reader = BufReader::with_capacity(256 * 1024, file);
    let mut de = serde_json::Deserializer::from_reader(reader);

    let mut stats = IngestStats::default();
    let tx = conn.transaction()?;
    {
        let mut entity_cache = EntityUpsertCache::new(&tx)?;
        let mut stmt_an = tx.prepare(
            r#"
            INSERT OR REPLACE INTO base_anuncios (
                id_anuncio, n_anuncio, ano, nif_entidade, designacao_entidade,
                modelo_anuncio, tipo_ato, tipos_contrato, descricao,
                data_publicacao, data_limite_propostas, prazo_propostas,
                preco_base, cpv, acordo_quadro, criterio_ambiental,
                sistema_dinamico, url_dr, link_pecas
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19
            )
            "#,
        )?;

        struct AnunciosVisitor<'a, 'b> {
            entity_cache: &'a mut EntityUpsertCache<'b>,
            stmt_an: &'a mut Statement<'b>,
            fallback_year: u16,
            stats: &'a mut IngestStats,
            db_err: &'a mut Option<NifrsError>,
        }

        impl<'de> Visitor<'de> for AnunciosVisitor<'_, '_> {
            type Value = ();

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("array JSON de anúncios do Portal BASE")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> std::result::Result<(), A::Error> {
                while let Some(a) = seq.next_element::<BaseAnuncioRaw>()? {
                    self.stats.rows_total += 1;
                    let Some(id_anuncio) = value_to_string(&a.id_anuncio) else {
                        continue;
                    };
                    let raw_nif = a.nif_entidade.as_deref().unwrap_or("");
                    match parse_collective_nif(raw_nif) {
                        NifParseOutcome::Accepted { nif, kind } => {
                            let desig = opt_clean_text(a.designacao_entidade.as_deref())
                                .unwrap_or_default();
                            let ano = value_to_i64(&a.ano).unwrap_or(self.fallback_year as i64);
                            let n_anuncio = opt_clean_text(a.n_anuncio.as_deref());
                            let modelo = opt_clean_text(a.modelo_anuncio.as_deref());
                            let tipo_ato = opt_clean_text(a.tipo_ato.as_deref());
                            let tipos_contrato = extract_string_list(&a.tipos_contrato);
                            let descricao = opt_clean_text(a.descricao_anuncio.as_deref());
                            let data_pub = normalize_base_date(a.data_publicacao.as_deref());
                            let data_lim = normalize_base_date(a.data_limite_propostas.as_deref());
                            let prazo = value_to_i64(&a.prazo_propostas).filter(|&v| v > 0);
                            let preco_base = opt_positive_f64(&a.preco_base);
                            let cpv = extract_string_list(&a.cpvs);
                            let aq = parse_pt_bool(a.acordo_quadro.as_deref());
                            let amb = parse_pt_bool(a.criter_ambient.as_deref());
                            let sad = parse_pt_bool(a.sistema_aquisicao_dinamico.as_deref());
                            let url_dr = opt_http_url(a.url.as_deref());
                            let link_pecas = opt_http_url(a.pecas_procedimento.as_deref());

                            let res = self
                                .stmt_an
                                .execute(params![
                                    &id_anuncio,
                                    n_anuncio,
                                    ano,
                                    &nif,
                                    &desig,
                                    modelo,
                                    tipo_ato,
                                    tipos_contrato,
                                    descricao,
                                    data_pub,
                                    data_lim,
                                    prazo,
                                    preco_base,
                                    cpv,
                                    aq,
                                    amb,
                                    sad,
                                    url_dr,
                                    link_pecas,
                                ])
                                .map_err(NifrsError::from)
                                .and_then(|_| {
                                    self.entity_cache.upsert_clean(
                                        &nif,
                                        kind,
                                        &desig,
                                        "base_anuncios",
                                        46,
                                    )
                                });
                            if let Err(e) = res {
                                *self.db_err = Some(e);
                                return Ok(());
                            }
                            self.stats.rows_kept += 1;
                        }
                        NifParseOutcome::FilteredPersonal => self.stats.rows_filtered_rgpd += 1,
                        NifParseOutcome::InvalidOrNonPt => {}
                    }
                }
                Ok(())
            }
        }

        let mut db_err = None;
        let visitor = AnunciosVisitor {
            entity_cache: &mut entity_cache,
            stmt_an: &mut stmt_an,
            fallback_year,
            stats: &mut stats,
            db_err: &mut db_err,
        };
        de.deserialize_seq(visitor)?;
        if let Some(err) = db_err {
            return Err(err);
        }
    }
    tx.commit()?;
    Ok(stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::init_schema;

    #[test]
    fn normalizes_portuguese_base_dates() {
        assert_eq!(
            normalize_base_date(Some("21/05/2026 00:00:00")),
            Some("2026-05-21".into())
        );
        assert_eq!(
            normalize_base_date(Some("2026-05-21T10:00:00Z")),
            Some("2026-05-21".into())
        );
        assert_eq!(
            normalize_base_date(Some("2026-05-2é")),
            Some("2026-05-2é".into())
        );
        assert_eq!(normalize_base_date(Some("")), None);
    }

    #[test]
    fn ingests_base_modificacoes_linked_only_to_existing_contracts() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();
        conn.execute(
            "INSERT INTO base_contratos (id_contrato, ano, objeto, preco_contratual, prazo_execucao) VALUES ('12404873', 2026, 'Fornecimento', 1000.0, 365)",
            [],
        )
        .unwrap();

        let tmp = std::env::temp_dir().join("nifrs_test_base_mod.json");
        std::fs::write(
            &tmp,
            r#"[
              {
                "idcontrato":"12404873",
                "Ano":2026,
                "modifContratoData":"21/05/2026 00:00:00",
                "modifDataPublicacao":"22/05/2026 00:00:00",
                "modifContratoTipoAto":"Acordo entre as partes",
                "modifContratoFundamento":"Alteração anormal",
                "modifContratoPrecoAlterado":1500.0,
                "modifPrazoExecucao":"400",
                "modifJustNContratEscrito":"Art. 95.º",
                "modifEntidadesSubcontrat":[
                  {"NIPCEntidade":"509257585","Entidade":"Construgomes, Engenharia, S.A."},
                  {"NIPCEntidade":"215123140","Entidade":"Pessoa Singular Filtrada"}
                ]
              },
              {"idcontrato":"99999999","Ano":2026,"modifContratoData":"21/05/2026 00:00:00","modifContratoPrecoAlterado":200.0,"modifPrazoExecucao":"30"}
            ]"#,
        )
        .unwrap();

        let stats = ingest_base_modificacoes_json(&mut conn, &tmp, 2026).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(stats.rows_total, 2);
        assert_eq!(stats.rows_kept, 1);

        let (dt, preco, prazo, sub, justif): (String, f64, i64, Option<String>, Option<String>) =
            conn.query_row(
                "SELECT data_modificacao, preco_alterado, prazo_alterado, subcontratados, justif_nao_escrito FROM base_modificacoes WHERE id_contrato = '12404873'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(dt, "2026-05-21");
        assert!((preco - 1500.0).abs() < 1e-6);
        assert_eq!(prazo, 400);
        // Apenas a pessoa coletiva (509257585) é mantida; pessoa singular (215123140) é excluída por RGPD
        assert_eq!(
            sub.as_deref(),
            Some("509257585 - Construgomes, Engenharia, S.A.")
        );
        assert_eq!(justif.as_deref(), Some("Art. 95.º"));
    }

    #[test]
    fn parses_nivel1_base_helpers() {
        assert_eq!(parse_pt_bool(Some("Sim")), Some(1));
        assert_eq!(parse_pt_bool(Some("Não")), Some(0));
        assert_eq!(parse_pt_bool(Some("")), None);
        assert_eq!(
            build_acordo_quadro(Some("AQ-1"), Some("Energia")),
            Some("AQ-1 - Energia".into())
        );
        assert_eq!(build_acordo_quadro(Some(""), Some("-")), None);
        assert_eq!(
            opt_clean_text(Some("Justificação ref. 215123140")),
            Some("Justificação ref. [NIF-RGPD]".into())
        );
        assert_eq!(opt_positive_f64(&Some(serde_json::json!(0.0))), None);
        assert_eq!(
            opt_positive_f64(&Some(serde_json::json!(1250.5))),
            Some(1250.5)
        );
    }

    #[test]
    fn ingests_base_anuncios_with_rgpd_and_dedup() {
        let mut conn = Connection::open_in_memory().unwrap();
        init_schema(&conn).unwrap();

        let tmp = std::env::temp_dir().join("nifrs_test_base_anuncios.json");
        std::fs::write(
            &tmp,
            r#"[
              {
                "IDAnuncio": "404565",
                "nAnuncio": "9969/2026",
                "Ano": 2026,
                "nifEntidade": "500051054",
                "designacaoEntidade": "Município de Almada",
                "modeloAnuncio": "Concurso público",
                "tipoActo": "Anúncio de procedimento",
                "tiposContrato": ["Aquisição de serviços", "Aquisição de serviços"],
                "descricaoAnuncio": "Concurso ref. NIF 215123140 para obra",
                "dataPublicacao": "2026-04-17",
                "DataLimitePropostas": "2026-05-21",
                "PrazoPropostas": 34,
                "PrecoBase": 250000.0,
                "CPVs": ["79341200-8 - Publicidade"],
                "AcordoQuadro": "Não",
                "CriterAmbient": "Sim",
                "sistemaAquisicaoDinamico": "Não",
                "url": "https://files.diariodarepublica.pt/cp_hora/2026/04/075/419958342.pdf",
                "PecasProcedimento": "javascript:alert(1)"
              },
              {
                "IDAnuncio": "404566",
                "Ano": 2026,
                "nifEntidade": "215123140",
                "designacaoEntidade": "Pessoa Singular"
              }
            ]"#,
        )
        .unwrap();

        let stats = ingest_base_anuncios_json(&mut conn, &tmp, 2026).unwrap();
        let _ = std::fs::remove_file(&tmp);

        assert_eq!(stats.rows_total, 2);
        assert_eq!(stats.rows_kept, 1);
        assert_eq!(stats.rows_filtered_rgpd, 1);

        let (desc, tipos, amb, url_dr, link_pecas): (
            String,
            String,
            i64,
            Option<String>,
            Option<String>,
        ) = conn
            .query_row(
                "SELECT descricao, tipos_contrato, criterio_ambiental, url_dr, link_pecas FROM base_anuncios WHERE id_anuncio = '404565'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .unwrap();
        assert_eq!(desc, "Concurso ref. NIF [NIF-RGPD] para obra");
        assert_eq!(tipos, "Aquisição de serviços");
        assert_eq!(amb, 1);
        assert!(url_dr.unwrap().starts_with("https://"));
        assert_eq!(link_pecas, None);
    }

    #[test]
    fn ingests_base_contratos_zip_typed_deserializers_cpv_invites_and_rgpd() {
        let dir = std::env::temp_dir().join(format!(
            "nifrs-test-base-typed-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let zip_path = dir.join("contratos2025.zip");
        {
            let f = File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            zw.start_file("contratos.json", zip::write::SimpleFileOptions::default())
                .unwrap();
            use std::io::Write;
            zw.write_all(
                r#"[
                  {
                    "idcontrato": 9001,
                    "idprocedimento": "777",
                    "Ano": "2025",
                    "tipoprocedimento": "Concurso público",
                    "tipoContrato": ["Aquisição de serviços", "Aquisição de serviços", "Locação de bens móveis", "Obras", "Extra 4"],
                    "objectoContrato": "Serviços TI",
                    "precoBaseProcedimento": "12.500,50 €",
                    "precoContratual": 10000.0,
                    "prazoExecucao": "120",
                    "CPV": [
                      {"cpvID": "72200000-7", "cpvdescricao": "Programação"},
                      "72000000-5 - Serviços TI",
                      "48000000-8 - Software",
                      "30200000-1 - Hardware"
                    ],
                    "concorrentes": [{"nif": "a"}, {"nif": "b"}, {"nif": "c"}],
                    "entidadesConvidadas": [
                      {"AliasPais": "PRT", "NIPCEntidade": 501373357, "Entidade": "Convidada Alfa  215  123  140"},
                      {"AliasPais": "PRT", "NIPCEntidade": "215123140", "Entidade": "Singular"},
                      {"AliasPais": "ESP", "NIPCEntidade": "B12345678", "Entidade": "Estrangeira"}
                    ],
                    "adjudicante": [{"nifEntContrato": "600000001", "descEntContrato": "Entidade Pública"}],
                    "adjudicatarios": [{"nifEntContrato": "500391670", "descEntContrato": "1 - 2 - Fornecedor SA", "adjudicatarioPME": "Sim"}]
                  },
                  {
                    "idcontrato": "9002",
                    "idprocedimento": null,
                    "Ano": 2025,
                    "precoContratual": "500,00",
                    "concorrentes": null,
                    "entidadesConvidadas": [],
                    "adjudicante": [{"nifEntContrato": "600000001", "descEntContrato": "Entidade Pública"}],
                    "adjudicatarios": [{"nifEntContrato": "215123140", "descEntContrato": "Singular Filtrado"}]
                  }
                ]"#
                .as_bytes(),
            )
            .unwrap();
            zw.finish().unwrap();
        }

        let mut conn = Connection::open_in_memory().unwrap();
        crate::schema::configure_bulk_load_pragmas(&conn).unwrap();
        crate::schema::init_tables(&conn).unwrap();
        let stats = ingest_base_contratos_zip(&mut conn, &zip_path, 2025).unwrap();
        crate::schema::finalize_canonical_and_fts(&conn).unwrap();
        crate::schema::create_indexes(&conn).unwrap();
        crate::schema::compact_database(&conn).unwrap();

        assert_eq!(stats.rows_total, 2);
        assert_eq!(stats.rows_kept, 1);
        // 1 convidado singular + 1 contrato adjudicado só a singular
        assert_eq!(stats.rows_filtered_rgpd, 2);

        struct ContractCheck {
            pb: Option<f64>,
            pc: Option<f64>,
            prazo: Option<i64>,
            nc: Option<i64>,
            nv: Option<i64>,
            cpv_str: Option<String>,
            tipo_str: Option<String>,
        }
        let row = conn
            .query_row(
                "SELECT preco_base, preco_contratual, prazo_execucao, num_concorrentes, num_convidados, cpv, tipo_contrato FROM base_contratos WHERE id_contrato = '9001'",
                [],
                |r| {
                    Ok(ContractCheck {
                        pb: r.get(0)?,
                        pc: r.get(1)?,
                        prazo: r.get(2)?,
                        nc: r.get(3)?,
                        nv: r.get(4)?,
                        cpv_str: r.get(5)?,
                        tipo_str: r.get(6)?,
                    })
                },
            )
            .unwrap();
        assert_eq!(row.pb, Some(12500.5));
        assert_eq!(row.pc, Some(10000.0));
        assert_eq!(row.prazo, Some(120));
        assert_eq!(row.nc, Some(3));
        assert_eq!(row.nv, Some(3));
        assert_eq!(
            row.cpv_str.as_deref(),
            Some("72200000-7 - Programação ; 72000000-5 - Serviços TI ; 48000000-8 - Software")
        );
        assert_eq!(
            row.tipo_str.as_deref(),
            Some("Aquisição de serviços ; Locação de bens móveis ; Obras")
        );

        // Todos os 4 CPVs indexados (mesmo o 4.º fora do resumo truncado a 3)
        let cpv_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM base_contrato_cpv WHERE id_contrato = '9001'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(cpv_count, 4);

        // Convidado PRT com NIF numérico indexado + NIF pessoal redigido no nome
        let conv_name: String = conn
            .query_row(
                "SELECT nome_principal FROM entidades WHERE nif = '501373357'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(conv_name, "Convidada Alfa [NIF-RGPD]");

        // Prefixos numéricos encadeados ("1 - 2 - Fornecedor SA") são removidos até "Fornecedor SA"
        let supp_name: String = conn
            .query_row(
                "SELECT nome_principal FROM entidades WHERE nif = '500391670'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(supp_name, "Fornecedor SA");

        // designacao em base_contrato_partes fica NULL (guardada em entidades/entidade_nomes)
        let null_desig: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM base_contrato_partes WHERE designacao IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(null_desig, 0);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn flex_string_matches_serde_json_value_to_string_across_numeric_edge_cases() {
        let cases = [
            "\"9001\"",
            "\"  9001  \"",
            "\"\"",
            "\"   \"",
            "0",
            "9001",
            "-42",
            "9223372036854775807",
            "-9223372036854775808",
            "18446744073709551615",
            "18446744073709551616",
            "9001.0",
            "0.0",
            "-0.0",
            "501373357.0",
            "12.34",
            "-0.001",
            "1e5",
            "1.5e20",
            "1e-5",
            "1e25",
            "null",
            "true",
            "false",
            "[]",
            "[1, 2]",
            "{}",
            "{\"a\": 1}",
        ];
        for raw in cases {
            let val: Option<serde_json::Value> = serde_json::from_str(raw).unwrap();
            let expected = value_to_string(&val);
            let actual = serde_json::from_str::<FlexString>(raw).unwrap().0;
            assert_eq!(actual, expected, "divergência FlexString para JSON `{raw}`");
        }
        // Confirma especificamente que 9001.0 preserva a representação de serde_json::Number
        assert_eq!(
            serde_json::from_str::<FlexString>("9001.0")
                .unwrap()
                .0
                .as_deref(),
            Some("9001.0")
        );
    }
}
