//! Cliente *on-demand* (100% *opt-in*) para a API REST oficial EU VIES da Comissão Europeia.
//!
//! Os resultados **não** são persistidos no SQLite e respeitam estritamente o filtro RGPD
//! (`parse_collective_nif`): NIFs de pessoas singulares são rejeitados localmente antes de
//! qualquer pedido de rede.

use std::time::Duration;

use chrono::Utc;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};

use crate::error::{NifrsError, Result};
use crate::nif::{NifParseOutcome, parse_collective_nif, redact_personal_nifs_in_text};

/// Base oficial da API REST EU VIES para o Estado-Membro Portugal (`PT`).
pub const VIES_PT_BASE_URL: &str = "https://ec.europa.eu/taxation_customs/vies/rest-api/ms/PT/vat";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ViesStatus {
    /// NIF registado e válido para operações intracomunitárias de IVA na UE.
    Valid,
    /// NIF não registado / inativo no sistema VIES (pode ser entidade pública ou sem IVA UE).
    Invalid,
    /// Serviço VIES ou portal da AT temporariamente indisponível/saturado (não concluir inválido).
    Unavailable,
}

impl ViesStatus {
    pub fn label_pt(self) -> &'static str {
        match self {
            Self::Valid => "Válido (IVA UE ativo)",
            Self::Invalid => "Não registado no VIES",
            Self::Unavailable => "Serviço temporariamente indisponível",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ViesCheckResult {
    pub nif: String,
    pub country_code: String,
    pub vat_number: String,
    pub status: ViesStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valid: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_identifier: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub checked_at: String,
}

#[derive(Debug, Deserialize)]
struct ViesApiPayload {
    #[serde(rename = "isValid")]
    is_valid: Option<bool>,
    #[serde(rename = "requestDate")]
    request_date: Option<String>,
    #[serde(rename = "userError")]
    user_error: Option<String>,
    name: Option<String>,
    address: Option<String>,
    #[serde(rename = "requestIdentifier")]
    request_identifier: Option<String>,
    #[serde(rename = "actionSucceed")]
    action_succeed: Option<bool>,
    #[serde(rename = "errorWrappers", default)]
    error_wrappers: Vec<ViesErrorWrapper>,
}

#[derive(Debug, Deserialize)]
struct ViesErrorWrapper {
    error: Option<String>,
    message: Option<String>,
}

/// Valida um NIF português coletivo/público em tempo real junto da API REST EU VIES.
///
/// Rejeita localmente NIFs de pessoas singulares ou inválidos (Mod 11) sem efetuar qualquer
/// pedido de rede. Erros transientes (`MS_UNAVAILABLE`, `MS_MAX_CONCURRENT_REQ`, timeouts, HTTP 5xx)
/// são devolvidos como `ViesStatus::Unavailable` para nunca serem confundidos com "IVA inválido".
pub fn check_pt_vat(raw_nif: &str) -> Result<ViesCheckResult> {
    check_pt_vat_with_base_url(raw_nif, VIES_PT_BASE_URL)
}

pub fn check_pt_vat_with_base_url(raw_nif: &str, base_url: &str) -> Result<ViesCheckResult> {
    let nif = match parse_collective_nif(raw_nif) {
        NifParseOutcome::Accepted { nif, .. } => nif,
        NifParseOutcome::FilteredPersonal | NifParseOutcome::InvalidOrNonPt => {
            return Err(NifrsError::InvalidOrFilteredNif(raw_nif.to_string()));
        }
    };

    let client = Client::builder()
        .connect_timeout(Duration::from_secs(6))
        .timeout(Duration::from_secs(10))
        .user_agent(format!(
            "nifrs/{} (+https://github.com/fabiocostagomes/nifrs)",
            env!("CARGO_PKG_VERSION")
        ))
        .build()?;

    let url = format!("{}/{}", base_url.trim_end_matches('/'), nif);
    let resp = match client
        .get(&url)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
    {
        Ok(r) => r,
        Err(err) => {
            return Ok(unavailable_result(
                &nif,
                None,
                format!("Falha de ligação ao serviço EU VIES: {err}"),
            ));
        }
    };

    let status_code = resp.status().as_u16();
    let body = match resp.text() {
        Ok(t) => t,
        Err(err) => {
            return Ok(unavailable_result(
                &nif,
                None,
                format!("Erro ao ler resposta EU VIES (HTTP {status_code}): {err}"),
            ));
        }
    };

    Ok(parse_vies_response(&nif, status_code, &body))
}

fn clean_vies_field(raw: Option<String>) -> Option<String> {
    let s = raw?;
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed == "---" || trimmed == "-" {
        return None;
    }
    let normalized = trimmed
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    if normalized.is_empty() || normalized == "---" {
        None
    } else {
        Some(redact_personal_nifs_in_text(&normalized))
    }
}

fn unavailable_result(nif: &str, user_error: Option<String>, message: String) -> ViesCheckResult {
    ViesCheckResult {
        nif: nif.to_string(),
        country_code: "PT".to_string(),
        vat_number: format!("PT{nif}"),
        status: ViesStatus::Unavailable,
        valid: None,
        user_error,
        name: None,
        address: None,
        request_date: None,
        request_identifier: None,
        message: Some(message),
        checked_at: Utc::now().to_rfc3339(),
    }
}

pub fn parse_vies_response(nif: &str, http_status: u16, body: &str) -> ViesCheckResult {
    let parsed: ViesApiPayload = match serde_json::from_str(body) {
        Ok(p) => p,
        Err(_) => {
            return unavailable_result(
                nif,
                None,
                format!("Resposta inválida do serviço EU VIES (HTTP {http_status})."),
            );
        }
    };

    if parsed.action_succeed == Some(false) || !parsed.error_wrappers.is_empty() {
        let code = parsed
            .error_wrappers
            .first()
            .and_then(|w| w.error.clone())
            .or_else(|| parsed.user_error.clone());
        let msg = parsed
            .error_wrappers
            .iter()
            .filter_map(|w| match (&w.error, &w.message) {
                (Some(e), Some(m)) => Some(format!("{e}: {m}")),
                (Some(e), None) => Some(e.clone()),
                (None, Some(m)) => Some(m.clone()),
                (None, None) => None,
            })
            .collect::<Vec<_>>()
            .join("; ");
        let final_msg = if msg.is_empty() {
            format!("Serviço EU VIES devolveu erro (HTTP {http_status}).")
        } else {
            msg
        };
        return unavailable_result(nif, code, final_msg);
    }

    if http_status == 429 || http_status >= 500 {
        return unavailable_result(
            nif,
            parsed.user_error,
            format!("Serviço EU VIES temporariamente indisponível (HTTP {http_status})."),
        );
    }

    let ue_norm = parsed
        .user_error
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_uppercase);

    let (status, valid, message) = match ue_norm.as_deref() {
        Some("VALID") if parsed.is_valid == Some(true) => (ViesStatus::Valid, Some(true), None),
        Some("INVALID") if parsed.is_valid == Some(false) => (
            ViesStatus::Invalid,
            Some(false),
            Some(
                "Número não registado no VIES (pode ser entidade sem operações intracomunitárias ou entidade pública)."
                    .to_string(),
            ),
        ),
        Some("INVALID_INPUT") => (
            ViesStatus::Invalid,
            Some(false),
            Some("Parâmetros de validação rejeitados pelo VIES (INVALID_INPUT).".to_string()),
        ),
        Some(other) => {
            return unavailable_result(
                nif,
                Some(other.to_string()),
                format!(
                    "Serviço EU VIES ou Autoridade Tributária indisponível ({other}). Tenta novamente mais tarde."
                ),
            );
        }
        None => match parsed.is_valid {
            Some(true) => (ViesStatus::Valid, Some(true), None),
            Some(false) => (ViesStatus::Invalid, Some(false), None),
            None => {
                return unavailable_result(
                    nif,
                    None,
                    format!("Resposta incompleta do serviço EU VIES (HTTP {http_status})."),
                );
            }
        },
    };

    let request_identifier = parsed
        .request_identifier
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    ViesCheckResult {
        nif: nif.to_string(),
        country_code: "PT".to_string(),
        vat_number: format!("PT{nif}"),
        status,
        valid,
        user_error: ue_norm,
        name: clean_vies_field(parsed.name),
        address: clean_vies_field(parsed.address),
        request_date: parsed.request_date,
        request_identifier,
        message,
        checked_at: Utc::now().to_rfc3339(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_personal_and_invalid_nifs_without_network() {
        assert!(matches!(
            check_pt_vat("215123140"),
            Err(NifrsError::InvalidOrFilteredNif(_))
        ));
        assert!(matches!(
            check_pt_vat("123456789"),
            Err(NifrsError::InvalidOrFilteredNif(_))
        ));
    }

    #[test]
    fn parses_valid_invalid_and_transient_vies_responses() {
        let valid_json = r#"{
            "isValid": true,
            "requestDate": "2026-12-26T05:57:15.639Z",
            "userError": "VALID",
            "name": "JERONIMO MARTINS SGPS S A",
            "address": "R ACTOR ANTONIO SILVA N 7\nLISBOA\n1649-033 LISBOA",
            "requestIdentifier": ""
        }"#;
        let res = parse_vies_response("500100144", 200, valid_json);
        assert_eq!(res.status, ViesStatus::Valid);
        assert_eq!(res.valid, Some(true));
        assert_eq!(res.vat_number, "PT500100144");
        assert_eq!(res.name.as_deref(), Some("JERONIMO MARTINS SGPS S A"));
        assert_eq!(
            res.address.as_deref(),
            Some("R ACTOR ANTONIO SILVA N 7, LISBOA, 1649-033 LISBOA")
        );

        let invalid_json = r#"{
            "isValid": false,
            "requestDate": "2026-12-26T05:57:16.000Z",
            "userError": "INVALID",
            "name": "---",
            "address": "---"
        }"#;
        let res_inv = parse_vies_response("600052737", 200, invalid_json);
        assert_eq!(res_inv.status, ViesStatus::Invalid);
        assert_eq!(res_inv.valid, Some(false));
        assert_eq!(res_inv.name, None);
        assert_eq!(res_inv.address, None);

        // Erro transiente com isValid=false NUNCA deve ser interpretado como IVA inválido!
        let transient_json = r#"{
            "isValid": false,
            "userError": "MS_UNAVAILABLE",
            "name": "---",
            "address": "---"
        }"#;
        let res_tr = parse_vies_response("500100144", 200, transient_json);
        assert_eq!(res_tr.status, ViesStatus::Unavailable);
        assert_eq!(res_tr.valid, None);
        assert_eq!(res_tr.user_error.as_deref(), Some("MS_UNAVAILABLE"));

        let wrapper_err = r#"{
            "actionSucceed": false,
            "errorWrappers": [{ "error": "MS_MAX_CONCURRENT_REQ", "message": "Too many requests" }]
        }"#;
        let res_wrap = parse_vies_response("500100144", 429, wrapper_err);
        assert_eq!(res_wrap.status, ViesStatus::Unavailable);
        assert_eq!(res_wrap.valid, None);
    }
}
