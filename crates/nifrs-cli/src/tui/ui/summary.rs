use std::borrow::Cow;

use nifrs_core::query::EntityProfile;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::{clean, exec_bar_line, section_header};
use crate::format::{fmt_eur, fmt_eur_signed, fmt_int, fmt_pct};

fn entity_header_lines(p: &EntityProfile) -> Vec<Line<'static>> {
    let mut lines = Vec::new();
    let mut badges = vec![
        Span::styled(
            format!("NIF {} ", p.nif),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!("· {} ", p.kind.label_pt()),
            Style::default().fg(Color::Cyan),
        ),
    ];
    if let Some(cae) = &p.cae {
        badges.push(Span::raw(format!("· CAE {} ", clean(cae))));
    }
    if let Some(sede) = &p.sede {
        badges.push(Span::raw(format!("· Sede: {} ", clean(sede))));
    }
    if let Some(pme) = p.pme {
        let (lbl, col) = if pme {
            ("· PME: Sim ", Color::Green)
        } else {
            ("· PME: Não ", Color::Gray)
        };
        badges.push(Span::styled(lbl, Style::default().fg(col)));
    }
    if let Some(st) = &p.startup {
        badges.push(Span::styled(
            format!("· ★ {} ", clean(&st.estatuto)),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ));
    }
    if let Some(cons) = &p.consignacao_irs {
        let lbl = if cons.ativo_ultimo_ano_disponivel {
            format!("· ♥ Consignação IRS/IVA ({}) ", cons.ultimo_ano)
        } else {
            format!("· Consignação IRS/IVA (até {}) ", cons.ultimo_ano)
        };
        badges.push(Span::styled(
            lbl,
            Style::default()
                .fg(if cons.ativo_ultimo_ano_disponivel {
                    Color::Magenta
                } else {
                    Color::Gray
                })
                .add_modifier(Modifier::BOLD),
        ));
    }
    if let Some(g) = &p.gleif {
        let col = if g
            .entity_status
            .as_deref()
            .is_some_and(|s| s.eq_ignore_ascii_case("INACTIVE"))
        {
            Color::Red
        } else {
            Color::Cyan
        };
        badges.push(Span::styled(
            format!("· LEI {} ", g.lei),
            Style::default().fg(col).add_modifier(Modifier::BOLD),
        ));
    }
    lines.push(Line::from(badges));

    if !p.nomes_alternativos.is_empty() {
        let alts: Vec<Cow<'_, str>> = p.nomes_alternativos.iter().map(|s| clean(s)).collect();
        lines.push(Line::from(vec![
            Span::styled("Outros nomes: ", Style::default().fg(Color::DarkGray)),
            Span::styled(alts.join(" ; "), Style::default().fg(Color::Gray)),
        ]));
    }
    lines.push(Line::from(""));
    lines
}

