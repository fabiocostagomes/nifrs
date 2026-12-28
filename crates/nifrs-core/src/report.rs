//! Geração de dossiê / relatório exportável por NIF em **Markdown** (`.md`) ou
//! **HTML autónomo imprimível em PDF A4** (`.html`), reutilizável na CLI, API HTTP, MCP e Web UI.

use std::fmt::Write as _;
use std::sync::OnceLock;

use crate::error::{NifrsError, Result};
use crate::nif::sanitize_cp1252_control_chars;
use crate::query::{
    BaseContractItem, BaseProcurementSignals, BpstatBenchmarkInfo, Database, EntityProfile,
    Indicadores, IneFinancasMunicipaisSummary, Mercado, PartnerSummary, ProcurementIndicators,
};

const DM_SANS_LATIN_WOFF2: &[u8] = include_bytes!("../assets/dm-sans-latin.woff2");

fn dm_sans_font_face_css() -> &'static str {
    static CSS: OnceLock<String> = OnceLock::new();
    CSS.get_or_init(|| {
        let b64 = encode_base64(DM_SANS_LATIN_WOFF2);
        format!(
            "@font-face{{font-family:'DM Sans';font-style:normal;font-weight:400 700;font-display:swap;src:url(data:font/woff2;base64,{b64}) format('woff2');}}"
        )
    })
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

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

// =============================================================================
// Markdown
// =============================================================================

/// Uma tabela do dossiê, igual em Markdown e em HTML. Os textos vêm por escapar.
struct ReportBlock {
    title: String,
    /// Cada cabeçalho indica se a coluna é numérica.
    headers: Vec<(String, bool)>,
    rows: Vec<Vec<String>>,
    notes: Vec<String>,
}

fn market_blocks(m: &Mercado) -> Vec<ReportBlock> {
    let share = |v: Option<f64>| v.map_or_else(|| "—".into(), fmt_pct);
    let mut blocks = vec![];
    for role in &m.concentracao {
        let (title, partner) = market_role(role.papel);
        let mut rows: Vec<_> = role.anos.iter().collect();
        if rows.len() > 1 {
            rows.push(&role.periodo);
        }
        let mut notes = vec![];
        if role.anos.iter().any(|y| y.parcial) {
            notes.push("O ano assinalado com * está incompleto.".into());
        }
        if role.periodo.contratos_sem_contraparte > 0 {
            notes.push(format!(
                "Contratos sem {partner} identificado · {}. Contam para o valor total.",
                fmt_int(role.periodo.contratos_sem_contraparte)
            ));
        }
        blocks.push(ReportBlock {
            title: format!("Concentração por ano · {title}"),
            headers: vec![
                ("Ano".into(), false),
                ("Contratos".into(), true),
                ("Valor".into(), true),
                (format!("Peso do principal {partner}"), true),
                ("Peso dos três principais".into(), true),
                (format!("Principal {partner}"), false),
            ],
            rows: rows
                .into_iter()
                .map(|y| {
                    vec![
                        y.ano.map_or_else(
                            || "Total".into(),
                            |ano| format!("{ano}{}", if y.parcial { "*" } else { "" }),
                        ),
                        fmt_int(y.contratos),
                        fmt_eur(y.valor_total),
                        share(y.top1_pct),
                        share(y.top3_pct),
                        y.principal
                            .as_ref()
                            .map_or_else(|| "—".into(), |p| format!("{} · {}", p.nome, p.nif)),
                    ]
                })
                .collect(),
            notes,
        });
    }
    for c in &m.comparacao {
        let (title, partner) = market_role(c.papel);
        let mut notes = vec![format!(
            "Posição {} entre {} entidades nesta categoria, por valor · {} · {}.",
            fmt_int(c.posicao),
            fmt_int(c.entidades),
            match c.contratos {
                1 => "1 contrato".into(),
                n => format!("{} contratos", fmt_int(n)),
            },
            fmt_eur(c.valor_total)
        )];
        if c.metricas.is_empty() {
            notes.push("Não há entidades semelhantes suficientes para calcular medianas.".into());
        } else {
            notes.push(format!(
                "Medianas de {} entidades com um valor próximo na mesma categoria. A semelhança não significa que concorram entre si.",
                c.semelhantes.len()
            ));
        }
        let show = |name: &str, v: Option<f64>| match v {
            None => "—".into(),
            Some(v) if name == "valor_medio" => fmt_eur(v),
            Some(v) if name.ends_with("_pct") => fmt_pct(v),
            Some(v) if v.fract() == 0.0 => fmt_int(v as u64),
            Some(v) => fmt_dec1(v),
        };
        blocks.push(ReportBlock {
            title: format!("Comparação · {title} · CPV {} {}", c.cpv, c.descricao),
            headers: ["Indicador", "Esta entidade", "Mediana", "Metade central"]
                .into_iter()
                .enumerate()
                .map(|(i, h)| (h.into(), i > 0))
                .collect(),
            rows: c
                .metricas
                .iter()
                .map(|x| {
                    vec![
                        match x.nome {
                            "contratos" => "Contratos".into(),
                            "valor_medio" => "Valor médio por contrato".into(),
                            "contrapartes" if c.papel == "adjudicante" => "Fornecedores".into(),
                            "contrapartes" => "Compradores".into(),
                            "top1_pct" => format!("Peso do principal {partner}"),
                            _ => "Ajustes diretos".into(),
                        },
                        show(x.nome, x.valor),
                        show(x.nome, x.mediana),
                        match (x.q1, x.q3) {
                            (Some(_), Some(_)) => {
                                format!("{} a {}", show(x.nome, x.q1), show(x.nome, x.q3))
                            }
                            _ => "—".into(),
                        },
                    ]
                })
                .collect(),
            notes,
        });
        if !c.semelhantes.is_empty() {
            blocks.push(ReportBlock {
                title: format!("Entidades mais próximas · CPV {}", c.cpv),
                headers: vec![
                    ("Entidade".into(), false),
                    ("Contratos".into(), true),
                    ("Valor".into(), true),
                    (format!("Peso do principal {partner}"), true),
                ],
                rows: c
                    .semelhantes
                    .iter()
                    .take(10)
                    .map(|x| {
                        vec![
                            format!("{} · {}", x.nome, x.nif),
                            fmt_int(x.contratos),
                            fmt_eur(x.valor_total),
                            share(x.top1_pct),
                        ]
                    })
                    .collect(),
                notes: vec![],
            });
        }
    }
    blocks
}

fn market_role(papel: &str) -> (&'static str, &'static str) {
    if papel == "adjudicante" {
        ("como comprador", "fornecedor")
    } else {
        ("como fornecedor", "comprador")
    }
}

fn write_md_blocks(out: &mut String, blocks: &[ReportBlock]) {
    for block in blocks {
        let _ = writeln!(out, "### {}\n", escape_md_cell(&block.title));
        if !block.rows.is_empty() {
            for (name, _) in &block.headers {
                let _ = write!(out, "| {} ", escape_md_cell(name));
            }
            out.push_str("|\n");
            for (_, number) in &block.headers {
                out.push_str(if *number { "| ---: " } else { "| --- " });
            }
            out.push_str("|\n");
            for row in &block.rows {
                for cell in row {
                    let _ = write!(out, "| {} ", escape_md_cell(cell));
                }
                out.push_str("|\n");
            }
            out.push('\n');
        }
        for note in &block.notes {
            let _ = writeln!(out, "{}\n", escape_md_cell(note));
        }
    }
}

fn write_html_blocks(out: &mut String, blocks: &[ReportBlock]) {
    for block in blocks {
        let _ = writeln!(out, "<h3>{}</h3>", escape_html(&block.title));
        if !block.rows.is_empty() {
            let class = |i: usize| {
                if block.headers[i].1 {
                    r#" class="num""#
                } else {
                    ""
                }
            };
            out.push_str("<table><thead><tr>");
            for (i, (name, _)) in block.headers.iter().enumerate() {
                let _ = write!(out, "<th{}>{}</th>", class(i), escape_html(name));
            }
            out.push_str("</tr></thead><tbody>");
            for row in &block.rows {
                out.push_str("<tr>");
                for (i, cell) in row.iter().enumerate() {
                    let _ = write!(out, "<td{}>{}</td>", class(i), escape_html(cell));
                }
                out.push_str("</tr>");
            }
            out.push_str("</tbody></table>");
        }
        for note in &block.notes {
            let _ = writeln!(out, "<p>{}</p>", escape_html(note));
        }
    }
}

