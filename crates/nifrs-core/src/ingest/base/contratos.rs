use std::collections::HashMap;
use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use rusqlite::{Connection, Statement, params};
use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use zip::ZipArchive;

use super::{
    ArrayLenOpt, FlexF64, FlexI64, FlexString, build_acordo_quadro, normalize_base_date,
    opt_clean_text, parse_pt_bool,
};
use crate::error::{NifrsError, Result};
use crate::ingest::common::{EntityUpsertCache, IngestStats};
use crate::nif::{
    NifParseOutcome, clean_entity_name, parse_collective_nif, redact_personal_nifs_cow,
};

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