pub(super) fn build_resumo_lines(p: &EntityProfile, base_period: &str) -> Vec<Line<'static>> {
    let mut lines = entity_header_lines(p);
    for (label, value) in p.detalhes_identidade() {
        lines.push(Line::from(format!("  {label} · {}", clean(&value))));
    }

    if let Some(st) = &p.startup {
        lines.push(section_header("★ Estatuto Startup Portugal"));
        lines.push(Line::from(format!(
            "  {} — {} (certificado: {})",
            clean(&st.estatuto),
            clean(&st.firma),
            st.file_date.as_deref().unwrap_or("-")
        )));
        lines.push(Line::from(""));
    }

    if let Some(cons) = &p.consignacao_irs {
        let min_y = cons
            .anos_autorizados
            .iter()
            .min()
            .copied()
            .unwrap_or(cons.ultimo_ano);
        let span = if min_y == cons.ultimo_ano {
            format!("{}", cons.ultimo_ano)
        } else {
            format!("{min_y}–{}", cons.ultimo_ano)
        };
        let status_lbl = if cons.ativo_ultimo_ano_disponivel {
            format!("Autorizada ({})", cons.ultimo_ano)
        } else {
            format!("Histórico (último ano: {})", cons.ultimo_ano)
        };
        lines.push(section_header("♥ Consignação IRS/IVA — AT"));
        lines.push(Line::from(format!(
            "  {} | {} ano(s) ({span}){}",
            status_lbl,
            cons.anos_autorizados.len(),
            cons.localidade
                .as_deref()
                .map(|l| format!(" | {}", clean(l)))
                .unwrap_or_default()
        )));
        lines.push(Line::from(""));
    }

    if let Some(g) = &p.gleif {
        lines.push(section_header("GLEIF — Identificador Jurídico (LEI)"));
        let mut parts = vec![format!("LEI: {}", g.lei)];
        if let Some(st) = &g.entity_status {
            parts.push(format!("Estado: {st}"));
        }
        if let Some(elf) = &g.legal_form_elf {
            parts.push(format!("ELF: {elf}"));
        }
        if let Some(bic) = &g.bic {
            parts.push(format!("BIC: {bic}"));
        }
        lines.push(Line::from(format!("  {}", parts.join(" · "))));
        let addr: Vec<&str> = [
            g.legal_address.as_deref(),
            g.legal_postal_code.as_deref(),
            g.legal_city.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !addr.is_empty() {
            lines.push(Line::from(format!(
                "  Morada legal: {}",
                clean(&addr.join(", "))
            )));
        }
        lines.push(Line::from(""));
    }

    if let Some(fm) = &p.financas_municipais {
        let u = &fm.ultimo;
        lines.push(section_header("Finanças Municipais — INE"));
        lines.push(Line::from(vec![
            Span::raw(format!(
                "  {} (DICO {} · {}) | Receitas: ",
                clean(&fm.municipio_nome),
                fm.dico,
                fm.ultimo_ano
            )),
            Span::styled(
                u.receitas_total_eur
                    .map(fmt_eur)
                    .unwrap_or_else(|| "-".into()),
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(" | Despesas: "),
            Span::styled(
                u.despesas_total_eur
                    .map(fmt_eur)
                    .unwrap_or_else(|| "-".into()),
                Style::default().fg(Color::Yellow),
            ),
        ]));
        let mut r_parts = Vec::new();
        if let Some(v) = u.receitas_proprias_pct {
            r_parts.push(format!("Rec. próprias: {}", fmt_pct(v)));
        }
        if let Some(v) = u.despesas_pessoal_pct {
            r_parts.push(format!("Pessoal: {}", fmt_pct(v)));
        }
        if let Some(v) = u.racio_rec_desp_nf_pct {
            r_parts.push(format!("Rec./Desp. NF: {}", fmt_pct(v)));
        }
        if let Some(v) = u.receita_nf_por_habitante_eur {
            r_parts.push(format!("Rec./hab.: {}", fmt_eur(v)));
        }
        if !r_parts.is_empty() {
            lines.push(Line::from(format!("  {}", r_parts.join(" · "))));
        }
        lines.push(Line::from(""));
    }

    // PRR
    lines.push(section_header("PRR — Recuperar Portugal"));
    if p.prr.totais_por_papel.is_empty() && p.prr.contratualizacao.is_empty() {
        lines.push(Line::from(Span::styled(
            "  Sem registos no PRR.",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        for r in &p.prr.totais_por_papel {
            let role_color = if r.papel.contains("Intermediário") {
                Color::Magenta
            } else {
                Color::Green
            };
            lines.push(Line::from(vec![
                Span::raw("  • "),
                Span::styled(
                    format!("{}: ", clean(&r.papel)),
                    Style::default().fg(role_color).add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "{} projetos | contratado: {} | pago: {}",
                    fmt_int(r.num_projetos),
                    fmt_eur(r.valor_contratado),
                    fmt_eur(r.valor_pago)
                )),
            ]));
            if let Some(bar) = exec_bar_line("  Execução paga", r.valor_pago, r.valor_contratado)
            {
                lines.push(bar);
            }
        }
        if !p.prr.contratualizacao.is_empty() {
            lines.push(Line::from(format!(
                "  • Contratualização direta: {} contrato(s) macro",
                fmt_int(p.prr.contratualizacao.len() as u64)
            )));
        }
    }
    lines.push(Line::from(""));

    // PT2030
    lines.push(section_header("PT2030 — AD&C"));
    if p.pt2030.total_operacoes == 0 {
        lines.push(Line::from(Span::styled(
            "  Sem operações no PT2030.",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        lines.push(Line::from(format!(
            "  {} operações | contratualizado: {} | fundo aprovado: {} | pago: {}",
            fmt_int(p.pt2030.total_operacoes),
            fmt_eur(p.pt2030.entidade_valor_contratualizado_total),
            fmt_eur(p.pt2030.entidade_fundo_aprovado_total),
            fmt_eur(p.pt2030.entidade_fundo_pago_total)
        )));
        if let Some(bar) = exec_bar_line(
            "Execução paga",
            p.pt2030.entidade_fundo_pago_total,
            p.pt2030.entidade_fundo_aprovado_total,
        ) {
            lines.push(bar);
        }
    }
    lines.push(Line::from(""));

    // PT2020 + MAR2020
    lines.push(section_header("PT2020 / MAR2020 — AD&C"));
    if p.pt2020.total_operacoes == 0 {
        lines.push(Line::from(Span::styled(
            "  Sem operações no PT2020/MAR2020.",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        lines.push(Line::from(format!(
            "  {} operações | apoio aprovado (quota estimada): {} | executado: {}",
            fmt_int(p.pt2020.total_operacoes),
            fmt_eur(p.pt2020.apoio_aprovado_proporcional_estimado),
            fmt_eur(p.pt2020.apoio_executado_proporcional_estimado)
        )));
    }
    lines.push(Line::from(""));

    // Fundos UE (EU FTS)
    lines.push(section_header("Fundos UE — EU FTS (Comissão Europeia)"));
    if p.eu_fts.total_registos == 0 {
        lines.push(Line::from(Span::styled(
            "  Sem fundos europeus diretos no EU FTS.",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        lines.push(Line::from(format!(
            "  {} registos ({} projetos) | contratado ou estimado: {} | consumido: {}",
            fmt_int(p.eu_fts.total_registos),
            fmt_int(p.eu_fts.total_projetos_distintos),
            p.eu_fts.format_contracted(fmt_eur),
            p.eu_fts.format_consumed(fmt_eur),
        )));
        if p.eu_fts.comparable()
            && let Some(bar) = exec_bar_line(
                "Consumo EU FTS",
                p.eu_fts.montante_consumido_total,
                p.eu_fts.montante_contratado_total,
            )
        {
            lines.push(bar);
        }
    }
    lines.push(Line::from(""));

    // Portal BASE
    lines.push(section_header("Portal BASE — IMPIC"));
    let has_base_period = p.portal_base.como_adjudicatario.total_no_periodo > 0
        || p.portal_base.como_adjudicante.total_no_periodo > 0;
    let has_base_mods = p.portal_base.modificacoes.total_modificacoes > 0;
    let has_base_anuncios = p.portal_base.anuncios.total_anuncios > 0;
    if let Some(h) = &p.portal_base.resumo_historico {
        lines.push(Line::from(vec![
            Span::raw("  Histórico total: "),
            Span::styled(
                format!("{} contratos", fmt_int(h.num_contratos)),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw(" | "),
            Span::styled("Adjudicatário: ", Style::default().fg(Color::Green)),
            Span::raw(format!(
                "{} ({}) ",
                fmt_int(h.tot_adjudicatario),
                fmt_eur(h.tot_valor_adjudicatario)
            )),
            Span::raw("| "),
            Span::styled("Adjudicante: ", Style::default().fg(Color::Yellow)),
            Span::raw(format!(
                "{} ({})",
                fmt_int(h.tot_adjudicante),
                fmt_eur(h.tot_valor_adjudicante)
            )),
        ]));
    }
    if p.portal_base.resumo_historico.is_some() || has_base_period {
        lines.push(Line::from(format!(
            "  Detalhe {base_period}: {} como adjudicatário ({}) | {} como adjudicante ({})",
            fmt_int(p.portal_base.como_adjudicatario.total_no_periodo),
            fmt_eur(
                p.portal_base
                    .como_adjudicatario
                    .valor_total_contratos_no_periodo
            ),
            fmt_int(p.portal_base.como_adjudicante.total_no_periodo),
            fmt_eur(
                p.portal_base
                    .como_adjudicante
                    .valor_total_contratos_no_periodo
            ),
        )));
    }
    if has_base_mods {
        let m = &p.portal_base.modificacoes;
        lines.push(Line::from(format!(
            "  Modificações: {} ({} contratos) | desvio preço: {}",
            fmt_int(m.total_modificacoes),
            fmt_int(m.total_contratos_modificados),
            fmt_eur_signed(m.delta_preco_total),
        )));
    }
    if has_base_anuncios {
        let an = &p.portal_base.anuncios;
        lines.push(Line::from(format!(
            "  Anúncios (adjudicante): {} | preço base acumulado: {}",
            fmt_int(an.total_anuncios),
            an.format_prices(fmt_eur),
        )));
    }
    if p.portal_base.resumo_historico.is_none()
        && !has_base_period
        && !has_base_mods
        && !has_base_anuncios
    {
        lines.push(Line::from(Span::styled(
            "  Sem registos no Portal BASE.",
            Style::default().fg(Color::DarkGray),
        )));
    }
    lines.push(Line::from(""));

    // IGF
    lines.push(section_header("Subvenções & Doações — IGF"));
    if p.subvencoes.total_recebidas == 0 && p.subvencoes.total_concedidas == 0 {
        lines.push(Line::from(Span::styled(
            "  Sem registos na IGF.",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        if p.subvencoes.total_recebidas > 0 {
            lines.push(Line::from(format!(
                "  Recebidas: {} registos | total: {}",
                fmt_int(p.subvencoes.total_recebidas),
                fmt_eur(p.subvencoes.valor_total_recebido)
            )));
        }
        if p.subvencoes.total_concedidas > 0 {
            lines.push(Line::from(format!(
                "  Concedidas (entidade pública): {} registos | total: {}",
                fmt_int(p.subvencoes.total_concedidas),
                fmt_eur(p.subvencoes.valor_total_concedido)
            )));
        }
    }
    lines.push(Line::from(""));

    // Benefícios Fiscais AT
    lines.push(section_header(
        "Benefícios Fiscais — AT (Art.º 15.º-A do EBF)",
    ));
    if p.beneficios_fiscais.total_registos == 0 {
        lines.push(Line::from(Span::styled(
            "  Sem benefícios fiscais publicados pela AT.",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        let bf = &p.beneficios_fiscais;
        let impostos: Vec<String> = bf
            .totais_por_imposto
            .iter()
            .map(|i| format!("{}: {}", i.imposto, fmt_eur(i.valor_total)))
            .collect();
        lines.push(Line::from(format!(
            "  Total líquido: {} em {} registos ({} ano(s))",
            fmt_eur(bf.valor_total),
            fmt_int(bf.total_registos),
            bf.anos_abrangidos.len()
        )));
        if !impostos.is_empty() {
            lines.push(Line::from(format!("  Impostos: {}", impostos.join(" · "))));
        }
    }

    lines
}
