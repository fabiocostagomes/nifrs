//! Verificação individual, só a pedido. Não altera a ficha local nem a revisão usada nos benchmarks.
use reqwest::blocking::Client;
use scraper::{Html, Selector};
use serde::Serialize;
use std::time::Duration;

use crate::{
    error::{NifrsError, Result},
    nif::{NifParseOutcome, parse_collective_nif, redact_personal_nifs_in_text},
};

pub const WEBINQ: &str = "https://webinq.ine.pt/caeConsulta";
pub const SICAE: &str = "https://www.sicae.pt/consulta.aspx";

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct IneCae {
    pub nif: String,
    pub nome: String,
    pub cae: String,
    pub designacao: Option<String>,
    pub revisao: u8,
    pub fonte: &'static str,
    pub sicae: &'static str,
}

fn unexpected() -> NifrsError {
    NifrsError::Other("O WebInq não devolveu um CAE Rev. 4 verificável para este NIF.".into())
}

fn cliente() -> Result<Client> {
    Ok(Client::builder()
        .user_agent(concat!("nifrs/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(12))
        .redirect(reqwest::redirect::Policy::none())
        .build()?)
}

pub fn consultar(raw: &str) -> Result<IneCae> {
    let NifParseOutcome::Accepted { nif, .. } = parse_collective_nif(raw) else {
        return Err(NifrsError::InvalidOrFilteredNif(raw.to_owned()));
    };
    let client = cliente()?;
    let html = client.get(WEBINQ).send()?.error_for_status()?.text()?;
    let doc = Html::parse_document(&html);
    let mut fields = Vec::new();
    for field in doc.select(&Selector::parse("form input[type=hidden]").unwrap()) {
        if let Some(key) = field.attr("name").filter(|k| k.starts_with("__")) {
            fields.push((key, field.attr("value").unwrap_or_default()));
        }
    }
    if !fields.iter().any(|(k, _)| *k == "__VIEWSTATE") {
        return Err(unexpected());
    }
    fields.extend([
        ("ctl00$contentBody$txtNif", nif.as_str()),
        ("ctl00$contentBody$txtNome", ""),
        ("ctl00$contentBody$btPesquisar", "Pesquisar"),
    ]);
    let response = client
        .post(WEBINQ)
        .form(&fields)
        .send()?
        .error_for_status()?
        .text()?;
    parse(&nif, &response)
}

fn clean(element: scraper::ElementRef<'_>) -> String {
    element
        .text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse(nif: &str, html: &str) -> Result<IneCae> {
    let doc = Html::parse_document(html);
    let heading = Selector::parse("#ctl00_contentBody_th_cae").unwrap();
    let version = doc
        .select(&heading)
        .next()
        .ok_or_else(unexpected)?
        .text()
        .collect::<String>();
    if version.split_whitespace().collect::<String>() != "CAERev.4" {
        return Err(unexpected());
    }
    let selector = Selector::parse("#ctl00_contentBody_divResult tbody tr").unwrap();
    let mut rows = doc.select(&selector);
    let row = rows.next().ok_or_else(unexpected)?;
    if rows.next().is_some() {
        return Err(unexpected());
    }
    let field = |suffix: &str| {
        row.select(&Selector::parse(&format!("[id$='_{suffix}']")).unwrap())
            .next()
            .ok_or_else(unexpected)
    };
    let name = clean(field("nome")?);
    let link = field("cae")?;
    let cae = clean(link);
    if clean(field("npc")?) != nif || name.is_empty() || !codigo_valido(&cae) {
        return Err(unexpected());
    }
    Ok(IneCae {
        nif: nif.into(),
        nome: redact_personal_nifs_in_text(&name),
        cae,
        designacao: link
            .attr("title")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(redact_personal_nifs_in_text),
        revisao: 4,
        fonte: WEBINQ,
        sicae: SICAE,
    })
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct CodigoCae {
    pub codigo: String,
    pub designacao: String,
}

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct ConversaoCae {
    pub origem: CodigoCae,
    pub revisao: u8,
    pub revisao_destino: u8,
    pub correspondencias: Vec<CodigoCae>,
    pub fonte: String,
}

fn codigo_valido(code: &str) -> bool {
    code.len() == 5 && code != "00000" && code.bytes().all(|b| b.is_ascii_digit())
}

/// Uma subclasse pode ter várias correspondências. Nunca escolher uma automaticamente.
pub fn converter(codigo: &str, revisao: u8) -> Result<ConversaoCae> {
    if !matches!(revisao, 3 | 4) || !codigo_valido(codigo) {
        return Err(NifrsError::Other(
            "Indica um CAE de cinco dígitos e a revisão de origem (3 ou 4).".into(),
        ));
    }
    let url = format!("https://webinq.ine.pt/cae?ver={revisao}&cae={codigo}");
    let html = cliente()?.get(&url).send()?.error_for_status()?.text()?;
    parse_conversao(codigo, revisao, url, &html)
}

fn parse_conversao(codigo: &str, revisao: u8, fonte: String, html: &str) -> Result<ConversaoCae> {
    let invalid = || {
        NifrsError::Other(format!(
            "O INE não devolveu uma correspondência verificável para o CAE {codigo} Rev. {revisao}."
        ))
    };
    let doc = Html::parse_document(html);
    let campo = |id: &str| {
        doc.select(&Selector::parse(&format!("#ctl00_contentBody_{id}")).unwrap())
            .next()
            .map(clean)
            .ok_or_else(invalid)
    };
    let origem = campo("lblCodigoInicial")?;
    let (code, desc) = origem.split_once(' ').ok_or_else(invalid)?;
    let destino = if revisao == 3 { 4 } else { 3 };
    if code != codigo
        || desc.is_empty()
        || campo("lblCodigoInicialCaption")?.replace(' ', "") != format!("CAERev.{revisao}")
        || !campo("h2_titulo")?
            .replace(' ', "")
            .ends_with(&format!("CAERev.{revisao}paraCAERev.{destino}"))
    {
        return Err(invalid());
    }
    let mut correspondencias = Vec::new();
    let cells = Selector::parse("td").unwrap();
    for row in doc.select(&Selector::parse("#topMais tbody tr").unwrap()) {
        let mut fields = row.select(&cells).map(clean);
        let codigo = fields
            .next()
            .filter(|v| codigo_valido(v))
            .ok_or_else(invalid)?;
        let designacao = fields
            .next()
            .filter(|v| !v.is_empty())
            .ok_or_else(invalid)?;
        correspondencias.push(CodigoCae { codigo, designacao });
    }
    if correspondencias.is_empty() {
        return Err(invalid());
    }
    Ok(ConversaoCae {
        origem: CodigoCae {
            codigo: code.into(),
            designacao: desc.into(),
        },
        revisao,
        revisao_destino: destino,
        correspondencias,
        fonte,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn conversion_keeps_every_destination_and_checks_origin() {
        let page = r#"<h2 id="ctl00_contentBody_lblCodigoInicialCaption">CAE Rev.3</h2>
            <span id="ctl00_contentBody_lblCodigoInicial">12345 Exemplo</span>
            <h2 id="ctl00_contentBody_h2_titulo">Lista de conversões CAE Rev.3 para CAE Rev.4</h2>
            <table id="topMais"><tr><td>12346</td><td>Um</td></tr><tr><td>12347</td><td>Dois</td></tr></table>"#;
        let result = parse_conversao("12345", 3, String::new(), page).unwrap();
        assert_eq!(result.correspondencias.len(), 2);
        assert!(parse_conversao("12346", 3, String::new(), page).is_err());
        assert!(parse_conversao("12345", 4, String::new(), page).is_err());
        assert!(converter("62", 3).is_err());
    }

    #[test]
    fn validates_response_before_attribution() {
        let html = r#"<div id="ctl00_contentBody_divResult"><table><thead><tr><th id="ctl00_contentBody_th_cae">CAE Rev.4</th></tr></thead><tbody><tr>
        <td id="r_npc">506811913</td><td id="r_nome">Município de Ponte de Lima</td>
        <td><a id="r_cae" title="Administração Local">84113</a></td></tr></tbody></table></div>"#;
        let r = parse("506811913", html).unwrap();
        assert_eq!(r.designacao.as_deref(), Some("Administração Local"));
        assert!(parse("500051070", html).is_err());
        assert!(parse("506811913", &html.replace("Rev.4", "Rev.3")).is_err());
        assert!(parse("506811913", &html.replace("84113", "?")).is_err());
        assert!(consultar("123456789").is_err());
    }
}