fn render_markdown(
    p: &EntityProfile,
    indicators: Option<&Indicadores>,
    market: &[ReportBlock],
) -> String {
    let mut out = String::with_capacity(8192);
    let clean_name = sanitize_cp1252_control_chars(&p.nome_principal);
    let _ = writeln!(out, "# {clean_name} (`NIF {}`)\n", p.nif);

    let mut meta_rows: Vec<(&str, String)> = vec![
        ("NIF / NIPC", format!("`{}`", p.nif)),
        ("Tipo", p.kind.label_pt().to_string()),
    ];
    if let Some(cae) = &p.cae {
        meta_rows.push(("CAE", format!("`{cae}`")));
    }
    if let Some(sede) = &p.sede {
        meta_rows.push(("Sede", sede.clone()));
    }
    if let Some(pme) = p.pme {
        meta_rows.push(("PME", if pme { "Sim" } else { "Não" }.to_string()));
    }
    if let Some(pais) = &p.pais {
        meta_rows.push(("País", pais.clone()));
    }
    if let Some(st) = &p.startup {
        meta_rows.push((
            "Estatuto Startup Portugal",
            format!("{} ({})", st.estatuto, st.firma),
        ));
    }
    if let Some(c) = &p.consignacao_irs {
        let anos = format_year_range(&c.anos_autorizados);
        let estado = if c.ativo_ultimo_ano_disponivel {
            format!("Ativa ({}) · {anos}", c.ultimo_ano)
        } else {
            format!("Histórico ({anos})")
        };
        meta_rows.push(("Consignação IRS/IVA (AT)", estado));
    }
    if let Some(g) = &p.gleif {
        let mut ginfo = format!("`{}`", g.lei);
        if let Some(st) = &g.entity_status {
            let _ = write!(ginfo, " · {st}");
        }
        if let Some(elf) = &g.legal_form_elf {
            let _ = write!(ginfo, " · ELF `{elf}`");
        }
        if let Some(bic) = &g.bic {
            let _ = write!(ginfo, " · BIC `{bic}`");
        }
        meta_rows.push(("GLEIF (LEI)", ginfo));
        if let Some(addr) = format_gleif_address(g) {
            meta_rows.push(("Morada legal (GLEIF)", addr));
        }
    }
    if !p.nomes_alternativos.is_empty() {
        meta_rows.push(("Nomes alternativos", p.nomes_alternativos.join(" ; ")));
    }

    let _ = writeln!(out, "## 1. Identificação Oficial\n");
    let _ = writeln!(out, "| Campo | Valor |");
    let _ = writeln!(out, "| :--- | :--- |");
    meta_rows.extend(p.detalhes_identidade());
    for (k, v) in meta_rows {
        let _ = writeln!(out, "| {k} | {} |", escape_md_cell(&v));
    }
    let _ = writeln!(out);

    // 2. Resumo Executivo
    let _ = writeln!(out, "## 2. Resumo Executivo por Fonte\n");
    let _ = writeln!(
        out,
        "| Fonte Oficial | Registos / Projetos | Montante Principal |"
    );
    let _ = writeln!(out, "| :--- | ---: | ---: |");
    if !p.prr.totais_por_papel.is_empty() {
        for r in &p.prr.totais_por_papel {
            let _ = writeln!(
                out,
                "| PRR ({}) | {} | {} (pago: {}) |",
                escape_md_cell(&r.papel),
                fmt_int(r.num_projetos),
                fmt_eur(r.valor_contratado),
                fmt_eur(r.valor_pago),
            );
        }
    }
    if !p.prr.contratualizacao.is_empty() {
        let total_contr: f64 = p
            .prr
            .contratualizacao
            .iter()
            .filter_map(|c| c.montante_contratualizado)
            .sum();
        let total_pago: f64 = p
            .prr
            .contratualizacao
            .iter()
            .filter_map(|c| c.valor_pago)
            .sum();
        let _ = writeln!(
            out,
            "| PRR (Contratualização) | {} | {} (pago: {}) |",
            fmt_int(p.prr.contratualizacao.len() as u64),
            fmt_eur(total_contr),
            fmt_eur(total_pago),
        );
    }
    if p.pt2030.total_operacoes > 0 {
        let _ = writeln!(
            out,
            "| PT2030 (AD&C) | {} | {} (fundo aprovado · pago: {}) |",
            fmt_int(p.pt2030.total_operacoes),
            fmt_eur(p.pt2030.entidade_fundo_aprovado_total),
            fmt_eur(p.pt2030.entidade_fundo_pago_total),
        );
    }
    if p.pt2020.total_operacoes > 0 {
        let _ = writeln!(
            out,
            "| PT2020 / MAR2020 (AD&C) | {} | {} (quota estimada · exec.: {}) |",
            fmt_int(p.pt2020.total_operacoes),
            fmt_eur(p.pt2020.apoio_aprovado_proporcional_estimado),
            fmt_eur(p.pt2020.apoio_executado_proporcional_estimado),
        );
    }
    if p.eu_fts.total_registos > 0 {
        let _ = writeln!(
            out,
            "| Fundos UE diretos (EU FTS) | {} ({} projetos) | {} (contratado · cons.: {}) |",
            fmt_int(p.eu_fts.total_registos),
            fmt_int(p.eu_fts.total_projetos_distintos),
            fmt_eur(p.eu_fts.montante_contratado_total),
            fmt_eur(p.eu_fts.montante_consumido_total),
        );
    }
    if let Some(h) = &p.portal_base.resumo_historico {
        if h.tot_adjudicatario > 0 {
            let _ = writeln!(
                out,
                "| Portal BASE — Adjudicatário (histórico) | {} | {} |",
                fmt_int(h.tot_adjudicatario),
                fmt_eur(h.tot_valor_adjudicatario),
            );
        }
        if h.tot_adjudicante > 0 {
            let _ = writeln!(
                out,
                "| Portal BASE — Adjudicante (histórico) | {} | {} |",
                fmt_int(h.tot_adjudicante),
                fmt_eur(h.tot_valor_adjudicante),
            );
        }
    }
    if p.portal_base.modificacoes.total_modificacoes > 0 {
        let m = &p.portal_base.modificacoes;
        let _ = writeln!(
            out,
            "| Portal BASE — Modificações | {} ({} contratos) | {} (Δ prazo: {:+}d) |",
            fmt_int(m.total_modificacoes),
            fmt_int(m.total_contratos_modificados),
            fmt_eur_signed(m.delta_preco_total),
            m.delta_prazo_dias_total,
        );
    }
    if p.portal_base.anuncios.total_anuncios > 0 {
        let an = &p.portal_base.anuncios;
        let _ = writeln!(
            out,
            "| Portal BASE — Anúncios | {} | {} (preço base) |",
            fmt_int(an.total_anuncios),
            fmt_eur(an.preco_base_total),
        );
    }
    if p.subvencoes.total_recebidas > 0 {
        let _ = writeln!(
            out,
            "| Subvenções & Doações (IGF — recebidas) | {} | {} |",
            fmt_int(p.subvencoes.total_recebidas),
            fmt_eur(p.subvencoes.valor_total_recebido),
        );
    }
    if p.subvencoes.total_concedidas > 0 {
        let _ = writeln!(
            out,
            "| Subvenções & Doações (IGF — concedidas) | {} | {} |",
            fmt_int(p.subvencoes.total_concedidas),
            fmt_eur(p.subvencoes.valor_total_concedido),
        );
    }
    if p.beneficios_fiscais.total_registos > 0 {
        let _ = writeln!(
            out,
            "| Benefícios Fiscais (AT · Art.º 15.º-A EBF) | {} | {} |",
            fmt_int(p.beneficios_fiscais.total_registos),
            fmt_eur(p.beneficios_fiscais.valor_total),
        );
    }
    let _ = writeln!(out);

    let mut sec_num: u32 = 3;

    // Fundos Europeus & Nacionais
    if !p.prr.projetos.is_empty()
        || !p.prr.contratualizacao.is_empty()
        || !p.pt2030.operacoes.is_empty()
        || !p.pt2020.operacoes.is_empty()
        || !p.eu_fts.registos.is_empty()
    {
        let _ = writeln!(out, "## {sec_num}. Fundos Europeus e Nacionais\n");
        sec_num += 1;

        if !p.prr.projetos.is_empty() {
            let _ = writeln!(out, "### PRR — Recuperar Portugal (Projetos)\n");
            let _ = writeln!(
                out,
                "| Código | Papel | Projeto | Contratado (Entidade) | Pago (Entidade) |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | ---: |");
            for pr in &p.prr.projetos {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} | {} |",
                    escape_md_cell(&pr.cd_projeto),
                    escape_md_cell(pr.papel_entidade.as_deref().unwrap_or("-")),
                    escape_md_cell(pr.ds_projeto.as_deref().unwrap_or("-")),
                    fmt_eur(pr.entidade_valor_contratado.unwrap_or(0.0)),
                    fmt_eur(pr.entidade_valor_pago.unwrap_or(0.0)),
                );
            }
            let _ = writeln!(out);
        }

        if !p.prr.contratualizacao.is_empty() {
            let _ = writeln!(out, "### PRR — Contratualização\n");
            let _ = writeln!(
                out,
                "| Código | Investimento | Contrato | Assinatura | Contratualizado | Pago | Estado |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | :--- | ---: | ---: | :--- |");
            for c in &p.prr.contratualizacao {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} | {} | {} | {} |",
                    escape_md_cell(c.cd_contrato.as_deref().unwrap_or("-")),
                    escape_md_cell(c.cd_investimento.as_deref().unwrap_or("-")),
                    escape_md_cell(c.ds_contrato.as_deref().unwrap_or("-")),
                    escape_md_cell(c.dt_assinatura.as_deref().unwrap_or("-")),
                    fmt_eur(c.montante_contratualizado.unwrap_or(0.0)),
                    fmt_eur(c.valor_pago.unwrap_or(0.0)),
                    escape_md_cell(c.estado.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }

        if !p.pt2030.operacoes.is_empty() {
            let _ = writeln!(out, "### PT2030 — AD&C\n");
            let _ = writeln!(
                out,
                "| Código | Operação | Papel | Fundo Aprovado | Estado |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | :--- |");
            for op in &p.pt2030.operacoes {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} | {} |",
                    escape_md_cell(&op.codigo_operacao),
                    escape_md_cell(op.nome.as_deref().unwrap_or("-")),
                    escape_md_cell(op.papel.as_deref().unwrap_or("-")),
                    fmt_eur(op.entidade_fundo_aprovado.unwrap_or(0.0)),
                    escape_md_cell(op.estado.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }

        if !p.pt2020.operacoes.is_empty() {
            let _ = writeln!(out, "### PT2020 / MAR2020 — AD&C\n");
            let _ = writeln!(
                out,
                "| Fonte | Código | Programa | Quota | Apoio Operação |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | ---: |");
            for op in &p.pt2020.operacoes {
                let _ = writeln!(
                    out,
                    "| {} | `{}` | {} | {} | {} |",
                    escape_md_cell(&op.programa_fonte),
                    escape_md_cell(&op.codigo_operacao),
                    escape_md_cell(op.programa_operacional.as_deref().unwrap_or("-")),
                    fmt_pct_0(op.percentagem.unwrap_or(100.0)),
                    fmt_eur(op.operacao_apoio_aprovado.unwrap_or(0.0)),
                );
            }
            let _ = writeln!(out);
        }

        if !p.eu_fts.registos.is_empty() {
            let _ = writeln!(out, "### Fundos UE Diretos — EU FTS (Comissão Europeia)\n");
            let _ = writeln!(
                out,
                "| Ano | Programa | Projeto / Assunto | Contratado | Consumido |"
            );
            let _ = writeln!(out, "| ---: | :--- | :--- | ---: | ---: |");
            for g in &p.eu_fts.registos {
                let subj = g
                    .acronimo
                    .as_deref()
                    .or(g.assunto.as_deref())
                    .unwrap_or("-");
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    g.ano,
                    escape_md_cell(g.programa.as_deref().unwrap_or("-")),
                    escape_md_cell(subj),
                    fmt_eur(g.montante_contratado.or(g.montante_estimado).unwrap_or(0.0)),
                    g.montante_consumido
                        .map(fmt_eur)
                        .unwrap_or_else(|| "-".into()),
                );
            }
            let _ = writeln!(out);
        }
    }

    // Portal BASE
    let base = &p.portal_base;
    if !base.como_adjudicatario.contratos.is_empty()
        || !base.como_adjudicante.contratos.is_empty()
        || !base.modificacoes.registos.is_empty()
        || !base.anuncios.registos.is_empty()
    {
        let _ = writeln!(
            out,
            "## {sec_num}. Contratação Pública — Portal BASE (IMPIC)\n"
        );
        sec_num += 1;
        write_md_base_contracts(
            &mut out,
            "Contratos como Adjudicatário (Fornecedor)",
            &base.como_adjudicatario.contratos,
        );
        write_md_base_contracts(
            &mut out,
            "Contratos como Adjudicante (Comprador)",
            &base.como_adjudicante.contratos,
        );
        if !base.modificacoes.registos.is_empty() {
            let _ = writeln!(out, "### Modificações Contratuais\n");
            let _ = writeln!(
                out,
                "| Contrato | Data | Papel | Δ Preço | Δ Prazo | Fundamento |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | ---: | :--- |");
            for m in &base.modificacoes.registos {
                let dp = match (m.delta_preco, m.delta_preco_pct) {
                    (Some(d), Some(pct)) => {
                        format!("{} ({})", fmt_eur_signed(d), fmt_pct_signed(pct))
                    }
                    (Some(d), None) => fmt_eur_signed(d),
                    _ => "-".to_string(),
                };
                let dd = m
                    .delta_prazo_dias
                    .map(|d| format!("{d:+}d"))
                    .unwrap_or_else(|| "-".into());
                let _ = writeln!(
                    out,
                    "| `#{}` | {} | {} | {} | {} | {} |",
                    escape_md_cell(&m.id_contrato),
                    escape_md_cell(m.data_modificacao.as_deref().unwrap_or("-")),
                    escape_md_cell(&m.papel),
                    dp,
                    dd,
                    escape_md_cell(m.fundamento.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }
        if !base.anuncios.registos.is_empty() {
            let _ = writeln!(out, "### Anúncios Publicados (Entidade Adjudicante)\n");
            let _ = writeln!(
                out,
                "| Anúncio | Data Pub. | Modelo | Preço Base | Limite Propostas | Descrição |"
            );
            let _ = writeln!(out, "| :--- | :--- | :--- | ---: | :--- | :--- |");
            for an in &base.anuncios.registos {
                let num_lbl = an.n_anuncio.as_deref().unwrap_or(&an.id_anuncio);
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} | {} | {} | {} |",
                    escape_md_cell(num_lbl),
                    escape_md_cell(an.data_publicacao.as_deref().unwrap_or("-")),
                    escape_md_cell(an.modelo_anuncio.as_deref().unwrap_or("-")),
                    an.preco_base.map(fmt_eur).unwrap_or_else(|| "-".into()),
                    escape_md_cell(an.data_limite_propostas.as_deref().unwrap_or("-")),
                    escape_md_cell(an.descricao.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }
    }

    // Benefícios Fiscais & Subvenções IGF
    if p.beneficios_fiscais.total_registos > 0 || !p.subvencoes.recebidas.is_empty() {
        let _ = writeln!(
            out,
            "## {sec_num}. Benefícios Fiscais (AT) & Subvenções (IGF)\n"
        );
        sec_num += 1;
        if p.beneficios_fiscais.total_registos > 0 {
            let bf = &p.beneficios_fiscais;
            let _ = writeln!(
                out,
                "### Benefícios Fiscais — AT (Total líquido: {} em {} registos)\n",
                fmt_eur(bf.valor_total),
                fmt_int(bf.total_registos)
            );
            if !bf.totais_por_imposto.is_empty() {
                let _ = writeln!(out, "| Imposto | Registos | Valor Total |");
                let _ = writeln!(out, "| :--- | ---: | ---: |");
                for i in &bf.totais_por_imposto {
                    let _ = writeln!(
                        out,
                        "| {} | {} | {} |",
                        escape_md_cell(&i.imposto),
                        fmt_int(i.num_registos),
                        fmt_eur(i.valor_total)
                    );
                }
                let _ = writeln!(out);
            }
        }
        if !p.subvencoes.recebidas.is_empty() {
            let _ = writeln!(out, "### Subvenções & Doações Recebidas (IGF)\n");
            let _ = writeln!(out, "| Ano | Tipo | Concedente | Valor | Finalidade |");
            let _ = writeln!(out, "| ---: | :--- | :--- | ---: | :--- |");
            for s in &p.subvencoes.recebidas {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    s.ano,
                    escape_md_cell(&s.tipo),
                    escape_md_cell(s.contraparte_nome.as_deref().unwrap_or("-")),
                    fmt_eur(s.valor.unwrap_or(0.0)),
                    escape_md_cell(s.finalidade.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out);
        }
    }

    // Finanças Municipais (INE) — apenas municípios
    if let Some(fm) = &p.financas_municipais {
        write_md_financas_municipais(&mut out, sec_num, fm);
        sec_num += 1;
    }

    if let Some(data) = indicators {
        let _ = writeln!(out, "## {sec_num}. Evolução da contratação — Portal BASE\n");
        sec_num += 1;
        if !data.anos.is_empty() {
            out.push_str(
                "| Ano | Papel | Contratos | Valor contratual |\n| ---: | --- | ---: | ---: |\n",
            );
            for row in &data.anos {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} |",
                    row.ano,
                    escape_md_cell(&row.papel),
                    row.contratos,
                    fmt_eur(row.valor_total)
                );
            }
            out.push('\n');
        }
        if data.anuncios > 0 {
            let _ = writeln!(
                out,
                "Tempo até à primeira assinatura. Anúncios publicados {} · excluídos por falta de ligação ou datas válidas {}.\n",
                data.anuncios, data.anuncios_excluidos
            );
            if !data.prazos_assinatura.is_empty() {
                out.push_str(
                    "| Procedimento | Anúncios | Mediana em dias |\n| --- | ---: | ---: |\n",
                );
                for row in &data.prazos_assinatura {
                    let _ = writeln!(
                        out,
                        "| {} | {} | {} |",
                        escape_md_cell(&row.procedimento),
                        row.anuncios,
                        row.mediana_dias.to_string().replace('.', ",")
                    );
                }
                out.push('\n');
            }
        }
    }

    if !market.is_empty() {
        let _ = writeln!(
            out,
            "## {sec_num}. Concentração e comparação — Portal BASE\n"
        );
        sec_num += 1;
        write_md_blocks(&mut out, market);
    }

    // Análise, Indicadores Objetivos, Rede, GLEIF L2 & Benchmark BdP
    if !p.analise.is_empty() {
        let a = &p.analise;
        let _ = writeln!(
            out,
            "## {sec_num}. Análise de Contratação, Rede de Parceiros & Benchmarks\n"
        );
        for (lbl, sig_opt) in [
            ("Portal BASE como Adjudicatário", &a.base_como_adjudicatario),
            ("Portal BASE como Adjudicante", &a.base_como_adjudicante),
        ] {
            if let Some(s) = sig_opt {
                write_md_signals(&mut out, lbl, s);
            }
        }
        if let Some(ind) = &a.indicadores_contratacao {
            write_md_procurement_indicators(&mut out, ind);
        }
        for (k, v) in a.detalhes_base(usize::MAX) {
            let _ = writeln!(out, "- **{k}** · {}", escape_md_cell(&v));
        }
        let _ = writeln!(out);
        write_md_partners(
            &mut out,
            "Principais Compradores (BASE)",
            &a.top_compradores_base,
        );
        write_md_partners(
            &mut out,
            "Principais Fornecedores (BASE)",
            &a.top_fornecedores_base,
        );
        write_md_partners(
            &mut out,
            "Principais Parceiros em Consórcios",
            &a.top_parceiros_consorcio,
        );
        write_md_partners(
            &mut out,
            "Principais Concedentes (IGF)",
            &a.top_concedentes_igf,
        );

        if let Some(grp) = &a.grupo_economico {
            let _ = writeln!(out, "### Grupo Económico (GLEIF Level 2)\n");
            let _ = writeln!(out, "| Tipo | Identificador | Entidade | País | Relação |");
            let _ = writeln!(out, "| :--- | :--- | :--- | :--- | :--- |");
            for (kind_lbl, nodes) in [
                ("Mãe direta", &grp.empresa_mae_direta),
                ("Mãe última", &grp.empresa_mae_ultima),
                ("Subsidiária", &grp.subsidiarias),
                ("Outra", &grp.outras_relacoes),
            ] {
                for n in nodes {
                    let id = n
                        .nif
                        .as_deref()
                        .map(|x| format!("NIF `{x}`"))
                        .unwrap_or_else(|| format!("LEI `{}`", n.lei));
                    let _ = writeln!(
                        out,
                        "| {kind_lbl} | {id} | {} | {} | {} |",
                        escape_md_cell(&n.nome),
                        escape_md_cell(&n.pais),
                        escape_md_cell(&n.rel_label_pt),
                    );
                }
            }
            let _ = writeln!(out);
        }

        if let Some(bm) = &a.benchmark_setor {
            write_md_benchmark(&mut out, bm);
        }
    }

    let _ = writeln!(out, "---\n");
    let _ = writeln!(
        out,
        "*Relatório gerado por `nifrs v{}` a partir de dados abertos oficiais (`dados.gov.pt`, AT, Comissão Europeia, GLEIF, Banco de Portugal e INE). Snapshot: `{}`. Exclui pessoas singulares por conformidade RGPD. Os indicadores objetivos de contratação pública baseiam-se exclusivamente nos registos publicados no Portal BASE e não constituem juízo de ilegalidade.*",
        crate::VERSION,
        format_snapshot_ts(p.built_at.as_deref()),
    );

    out
}

fn write_md_base_contracts(out: &mut String, heading: &str, items: &[BaseContractItem]) {
    if items.is_empty() {
        return;
    }
    let _ = writeln!(out, "### {heading}\n");
    let _ = writeln!(
        out,
        "| Contrato | Data | Procedimento | Preço Contratual | Objeto |"
    );
    let _ = writeln!(out, "| :--- | :--- | :--- | ---: | :--- |");
    for c in items {
        let _ = writeln!(
            out,
            "| `#{}` | {} | {} | {} | {} |",
            escape_md_cell(&c.id_contrato),
            escape_md_cell(c.data_celebracao.as_deref().unwrap_or("-")),
            escape_md_cell(c.tipo_procedimento.as_deref().unwrap_or("-")),
            fmt_eur(c.preco_contratual.unwrap_or(0.0)),
            escape_md_cell(c.objeto.as_deref().unwrap_or("-")),
        );
    }
    let _ = writeln!(out);
}

fn write_md_signals(out: &mut String, heading: &str, s: &BaseProcurementSignals) {
    let _ = writeln!(
        out,
        "### {heading} ({} contratos · {})\n",
        fmt_int(s.total_contratos),
        fmt_eur(s.valor_total)
    );
    let _ = writeln!(out, "| Indicador | Valor |");
    let _ = writeln!(out, "| :--- | ---: |");
    let _ = writeln!(
        out,
        "| Ajuste direto | {} ({} · {} €) |",
        fmt_pct(s.ajustes_diretos_pct),
        fmt_int(s.ajustes_diretos_count),
        fmt_pct(s.ajustes_diretos_valor_pct),
    );
    let _ = writeln!(
        out,
        "| Consulta prévia | {} ({} · {} €) |",
        fmt_pct(s.consultas_previas_pct),
        fmt_int(s.consultas_previas_count),
        fmt_pct(s.consultas_previas_valor_pct),
    );
    let _ = writeln!(
        out,
        "| Concurso público/limitado | {} ({} · {} €) |",
        fmt_pct(s.concursos_pct),
        fmt_int(s.concursos_count),
        fmt_pct(s.concursos_valor_pct),
    );
    if let Some(v) = s.variacao_media_vs_base_pct {
        let _ = writeln!(
            out,
            "| Variação média vs. preço base | {} |",
            fmt_pct_signed(v)
        );
    }
    if let Some(c) = s.media_concorrentes {
        let _ = writeln!(out, "| Média de concorrentes | {} |", fmt_dec1(c));
    }
    if let Some(cv) = s.media_convidados {
        let _ = writeln!(out, "| Média de convidados | {} |", fmt_dec1(cv));
    }
    if s.contratos_modificados_count > 0 {
        let _ = writeln!(
            out,
            "| Contratos modificados | {} ({}) |",
            fmt_int(s.contratos_modificados_count),
            fmt_pct(s.contratos_modificados_pct),
        );
    }
    if s.contratos_ecologicos_count > 0 {
        let _ = writeln!(
            out,
            "| Contratos ecológicos | {} ({}) |",
            fmt_int(s.contratos_ecologicos_count),
            fmt_pct(s.contratos_ecologicos_pct),
        );
    }
    if let Some(t1) = s.concentracao_top1_pct {
        let t3 = s
            .concentracao_top3_pct
            .map(|v| format!(" / Top-3: {}", fmt_pct(v)))
            .unwrap_or_default();
        let _ = writeln!(out, "| Concentração | Top-1: {}{t3} |", fmt_pct(t1));
    }
    let _ = writeln!(out);
}

fn write_md_procurement_indicators(out: &mut String, ind: &ProcurementIndicators) {
    if ind.is_empty() {
        return;
    }
    let _ = writeln!(
        out,
        "### Indicadores Objetivos de Contratação Pública (Portal BASE)\n"
    );
    let _ = writeln!(
        out,
        "> *Nota metodológica:* sinais puramente factuais derivados dos contratos publicados no Portal BASE — não constituem juízo de ilegalidade ou irregularidade.\n"
    );
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicatario {
        let _ = writeln!(
            out,
            "- **Concursos com 1 concorrente (como adjudicatário):** {} de {} ({}) · {}",
            fmt_int(sb.concursos_1_concorrente),
            fmt_int(sb.total_concursos_com_dados),
            fmt_pct(sb.pct_1_concorrente),
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicante {
        let _ = writeln!(
            out,
            "- **Concursos com 1 concorrente (como adjudicante):** {} de {} ({}) · {}",
            fmt_int(sb.concursos_1_concorrente),
            fmt_int(sb.total_concursos_com_dados),
            fmt_pct(sb.pct_1_concorrente),
            fmt_eur(sb.valor_1_concorrente),
        );
    }
    for c in &ind.concentracoes_elevadas {
        let _ = writeln!(
            out,
            "- **Concentração elevada (como {}):** {} do valor ({} de {} contratos · {}) com `{}` ({})",
            c.papel_entidade,
            fmt_pct(c.quota_valor_pct),
            fmt_int(c.num_contratos_parceiro),
            fmt_int(c.total_contratos_papel),
            fmt_eur(c.valor_parceiro),
            c.contraparte_nif,
            escape_md_cell(&c.contraparte_nome),
        );
    }
    if !ind.ajustes_diretos_acima_limiar.is_empty() {
        let _ = writeln!(
            out,
            "\n**Ajustes diretos sucessivos abaixo do limiar CCP cuja soma anual o ultrapassa:**\n"
        );
        let _ = writeln!(
            out,
            "| Ano | Papel | Contraparte | Categoria (Limiar) | Contratos | Soma Anual |"
        );
        let _ = writeln!(out, "| ---: | :--- | :--- | :--- | ---: | ---: |");
        for cl in &ind.ajustes_diretos_acima_limiar {
            let cat_lbl = if cl.categoria == "empreitada" {
                "Empreitada (30 000 €)"
            } else {
                "Bens/Serviços (20 000 €)"
            };
            let _ = writeln!(
                out,
                "| {} | {} | `{}` {} | {} | {} | {} |",
                cl.ano,
                escape_md_cell(&cl.papel_entidade),
                escape_md_cell(&cl.contraparte_nif),
                escape_md_cell(&cl.contraparte_nome),
                cat_lbl,
                fmt_int(cl.num_contratos),
                fmt_eur(cl.valor_total),
            );
        }
    }
    if !ind.derrapagens_relevantes.is_empty() {
        let _ = writeln!(
            out,
            "\n**Modificações com derrapagem relevante (Δ preço ≥ +25% ou Δ prazo ≥ +180 dias):**\n"
        );
        let _ = writeln!(
            out,
            "| Contrato | Ano | Papel | Δ Preço | Δ Prazo | Objeto |"
        );
        let _ = writeln!(out, "| :--- | ---: | :--- | ---: | ---: | :--- |");
        for d in &ind.derrapagens_relevantes {
            let dp = match (d.delta_preco, d.delta_preco_pct) {
                (Some(v), Some(pct)) => {
                    format!("{} ({})", fmt_eur_signed(v), fmt_pct_signed(pct))
                }
                (Some(v), None) => fmt_eur_signed(v),
                _ => "-".into(),
            };
            let dd = d
                .delta_prazo_dias
                .map(|x| format!("{x:+}d"))
                .unwrap_or_else(|| "-".into());
            let _ = writeln!(
                out,
                "| `#{}` | {} | {} | {} | {} | {} |",
                escape_md_cell(&d.id_contrato),
                d.ano.map(|a| a.to_string()).unwrap_or_else(|| "-".into()),
                escape_md_cell(&d.papel_entidade),
                dp,
                dd,
                escape_md_cell(d.objeto.as_deref().unwrap_or("-")),
            );
        }
    }
    let _ = writeln!(out);
}

fn write_md_partners(out: &mut String, heading: &str, partners: &[PartnerSummary]) {
    if partners.is_empty() {
        return;
    }
    let _ = writeln!(out, "### {heading}\n");
    let _ = writeln!(
        out,
        "| NIF | Entidade | Ocorrências | Valor Total | Quota |"
    );
    let _ = writeln!(out, "| :--- | :--- | ---: | ---: | ---: |");
    for p in partners {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} |",
            escape_md_cell(&p.nif),
            escape_md_cell(&p.nome),
            fmt_int(p.contagem),
            fmt_eur(p.valor_total),
            p.quota_valor_pct.map(fmt_pct).unwrap_or_else(|| "-".into()),
        );
    }
    let _ = writeln!(out);
}

fn write_md_benchmark(out: &mut String, bm: &BpstatBenchmarkInfo) {
    let s = &bm.setor;
    let nat = bm.media_nacional_snf.as_ref();
    let _ = writeln!(
        out,
        "### Benchmark do Setor (Banco de Portugal · BPstat {} · CAE `{}` do PRR → {})\n",
        bm.ano,
        escape_md_cell(&bm.cae_entidade),
        escape_md_cell(&bm.setor_nome),
    );
    let _ = writeln!(out, "| Rácio Financeiro | Setor | Média Nacional SNF |");
    let _ = writeln!(out, "| :--- | ---: | ---: |");
    let rows = [
        (
            "Margem EBITDA",
            s.margem_ebitda_pct,
            nat.and_then(|n| n.margem_ebitda_pct),
        ),
        (
            "Autonomia financeira",
            s.autonomia_financeira_pct,
            nat.and_then(|n| n.autonomia_financeira_pct),
        ),
        (
            "Rendibilidade dos capitais próprios (ROE)",
            s.rendibilidade_cp_pct,
            nat.and_then(|n| n.rendibilidade_cp_pct),
        ),
        (
            "Endividamento",
            s.endividamento_pct,
            nat.and_then(|n| n.endividamento_pct),
        ),
        (
            "Peso dos gastos com pessoal",
            s.peso_gastos_pessoal_pct,
            nat.and_then(|n| n.peso_gastos_pessoal_pct),
        ),
        (
            "Margem líquida",
            s.margem_liquida_pct,
            nat.and_then(|n| n.margem_liquida_pct),
        ),
    ];
    for (lbl, sv, nv) in rows {
        if let Some(val) = sv {
            let _ = writeln!(
                out,
                "| {lbl} | {} | {} |",
                fmt_pct(val),
                nv.map(fmt_pct).unwrap_or_else(|| "-".into())
            );
        }
    }
    if let Some(vn) = s.volume_negocios_medio_eur {
        let _ = writeln!(
            out,
            "| Volume de negócios médio / empresa | {} | {} |",
            fmt_eur(vn),
            nat.and_then(|n| n.volume_negocios_medio_eur)
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into())
        );
    }
    if let Some(n) = s.num_empresas {
        let _ = writeln!(
            out,
            "| Empresas no setor | {} | {} |",
            fmt_int(n as u64),
            nat.and_then(|m| m.num_empresas)
                .map(|m| fmt_int(m as u64))
                .unwrap_or_else(|| "-".into())
        );
    }
    let _ = writeln!(out);
}

fn write_md_financas_municipais(out: &mut String, sec_num: u32, fm: &IneFinancasMunicipaisSummary) {
    let _ = writeln!(
        out,
        "## {sec_num}. Finanças Municipais — INE ({} · DICO `{}` · {})\n",
        escape_md_cell(&fm.municipio_nome),
        escape_md_cell(&fm.dico),
        fm.ultimo_ano
    );
    let _ = writeln!(
        out,
        "| Ano | Receitas Totais | Despesas Totais | Rec. Próprias | Desp. Pessoal | Rácio NF | Rec./Hab. |"
    );
    let _ = writeln!(out, "| ---: | ---: | ---: | ---: | ---: | ---: | ---: |");
    for y in &fm.evolucao_anual {
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {} | {} |",
            y.ano,
            y.receitas_total_eur
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into()),
            y.despesas_total_eur
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into()),
            y.receitas_proprias_pct
                .map(fmt_pct)
                .unwrap_or_else(|| "-".into()),
            y.despesas_pessoal_pct
                .map(fmt_pct)
                .unwrap_or_else(|| "-".into()),
            y.racio_rec_desp_nf_pct
                .map(fmt_pct)
                .unwrap_or_else(|| "-".into()),
            y.receita_nf_por_habitante_eur
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into()),
        );
    }
    let _ = writeln!(out);
}

