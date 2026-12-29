//! Geração de dossiê / relatório exportável por NIF em **Markdown** (`.md`) ou
//! **HTML autónomo imprimível em PDF A4** (`.html`), reutilizável na CLI, API HTTP, MCP e Web UI.

mod formatting;
mod html;
mod markdown;
mod market;

#[cfg(test)]
mod tests;

use crate::error::{NifrsError, Result};
use crate::query::{Database, EntityProfile, Indicadores, Mercado};
use html::render_html;
use markdown::render_markdown;
use market::market_blocks;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReportFormat {
    Markdown,
    Html,
}

impl ReportFormat {
    pub fn parse(raw: &str) -> Result<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "md" | "markdown" => Ok(Self::Markdown),
            "html" | "htm" => Ok(Self::Html),
            other => Err(NifrsError::Other(format!(
                "Formato de relatório desconhecido '{other}'. Usa: md | html"
            ))),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Html => "html",
        }
    }

    pub fn content_type(self) -> &'static str {
        match self {
            Self::Markdown => "text/markdown; charset=utf-8",
            Self::Html => "text/html; charset=utf-8",
        }
    }
}

/// Gera o dossiê completo de uma entidade no formato pedido (Markdown ou HTML autónomo).
pub fn render_entity_report(profile: &EntityProfile, format: ReportFormat) -> String {
    render_report(profile, format, None, None)
}

/// Acrescenta as séries anuais do Portal BASE à ficha, quando disponíveis.
/// Bases antigas sem anúncios continuam a permitir exportar o dossiê.
pub fn render_database_report(
    db: &Database,
    profile: &EntityProfile,
    format: ReportFormat,
) -> String {
    let indicators = db.contract_indicators(&profile.nif).ok();
    let market = db.market(&profile.nif, None).ok();
    render_report(profile, format, indicators.as_ref(), market.as_ref())
}

fn render_report(
    profile: &EntityProfile,
    format: ReportFormat,
    indicators: Option<&Indicadores>,
    market: Option<&Mercado>,
) -> String {
    let blocks = market
        .filter(|m| m.nif == profile.nif)
        .map(market_blocks)
        .unwrap_or_default();
    let data =
        indicators.filter(|d| d.nif == profile.nif && (!d.anos.is_empty() || d.anuncios > 0));
    match format {
        ReportFormat::Markdown => render_markdown(profile, data, &blocks),
        ReportFormat::Html => render_html(profile, data, &blocks),
    }
}

/// Uma tabela do dossiê, igual em Markdown e em HTML. Os textos vêm por escapar.
struct ReportBlock {
    title: String,
    /// Cada cabeçalho indica se a coluna é numérica.
    headers: Vec<(String, bool)>,
    rows: Vec<Vec<String>>,
    notes: Vec<String>,
}
