use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use rusqlite::{Connection, Statement, params};
use serde::Deserialize;
use serde::de::{Deserializer, SeqAccess, Visitor};
use zip::ZipArchive;

use crate::error::{NifrsError, Result};
use crate::ingest::common::{IngestStats, prepare_entity_stmts, upsert_entity};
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
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
        let mut stmt_base = tx.prepare(
            r#"
            INSERT OR REPLACE INTO base_entidades_resumo (
                nif, designacao, num_contratos, tot_adjudicatario, tot_valor_adjudicatario,
                tot_adjudicante, tot_valor_adjudicante, pais
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
            "#,
        )?;

        struct EntidadesVisitor<'a, 'b> {
            stmt_ent: &'a mut Statement<'b>,
            stmt_name: &'a mut Statement<'b>,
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
                                    upsert_entity(
                                        self.stmt_ent,
                                        self.stmt_name,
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
            stmt_ent: &mut stmt_ent,
            stmt_name: &mut stmt_name,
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

#[derive(Debug, Deserialize)]
struct BaseContratoRaw {
    idcontrato: Option<serde_json::Value>,
    idprocedimento: Option<serde_json::Value>,
    #[serde(rename = "Ano")]
    ano: Option<serde_json::Value>,
    tipoprocedimento: Option<String>,
    #[serde(rename = "tipoContrato", default)]
    tipo_contrato: Option<serde_json::Value>,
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
    #[serde(rename = "precoBaseProcedimento")]
    preco_base_procedimento: Option<serde_json::Value>,
    #[serde(rename = "precoEstimadoProc")]
    preco_estimado_proc: Option<serde_json::Value>,
    #[serde(rename = "precoContratual")]
    preco_contratual: Option<serde_json::Value>,
    #[serde(rename = "PrecoTotalEfetivo")]
    preco_total_efetivo: Option<serde_json::Value>,
    #[serde(rename = "estadoContrato")]
    estado_contrato: Option<String>,
    #[serde(rename = "prazoExecucao")]
    prazo_execucao: Option<serde_json::Value>,
    #[serde(rename = "CPV", default)]
    cpv: Option<serde_json::Value>,
    #[serde(rename = "localExecucao", default)]
    local_execucao: Option<serde_json::Value>,
    fundamentacao: Option<String>,
    #[serde(rename = "fundamentAjusteDireto")]
    fundament_ajuste_direto: Option<String>,
    #[serde(rename = "CritMateriais")]
    crit_materiais: Option<String>,
    regime: Option<String>,
    #[serde(rename = "TipoMEC")]
    tipo_mec: Option<String>,
    #[serde(rename = "IDAnuncio")]
    id_anuncio: Option<serde_json::Value>,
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
    concorrentes: Option<serde_json::Value>,
    #[serde(rename = "entidadesConvidadas", default)]
    entidades_convidadas: Option<serde_json::Value>,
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

fn array_len_opt(v: &Option<serde_json::Value>) -> Option<i64> {
    match v {
        Some(serde_json::Value::Array(arr)) if !arr.is_empty() => Some(arr.len() as i64),
        _ => None,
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
}

impl ContractExtras<'_> {
    // O texto da ficha de contrato é truncado a três itens. Indexar o array original inteiro.
    fn categories(&mut self, contract: &str, raw: Option<&serde_json::Value>) -> Result<()> {
        for item in raw.into_iter().flat_map(|v| {
            v.as_array()
                .map(Vec::as_slice)
                .unwrap_or(std::slice::from_ref(v))
        }) {
            let Some(text) = item["cpvID"].as_str().or_else(|| item.as_str()) else {
                continue;
            };
            let (code, desc) = text.split_once(" - ").unwrap_or((text, ""));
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
            let desc = item["cpvdescricao"].as_str().unwrap_or(desc).trim();
            self.cpv.execute(params![code, desc])?;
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
    {
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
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
        let mut stmt_p = tx.prepare(
            r#"
            INSERT INTO base_contrato_partes (
                id_contrato, nif, papel, designacao, pme, nuts_desc
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            "#,
        )?;

        let mut extras = ContractExtras {
            cpv: tx.prepare("INSERT INTO base_cpv VALUES (?1,?2) ON CONFLICT(codigo) DO UPDATE SET descricao=excluded.descricao WHERE descricao=''")?,
            category: tx.prepare("INSERT OR IGNORE INTO base_contrato_cpv VALUES (?1,?2)")?,
            invitation: tx.prepare("INSERT OR IGNORE INTO base_convites VALUES (?1,?2)")?,
            buyer: tx.prepare("INSERT OR IGNORE INTO base_compradores_procedimento VALUES (?1,?2)")?,
        };

        struct ContratosVisitor<'a, 'b> {
            stmt_ent: &'a mut Statement<'b>,
            stmt_name: &'a mut Statement<'b>,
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
                    let Some(id_contrato) = value_to_string(&c.idcontrato) else {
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

                    let ano = value_to_i64(&c.ano).unwrap_or(self.fallback_year as i64);
                    let tipo_contrato = extract_string_list(&c.tipo_contrato);
                    let cpv = extract_string_list(&c.cpv);
                    let local = extract_string_list(&c.local_execucao);
                    let objeto = c.objecto_contrato.as_deref().map(clean_entity_name);
                    let prazo = value_to_i64(&c.prazo_execucao);
                    let preco_base = opt_positive_f64(&c.preco_base_procedimento);
                    let preco_estimado = opt_positive_f64(&c.preco_estimado_proc);
                    let preco_contratual = value_to_f64(&c.preco_contratual);
                    let preco_total_efetivo = value_to_f64(&c.preco_total_efetivo);
                    let data_decisao = normalize_base_date(c.data_decisao_adjudicacao.as_deref());
                    let data_fecho = normalize_base_date(c.data_fecho_contrato.as_deref());
                    let tipo_fim = opt_clean_text(c.tipo_fim_contrato.as_deref());
                    let fundamentacao = opt_clean_text(c.fundamentacao.as_deref());
                    let fund_ajuste = opt_clean_text(c.fundament_ajuste_direto.as_deref());
                    let crit_mat = parse_pt_bool(c.crit_materiais.as_deref());
                    let regime = opt_clean_text(c.regime.as_deref());
                    let tipo_mec = opt_clean_text(c.tipo_mec.as_deref());
                    let id_anuncio = value_to_string(&c.id_anuncio);
                    let n_anuncio = opt_clean_text(c.n_anuncio.as_deref());
                    let acordo_quadro = build_acordo_quadro(
                        c.num_acordo_quadro.as_deref(),
                        c.descr_acordo_quadro.as_deref(),
                    );
                    let centralizado = parse_pt_bool(c.procedimento_centralizado.as_deref());
                    let compra_conjunta = parse_pt_bool(c.compra_conjunta.as_deref());
                    let ecologico = parse_pt_bool(c.contrat_ecologico.as_deref());
                    let num_concorrentes = array_len_opt(&c.concorrentes);
                    let num_convidados = array_len_opt(&c.entidades_convidadas);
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
                            cpv,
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

                        self.extras.categories(&id_contrato, c.cpv.as_ref())?;
                        if let Some(proc_id) = value_to_string(&c.idprocedimento)
                            && proc_id.parse::<u64>().is_ok_and(|n| n > 0)
                        {
                            let mut has_invites = false;
                            for entry in c
                                .entidades_convidadas
                                .as_ref()
                                .and_then(|v| v.as_array())
                                .into_iter()
                                .flatten()
                            {
                                if entry["AliasPais"].as_str() != Some("PRT") {
                                    continue;
                                }
                                let raw = entry["NIPCEntidade"]
                                    .as_str()
                                    .map(str::to_owned)
                                    .unwrap_or_else(|| entry["NIPCEntidade"].to_string());
                                let (nif, kind) = match parse_collective_nif(&raw) {
                                    NifParseOutcome::Accepted { nif, kind } => (nif, kind),
                                    NifParseOutcome::FilteredPersonal => {
                                        self.stats.rows_filtered_rgpd += 1;
                                        continue;
                                    }
                                    _ => continue,
                                };
                                has_invites = true;
                                if self.extras.invitation.execute(params![nif, proc_id])? > 0 {
                                    let name = redact_personal_nifs_in_text(
                                        entry["Entidade"].as_str().unwrap_or(""),
                                    );
                                    upsert_entity(
                                        self.stmt_ent,
                                        self.stmt_name,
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
                                &p.desig,
                                p.pme,
                                p.nuts_desc
                            ])?;
                            upsert_entity(
                                self.stmt_ent,
                                self.stmt_name,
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
            stmt_ent: &mut stmt_ent,
            stmt_name: &mut stmt_name,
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
        let (mut stmt_ent, mut stmt_name) = prepare_entity_stmts(&tx)?;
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
            stmt_ent: &'a mut Statement<'b>,
            stmt_name: &'a mut Statement<'b>,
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
                                    upsert_entity(
                                        self.stmt_ent,
                                        self.stmt_name,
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
            stmt_ent: &mut stmt_ent,
            stmt_name: &mut stmt_name,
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
}
