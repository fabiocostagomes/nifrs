//! HTML / PDF A4 (Editorial Executive Dossier · 100% CSP-safe Inline SVG)

mod finance;
mod header;
mod procurement;

use std::fmt::Write as _;

use super::ReportBlock;
use super::formatting::{
    fmt_eur, fmt_eur_signed, fmt_int, fmt_montante, fmt_pct, fmt_pct_signed, fmt_quota,
    format_snapshot_ts, format_year_range,
};
use crate::nif::sanitize_cp1252_control_chars;
use crate::query::{EntityProfile, Indicadores};
use finance::{write_html_benchmark, write_html_financas_municipais};
use header::write_html_header;
use procurement::{write_html_base_signals, write_html_procurement_indicators};

pub(super) fn render_html(
    p: &EntityProfile,
    indicators: Option<&Indicadores>,
    market: &[ReportBlock],
) -> String {
    let mut out = String::with_capacity(110_000);
    write_html_header(&mut out, p);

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
        let exec = if p.pt2020.cobertura_completa() {
            execution_bar_html(
                p.pt2020.apoio_executado_proporcional_estimado,
                p.pt2020.apoio_aprovado_proporcional_estimado,
                "Exec.",
            )
        } else {
            escape_html(&fmt_montante(p.pt2020.executado_estimado()))
        };
        let _ = writeln!(
            out,
            "<tr><td>PT2020 / MAR2020 (AD&amp;C)</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.pt2020.total_operacoes),
            escape_html(&fmt_montante(p.pt2020.aprovado_estimado())),
            exec,
        );
    }
    if let Some(nota) = p.pt2020.nota_cobertura() {
        let _ = writeln!(
            out,
            r#"<tr><td colspan="4">PT2020 / MAR2020 · {}</td></tr>"#,
            escape_html(&nota)
        );
    }
    if p.eu_fts.total_registos > 0 {
        let exec = if p.eu_fts.comparable() {
            execution_bar_html(
                p.eu_fts.montante_consumido_total,
                p.eu_fts.montante_contratado_total,
                "Cons.",
            )
        } else {
            format!(
                "Consumido · {}",
                escape_html(&p.eu_fts.format_consumed(fmt_eur))
            )
        };
        let _ = writeln!(
            out,
            "<tr><td>Fundos UE diretos (EU FTS) · contratado ou estimado</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
            fmt_int(p.eu_fts.total_registos),
            escape_html(&p.eu_fts.format_contracted(fmt_eur)),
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
            escape_html(&an.format_prices(fmt_eur)),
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
                "<h3>PT2020 / MAR2020 — AD&amp;C</h3><table><thead><tr><th>Fonte</th><th>Código</th><th>Programa</th><th class=\"num\">Quota</th><th class=\"num\">Apoio à operação</th><th class=\"num\">Parte estimada</th></tr></thead><tbody>"
            );
            for op in &p.pt2020.operacoes {
                let _ = writeln!(
                    out,
                    "<tr><td class=\"nowrap\">{}</td><td class=\"mono nowrap\">{}</td><td class=\"desc\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                    escape_html(&op.programa_fonte),
                    escape_html(&op.codigo_operacao),
                    escape_html(op.programa_operacional.as_deref().unwrap_or("-")),
                    escape_html(&fmt_quota(op.percentagem)),
                    escape_html(&fmt_montante(op.operacao_apoio_aprovado)),
                    escape_html(&fmt_montante(op.aprovado_estimado())),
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
                    escape_html(&g.format_contracted(fmt_eur)),
                    escape_html(&g.format_consumed(fmt_eur)),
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

pub(super) fn write_html_blocks(out: &mut String, blocks: &[ReportBlock]) {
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

pub(super) fn execution_bar_html(executed: f64, total: f64, label: &str) -> String {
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