// =============================================================================
// HTML / PDF A4 (Editorial Executive Dossier · 100% CSP-safe Inline SVG)
// =============================================================================

fn render_html(
    p: &EntityProfile,
    indicators: Option<&Indicadores>,
    market: &[ReportBlock],
) -> String {
    let mut out = String::with_capacity(110_000);
    let title = format!("{} (NIF {}) — Dossiê nifrs", p.nome_principal, p.nif);
    let snapshot_date = p
        .built_at
        .as_deref()
        .map(|s| s.get(..10).unwrap_or(s))
        .unwrap_or("—");

    let _ = writeln!(
        out,
        r#"<!doctype html>
<html lang="pt-PT">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{}</title>
<style>
  {}
  @page {{ size: A4; margin: 14mm 13mm 15mm 13mm; }}
  :root {{
    --ink: #0a0a0b;
    --secondary: #48484f;
    --muted: #636369;
    --subtle: #a1a1aa;
    --line: #e4e4e7;
    --edge: #d4d4d8;
    --bg: #ffffff;
    --tint: #fafafa;
    --bar-1: #0a0a0b;
    --bar-2: #52525b;
    --bar-3: #a1a1aa;
    --bar-4: #d4d4d8;
    --danger: #b91c1c;
    --sans: "DM Sans", "SF Pro Display", "Inter", "Adwaita Sans", "Helvetica Neue", -apple-system, sans-serif;
    --mono: ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace;
  }}
  * {{ box-sizing: border-box; }}
  html {{ background: #f4f4f5; }}
  body {{
    font-family: var(--sans);
    color: var(--ink);
    background: var(--bg);
    margin: 24px auto;
    max-width: 960px;
    padding: 0;
    line-height: 1.5;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    border-top: 2px solid var(--ink);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.05), 0 16px 40px rgba(0, 0, 0, 0.05);
    -webkit-font-smoothing: antialiased;
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
  }}
  .wrap {{ padding: 30px 36px 32px; }}
  header {{
    padding-bottom: 18px;
    margin-bottom: 20px;
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
    flex-wrap: wrap;
  }}
  .eyebrow {{
    font-size: 10px;
    font-weight: 500;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
    margin-bottom: 6px;
  }}
  h1 {{
    margin: 0 0 6px;
    font-size: 26px;
    font-weight: 500;
    line-height: 1.15;
    letter-spacing: -0.03em;
    color: var(--ink);
  }}
  h2 {{
    font-size: 14px;
    font-weight: 600;
    letter-spacing: -0.015em;
    margin: 28px 0 10px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--ink);
    color: var(--ink);
    display: flex;
    align-items: baseline;
    gap: 8px;
    break-after: avoid;
    page-break-after: avoid;
  }}
  .sec-num {{
    font-size: 11px;
    font-weight: 500;
    color: var(--muted);
    letter-spacing: 0.03em;
  }}
  h3 {{
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    margin: 20px 0 8px;
    color: var(--secondary);
    break-after: avoid;
    page-break-after: avoid;
  }}
  p {{ margin: 6px 0; }}
  .meta-line {{
    font-size: 12px;
    color: var(--secondary);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
  }}
  .meta-line .sep {{ color: var(--subtle); }}
  .meta-tag {{
    font-size: 11px;
    font-weight: 500;
    color: var(--ink);
    border: 1px solid var(--edge);
    border-radius: 999px;
    padding: 0 7px;
    line-height: 1.55;
  }}
  .mono {{ font-family: var(--mono); font-variant-numeric: tabular-nums; }}
  .nowrap {{ white-space: nowrap; }}
  .num {{ text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }}
  .muted {{ color: var(--muted); }}
  .small {{ font-size: 11px; color: var(--muted); }}
  .print-btn {{
    padding: 7px 14px;
    border: 1px solid var(--ink);
    background: var(--ink);
    color: #fff;
    border-radius: 7px;
    cursor: pointer;
    font-family: inherit;
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
  }}
  .print-btn:hover {{ background: #27272a; border-color: #27272a; }}

  /* Architectural Executive KPI strip (zero colored top borders) */
  .kpi-grid {{
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    margin: 0 0 22px;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .kpi-card {{
    padding: 13px 14px;
    border-right: 1px solid var(--line);
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .kpi-card:first-child {{ padding-left: 0; }}
  .kpi-card:last-child {{ border-right: none; padding-right: 0; }}
  .kpi-label {{
    font-size: 10.5px;
    font-weight: 500;
    color: var(--muted);
    margin-bottom: 5px;
  }}
  .kpi-val {{
    font-size: 20px;
    font-weight: 500;
    letter-spacing: -0.03em;
    line-height: 1.15;
    color: var(--ink);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }}
  .kpi-sub {{
    margin-top: 4px;
    font-size: 11px;
    color: var(--muted);
    line-height: 1.35;
  }}

  /* Meta grid */
  .meta-grid {{
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(215px, 1fr));
    gap: 8px 20px;
    padding: 0 0 16px;
    border-bottom: 1px solid var(--line);
    margin: 0 0 18px;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .meta-item dt {{
    font-size: 10px;
    font-weight: 500;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }}
  .meta-item dd {{ margin: 2px 0 0; font-size: 12px; color: var(--ink); overflow-wrap: break-word; }}

  /* Tables */
  table {{ width: 100%; border-collapse: collapse; margin: 6px 0 16px; font-size: 12.5px; }}
  thead {{ display: table-header-group; }}
  tfoot {{ display: table-footer-group; }}
  tr {{ break-inside: avoid; page-break-inside: avoid; }}
  th, td {{ border-bottom: 1px solid var(--line); padding: 7px 8px; text-align: left; vertical-align: top; }}
  tr > :first-child {{ padding-left: 0; }}
  tr > :last-child {{ padding-right: 0; }}
  th {{
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    border-bottom: 1px solid var(--edge);
    white-space: nowrap;
    padding-top: 4px;
    padding-bottom: 7px;
  }}
  td.desc {{ overflow-wrap: break-word; word-break: normal; }}

  /* Subtle methodology note & charts */
  .callout {{
    border-left: 1.5px solid var(--secondary);
    padding: 4px 0 4px 12px;
    font-size: 11.5px;
    color: var(--secondary);
    margin: 8px 0 14px;
    break-inside: avoid;
    page-break-inside: avoid;
    break-after: avoid;
    page-break-after: avoid;
  }}
  .chart-box {{
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    padding: 12px 0;
    margin: 8px 0 16px;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .chart-title {{
    font-size: 10.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    margin-bottom: 10px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }}
  .legend {{
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    font-size: 11px;
    color: var(--secondary);
    margin-top: 8px;
  }}
  .legend-item {{ display: inline-flex; align-items: center; gap: 5px; white-space: nowrap; }}
  .swatch {{ width: 8px; height: 8px; border-radius: 2px; display: inline-block; flex: none; }}
  .mini-bar-wrap {{
    display: inline-flex;
    align-items: center;
    gap: 7px;
    justify-content: flex-end;
    white-space: nowrap;
  }}
  .mini-track {{
    width: 48px;
    height: 3.5px;
    background: var(--line);
    border-radius: 99px;
    overflow: hidden;
    display: inline-block;
    vertical-align: middle;
  }}
  .mini-fill {{
    height: 100%;
    background: var(--ink);
    border-radius: 99px;
    display: block;
  }}
  .alert-grid {{
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 10px;
    margin: 8px 0 14px;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .alert-card {{
    border: 1px solid var(--line);
    border-left: 2px solid var(--ink);
    padding: 9px 12px;
    font-size: 12px;
    break-inside: avoid;
  }}
  .alert-card strong {{ display: block; font-size: 10.5px; font-weight: 600; color: var(--ink); text-transform: uppercase; letter-spacing: 0.04em; margin-bottom: 3px; }}
  .svg-full {{ width: 100%; height: auto; display: block; }}

  footer {{
    margin-top: 26px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    font-size: 10.5px;
    color: var(--muted);
    display: flex;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 16px;
    break-inside: avoid;
  }}

  @media (max-width: 720px) {{
    body {{ margin: 0; box-shadow: none; }}
    .wrap {{ padding: 18px 16px 24px; }}
    table {{ font-size: 11.5px; }}
    th, td {{ padding: 5px 5px; }}
    .kpi-card {{ border-right: none; padding: 10px 0; border-bottom: 1px solid var(--line); }}
    .kpi-card:last-child {{ border-bottom: none; }}
  }}
  @media print {{
    html {{ background: #ffffff; }}
    body {{
      margin: 0;
      max-width: none;
      box-shadow: none;
      font-size: 10.5px;
      line-height: 1.44;
    }}
    .wrap {{ padding: 10px 0 0; }}
    .no-print {{ display: none !important; }}
    header {{ break-after: avoid; page-break-after: avoid; padding-bottom: 10px; margin-bottom: 14px; }}
    h1 {{ font-size: 20px; }}
    h2 {{ font-size: 12.5px; margin: 18px 0 7px; }}
    h3 {{ font-size: 10.5px; margin: 12px 0 6px; }}
    table {{ font-size: 10px; margin: 4px 0 10px; }}
    th, td {{ padding: 4.5px 6px; }}
    .kpi-grid {{ grid-template-columns: repeat(auto-fit, minmax(135px, 1fr)); margin-bottom: 14px; }}
    .kpi-card {{ padding: 8px 10px; }}
    .kpi-val {{ font-size: 15px; }}
    .chart-box {{ padding: 9px 0; margin: 6px 0 10px; }}
  }}
</style>
</head>
<body>
<div class="wrap">
<header>
  <div>
    <div class="eyebrow">nifrs v{} · Dossiê Oficial de Entidade · Portugal · {}</div>
    <h1>{}</h1>
    <div class="meta-line">
      <span>NIF {}</span><span class="sep">·</span><span>{}</span>"#,
        escape_html(&title),
        dm_sans_font_face_css(),
        escape_html(crate::VERSION),
        escape_html(snapshot_date),
        escape_html(&p.nome_principal),
        escape_html(&p.nif),
        escape_html(p.kind.label_pt()),
    );

    if let Some(cae) = &p.cae {
        let _ = writeln!(
            out,
            r#"      <span class="sep">·</span><span>CAE {}</span>"#,
            escape_html(cae)
        );
    }
    if let Some(sede) = &p.sede {
        let _ = writeln!(
            out,
            r#"      <span class="sep">·</span><span>{}</span>"#,
            escape_html(sede)
        );
    }
    if let Some(pme) = p.pme {
        let _ = writeln!(
            out,
            r#"      <span class="sep">·</span><span>{}</span>"#,
            if pme { "PME" } else { "Não PME" }
        );
    }
    if let Some(g) = &p.gleif {
        let _ = writeln!(
            out,
            r#"      <span class="sep">·</span><span class="mono">LEI {}</span>"#,
            escape_html(&g.lei)
        );
    }
    if let Some(st) = &p.startup {
        let _ = writeln!(
            out,
            r#"      <span class="meta-tag">{}</span>"#,
            escape_html(&st.estatuto)
        );
    }
    if let Some(c) = &p.consignacao_irs {
        let lbl = if c.ativo_ultimo_ano_disponivel {
            format!("Consignação IRS/IVA ({})", c.ultimo_ano)
        } else {
            format!("Consignação IRS/IVA (até {})", c.ultimo_ano)
        };
        let _ = writeln!(
            out,
            r#"      <span class="meta-tag">{}</span>"#,
            escape_html(&lbl)
        );
    }

    let _ = writeln!(
        out,
        r#"    </div>
  </div>
  <button class="print-btn no-print" onclick="window.print()">Imprimir / Guardar PDF</button>
</header>"#
    );

    // Executive KPI Strip (Página 1)
    write_html_hero_kpis(&mut out, p);

    // Metadados adicionais (GLEIF / morada / nomes alternativos)
    let mut extras = p.detalhes_identidade();
    if let Some(g) = &p.gleif {
        if let Some(st) = &g.entity_status {
            extras.push(("Estado GLEIF", st.clone()));
        }
        if let Some(addr) = format_gleif_address(g) {
            extras.push(("Morada Legal (GLEIF)", addr));
        }
        if let Some(bic) = &g.bic {
            extras.push(("BIC (SWIFT)", bic.clone()));
        }
    }
    if let Some(c) = &p.consignacao_irs {
        extras.push((
            "Anos Consignação IRS/IVA",
            format_year_range(&c.anos_autorizados),
        ));
    }
    if !p.nomes_alternativos.is_empty() {
        extras.push(("Nomes Alternativos", p.nomes_alternativos.join(" ; ")));
    }
    if !extras.is_empty() {
        let _ = writeln!(out, r#"<dl class="meta-grid">"#);
        for (k, v) in extras {
            let _ = writeln!(
                out,
                r#"  <div class="meta-item"><dt>{}</dt><dd>{}</dd></div>"#,
                escape_html(k),
                escape_html(&v)
            );
        }
        let _ = writeln!(out, "</dl>");
    }

    let mut sec_num: u32 = 1;

    // Resumo Executivo
    let _ = writeln!(
        out,
        "<section><h2><span class=\"sec-num\">{sec_num:02}</span>Resumo Executivo por Fonte</h2><table><thead><tr><th>Fonte Oficial</th><th class=\"num\">Registos</th><th class=\"num\">Montante Principal</th><th class=\"num\">Execução / Detalhe</th></tr></thead><tbody>"
    );
    sec_num += 1;
    let summary_start = out.len();
    for r in &p.prr.totais_por_papel {
        let exec = execution_bar_html(r.valor_pago, r.valor_contratado, "Pago");
        let _ = writeln!(
            out,
            "<tr><td>PRR ({})</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            escape_html(&r.papel),
            fmt_int(r.num_projetos),
            escape_html(&fmt_eur(r.valor_contratado)),
            exec,
        );
    }
    if !p.prr.contratualizacao.is_empty() {
        let total_contr: f64 = p
            .prr
            .contratualizacao
            .iter()
            .filter_map(|c| c.montante_contratualizado)
            .sum();
        let total_pago: f64 = p
            .prr
            .contratualizacao
            .iter()
            .filter_map(|c| c.valor_pago)
            .sum();
        let exec = execution_bar_html(total_pago, total_contr, "Pago");
        let _ = writeln!(
            out,
            "<tr><td>PRR (Contratualização)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.prr.contratualizacao.len() as u64),
            escape_html(&fmt_eur(total_contr)),
            exec,
        );
    }
    if p.pt2030.total_operacoes > 0 {
        let exec = execution_bar_html(
            p.pt2030.entidade_fundo_pago_total,
            p.pt2030.entidade_fundo_aprovado_total,
            "Pago",
        );
        let _ = writeln!(
            out,
            "<tr><td>PT2030 (AD&amp;C)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.pt2030.total_operacoes),
            escape_html(&fmt_eur(p.pt2030.entidade_fundo_aprovado_total)),
            exec,
        );
    }
    if p.pt2020.total_operacoes > 0 {
        let exec = execution_bar_html(
            p.pt2020.apoio_executado_proporcional_estimado,
            p.pt2020.apoio_aprovado_proporcional_estimado,
            "Exec.",
        );
        let _ = writeln!(
            out,
            "<tr><td>PT2020 / MAR2020 (AD&amp;C)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.pt2020.total_operacoes),
            escape_html(&fmt_eur(p.pt2020.apoio_aprovado_proporcional_estimado)),
            exec,
        );
    }
    if p.eu_fts.total_registos > 0 {
        let exec = execution_bar_html(
            p.eu_fts.montante_consumido_total,
            p.eu_fts.montante_contratado_total,
            "Cons.",
        );
        let _ = writeln!(
            out,
            "<tr><td>Fundos UE diretos (EU FTS)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.eu_fts.total_registos),
            escape_html(&fmt_eur(p.eu_fts.montante_contratado_total)),
            exec,
        );
    }
    if let Some(h) = &p.portal_base.resumo_historico {
        if h.tot_adjudicatario > 0 {
            let _ = writeln!(
                out,
                "<tr><td>Portal BASE — Adjudicatário (histórico)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num small\">Período: {}</td></tr>",
                fmt_int(h.tot_adjudicatario),
                escape_html(&fmt_eur(h.tot_valor_adjudicatario)),
                fmt_int(p.portal_base.como_adjudicatario.total_no_periodo),
            );
        }
        if h.tot_adjudicante > 0 {
            let _ = writeln!(
                out,
                "<tr><td>Portal BASE — Adjudicante (histórico)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num small\">Período: {}</td></tr>",
                fmt_int(h.tot_adjudicante),
                escape_html(&fmt_eur(h.tot_valor_adjudicante)),
                fmt_int(p.portal_base.como_adjudicante.total_no_periodo),
            );
        }
    }
    if p.portal_base.modificacoes.total_modificacoes > 0 {
        let m = &p.portal_base.modificacoes;
        let _ = writeln!(
            out,
            "<tr><td>Portal BASE — Modificações</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num small\">{} contr. · Δ prazo {:+}d</td></tr>",
            fmt_int(m.total_modificacoes),
            escape_html(&fmt_eur_signed(m.delta_preco_total)),
            fmt_int(m.total_contratos_modificados),
            m.delta_prazo_dias_total,
        );
    }
    if p.portal_base.anuncios.total_anuncios > 0 {
        let an = &p.portal_base.anuncios;
        let _ = writeln!(
            out,
            "<tr><td>Portal BASE — Anúncios</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num small\">Preço base</td></tr>",
            fmt_int(an.total_anuncios),
            escape_html(&fmt_eur(an.preco_base_total)),
        );
    }
    if p.subvencoes.total_recebidas > 0 {
        let _ = writeln!(
            out,
            "<tr><td>Subvenções &amp; Doações (IGF — recebidas)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num small\">—</td></tr>",
            fmt_int(p.subvencoes.total_recebidas),
            escape_html(&fmt_eur(p.subvencoes.valor_total_recebido)),
        );
    }
    if p.subvencoes.total_concedidas > 0 {
        let _ = writeln!(
            out,
            "<tr><td>Subvenções &amp; Doações (IGF — concedidas)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num small\">—</td></tr>",
            fmt_int(p.subvencoes.total_concedidas),
            escape_html(&fmt_eur(p.subvencoes.valor_total_concedido)),
        );
    }
    if p.beneficios_fiscais.total_registos > 0 {
        let years = format_year_range(&p.beneficios_fiscais.anos_abrangidos);
        let _ = writeln!(
            out,
            "<tr><td>Benefícios Fiscais (AT · Art.º 15.º-A EBF)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num small mono\">{}</td></tr>",
            fmt_int(p.beneficios_fiscais.total_registos),
            escape_html(&fmt_eur(p.beneficios_fiscais.valor_total)),
            escape_html(&years),
        );
    }
    if out.len() == summary_start {
        let _ = writeln!(
            out,
            "<tr><td colspan=\"4\" class=\"muted\">Sem registos nas fontes incluídas neste resumo.</td></tr>"
        );
    }
    let _ = writeln!(out, "</tbody></table></section>");

    // Finanças Municipais (INE) — com gráficos SVG inline
    if let Some(fm) = &p.financas_municipais {
        write_html_financas_municipais(&mut out, sec_num, fm);
        sec_num += 1;
    }

    // Análise, Sinais BASE, Indicadores Objetivos, Benchmark BdP, Parceiros & GLEIF L2
    if !p.analise.is_empty() {
        let a = &p.analise;
        let _ = writeln!(
            out,
            "<section><h2><span class=\"sec-num\">{sec_num:02}</span>Análise de Contratação, Benchmarks &amp; Rede</h2>"
        );
        sec_num += 1;

        // Sinais de Contratação Portal BASE (paridade com Markdown + SVG stacked bar)
        for (lbl, sig_opt) in [
            (
                "Portal BASE · Sinais como Adjudicatário (Fornecedor)",
                &a.base_como_adjudicatario,
            ),
            (
                "Portal BASE · Sinais como Adjudicante (Comprador)",
                &a.base_como_adjudicante,
            ),
        ] {
            if let Some(s) = sig_opt {
                write_html_base_signals(&mut out, lbl, s);
            }
        }

        // Indicadores Objetivos de Contratação Pública
        if let Some(ind) = &a.indicadores_contratacao
            && !ind.is_empty()
        {
            write_html_procurement_indicators(&mut out, ind);
        }

        // Benchmark BdP com gráfico SVG comparativo SNF
        if let Some(bm) = &a.benchmark_setor {
            write_html_benchmark(&mut out, bm);
        }

        for (label, value) in a.detalhes_base(usize::MAX) {
            let _ = writeln!(
                out,
                "<p><strong>{label}</strong> · {}</p>",
                escape_html(&value)
            );
        }
        // Principais Parceiros (com mini-barra de quota)
        for (heading, partners) in [
            (
                "Principais Compradores (Portal BASE)",
                &a.top_compradores_base,
            ),
            (
                "Principais Fornecedores (Portal BASE)",
                &a.top_fornecedores_base,
            ),
            (
                "Principais Parceiros em Consórcios",
                &a.top_parceiros_consorcio,
            ),
            ("Principais Concedentes (IGF)", &a.top_concedentes_igf),
        ] {
            if partners.is_empty() {
                continue;
            }
            let _ = writeln!(
                out,
                "<h3>{heading}</h3><table><thead><tr><th>NIF</th><th>Entidade</th><th class=\"num\">Registos</th><th class=\"num\">Valor</th><th class=\"num\">Quota</th></tr></thead><tbody>"
            );
            for pt in partners {
                let quota_cell = match pt.quota_valor_pct {
                    Some(q) => {
                        let w = q.clamp(0.0, 100.0);
                        format!(
                            "<span class=\"mini-bar-wrap\"><span class=\"mini-track\"><span class=\"mini-fill\" style=\"width:{w:.1}%\"></span></span><span class=\"mono\">{}</span></span>",
                            escape_html(&fmt_pct(q))
                        )
                    }
                    None => "—".into(),
                };
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    escape_html(&pt.nif),
                    escape_html(&pt.nome),
                    fmt_int(pt.contagem),
                    escape_html(&fmt_eur(pt.valor_total)),
                    quota_cell,
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }

        // Grupo Económico GLEIF Level 2
        if let Some(grp) = &a.grupo_economico {
            let _ = writeln!(
                out,
                "<h3>Grupo Económico (GLEIF Level 2 · <span class=\"mono\">{}</span>)</h3><table><thead><tr><th>Tipo</th><th>ID</th><th>Entidade</th><th>País</th><th>Relação</th></tr></thead><tbody>",
                escape_html(&grp.lei),
            );
            for (kind_lbl, nodes) in [
                ("Mãe direta", &grp.empresa_mae_direta),
                ("Mãe última", &grp.empresa_mae_ultima),
                ("Subsidiária", &grp.subsidiarias),
                ("Outra", &grp.outras_relacoes),
            ] {
                for n in nodes {
                    let id = n
                        .nif
                        .as_deref()
                        .map(|x| format!("NIF {x}"))
                        .unwrap_or_else(|| format!("LEI {}", n.lei));
                    let _ = writeln!(
                        out,
                        "<tr><td class=\"nowrap\">{}</td><td class=\"mono nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"mono nowrap\">{}</td><td class=\"nowrap\">{}</td></tr>",
                        kind_lbl,
                        escape_html(&id),
                        escape_html(&n.nome),
                        escape_html(&n.pais),
                        escape_html(&n.rel_label_pt),
                    );
                }
            }
            let _ = writeln!(out, "</tbody></table>");
        }

        let _ = writeln!(out, "</section>");
    }

    // Secções detalhadas de Fundos Europeus e Nacionais
    if !p.prr.projetos.is_empty()
        || !p.prr.contratualizacao.is_empty()
        || !p.pt2030.operacoes.is_empty()
        || !p.pt2020.operacoes.is_empty()
        || !p.eu_fts.registos.is_empty()
    {
        let _ = writeln!(
            out,
            "<section><h2><span class=\"sec-num\">{sec_num:02}</span>Fundos Europeus e Nacionais</h2>"
        );
        sec_num += 1;
        if !p.prr.projetos.is_empty() {
            let _ = writeln!(
                out,
                "<h3>PRR — Recuperar Portugal (Projetos)</h3><table><thead><tr><th>Código</th><th>Papel</th><th>Projeto</th><th class=\"num\">Contratado</th><th class=\"num\">Pago</th></tr></thead><tbody>"
            );
            for pr in &p.prr.projetos {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono nowrap\">{}</td><td class=\"nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    escape_html(&pr.cd_projeto),
                    escape_html(pr.papel_entidade.as_deref().unwrap_or("-")),
                    escape_html(pr.ds_projeto.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(pr.entidade_valor_contratado.unwrap_or(0.0))),
                    escape_html(&fmt_eur(pr.entidade_valor_pago.unwrap_or(0.0))),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.prr.contratualizacao.is_empty() {
            let _ = writeln!(
                out,
                "<h3>PRR — Contratualização</h3><table><thead><tr><th>Código</th><th>Invest.</th><th>Contrato</th><th>Assinatura</th><th class=\"num\">Contratualizado</th><th class=\"num\">Pago</th><th>Estado</th></tr></thead><tbody>"
            );
            for c in &p.prr.contratualizacao {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono nowrap\">{}</td><td class=\"mono nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"mono nowrap\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"nowrap\">{}</td></tr>",
                    escape_html(c.cd_contrato.as_deref().unwrap_or("-")),
                    escape_html(c.cd_investimento.as_deref().unwrap_or("-")),
                    escape_html(c.ds_contrato.as_deref().unwrap_or("-")),
                    escape_html(c.dt_assinatura.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(c.montante_contratualizado.unwrap_or(0.0))),
                    escape_html(&fmt_eur(c.valor_pago.unwrap_or(0.0))),
                    escape_html(c.estado.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.pt2030.operacoes.is_empty() {
            let _ = writeln!(
                out,
                "<h3>PT2030 — AD&amp;C</h3><table><thead><tr><th>Código</th><th>Operação</th><th>Papel</th><th class=\"num\">Fundo Aprovado</th><th>Estado</th></tr></thead><tbody>"
            );
            for op in &p.pt2030.operacoes {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"nowrap\">{}</td><td class=\"num\">{}</td><td class=\"nowrap\">{}</td></tr>",
                    escape_html(&op.codigo_operacao),
                    escape_html(op.nome.as_deref().unwrap_or("-")),
                    escape_html(op.papel.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(op.entidade_fundo_aprovado.unwrap_or(0.0))),
                    escape_html(op.estado.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.pt2020.operacoes.is_empty() {
            let _ = writeln!(
                out,
                "<h3>PT2020 / MAR2020 — AD&amp;C</h3><table><thead><tr><th>Fonte</th><th>Código</th><th>Programa</th><th class=\"num\">Quota</th><th class=\"num\">Apoio Operação</th></tr></thead><tbody>"
            );
            for op in &p.pt2020.operacoes {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"nowrap\">{}</td><td class=\"mono nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    escape_html(&op.programa_fonte),
                    escape_html(&op.codigo_operacao),
                    escape_html(op.programa_operacional.as_deref().unwrap_or("-")),
                    escape_html(&fmt_pct_0(op.percentagem.unwrap_or(100.0))),
                    escape_html(&fmt_eur(op.operacao_apoio_aprovado.unwrap_or(0.0))),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.eu_fts.registos.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Fundos UE Diretos — EU FTS (Comissão Europeia)</h3><table><thead><tr><th class=\"num\">Ano</th><th>Programa</th><th>Projeto / Assunto</th><th class=\"num\">Contratado</th><th class=\"num\">Consumido</th></tr></thead><tbody>"
            );
            for g in &p.eu_fts.registos {
                let subj = g
                    .acronimo
                    .as_deref()
                    .or(g.assunto.as_deref())
                    .unwrap_or("-");
                let _ = writeln!(
                    out,
                    "<tr><td class=\"num mono\">{}</td><td class=\"desc\">{}</td><td class=\"desc\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    g.ano,
                    escape_html(g.programa.as_deref().unwrap_or("-")),
                    escape_html(subj),
                    escape_html(&fmt_eur(
                        g.montante_contratado.or(g.montante_estimado).unwrap_or(0.0)
                    )),
                    escape_html(
                        &g.montante_consumido
                            .map(fmt_eur)
                            .unwrap_or_else(|| "-".into())
                    ),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        let _ = writeln!(out, "</section>");
    }

    // Secção detalhada Portal BASE (Contratos, Modificações e Anúncios)
    let base = &p.portal_base;
    if !base.como_adjudicatario.contratos.is_empty()
        || !base.como_adjudicante.contratos.is_empty()
        || !base.modificacoes.registos.is_empty()
        || !base.anuncios.registos.is_empty()
    {
        let _ = writeln!(
            out,
            "<section><h2><span class=\"sec-num\">{sec_num:02}</span>Contratação Pública — Portal BASE (IMPIC)</h2>"
        );
        sec_num += 1;
        for (heading, items) in [
            (
                "Contratos como Adjudicatário (Fornecedor)",
                &base.como_adjudicatario.contratos,
            ),
            (
                "Contratos como Adjudicante (Comprador)",
                &base.como_adjudicante.contratos,
            ),
        ] {
            if items.is_empty() {
                continue;
            }
            let _ = writeln!(
                out,
                "<h3>{heading}</h3><table><thead><tr><th>Contrato</th><th>Data</th><th>Procedimento</th><th class=\"num\">Preço</th><th>Objeto</th></tr></thead><tbody>"
            );
            for c in items {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono nowrap\">#{}</td><td class=\"mono nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"num\">{}</td><td class=\"desc\">{}</td></tr>",
                    escape_html(&c.id_contrato),
                    escape_html(c.data_celebracao.as_deref().unwrap_or("-")),
                    escape_html(c.tipo_procedimento.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(c.preco_contratual.unwrap_or(0.0))),
                    escape_html(c.objeto.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !base.modificacoes.registos.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Modificações Contratuais</h3><table><thead><tr><th>Contrato</th><th>Data</th><th>Papel</th><th class=\"num\">Δ Preço</th><th class=\"num\">Δ Prazo</th><th>Fundamento</th></tr></thead><tbody>"
            );
            for m in &base.modificacoes.registos {
                let dp = match (m.delta_preco, m.delta_preco_pct) {
                    (Some(d), Some(pct)) => {
                        format!("{} ({})", fmt_eur_signed(d), fmt_pct_signed(pct))
                    }
                    (Some(d), None) => fmt_eur_signed(d),
                    _ => "-".into(),
                };
                let dd = m
                    .delta_prazo_dias
                    .map(|d| format!("{d:+}d"))
                    .unwrap_or_else(|| "-".into());
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono nowrap\">#{}</td><td class=\"mono nowrap\">{}</td><td class=\"nowrap\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"desc\">{}</td></tr>",
                    escape_html(&m.id_contrato),
                    escape_html(m.data_modificacao.as_deref().unwrap_or("-")),
                    escape_html(&m.papel),
                    escape_html(&dp),
                    escape_html(&dd),
                    escape_html(m.fundamento.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !base.anuncios.registos.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Anúncios Publicados (Entidade Adjudicante)</h3><table><thead><tr><th>Anúncio</th><th>Data Pub.</th><th>Modelo</th><th class=\"num\">Preço Base</th><th>Limite</th><th>Descrição</th></tr></thead><tbody>"
            );
            for an in &base.anuncios.registos {
                let num_lbl = an.n_anuncio.as_deref().unwrap_or(&an.id_anuncio);
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono nowrap\">{}</td><td class=\"mono nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"num\">{}</td><td class=\"mono nowrap\">{}</td><td class=\"desc\">{}</td></tr>",
                    escape_html(num_lbl),
                    escape_html(an.data_publicacao.as_deref().unwrap_or("-")),
                    escape_html(an.modelo_anuncio.as_deref().unwrap_or("-")),
                    escape_html(&an.preco_base.map(fmt_eur).unwrap_or_else(|| "-".into())),
                    escape_html(an.data_limite_propostas.as_deref().unwrap_or("-")),
                    escape_html(an.descricao.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        let _ = writeln!(out, "</section>");
    }

    if let Some(data) = indicators {
        let _ = writeln!(
            out,
            r#"<section><h2><span class="sec-num">{sec_num:02}</span>Evolução da contratação — Portal BASE</h2>"#
        );
        sec_num += 1;
        if !data.anos.is_empty() {
            out.push_str("<table><thead><tr><th>Ano</th><th>Papel</th><th>Contratos</th><th>Valor contratual</th></tr></thead><tbody>");
            for row in &data.anos {
                let _ = writeln!(
                    out,
                    r#"<tr><td>{}</td><td>{}</td><td class="num">{}</td><td class="num">{}</td></tr>"#,
                    row.ano,
                    escape_html(&row.papel),
                    row.contratos,
                    fmt_eur(row.valor_total)
                );
            }
            out.push_str("</tbody></table>");
        }
        if data.anuncios > 0 {
            let _ = writeln!(
                out,
                "<p>Tempo até à primeira assinatura. Anúncios publicados {} · excluídos por falta de ligação ou datas válidas {}.</p>",
                data.anuncios, data.anuncios_excluidos
            );
            if !data.prazos_assinatura.is_empty() {
                out.push_str("<table><thead><tr><th>Procedimento</th><th>Anúncios</th><th>Mediana em dias</th></tr></thead><tbody>");
                for row in &data.prazos_assinatura {
                    let _ = writeln!(
                        out,
                        r#"<tr><td>{}</td><td class="num">{}</td><td class="num">{}</td></tr>"#,
                        escape_html(&row.procedimento),
                        row.anuncios,
                        row.mediana_dias.to_string().replace('.', ",")
                    );
                }
                out.push_str("</tbody></table>");
            }
        }
        out.push_str("</section>");
    }

    if !market.is_empty() {
        let _ = writeln!(
            out,
            r#"<section><h2><span class="sec-num">{sec_num:02}</span>Concentração e comparação — Portal BASE</h2>"#
        );
        sec_num += 1;
        write_html_blocks(&mut out, market);
        out.push_str("</section>");
    }

    // Benefícios Fiscais AT & Subvenções IGF
    if p.beneficios_fiscais.total_registos > 0 || !p.subvencoes.recebidas.is_empty() {
        let _ = writeln!(
            out,
            "<section><h2><span class=\"sec-num\">{sec_num:02}</span>Benefícios Fiscais (AT) &amp; Subvenções (IGF)</h2>"
        );
        if !p.beneficios_fiscais.totais_por_imposto.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Benefícios Fiscais por Imposto (Total líquido: {})</h3><table><thead><tr><th>Imposto</th><th class=\"num\">Registos</th><th class=\"num\">Valor Total</th></tr></thead><tbody>",
                escape_html(&fmt_eur(p.beneficios_fiscais.valor_total)),
            );
            for i in &p.beneficios_fiscais.totais_por_imposto {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"mono nowrap\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    escape_html(&i.imposto),
                    fmt_int(i.num_registos),
                    escape_html(&fmt_eur(i.valor_total)),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        if !p.subvencoes.recebidas.is_empty() {
            let _ = writeln!(
                out,
                "<h3>Subvenções &amp; Doações Recebidas (IGF)</h3><table><thead><tr><th class=\"num\">Ano</th><th>Tipo</th><th>Concedente</th><th class=\"num\">Valor</th><th>Finalidade</th></tr></thead><tbody>"
            );
            for s in &p.subvencoes.recebidas {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"num mono\">{}</td><td class=\"nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"num\">{}</td><td class=\"desc\">{}</td></tr>",
                    s.ano,
                    escape_html(&s.tipo),
                    escape_html(s.contraparte_nome.as_deref().unwrap_or("-")),
                    escape_html(&fmt_eur(s.valor.unwrap_or(0.0))),
                    escape_html(s.finalidade.as_deref().unwrap_or("-")),
                );
            }
            let _ = writeln!(out, "</tbody></table>");
        }
        let _ = writeln!(out, "</section>");
    }

    let footer_snapshot = format_snapshot_ts(p.built_at.as_deref());
    let _ = writeln!(
        out,
        r#"<footer>
  <span>Relatório gerado por <code class="mono">nifrs v{}</code> · dados.gov.pt, AT, Comissão Europeia, GLEIF, Banco de Portugal e INE</span>
  <span>Snapshot: <code class="mono">{}</code> · Conformidade RGPD (apenas entidades coletivas)</span>
</footer>
</div>
</body>
</html>"#,
        escape_html(crate::VERSION),
        escape_html(&footer_snapshot),
    );

    out
}

fn write_html_hero_kpis(out: &mut String, p: &EntityProfile) {
    struct KpiCard {
        label: String,
        value: String,
        sub: String,
        tone: &'static str,
    }
    let mut cards: Vec<KpiCard> = Vec::new();

    // 1. Portal BASE (papel dominante histórico ou período)
    let base_hist = p.portal_base.resumo_historico.as_ref();
    let (adj_n, adj_v, buy_n, buy_v) = match base_hist {
        Some(h) => (
            h.tot_adjudicatario,
            h.tot_valor_adjudicatario,
            h.tot_adjudicante,
            h.tot_valor_adjudicante,
        ),
        None => (
            p.portal_base.como_adjudicatario.total_no_periodo,
            p.portal_base
                .como_adjudicatario
                .valor_total_contratos_no_periodo,
            p.portal_base.como_adjudicante.total_no_periodo,
            p.portal_base
                .como_adjudicante
                .valor_total_contratos_no_periodo,
        ),
    };
    if buy_n > 0 || adj_n > 0 {
        if buy_v >= adj_v && buy_n > 0 {
            let mut sub = format!("{} contratos", fmt_int(buy_n));
            if adj_n > 0 {
                let _ = write!(sub, " · Forn.: {}", fmt_compact_eur(adj_v));
            }
            cards.push(KpiCard {
                label: "Portal BASE · Adjudicante".into(),
                value: fmt_compact_eur(buy_v),
                sub,
                tone: "blue",
            });
        } else {
            let mut sub = format!("{} contratos", fmt_int(adj_n));
            if buy_n > 0 {
                let _ = write!(sub, " · Comp.: {}", fmt_compact_eur(buy_v));
            }
            cards.push(KpiCard {
                label: "Portal BASE · Adjudicatário".into(),
                value: fmt_compact_eur(adj_v),
                sub,
                tone: "blue",
            });
        }
    }

    // 2. Fundos Europeus acumulados (PRR Beneficiário Final + PT2030 + PT2020 + EU FTS)
    // Separa estritamente verbas recebidas como Beneficiário Final das verbas geridas como
    // Beneficiário Intermediário (docs/phase0-fontes.md) e nunca soma `contratualizacao`
    // limitada por `--limit` nos totais agregados.
    let prr_bf_total: f64 = p
        .prr
        .totais_por_papel
        .iter()
        .filter(|r| r.papel == "Beneficiário Final")
        .map(|r| r.valor_contratado)
        .sum();
    let prr_interm_total: f64 = p
        .prr
        .totais_por_papel
        .iter()
        .filter(|r| r.papel.contains("Intermediário"))
        .map(|r| r.valor_contratado)
        .sum();
    let prr_interm_proj: u64 = p
        .prr
        .totais_por_papel
        .iter()
        .filter(|r| r.papel.contains("Intermediário"))
        .map(|r| r.num_projetos)
        .sum();
    let eu_total = prr_bf_total
        + p.pt2030.entidade_fundo_aprovado_total
        + p.pt2020.apoio_aprovado_proporcional_estimado
        + p.eu_fts.montante_contratado_total;
    if eu_total > 0.0 {
        let mut parts: Vec<String> = Vec::new();
        if prr_bf_total > 0.0 {
            parts.push(format!(
                "PRR (Benef. Final) {}",
                fmt_compact_eur(prr_bf_total)
            ));
        }
        if p.pt2030.entidade_fundo_aprovado_total > 0.0 {
            parts.push(format!(
                "PT2030 {}",
                fmt_compact_eur(p.pt2030.entidade_fundo_aprovado_total)
            ));
        }
        if p.pt2020.apoio_aprovado_proporcional_estimado > 0.0 {
            parts.push(format!(
                "PT2020 {}",
                fmt_compact_eur(p.pt2020.apoio_aprovado_proporcional_estimado)
            ));
        }
        if p.eu_fts.montante_contratado_total > 0.0 {
            parts.push(format!(
                "UE FTS {}",
                fmt_compact_eur(p.eu_fts.montante_contratado_total)
            ));
        }
        cards.push(KpiCard {
            label: "Fundos Europeus & PRR".into(),
            value: fmt_compact_eur(eu_total),
            sub: parts.join(" · "),
            tone: "",
        });
    }
    if prr_interm_total > 0.0 && cards.len() < 4 {
        cards.push(KpiCard {
            label: "PRR · Intermediação".into(),
            value: fmt_compact_eur(prr_interm_total),
            sub: format!(
                "{} projetos (verbas geridas como Benef. Intermediário)",
                fmt_int(prr_interm_proj)
            ),
            tone: "violet",
        });
    }

    // 3. Finanças Municipais (se município)
    if let Some(fm) = &p.financas_municipais
        && let Some(rec) = fm.ultimo.receitas_total_eur
    {
        let mut sub_parts: Vec<String> = Vec::new();
        if let Some(desp) = fm.ultimo.despesas_total_eur {
            sub_parts.push(format!("Desp. {}", fmt_compact_eur(desp)));
        }
        if let Some(rp) = fm.ultimo.receitas_proprias_pct {
            sub_parts.push(format!("Rec. próprias {}", fmt_pct(rp)));
        }
        cards.push(KpiCard {
            label: format!("Receitas Municipais ({})", fm.ultimo_ano),
            value: fmt_compact_eur(rec),
            sub: sub_parts.join(" · "),
            tone: "violet",
        });
    }

    // 4. Benefícios Fiscais AT ou Subvenções IGF
    if p.beneficios_fiscais.total_registos > 0 && cards.len() < 4 {
        let years = format_year_range(&p.beneficios_fiscais.anos_abrangidos);
        cards.push(KpiCard {
            label: "Benefícios Fiscais (AT)".into(),
            value: fmt_compact_eur(p.beneficios_fiscais.valor_total),
            sub: format!(
                "{} registos · {years}",
                fmt_int(p.beneficios_fiscais.total_registos)
            ),
            tone: "amber",
        });
    } else if p.subvencoes.total_recebidas > 0 && cards.len() < 4 {
        cards.push(KpiCard {
            label: "Subvenções IGF (Recebidas)".into(),
            value: fmt_compact_eur(p.subvencoes.valor_total_recebido),
            sub: format!("{} registos", fmt_int(p.subvencoes.total_recebidas)),
            tone: "amber",
        });
    }

    // 5. Fallback para modificações ou anúncios se poucos cartões
    if p.portal_base.modificacoes.total_modificacoes > 0 && cards.len() < 4 {
        let m = &p.portal_base.modificacoes;
        cards.push(KpiCard {
            label: "Modificações BASE".into(),
            value: fmt_compact_eur_signed(m.delta_preco_total),
            sub: format!(
                "{} adendas · Δ prazo {:+}d",
                fmt_int(m.total_modificacoes),
                m.delta_prazo_dias_total
            ),
            tone: "rose",
        });
    }

    if cards.is_empty() {
        return;
    }

    let _ = writeln!(out, r#"<div class="kpi-grid">"#);
    for c in cards.into_iter().take(4) {
        let cls = if c.tone.is_empty() {
            "kpi-card".to_string()
        } else {
            format!("kpi-card {}", c.tone)
        };
        let _ = writeln!(
            out,
            r#"  <div class="{cls}"><div class="kpi-label">{}</div><div class="kpi-val">{}</div><div class="kpi-sub">{}</div></div>"#,
            escape_html(&c.label),
            escape_html(&c.value),
            escape_html(&c.sub),
        );
    }
    let _ = writeln!(out, "</div>");
}

fn write_html_base_signals(out: &mut String, heading: &str, s: &BaseProcurementSignals) {
    let _ = writeln!(out, "<h3>{}</h3>", escape_html(heading));

    // Barra SVG empilhada: distribuição por contagem e (quando há valor > 0) por valor
    let has_monetary = s.valor_total.is_finite() && s.valor_total > 0.005;
    let other_cnt_pct =
        (100.0 - s.ajustes_diretos_pct - s.consultas_previas_pct - s.concursos_pct).max(0.0);
    let other_val_pct = if has_monetary {
        (100.0
            - s.ajustes_diretos_valor_pct
            - s.consultas_previas_valor_pct
            - s.concursos_valor_pct)
            .max(0.0)
    } else {
        0.0
    };

    let bar_w = 560.0_f64;
    let draw_row = |y: f64, label: &str, ad: f64, cp: f64, cc: f64, ot: f64| -> String {
        let sum = (ad + cp + cc + ot).max(1.0);
        let w1 = bar_w * (ad / sum);
        let w2 = bar_w * (cp / sum);
        let w3 = bar_w * (cc / sum);
        let w4 = (bar_w - w1 - w2 - w3).max(0.0);
        let x0 = 96.0;
        let x1 = x0 + w1;
        let x2 = x1 + w2;
        let x3 = x2 + w3;
        let mut segs = String::new();
        if w1 > 0.05 {
            let _ = write!(
                segs,
                r##"<rect x="{x0:.1}" y="{y:.1}" width="{w1:.1}" height="8" rx="1.5" fill="#52525b"/>"##
            );
        }
        if w2 > 0.05 {
            let _ = write!(
                segs,
                r##"<rect x="{x1:.1}" y="{y:.1}" width="{w2:.1}" height="8" fill="#a1a1aa"/>"##
            );
        }
        if w3 > 0.05 {
            let _ = write!(
                segs,
                r##"<rect x="{x2:.1}" y="{y:.1}" width="{w3:.1}" height="8" fill="#0a0a0b"/>"##
            );
        }
        if w4 > 0.05 {
            let _ = write!(
                segs,
                r##"<rect x="{x3:.1}" y="{y:.1}" width="{w4:.1}" height="8" rx="1.5" fill="#d4d4d8"/>"##
            );
        }
        format!(
            r##"<text x="0" y="{yt:.1}" font-size="10.5" fill="#52525b" font-weight="500">{lbl}</text>
<rect x="{x0:.1}" y="{y:.1}" width="{bar_w:.1}" height="8" rx="4" fill="#f4f4f5"/>
{segs}"##,
            yt = y + 7.5,
            lbl = escape_html(label),
        )
    };

    let val_row_svg = if has_monetary {
        draw_row(
            22.0,
            "Valor (€)",
            s.ajustes_diretos_valor_pct,
            s.consultas_previas_valor_pct,
            s.concursos_valor_pct,
            other_val_pct,
        )
    } else {
        r##"<text x="0" y="29.5" font-size="10.5" fill="#52525b" font-weight="500">Valor (€)</text>
<rect x="96.0" y="22.0" width="560.0" height="8" rx="4" fill="#fafafa" stroke="#d4d4d8" stroke-dasharray="3,2"/>
<text x="376.0" y="29.0" text-anchor="middle" font-size="9" fill="#71717a">Distribuição monetária indisponível (sem valor publicado)</text>"##
            .to_string()
    };
    let fmt_val_share = |pct: f64| -> String {
        if has_monetary {
            format!("{} €", fmt_pct(pct))
        } else {
            "indisp. €".to_string()
        }
    };

    let _ = writeln!(
        out,
        r#"<div class="chart-box">
  <div class="chart-title">
    <span>Distribuição por tipo de procedimento</span>
    <span>{} contratos · {}</span>
  </div>
  <svg class="svg-full" viewBox="0 0 660 36" role="img" aria-label="Distribuição de procedimentos Portal BASE">
    {}
    {}
  </svg>
  <div class="legend">
    <span class="legend-item"><span class="swatch" style="background:#0a0a0b"></span>Concursos: {} ({} · {})</span>
    <span class="legend-item"><span class="swatch" style="background:#52525b"></span>Ajuste direto: {} ({} · {})</span>
    <span class="legend-item"><span class="swatch" style="background:#a1a1aa"></span>Consulta prévia: {} ({} · {})</span>
    <span class="legend-item"><span class="swatch" style="background:#d4d4d8"></span>Outros: {} ({})</span>
  </div>
</div>"#,
        fmt_int(s.total_contratos),
        escape_html(&fmt_eur(s.valor_total)),
        draw_row(
            4.0,
            "Contratos",
            s.ajustes_diretos_pct,
            s.consultas_previas_pct,
            s.concursos_pct,
            other_cnt_pct
        ),
        val_row_svg,
        escape_html(&fmt_pct(s.concursos_pct)),
        fmt_int(s.concursos_count),
        escape_html(&fmt_val_share(s.concursos_valor_pct)),
        escape_html(&fmt_pct(s.ajustes_diretos_pct)),
        fmt_int(s.ajustes_diretos_count),
        escape_html(&fmt_val_share(s.ajustes_diretos_valor_pct)),
        escape_html(&fmt_pct(s.consultas_previas_pct)),
        fmt_int(s.consultas_previas_count),
        escape_html(&fmt_val_share(s.consultas_previas_valor_pct)),
        escape_html(&fmt_pct(other_cnt_pct)),
        escape_html(&fmt_val_share(other_val_pct)),
    );

    // Métricas complementares em cartões limpos
    let mut extras: Vec<(&str, String, String)> = Vec::new();
    if let Some(v) = s.variacao_media_vs_base_pct {
        extras.push((
            "Var. média vs. base",
            fmt_pct_signed(v),
            "Preço contratual face ao preço base".into(),
        ));
    }
    if s.media_concorrentes.is_some() || s.media_convidados.is_some() {
        let mc = s
            .media_concorrentes
            .map(fmt_dec1)
            .unwrap_or_else(|| "—".into());
        let mv = s
            .media_convidados
            .map(fmt_dec1)
            .unwrap_or_else(|| "—".into());
        extras.push((
            "Concorrentes / Convidados",
            format!("{mc} / {mv}"),
            "Média por procedimento com dados".into(),
        ));
    }
    if s.contratos_modificados_count > 0 {
        extras.push((
            "Contratos modificados",
            fmt_pct(s.contratos_modificados_pct),
            format!("{} contratos", fmt_int(s.contratos_modificados_count)),
        ));
    }
    if s.contratos_ecologicos_count > 0 {
        extras.push((
            "Contratos ecológicos",
            fmt_pct(s.contratos_ecologicos_pct),
            format!("{} contratos", fmt_int(s.contratos_ecologicos_count)),
        ));
    }
    if let Some(t1) = s.concentracao_top1_pct {
        let val = match s.concentracao_top3_pct {
            Some(t3) => format!("{} / {}", fmt_pct(t1), fmt_pct(t3)),
            None => fmt_pct(t1),
        };
        extras.push((
            "Concentração Top-1 / Top-3",
            val,
            "Quota do valor nos principais parceiros".into(),
        ));
    }
    if !extras.is_empty() {
        let _ = writeln!(out, r#"<div class="kpi-grid">"#);
        for (lbl, val, sub) in extras {
            let _ = writeln!(
                out,
                r#"  <div class="kpi-card"><div class="kpi-label">{}</div><div class="kpi-val">{}</div><div class="kpi-sub">{}</div></div>"#,
                escape_html(lbl),
                escape_html(&val),
                escape_html(&sub),
            );
        }
        let _ = writeln!(out, "</div>");
    }
}

fn write_html_procurement_indicators(out: &mut String, ind: &ProcurementIndicators) {
    let _ = writeln!(
        out,
        "<h3>Indicadores Objetivos de Contratação Pública (Portal BASE)</h3>"
    );
    let _ = writeln!(
        out,
        r#"<div class="callout"><strong>Nota metodológica:</strong> os indicadores abaixo refletem exclusivamente padrões factuais nos registos públicos do Portal BASE e não constituem juízo de ilegalidade ou irregularidade.</div>"#
    );

    let mut alerts: Vec<(String, String)> = Vec::new();
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicatario {
        alerts.push((
            "Concursos 1 concorrente · Adjudicatário".into(),
            format!(
                "{} de {} ({}) · {}",
                fmt_int(sb.concursos_1_concorrente),
                fmt_int(sb.total_concursos_com_dados),
                fmt_pct(sb.pct_1_concorrente),
                fmt_eur(sb.valor_1_concorrente),
            ),
        ));
    }
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicante {
        alerts.push((
            "Concursos 1 concorrente · Adjudicante".into(),
            format!(
                "{} de {} ({}) · {}",
                fmt_int(sb.concursos_1_concorrente),
                fmt_int(sb.total_concursos_com_dados),
                fmt_pct(sb.pct_1_concorrente),
                fmt_eur(sb.valor_1_concorrente),
            ),
        ));
    }
    for c in &ind.concentracoes_elevadas {
        alerts.push((
            format!("Concentração elevada ({})", c.papel_entidade),
            format!(
                "{} ({} de {} contr. · {}) com {} — {}",
                fmt_pct(c.quota_valor_pct),
                fmt_int(c.num_contratos_parceiro),
                fmt_int(c.total_contratos_papel),
                fmt_eur(c.valor_parceiro),
                c.contraparte_nif,
                c.contraparte_nome,
            ),
        ));
    }
    if !alerts.is_empty() {
        let _ = writeln!(out, r#"<div class="alert-grid">"#);
        for (title, body) in alerts {
            let _ = writeln!(
                out,
                r#"  <div class="alert-card"><strong>{}</strong><span>{}</span></div>"#,
                escape_html(&title),
                escape_html(&body),
            );
        }
        let _ = writeln!(out, "</div>");
    }

    if !ind.ajustes_diretos_acima_limiar.is_empty() {
        let _ = writeln!(
            out,
            "<h3>Ajustes Diretos Sucessivos Acima do Limiar CCP (Soma Anual)</h3><table><thead><tr><th>Ano</th><th>Papel</th><th>Contraparte</th><th>Categoria</th><th class=\"num\">Contratos</th><th class=\"num\">Soma Anual</th></tr></thead><tbody>"
        );
        for cl in &ind.ajustes_diretos_acima_limiar {
            let cat = if cl.categoria == "empreitada" {
                "Empreitada (>30k €)"
            } else {
                "Bens/Serv. (>20k €)"
            };
            let _ = writeln!(
                out,
                "<tr><td class=\"mono nowrap\">{}</td><td class=\"nowrap\">{}</td><td class=\"desc\"><span class=\"mono nowrap\">{}</span> {}</td><td class=\"nowrap\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                cl.ano,
                escape_html(&cl.papel_entidade),
                escape_html(&cl.contraparte_nif),
                escape_html(&cl.contraparte_nome),
                cat,
                fmt_int(cl.num_contratos),
                escape_html(&fmt_eur(cl.valor_total)),
            );
        }
        let _ = writeln!(out, "</tbody></table>");
    }

    if !ind.derrapagens_relevantes.is_empty() {
        let _ = writeln!(
            out,
            "<h3>Modificações com Derrapagem Relevante (Δ Preço ≥ +25% ou Δ Prazo ≥ +180d)</h3><table><thead><tr><th>Contrato</th><th>Ano</th><th>Papel</th><th class=\"num\">Δ Preço</th><th class=\"num\">Δ Prazo</th><th>Objeto</th></tr></thead><tbody>"
        );
        for d in &ind.derrapagens_relevantes {
            let dp = match (d.delta_preco, d.delta_preco_pct) {
                (Some(v), Some(pct)) => {
                    format!("{} ({})", fmt_eur_signed(v), fmt_pct_signed(pct))
                }
                (Some(v), None) => fmt_eur_signed(v),
                _ => "-".into(),
            };
            let dd = d
                .delta_prazo_dias
                .map(|x| format!("{x:+}d"))
                .unwrap_or_else(|| "-".into());
            let _ = writeln!(
                out,
                "<tr><td class=\"mono nowrap\">#{}</td><td class=\"mono nowrap\">{}</td><td class=\"nowrap\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"desc\">{}</td></tr>",
                escape_html(&d.id_contrato),
                escape_html(&d.ano.map(|x| x.to_string()).unwrap_or_else(|| "-".into())),
                escape_html(&d.papel_entidade),
                escape_html(&dp),
                escape_html(&dd),
                escape_html(d.objeto.as_deref().unwrap_or("-")),
            );
        }
        let _ = writeln!(out, "</tbody></table>");
    }
}

fn write_html_financas_municipais(
    out: &mut String,
    sec_num: u32,
    fm: &IneFinancasMunicipaisSummary,
) {
    let _ = writeln!(
        out,
        "<section><h2><span class=\"sec-num\">{sec_num:02}</span>Finanças Municipais — INE ({} · DICO {})</h2>",
        escape_html(&fm.municipio_nome),
        escape_html(&fm.dico),
    );

    // Gráfico SVG agrupado: Evolução Anual Receitas vs. Despesas (ordem cronológica)
    let mut series: Vec<_> = fm
        .evolucao_anual
        .iter()
        .filter(|y| y.receitas_total_eur.is_some() || y.despesas_total_eur.is_some())
        .collect();
    series.sort_by_key(|y| y.ano);
    if series.len() > 6 {
        let start = series.len() - 6;
        series = series[start..].to_vec();
    }

    if series.len() >= 2 {
        let max_val = series
            .iter()
            .flat_map(|y| [y.receitas_total_eur, y.despesas_total_eur])
            .flatten()
            .fold(0.0_f64, f64::max)
            .max(1.0);
        let chart_w = 640.0_f64;
        let pad_l = 78.0_f64;
        let pad_r = 16.0_f64;
        let pad_t = 18.0_f64;
        let plot_h = 112.0_f64;
        let base_y = pad_t + plot_h;
        let plot_w = chart_w - pad_l - pad_r;
        let group_w = plot_w / (series.len() as f64);
        let bar_w = (group_w * 0.28).clamp(12.0, 32.0);
        let bar_gap = 4.0_f64;

        let mut svg_body = String::new();
        for step in 0..=3 {
            let frac = step as f64 / 3.0;
            let y = base_y - plot_h * frac;
            let tick_val = max_val * frac;
            let _ = writeln!(
                svg_body,
                r##"    <line x1="{pad_l:.1}" y1="{y:.1}" x2="{x2:.1}" y2="{y:.1}" stroke="#e4e4e7" stroke-width="1"/>
    <text x="{tx:.1}" y="{ty:.1}" text-anchor="end" font-size="9.5" fill="#71717a">{lbl}</text>"##,
                x2 = chart_w - pad_r,
                tx = pad_l - 8.0,
                ty = y + 3.0,
                lbl = escape_html(&fmt_compact_eur(tick_val)),
            );
        }
        let mut has_missing = false;
        for (idx, yrow) in series.iter().enumerate() {
            let cx = pad_l + group_w * (idx as f64 + 0.5);
            let rx = cx - bar_w - bar_gap * 0.5;
            let dx = cx + bar_gap * 0.5;
            match yrow.receitas_total_eur {
                Some(v) => {
                    let rh =
                        ((v.max(0.0) / max_val) * plot_h).max(if v <= 0.0 { 1.5 } else { 0.0 });
                    let ry = base_y - rh;
                    let _ = writeln!(
                        svg_body,
                        r##"    <rect x="{rx:.1}" y="{ry:.1}" width="{bar_w:.1}" height="{rh:.1}" rx="1.5" fill="#0a0a0b"/>"##,
                    );
                }
                None => {
                    has_missing = true;
                    let _ = writeln!(
                        svg_body,
                        r##"    <rect x="{rx:.1}" y="{my:.1}" width="{bar_w:.1}" height="18" rx="1.5" fill="none" stroke="#a1a1aa" stroke-dasharray="2,2"/>
    <text x="{mx:.1}" y="{ty:.1}" text-anchor="middle" font-size="8.5" fill="#71717a">s/d</text>"##,
                        my = base_y - 18.0,
                        mx = rx + bar_w * 0.5,
                        ty = base_y - 6.0,
                    );
                }
            }
            match yrow.despesas_total_eur {
                Some(v) => {
                    let dh =
                        ((v.max(0.0) / max_val) * plot_h).max(if v <= 0.0 { 1.5 } else { 0.0 });
                    let dy = base_y - dh;
                    let _ = writeln!(
                        svg_body,
                        r##"    <rect x="{dx:.1}" y="{dy:.1}" width="{bar_w:.1}" height="{dh:.1}" rx="1.5" fill="#a1a1aa"/>"##,
                    );
                }
                None => {
                    has_missing = true;
                    let _ = writeln!(
                        svg_body,
                        r##"    <rect x="{dx:.1}" y="{my:.1}" width="{bar_w:.1}" height="18" rx="1.5" fill="none" stroke="#a1a1aa" stroke-dasharray="2,2"/>
    <text x="{mx:.1}" y="{ty:.1}" text-anchor="middle" font-size="8.5" fill="#71717a">s/d</text>"##,
                        my = base_y - 18.0,
                        mx = dx + bar_w * 0.5,
                        ty = base_y - 6.0,
                    );
                }
            }
            let _ = writeln!(
                svg_body,
                r##"    <text x="{cx:.1}" y="{ly:.1}" text-anchor="middle" font-size="10.5" fill="#52525b" font-weight="500">{ano}</text>"##,
                ly = base_y + 15.0,
                ano = yrow.ano,
            );
        }

        let missing_legend = if has_missing {
            r#"<span class="legend-item"><span class="swatch" style="background:none;border:1px dashed #a1a1aa"></span>s/d = sem dados publicados</span>"#
        } else {
            ""
        };
        let _ = writeln!(
            out,
            r#"<div class="chart-box">
  <div class="chart-title">
    <span>Evolução Orçamental · Receitas vs. Despesas Totais ({}–{})</span>
    <span>INE · {}</span>
  </div>
  <svg class="svg-full" viewBox="0 0 640 154" role="img" aria-label="Evolução de receitas e despesas municipais">
{}  </svg>
  <div class="legend">
    <span class="legend-item"><span class="swatch" style="background:#0a0a0b"></span>Receitas totais</span>
    <span class="legend-item"><span class="swatch" style="background:#a1a1aa"></span>Despesas totais</span>
    {}
  </div>
</div>"#,
            series.first().map(|y| y.ano).unwrap_or(fm.ultimo_ano),
            series.last().map(|y| y.ano).unwrap_or(fm.ultimo_ano),
            escape_html(&fm.municipio_nome),
            svg_body,
            missing_legend,
        );
    }

    // Barra de composição fiscal municipal (IMT / IMI / Derrama / IUC)
    let u = &fm.ultimo;
    let tax_items: Vec<(&str, f64, &str)> = [
        ("IMT", u.imt_eur, "#0a0a0b"),
        ("IMI", u.imi_eur, "#52525b"),
        ("Derrama", u.derrama_eur, "#a1a1aa"),
        ("IUC", u.iuc_eur, "#d4d4d8"),
    ]
    .into_iter()
    .filter_map(|(lbl, val, col)| val.filter(|&v| v > 0.0).map(|v| (lbl, v, col)))
    .collect();

    if !tax_items.is_empty() {
        let tax_sum: f64 = tax_items.iter().map(|(_, v, _)| *v).sum();
        let total_w = 620.0_f64;
        let mut x = 0.0_f64;
        let mut rects = String::new();
        let mut legend = String::new();
        for (lbl, val, col) in &tax_items {
            let pct = (*val / tax_sum) * 100.0;
            let w = (*val / tax_sum) * total_w;
            let _ = writeln!(
                rects,
                r#"    <rect x="{x:.1}" y="2" width="{w:.1}" height="8" fill="{col}"/>"#
            );
            x += w;
            let _ = writeln!(
                legend,
                r#"    <span class="legend-item"><span class="swatch" style="background:{col}"></span>{lbl}: {} ({})</span>"#,
                escape_html(&fmt_compact_eur(*val)),
                escape_html(&fmt_pct(pct)),
            );
        }
        let _ = writeln!(
            out,
            r##"<div class="chart-box">
  <div class="chart-title">
    <span>Composição dos Impostos Municipais ({})</span>
    <span>Total: {}</span>
  </div>
  <svg class="svg-full" viewBox="0 0 620 12" role="img" aria-label="Composição dos impostos municipais">
    <rect x="0" y="2" width="620" height="8" rx="4" fill="#f4f4f5"/>
{}  </svg>
  <div class="legend">
{}  </div>
</div>"##,
            fm.ultimo_ano,
            escape_html(&fmt_eur(tax_sum)),
            rects,
            legend,
        );
    }

    // Tabela anual
    let _ = writeln!(
        out,
        "<table><thead><tr><th>Ano</th><th class=\"num\">Receitas</th><th class=\"num\">Despesas</th><th class=\"num\">Rec. Próprias</th><th class=\"num\">Pessoal</th><th class=\"num\">Rácio NF</th><th class=\"num\">Rec./Hab.</th></tr></thead><tbody>"
    );
    for y in &fm.evolucao_anual {
        let _ = writeln!(
            out,
            "<tr><td class=\"mono nowrap\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            y.ano,
            escape_html(
                &y.receitas_total_eur
                    .map(fmt_eur)
                    .unwrap_or_else(|| "-".into())
            ),
            escape_html(
                &y.despesas_total_eur
                    .map(fmt_eur)
                    .unwrap_or_else(|| "-".into())
            ),
            escape_html(
                &y.receitas_proprias_pct
                    .map(fmt_pct)
                    .unwrap_or_else(|| "-".into())
            ),
            escape_html(
                &y.despesas_pessoal_pct
                    .map(fmt_pct)
                    .unwrap_or_else(|| "-".into())
            ),
            escape_html(
                &y.racio_rec_desp_nf_pct
                    .map(fmt_pct)
                    .unwrap_or_else(|| "-".into())
            ),
            escape_html(
                &y.receita_nf_por_habitante_eur
                    .map(fmt_eur)
                    .unwrap_or_else(|| "-".into())
            ),
        );
    }
    let _ = writeln!(out, "</tbody></table></section>");
}

fn write_html_benchmark(out: &mut String, bm: &BpstatBenchmarkInfo) {
    let s = &bm.setor;
    let nat = bm.media_nacional_snf.as_ref();
    let _ = writeln!(
        out,
        "<h3>Benchmark do Setor (Banco de Portugal · BPstat {} · CAE {} do PRR — {})</h3>",
        bm.ano,
        escape_html(&bm.cae_entidade),
        escape_html(&bm.setor_nome),
    );

    let ratios: Vec<(&str, f64, Option<f64>)> = [
        (
            "Margem EBITDA",
            s.margem_ebitda_pct,
            nat.and_then(|n| n.margem_ebitda_pct),
        ),
        (
            "Autonomia financeira",
            s.autonomia_financeira_pct,
            nat.and_then(|n| n.autonomia_financeira_pct),
        ),
        (
            "ROE (Cap. Próprios)",
            s.rendibilidade_cp_pct,
            nat.and_then(|n| n.rendibilidade_cp_pct),
        ),
        (
            "Endividamento",
            s.endividamento_pct,
            nat.and_then(|n| n.endividamento_pct),
        ),
        (
            "Gastos c/ pessoal",
            s.peso_gastos_pessoal_pct,
            nat.and_then(|n| n.peso_gastos_pessoal_pct),
        ),
        (
            "Margem líquida",
            s.margem_liquida_pct,
            nat.and_then(|n| n.margem_liquida_pct),
        ),
    ]
    .into_iter()
    .filter_map(|(lbl, sv, nv)| sv.map(|v| (lbl, v, nv)))
    .collect();

    if !ratios.is_empty() {
        let max_abs = ratios
            .iter()
            .flat_map(|(_, sv, nv)| [Some(sv.abs()), nv.map(f64::abs)])
            .flatten()
            .fold(100.0_f64, f64::max);
        let row_h = 26.0_f64;
        let svg_h = (ratios.len() as f64) * row_h + 6.0;
        let bar_x = 162.0_f64;
        let bar_w = 320.0_f64;

        let mut svg_rows = String::new();
        for (i, (lbl, sv, nv)) in ratios.iter().enumerate() {
            let y = (i as f64) * row_h + 8.0;
            let fill_w = ((sv.abs() / max_abs) * bar_w).clamp(0.0, bar_w);
            let fill_col = if *sv < 0.0 { "#b91c1c" } else { "#0a0a0b" };
            let delta_str = match nv {
                Some(n) => {
                    let diff = sv - n;
                    let norm = if diff.abs() < 0.05 { 0.0 } else { diff };
                    let sign = if norm > 0.0 { "+" } else { "" };
                    format!("{sign}{} pp", fmt_dec1(norm))
                }
                None => String::new(),
            };
            let marker = match nv {
                Some(n) if (*sv >= 0.0 && *n >= 0.0) || (*sv < 0.0 && *n < 0.0) => {
                    let mx = bar_x + ((n.abs() / max_abs) * bar_w).clamp(0.0, bar_w);
                    format!(
                        r##"<line x1="{mx:.1}" y1="{y1:.1}" x2="{mx:.1}" y2="{y2:.1}" stroke="#71717a" stroke-width="1.8"/>"##,
                        y1 = y - 4.0,
                        y2 = y + 10.0,
                    )
                }
                _ => String::new(),
            };
            let _ = writeln!(
                svg_rows,
                r##"    <text x="0" y="{yt:.1}" font-size="11" fill="#0a0a0b" font-weight="500">{lbl}</text>
    <rect x="{bar_x:.1}" y="{y:.1}" width="{bar_w:.1}" height="6" rx="3" fill="#e4e4e7"/>
    <rect x="{bar_x:.1}" y="{y:.1}" width="{fill_w:.1}" height="6" rx="3" fill="{fill_col}"/>
    {marker}
    <text x="{vx:.1}" y="{yt:.1}" text-anchor="end" font-size="11" fill="#0a0a0b" font-weight="500">{val}</text>
    <text x="{dx:.1}" y="{yt:.1}" text-anchor="end" font-size="10" fill="#71717a">{delta}</text>"##,
                yt = y + 6.5,
                lbl = escape_html(lbl),
                vx = bar_x + bar_w + 68.0,
                dx = bar_x + bar_w + 150.0,
                val = escape_html(&fmt_pct(*sv)),
                delta = escape_html(&delta_str),
            );
        }

        let _ = writeln!(
            out,
            r#"<div class="chart-box">
  <div class="chart-title">
    <span>Rácios Financeiros · Setor vs. Média Nacional SNF</span>
    <span>{} empresas no setor</span>
  </div>
  <svg class="svg-full" viewBox="0 0 640 {svg_h:.0}" role="img" aria-label="Benchmark financeiro do setor face à média nacional">
{svg_rows}  </svg>
  <div class="legend">
    <span class="legend-item"><span class="swatch" style="background:#0a0a0b"></span>Setor CAE</span>
    <span class="legend-item"><span class="swatch" style="background:#71717a;width:2px;height:11px"></span>Média Nacional SNF (marcador vertical)</span>
  </div>
</div>"#,
            s.num_empresas
                .map(|n| fmt_int(n as u64))
                .unwrap_or_else(|| "—".into()),
        );
    }

    // Tabela completa com VN médio e prazos
    let _ = writeln!(
        out,
        "<table><thead><tr><th>Indicador</th><th class=\"num\">Setor</th><th class=\"num\">Média SNF</th><th class=\"num\">Diferença</th></tr></thead><tbody>"
    );
    for (lbl, sv, nv) in ratios {
        let diff_cell = match nv {
            Some(n) => {
                let d = sv - n;
                let norm = if d.abs() < 0.05 { 0.0 } else { d };
                let sign = if norm > 0.0 { "+" } else { "" };
                format!("{sign}{} pp", fmt_dec1(norm))
            }
            None => "—".into(),
        };
        let _ = writeln!(
            out,
            "<tr><td>{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num mono\">{}</td></tr>",
            lbl,
            escape_html(&fmt_pct(sv)),
            escape_html(&nv.map(fmt_pct).unwrap_or_else(|| "—".into())),
            escape_html(&diff_cell),
        );
    }
    if let Some(vn) = s.volume_negocios_medio_eur {
        let _ = writeln!(
            out,
            "<tr><td>Volume de negócios médio / empresa</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">—</td></tr>",
            escape_html(&fmt_eur(vn)),
            escape_html(
                &nat.and_then(|n| n.volume_negocios_medio_eur)
                    .map(fmt_eur)
                    .unwrap_or_else(|| "—".into())
            ),
        );
    }
    if s.prazo_medio_receb_dias.is_some() || s.prazo_medio_pag_dias.is_some() {
        let pr = s
            .prazo_medio_receb_dias
            .map(|d| format!("{}d", fmt_dec1(d)))
            .unwrap_or_else(|| "—".into());
        let pp = s
            .prazo_medio_pag_dias
            .map(|d| format!("{}d", fmt_dec1(d)))
            .unwrap_or_else(|| "—".into());
        let n_pr = nat
            .and_then(|n| n.prazo_medio_receb_dias)
            .map(|d| format!("{}d", fmt_dec1(d)))
            .unwrap_or_else(|| "—".into());
        let n_pp = nat
            .and_then(|n| n.prazo_medio_pag_dias)
            .map(|d| format!("{}d", fmt_dec1(d)))
            .unwrap_or_else(|| "—".into());
        let _ = writeln!(
            out,
            "<tr><td>Prazos médios (Recebimento / Pagamento)</td><td class=\"num\">{} / {}</td><td class=\"num\">{} / {}</td><td class=\"num\">—</td></tr>",
            escape_html(&pr),
            escape_html(&pp),
            escape_html(&n_pr),
            escape_html(&n_pp),
        );
    }
    let _ = writeln!(out, "</tbody></table>");
}

fn execution_bar_html(executed: f64, total: f64, label: &str) -> String {
    if !executed.is_finite() || !total.is_finite() || total <= 0.005 {
        return "—".into();
    }
    let raw_pct = (executed / total) * 100.0;
    if !raw_pct.is_finite() {
        return "—".into();
    }
    let bar_pct = raw_pct.clamp(0.0, 100.0);
    format!(
        "<span class=\"mini-bar-wrap\"><span class=\"mini-track\"><span class=\"mini-fill\" style=\"width:{bar_pct:.1}%\"></span></span><span class=\"small\">{label} {}</span></span>",
        escape_html(&fmt_pct(raw_pct)),
    )
}

// =============================================================================
// Formatação pt-PT e sanitização
// =============================================================================

fn format_gleif_address(g: &crate::query::GleifInfo) -> Option<String> {
    let parts: Vec<&str> = [
        g.legal_address.as_deref(),
        g.legal_postal_code.as_deref(),
        g.legal_city.as_deref(),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.trim().is_empty())
    .collect();
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(", "))
    }
}

fn format_snapshot_ts(raw: Option<&str>) -> String {
    let Some(s) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return "—".to_string();
    };
    if s.len() >= 16 && s.is_char_boundary(10) && s.is_char_boundary(16) && s.as_bytes()[10] == b'T'
    {
        format!("{} {} UTC", &s[..10], &s[11..16])
    } else {
        s.to_string()
    }
}

fn format_year_range(years: &[i64]) -> String {
    if years.is_empty() {
        return "-".to_string();
    }
    let mut sorted: Vec<i64> = years.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut ranges = Vec::new();
    let mut start = sorted[0];
    let mut prev = sorted[0];
    for &y in &sorted[1..] {
        if y == prev + 1 {
            prev = y;
        } else {
            ranges.push(if start == prev {
                start.to_string()
            } else {
                format!("{start}–{prev}")
            });
            start = y;
            prev = y;
        }
    }
    ranges.push(if start == prev {
        start.to_string()
    } else {
        format!("{start}–{prev}")
    });
    ranges.join(", ")
}

fn fmt_int(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

fn fmt_dec1(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.05 { 0.0 } else { v };
    format!("{norm:.1}").replace('.', ",")
}

fn fmt_pct(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    format!("{}%", fmt_dec1(v))
}

fn fmt_pct_0(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.5 { 0.0 } else { v };
    format!("{norm:.0}%")
}

fn fmt_pct_signed(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.05 { 0.0 } else { v };
    if norm > 0.0 {
        format!("+{}%", fmt_dec1(norm))
    } else {
        format!("{}%", fmt_dec1(norm))
    }
}

fn fmt_eur(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.005 { 0.0 } else { v };
    let sign = if norm < 0.0 { "-" } else { "" };
    let abs = norm.abs();
    let whole = abs.trunc() as u64;
    let cents = ((abs - abs.trunc()) * 100.0).round() as u64;
    let (whole, cents) = if cents == 100 {
        (whole + 1, 0)
    } else {
        (whole, cents)
    };
    format!("{sign}{},{cents:02} €", fmt_int(whole))
}

fn fmt_eur_signed(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    if v > 0.005 {
        format!("+{}", fmt_eur(v))
    } else {
        fmt_eur(v)
    }
}

fn fmt_compact_eur(v: f64) -> String {
    if !v.is_finite() {
        return "—".to_string();
    }
    let norm = if v.abs() < 0.005 { 0.0 } else { v };
    let sign = if norm < 0.0 { "-" } else { "" };
    let abs = norm.abs();
    if abs >= 1_000_000_000.0 {
        format!(
            "{sign}{} mil M€",
            format!("{:.2}", abs / 1_000_000_000.0).replace('.', ",")
        )
    } else if abs >= 1_000_000.0 {
        format!(
            "{sign}{} M€",
            format!("{:.1}", abs / 1_000_000.0).replace('.', ",")
        )
    } else if abs >= 10_000.0 {
        format!(
            "{sign}{} k€",
            format!("{:.1}", abs / 1_000.0).replace('.', ",")
        )
    } else {
        fmt_eur(norm)
    }
}

fn fmt_compact_eur_signed(v: f64) -> String {
    if v > 0.005 {
        format!("+{}", fmt_compact_eur(v))
    } else {
        fmt_compact_eur(v)
    }
}

fn escape_md_cell(s: &str) -> String {
    sanitize_cp1252_control_chars(s)
        .replace('\\', "\\\\")
        .replace('|', "\\|")
        .replace('`', "\\`")
        .replace('\r', "")
        .replace('\n', " ")
}

fn escape_html(s: &str) -> String {
    let clean = sanitize_cp1252_control_chars(s);
    let mut out = String::with_capacity(clean.len());
    for ch in clean.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nif::EntityKind;
    use crate::query::{
        BaseAnuncioItem, BaseAnunciosSummary, BeneficiosFiscaisSummary, BpstatSectorMetrics,
        DirectAwardThresholdCluster, EntityAnalytics, EuFtsSummary, IneFinancasMunicipaisAno,
        PortalBaseSummary, PrrContratualizacaoItem, PrrSummary, Pt2020Summary, Pt2030Summary,
        SingleBidderStats, SubvencoesSummary,
    };

    #[test]
    fn market_blocks_are_escaped_and_keep_their_columns() {
        use crate::query::{
            Comparacao, Concentracao, ConcentracaoPapel, EntidadeSemelhante, Metrica,
            ParceiroPrincipal,
        };
        let name = "A <b>|</b> B".to_string();
        let year = |ano, parcial| Concentracao {
            ano,
            parcial,
            contratos: 1200,
            valor_total: 5000.0,
            contrapartes: 2,
            contratos_sem_contraparte: 1,
            top1_pct: Some(60.0),
            top3_pct: None,
            principal: Some(ParceiroPrincipal {
                nif: "500100144".into(),
                nome: name.clone(),
                quota_valor_pct: 60.0,
            }),
        };
        let blocks = market_blocks(&Mercado {
            nif: "506811913".into(),
            nome: name.clone(),
            ano_inicio: Some(2025),
            ano_fim: Some(2026),
            concentracao: vec![ConcentracaoPapel {
                papel: "adjudicante",
                periodo: year(None, false),
                anos: vec![year(Some(2025), false), year(Some(2026), true)],
            }],
            comparacao: vec![Comparacao {
                papel: "adjudicante",
                cpv: "452".into(),
                descricao: name.clone(),
                contratos: 3,
                valor_total: 300.0,
                quota_valor_pct: Some(1.0),
                posicao: 2,
                entidades: 9,
                contratos_sem_contraparte: 0,
                metricas: vec![Metrica {
                    nome: "valor_medio",
                    valor: Some(100.0),
                    q1: Some(50.0),
                    mediana: Some(75.0),
                    q3: Some(90.0),
                }],
                semelhantes: vec![EntidadeSemelhante {
                    nif: "500391670".into(),
                    nome: name,
                    contratos: 3,
                    valor_total: 290.0,
                    valor_medio: 96.67,
                    contrapartes: 1,
                    contratos_sem_contraparte: 0,
                    top1_pct: Some(100.0),
                    ajustes_diretos_pct: 0.0,
                }],
                categorias: vec![],
            }],
        });
        assert_eq!(blocks.len(), 3);
        assert!(
            blocks
                .iter()
                .all(|b| b.rows.iter().all(|r| r.len() == b.headers.len()))
        );
        let (mut md, mut html) = (String::new(), String::new());
        write_md_blocks(&mut md, &blocks);
        write_html_blocks(&mut html, &blocks);
        assert!(
            md.contains("| 2026* | 1 200 | 5 000,00 € | 60,0% | — |"),
            "{md}"
        );
        assert!(md.contains("| Total | 1 200 |"));
        assert!(md.contains("Valor médio por contrato | 100,00 € | 75,00 € | 50,00 € a 90,00 €"));
        assert!(html.contains(r#"<th class="num">Peso do principal fornecedor</th>"#));
        assert!(!html.contains("<b>") && html.contains("A &lt;b&gt;"));
        assert!(!md.contains("<b>|"));
    }

    #[test]
    fn renders_markdown_and_xss_safe_html_with_procurement_indicators_and_charts() {
        let profile = EntityProfile {
            contexto: None,
            nif: "504615947".into(),
            kind: EntityKind::PessoaColetiva,
            nome_principal: "Empresa <script>alert(1)</script> | \u{0093}Teste\u{0094}".into(),
            nomes_alternativos: vec![],
            cae: Some("62010".into()),
            sede: Some("Lisboa".into()),
            pme: Some(true),
            pais: Some("Portugal".into()),
            startup: None,
            consignacao_irs: None,
            gleif: None,
            financas_municipais: Some(IneFinancasMunicipaisSummary {
                dico: "1106".into(),
                municipio_nome: "Lisboa".into(),
                ultimo_ano: 2025,
                ultimo: IneFinancasMunicipaisAno {
                    ano: 2025,
                    receitas_total_eur: Some(1_261_654_000.0),
                    receitas_correntes_eur: Some(1_073_898_000.0),
                    receitas_capital_eur: Some(176_975_000.0),
                    imi_eur: Some(143_134_000.0),
                    imt_eur: Some(313_345_000.0),
                    iuc_eur: Some(18_527_000.0),
                    derrama_eur: Some(138_062_000.0),
                    despesas_total_eur: Some(1_143_894_000.0),
                    despesas_correntes_eur: Some(861_634_000.0),
                    despesas_pessoal_eur: Some(350_829_000.0),
                    despesas_capital_eur: Some(282_260_000.0),
                    investimento_bens_cap_eur: Some(231_479_000.0),
                    receitas_proprias_pct: Some(74.9),
                    despesas_pessoal_pct: Some(30.7),
                    racio_rec_desp_nf_pct: Some(103.0),
                    peso_impostos_pct: Some(53.0),
                    receita_nf_por_habitante_eur: Some(1758.0),
                },
                evolucao_anual: vec![
                    IneFinancasMunicipaisAno {
                        ano: 2025,
                        receitas_total_eur: Some(1_261_654_000.0),
                        receitas_correntes_eur: None,
                        receitas_capital_eur: None,
                        imi_eur: Some(143_134_000.0),
                        imt_eur: Some(313_345_000.0),
                        iuc_eur: Some(18_527_000.0),
                        derrama_eur: Some(138_062_000.0),
                        despesas_total_eur: Some(1_143_894_000.0),
                        despesas_correntes_eur: None,
                        despesas_pessoal_eur: None,
                        despesas_capital_eur: None,
                        investimento_bens_cap_eur: None,
                        receitas_proprias_pct: Some(74.9),
                        despesas_pessoal_pct: Some(30.7),
                        racio_rec_desp_nf_pct: Some(103.0),
                        peso_impostos_pct: Some(53.0),
                        receita_nf_por_habitante_eur: Some(1758.0),
                    },
                    IneFinancasMunicipaisAno {
                        ano: 2024,
                        receitas_total_eur: Some(1_064_186_000.0),
                        receitas_correntes_eur: None,
                        receitas_capital_eur: None,
                        imi_eur: None,
                        imt_eur: None,
                        iuc_eur: None,
                        derrama_eur: None,
                        despesas_total_eur: Some(1_069_688_000.0),
                        despesas_correntes_eur: None,
                        despesas_pessoal_eur: None,
                        despesas_capital_eur: None,
                        investimento_bens_cap_eur: None,
                        receitas_proprias_pct: Some(78.9),
                        despesas_pessoal_pct: Some(29.4),
                        racio_rec_desp_nf_pct: Some(93.6),
                        peso_impostos_pct: Some(56.7),
                        receita_nf_por_habitante_eur: Some(1469.0),
                    },
                ],
            }),
            pt2030: Pt2030Summary::default(),
            pt2020: Pt2020Summary::default(),
            prr: PrrSummary {
                contratualizacao: vec![PrrContratualizacaoItem {
                    cd_contrato: Some("C05-i01".into()),
                    ds_contrato: Some("Agenda Verde PRR".into()),
                    cd_investimento: Some("C05".into()),
                    dt_assinatura: Some("2024-02-01".into()),
                    montante_contratualizado: Some(500_000.0),
                    valor_transferido: Some(300_000.0),
                    valor_pago: Some(250_000.0),
                    estado: Some("Em Execução".into()),
                }],
                ..Default::default()
            },
            eu_fts: EuFtsSummary::default(),
            portal_base: PortalBaseSummary {
                anuncios: BaseAnunciosSummary {
                    total_anuncios: 1,
                    preco_base_total: 120_000.0,
                    registos: vec![BaseAnuncioItem {
                        id_anuncio: "A1".into(),
                        n_anuncio: Some("1234/2026".into()),
                        ano: Some(2026),
                        modelo_anuncio: Some("Concurso público".into()),
                        tipo_ato: None,
                        tipos_contrato: None,
                        descricao: Some("Aquisição de servidores".into()),
                        data_publicacao: Some("2026-03-01".into()),
                        data_limite_propostas: Some("2026-03-31".into()),
                        prazo_propostas: Some(30),
                        preco_base: Some(120_000.0),
                        cpv: None,
                        acordo_quadro: None,
                        criterio_ambiental: None,
                        sistema_dinamico: None,
                        url_dr: None,
                        link_pecas: None,
                    }],
                },
                ..Default::default()
            },
            subvencoes: SubvencoesSummary::default(),
            beneficios_fiscais: BeneficiosFiscaisSummary::default(),
            analise: EntityAnalytics {
                base_como_adjudicante: Some(BaseProcurementSignals {
                    total_contratos: 100,
                    valor_total: 2_500_000.0,
                    ajustes_diretos_count: 55,
                    ajustes_diretos_pct: 55.0,
                    ajustes_diretos_valor_pct: 22.5,
                    consultas_previas_count: 25,
                    consultas_previas_pct: 25.0,
                    consultas_previas_valor_pct: 30.0,
                    concursos_count: 15,
                    concursos_pct: 15.0,
                    concursos_valor_pct: 42.5,
                    variacao_media_vs_base_pct: Some(-4.2),
                    media_concorrentes: Some(2.3),
                    media_convidados: Some(3.1),
                    contratos_modificados_count: 5,
                    contratos_modificados_pct: 5.0,
                    contratos_ecologicos_count: 12,
                    contratos_ecologicos_pct: 12.0,
                    contratos_regime_especial_count: 0,
                    concentracao_top1_pct: Some(18.4),
                    concentracao_top3_pct: Some(34.7),
                }),
                benchmark_setor: Some(BpstatBenchmarkInfo {
                    cae_entidade: "62010".into(),
                    cae_cat_id: "62".into(),
                    setor_nome: "Consultoria informática".into(),
                    ano: 2024,
                    setor: BpstatSectorMetrics {
                        num_empresas: Some(12_400),
                        num_pessoas: None,
                        margem_ebitda_pct: Some(18.4),
                        margem_liquida_pct: Some(10.2),
                        autonomia_financeira_pct: Some(46.5),
                        endividamento_pct: Some(53.5),
                        rendibilidade_cp_pct: Some(24.1),
                        rendibilidade_ativo_pct: None,
                        peso_gastos_pessoal_pct: Some(42.0),
                        cobertura_gastos_fin: None,
                        custo_financiamento_pct: None,
                        financiamentos_ativo_pct: None,
                        prazo_medio_receb_dias: Some(58.0),
                        prazo_medio_pag_dias: Some(41.0),
                        pct_cp_negativo: None,
                        pct_rl_negativo: None,
                        pct_gastos_fin_gt_ebitda: None,
                        volume_negocios_medio_eur: Some(420_000.0),
                    },
                    media_nacional_snf: Some(BpstatSectorMetrics {
                        num_empresas: Some(450_000),
                        num_pessoas: None,
                        margem_ebitda_pct: Some(12.0),
                        margem_liquida_pct: Some(6.1),
                        autonomia_financeira_pct: Some(40.1),
                        endividamento_pct: Some(59.9),
                        rendibilidade_cp_pct: Some(14.5),
                        rendibilidade_ativo_pct: None,
                        peso_gastos_pessoal_pct: Some(21.4),
                        cobertura_gastos_fin: None,
                        custo_financiamento_pct: None,
                        financiamentos_ativo_pct: None,
                        prazo_medio_receb_dias: Some(65.0),
                        prazo_medio_pag_dias: Some(60.0),
                        pct_cp_negativo: None,
                        pct_rl_negativo: None,
                        pct_gastos_fin_gt_ebitda: None,
                        volume_negocios_medio_eur: Some(1_050_000.0),
                    }),
                    serie_historica: vec![],
                }),
                indicadores_contratacao: Some(ProcurementIndicators {
                    ajustes_diretos_acima_limiar: vec![DirectAwardThresholdCluster {
                        papel_entidade: "adjudicante".into(),
                        contraparte_nif: "500391670".into(),
                        contraparte_nome: "Fornecedor X".into(),
                        ano: 2025,
                        categoria: "bens_servicos".into(),
                        limiar_ccp_eur: 20_000.0,
                        num_contratos: 3,
                        valor_total: 48_000.0,
                        valor_medio: 16_000.0,
                    }],
                    concursos_concorrente_unico_adjudicante: Some(SingleBidderStats {
                        total_concursos_com_dados: 10,
                        concursos_1_concorrente: 4,
                        pct_1_concorrente: 40.0,
                        valor_1_concorrente: 250_000.0,
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            built_at: Some("2026-12-26T12:00:00Z".into()),
        };

        let data = Indicadores {
            nif: profile.nif.clone(),
            anos: vec![crate::query::ContratosAno {
                ano: 2025,
                papel: "adjudicante".into(),
                contratos: 2,
                valor_total: 130.5,
            }],
            anuncios: 3,
            anuncios_excluidos: 1,
            prazos_assinatura: vec![crate::query::PrazoAssinatura {
                procedimento: "A | <B>".into(),
                anuncios: 2,
                mediana_dias: 12.5,
            }],
            fontes: vec![],
            antigos: Default::default(),
        };
        let expanded = render_report(&profile, ReportFormat::Markdown, Some(&data), None);
        assert!(expanded.contains(r"A \| <B> | 2 | 12,5"));
        assert!(expanded.contains("2025 | adjudicante | 2 | 130,50 €"));
        let expanded = render_report(&profile, ReportFormat::Html, Some(&data), None);
        assert!(expanded.contains("A | &lt;B&gt;"));
        assert!(expanded.contains("12,5</td>"));

        let md = render_entity_report(&profile, ReportFormat::Markdown);
        assert!(md.contains("# Empresa <script>alert(1)</script> | “Teste” (`NIF 504615947`)"));
        // Regressão: nunca emitir tags HTML <tr> dentro da tabela Markdown
        assert!(!md.contains("<tr>"), "Markdown não pode conter HTML <tr>");
        assert!(md.contains("Indicadores Objetivos de Contratação Pública"));
        assert!(md.contains("48 000,00 €"));
        assert!(md.contains("74,9%"));
        assert!(md.contains("Fornecedor X"));
        assert!(md.contains("PRR — Contratualização"));
        assert!(md.contains("Agenda Verde PRR"));
        assert!(md.contains("Anúncios Publicados"));
        assert!(md.contains("1234/2026"));

        let html = render_entity_report(&profile, ReportFormat::Html);
        assert!(!html.contains("<script>alert(1)</script>"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("“Teste”"));
        assert!(!html.contains('\u{0093}'));
        assert!(html.contains("@page { size: A4;"));
        assert!(!html.contains("section { break-inside: avoid-page; }"));
        assert!(html.contains("tr { break-inside: avoid;"));
        assert!(html.contains("@media print"));
        assert!(html.contains("<svg"));
        // Paridade dos sinais Portal BASE + gráficos INE e BPstat no HTML
        assert!(html.contains("Portal BASE · Sinais como Adjudicante"));
        assert!(html.contains("Distribuição por tipo de procedimento"));
        assert!(html.contains("Evolução Orçamental · Receitas vs. Despesas Totais"));
        assert!(html.contains("Composição dos Impostos Municipais"));
        assert!(html.contains("Rácios Financeiros · Setor vs. Média Nacional SNF"));
        assert!(html.contains("Ajustes Diretos Sucessivos Acima do Limiar CCP"));
        assert!(html.contains("Concursos 1 concorrente · Adjudicante"));
        assert!(html.contains("PRR — Contratualização"));
        assert!(html.contains("Agenda Verde PRR"));
        assert!(html.contains("Anúncios Publicados"));
        assert!(html.contains("1234/2026"));
        // Garantir compatibilidade estrita com CSP img-src 'none'
        assert!(!html.contains("<img"));
        // Garantir normalização de zero negativo
        assert_eq!(fmt_pct(-0.01), "0,0%");
        assert_eq!(fmt_pct_signed(-0.01), "0,0%");
        assert_eq!(fmt_eur(-0.001), "0,00 €");
    }

    #[test]
    fn separates_prr_roles_handles_zero_value_base_signals_and_missing_municipal_values() {
        use crate::query::PrrRoleTotal;

        let profile = EntityProfile {
            contexto: None,
            nif: "501373357".into(),
            kind: EntityKind::AdministracaoPublica,
            nome_principal: "Instituto Teste".into(),
            nomes_alternativos: vec![],
            cae: None,
            sede: Some("Lisboa".into()),
            pme: None,
            pais: Some("Portugal".into()),
            startup: None,
            consignacao_irs: None,
            gleif: None,
            financas_municipais: Some(IneFinancasMunicipaisSummary {
                dico: "1106".into(),
                municipio_nome: "Lisboa".into(),
                ultimo_ano: 2025,
                ultimo: IneFinancasMunicipaisAno {
                    ano: 2025,
                    receitas_total_eur: Some(1_000_000.0),
                    receitas_correntes_eur: None,
                    receitas_capital_eur: None,
                    imi_eur: None,
                    imt_eur: None,
                    iuc_eur: None,
                    derrama_eur: None,
                    despesas_total_eur: None,
                    despesas_correntes_eur: None,
                    despesas_pessoal_eur: None,
                    despesas_capital_eur: None,
                    investimento_bens_cap_eur: None,
                    receitas_proprias_pct: None,
                    despesas_pessoal_pct: None,
                    racio_rec_desp_nf_pct: None,
                    peso_impostos_pct: None,
                    receita_nf_por_habitante_eur: None,
                },
                evolucao_anual: vec![
                    IneFinancasMunicipaisAno {
                        ano: 2025,
                        receitas_total_eur: Some(1_000_000.0),
                        receitas_correntes_eur: None,
                        receitas_capital_eur: None,
                        imi_eur: None,
                        imt_eur: None,
                        iuc_eur: None,
                        derrama_eur: None,
                        despesas_total_eur: None,
                        despesas_correntes_eur: None,
                        despesas_pessoal_eur: None,
                        despesas_capital_eur: None,
                        investimento_bens_cap_eur: None,
                        receitas_proprias_pct: None,
                        despesas_pessoal_pct: None,
                        racio_rec_desp_nf_pct: None,
                        peso_impostos_pct: None,
                        receita_nf_por_habitante_eur: None,
                    },
                    IneFinancasMunicipaisAno {
                        ano: 2024,
                        receitas_total_eur: Some(900_000.0),
                        receitas_correntes_eur: None,
                        receitas_capital_eur: None,
                        imi_eur: None,
                        imt_eur: None,
                        iuc_eur: None,
                        derrama_eur: None,
                        despesas_total_eur: Some(0.0),
                        despesas_correntes_eur: None,
                        despesas_pessoal_eur: None,
                        despesas_capital_eur: None,
                        investimento_bens_cap_eur: None,
                        receitas_proprias_pct: None,
                        despesas_pessoal_pct: None,
                        racio_rec_desp_nf_pct: None,
                        peso_impostos_pct: None,
                        receita_nf_por_habitante_eur: None,
                    },
                ],
            }),
            pt2030: Pt2030Summary::default(),
            pt2020: Pt2020Summary::default(),
            prr: PrrSummary {
                totais_por_papel: vec![
                    PrrRoleTotal {
                        papel: "Beneficiário Final".into(),
                        num_projetos: 2,
                        valor_contratado: 200_000.0,
                        valor_pago: 100_000.0,
                    },
                    PrrRoleTotal {
                        papel: "Beneficiário Intermediário".into(),
                        num_projetos: 500,
                        valor_contratado: 1_500_000_000.0,
                        valor_pago: 700_000_000.0,
                    },
                ],
                projetos: vec![],
                contratualizacao: vec![PrrContratualizacaoItem {
                    cd_contrato: Some("C01".into()),
                    ds_contrato: Some("Amostra limitada".into()),
                    cd_investimento: None,
                    dt_assinatura: None,
                    montante_contratualizado: Some(999_000_000.0),
                    valor_transferido: None,
                    valor_pago: None,
                    estado: None,
                }],
            },
            eu_fts: EuFtsSummary::default(),
            portal_base: PortalBaseSummary::default(),
            subvencoes: SubvencoesSummary::default(),
            beneficios_fiscais: BeneficiosFiscaisSummary::default(),
            analise: EntityAnalytics {
                base_como_adjudicante: Some(BaseProcurementSignals {
                    total_contratos: 5,
                    valor_total: 0.0,
                    ajustes_diretos_count: 5,
                    ajustes_diretos_pct: 100.0,
                    ajustes_diretos_valor_pct: 0.0,
                    consultas_previas_count: 0,
                    consultas_previas_pct: 0.0,
                    consultas_previas_valor_pct: 0.0,
                    concursos_count: 0,
                    concursos_pct: 0.0,
                    concursos_valor_pct: 0.0,
                    variacao_media_vs_base_pct: None,
                    media_concorrentes: None,
                    media_convidados: None,
                    contratos_modificados_count: 0,
                    contratos_modificados_pct: 0.0,
                    contratos_ecologicos_count: 0,
                    contratos_ecologicos_pct: 0.0,
                    contratos_regime_especial_count: 0,
                    concentracao_top1_pct: None,
                    concentracao_top3_pct: None,
                }),
                ..Default::default()
            },
            built_at: Some("2026-12-26T12:00:00Z".into()),
        };

        let html = render_entity_report(&profile, ReportFormat::Html);
        // Fundos Europeus & PRR soma apenas Beneficiário Final (200,0 k€), separando Intermediação (1,50 mil M€)
        assert!(html.contains("PRR (Benef. Final) 200,0 k€"));
        assert!(html.contains("PRR · Intermediação"));
        assert!(html.contains("1,50 mil M€"));
        // Valor total = 0 não atribui 100% a Outros
        assert!(html.contains("Distribuição monetária indisponível"));
        assert!(!html.contains("Outros: 0,0% (100,0% €)"));
        // Valor municipal None é assinalado como s/d (sem dados)
        assert!(html.contains(">s/d<"));
        assert!(html.contains("s/d = sem dados publicados"));

        // Perfil só com dados municipais não afirma ausência total de dados oficiais no resumo
        let mut only_muni = profile.clone();
        only_muni.prr = PrrSummary::default();
        let html_muni = render_entity_report(&only_muni, ReportFormat::Html);
        assert!(html_muni.contains("Sem registos nas fontes incluídas neste resumo."));
    }

    #[test]
    fn preserves_unclamped_execution_percentages_and_discontinuous_year_ranges() {
        let over = execution_bar_html(130.4, 100.0, "Pago");
        assert!(over.contains("width:100.0%"));
        assert!(over.contains("Pago 130,4%"));

        let neg = execution_bar_html(-16.7, 100.0, "Pago");
        assert!(neg.contains("width:0.0%"));
        assert!(neg.contains("Pago -16,7%"));

        assert_eq!(execution_bar_html(f64::NAN, 100.0, "Pago"), "—");
        assert_eq!(format_year_range(&[2024, 2026]), "2024, 2026");
        assert_eq!(
            format_year_range(&[2022, 2023, 2024, 2026]),
            "2022–2024, 2026"
        );
    }
}
