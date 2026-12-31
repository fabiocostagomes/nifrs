mod contratos;
pub use contratos::ingest_base_contratos_zip;

use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use rusqlite::{Connection, Statement, params};
use serde::Deserialize;
use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

use crate::error::{NifrsError, Result};
use crate::ingest::common::{EntityUpsertCache, IngestStats};
use crate::nif::{
    NifParseOutcome, clean_entity_name, parse_collective_nif, redact_personal_nifs_in_text,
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

// Zero é distinto de ausência ou de «Inexistente».
fn notice_price(value: &Option<serde_json::Value>) -> Option<f64> {
    value_to_f64(value).filter(|v| v.is_finite() && *v >= 0.0)
}

fn opt_clean_text(raw: Option<&str>) -> Option<String> {
    let s = redact_personal_nifs_in_text(&clean_entity_name(raw?));
    if s.is_empty() || s == "-" || s.eq_ignore_ascii_case("n/a") {
        None
    } else {
        Some(s)
    }
}

fn build_acordo_quadro(num: Option<&str>, descr: Option<&str>) -> Option<String> {
    match (opt_clean_text(num), opt_clean_text(descr)) {
        (Some(n), Some(d)) => Some(format!("{n} - {d}")),
        (Some(n), None) => Some(n),
        (None, Some(d)) => Some(d),
        (None, None) => None,
    }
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
    #[serde(rename = "anuncioAnterior")]
    anterior: Option<serde_json::Value>,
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

// A publicação pode indicar vários atos. Não escolher o primeiro nem
// inferir ligações a partir da descrição ou do número de anúncio.
fn previous_notice(raw: Option<&serde_json::Value>, current: &str) -> Option<(String, String)> {
    let [reference] = raw?.as_array()?.as_slice() else {
        return None;
    };
    let id = value_to_string(&reference.get("antIDAnuncio").cloned())?;
    let number = reference.get("antNAnuncio")?.as_str()?.trim();
    let (serial, year) = number.split_once('/')?;
    if id == current
        || id.len() > 20
        || !id.bytes().all(|b| b.is_ascii_digit())
        || serial.is_empty()
        || serial.len() > 8
        || year.len() != 4
        || !serial
            .bytes()
            .chain(year.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    Some((id, number.to_owned()))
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

        let mut clear_link =
            tx.prepare("DELETE FROM base_anuncios_anteriores WHERE id_anuncio=?1")?;
        let mut link = tx.prepare(
            "INSERT INTO base_anuncios_anteriores(id_anuncio, anterior_id, anterior_numero)
             VALUES (?1, ?2, ?3)",
        )?;

        struct AnunciosVisitor<'a, 'b> {
            entity_cache: &'a mut EntityUpsertCache<'b>,
            stmt_an: &'a mut Statement<'b>,
            clear_link: &'a mut Statement<'b>,
            link: &'a mut Statement<'b>,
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
                            let preco_base = notice_price(&a.preco_base);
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
                                .and_then(|_| {
                                    // INSERT OR REPLACE também substitui a referência.
                                    self.clear_link.execute([&id_anuncio])?;
                                    if let Some((id, number)) =
                                        previous_notice(a.anterior.as_ref(), &id_anuncio)
                                    {
                                        self.link.execute(params![id_anuncio, id, number])?;
                                    }
                                    Ok(())
                                })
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
            clear_link: &mut clear_link,
            link: &mut link,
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
mod tests;
