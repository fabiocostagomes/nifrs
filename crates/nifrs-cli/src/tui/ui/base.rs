use std::borrow::Cow;

use nifrs_core::query::EntityProfile;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::{clean, section_header};
use crate::format::{fmt_eur, fmt_eur_signed, fmt_int, fmt_opt_eur, fmt_pct_signed};
use crate::tui::app::BaseRoleFilter;

pub(super) fn build_base_lines<'a>(
    p: &'a EntityProfile,
    role: BaseRoleFilter,
    base_period: &str,
) -> Vec<Line<'a>> {
    let mut lines = vec![section_header(
        "Portal BASE — IMPIC (Prima 'a' para alternar Adjudicatário / Adjudicante)",
    )];

    if let Some(h) = &p.portal_base.resumo_historico {
        lines.push(Line::from(vec![
            Span::raw("Histórico acumulado (todos os anos): "),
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
        lines.push(Line::from(""));
    }

    let (role_label, role_color, bucket) = match role {
        BaseRoleFilter::Adjudicatario => (
            "ADJUDICATÁRIO (Fornecedor)",
            Color::Green,
            &p.portal_base.como_adjudicatario,
        ),
        BaseRoleFilter::Adjudicante => (
            "ADJUDICANTE (Entidade Compradora)",
            Color::Yellow,
            &p.portal_base.como_adjudicante,
        ),
    };

    lines.push(Line::from(vec![
        Span::styled(
            format!("Vista ativa: {role_label} "),
            Style::default().fg(role_color).add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            "— {} contratos no período {base_period} (soma: {})",
            fmt_int(bucket.total_no_periodo),
            fmt_eur(bucket.valor_total_contratos_no_periodo)
        )),
    ]));
    lines.push(Line::from(""));

    if bucket.contratos.is_empty() {
        lines.push(Line::from(Span::styled(
            format!(
                "Sem contratos detalhados ({base_period}) neste papel. Prima 'a' para alternar o papel."
            ),
            Style::default().fg(Color::DarkGray),
        )));
    }

    for c in &bucket.contratos {
        let mut head = vec![
            Span::styled(
                format!("▸ #{} ", c.id_contrato),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                "({}) ",
                c.data_celebracao.as_deref().unwrap_or("-")
            )),
            Span::styled(
                fmt_opt_eur(c.preco_contratual),
                Style::default().fg(role_color).add_modifier(Modifier::BOLD),
            ),
            Span::raw(" "),
        ];
        if c.prr_linked {
            head.push(Span::styled(
                "[PRR] ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if c.num_adjudicatarios > 1 {
            head.push(Span::styled(
                format!("[CONSÓRCIO: {} adj.] ", c.num_adjudicatarios),
                Style::default()
                    .fg(Color::LightMagenta)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if let Some(pct) = c.delta_preco_pct {
            head.push(Span::styled(
                format!("[MOD {}] ", fmt_pct_signed(pct)),
                Style::default()
                    .fg(if pct > 0.0 {
                        Color::LightRed
                    } else {
                        Color::Green
                    })
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if let Some(days) = c.delta_prazo_dias {
            head.push(Span::styled(
                format!("[{days:+}d prazo] "),
                Style::default().fg(Color::Yellow),
            ));
        }
        head.push(Span::raw(clean(c.objeto.as_deref().unwrap_or("-"))));
        lines.push(Line::from(head));

        let mut meta_parts: Vec<Cow<'_, str>> = vec![
            clean(c.tipo_procedimento.as_deref().unwrap_or("-")),
            Cow::Owned(format!("CPV: {}", clean(c.cpv.as_deref().unwrap_or("-")))),
        ];
        if let Some(pb) = c.preco_base {
            let var = c
                .variacao_vs_base_pct
                .map(|v| format!(" ({})", fmt_pct_signed(v)))
                .unwrap_or_default();
            meta_parts.push(Cow::Owned(format!("Base: {}{var}", fmt_eur(pb))));
        }
        if let Some(n) = c.num_concorrentes {
            meta_parts.push(Cow::Owned(format!("{n} conc.")));
        }
        if let Some(n) = c.num_convidados {
            meta_parts.push(Cow::Owned(format!("{n} conv.")));
        }
        if c.ecologico == Some(true) {
            meta_parts.push(Cow::Borrowed("Ecológico"));
        }
        if let Some(est) = c.estado.as_deref().filter(|s| !s.is_empty()) {
            meta_parts.push(Cow::Owned(format!("Estado: {}", clean(est))));
        }
        lines.push(Line::from(Span::styled(
            format!("    {}", meta_parts.join(" · ")),
            Style::default().fg(Color::DarkGray),
        )));
    }

    if p.portal_base.modificacoes.total_modificacoes > 0 {
        let m = &p.portal_base.modificacoes;
        lines.push(Line::from(""));
        lines.push(section_header("Modificações Contratuais — Portal BASE"));
        lines.push(Line::from(format!(
            "Modificações: {} ({} contratos) | Desvio preço líquido: {} | Desvio prazo: {:+} dias",
            fmt_int(m.total_modificacoes),
            fmt_int(m.total_contratos_modificados),
            fmt_eur_signed(m.delta_preco_total),
            m.delta_prazo_dias_total,
        )));
        for item in &m.registos {
            let mut mhead = vec![
                Span::styled(
                    format!("▸ #{} ", item.id_contrato),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "({} · {}) ",
                    item.data_modificacao.as_deref().unwrap_or("-"),
                    item.papel
                )),
            ];
            if let Some(dp) = item.delta_preco {
                let pct = item
                    .delta_preco_pct
                    .map(|v| format!(" ({})", fmt_pct_signed(v)))
                    .unwrap_or_default();
                mhead.push(Span::styled(
                    format!("{}{} ", fmt_eur_signed(dp), pct),
                    Style::default()
                        .fg(if dp > 0.0 {
                            Color::LightRed
                        } else {
                            Color::Green
                        })
                        .add_modifier(Modifier::BOLD),
                ));
            }
            if let Some(dd) = item.delta_prazo_dias {
                mhead.push(Span::styled(
                    format!("[{dd:+}d prazo] "),
                    Style::default().fg(Color::Cyan),
                ));
            }
            lines.push(Line::from(mhead));
            if let Some(fund) = item.fundamento.as_deref().or(item.objeto.as_deref()) {
                lines.push(Line::from(Span::styled(
                    format!("    {}", clean(fund)),
                    Style::default().fg(Color::Gray),
                )));
            }
            if let Some(sub) = item.subcontratados.as_deref() {
                lines.push(Line::from(Span::styled(
                    format!("    Subcontratados: {}", clean(sub)),
                    Style::default().fg(Color::DarkGray),
                )));
            }
        }
    }

    if p.portal_base.anuncios.total_anuncios > 0 {
        let an = &p.portal_base.anuncios;
        lines.push(Line::from(""));
        lines.push(section_header("Anúncios Publicados — Portal BASE"));
        lines.push(Line::from(format!(
            "Anúncios (adjudicante): {} | Preço base acumulado: {}",
            fmt_int(an.total_anuncios),
            fmt_eur(an.preco_base_total),
        )));
        for item in &an.registos {
            let mut ahead = vec![
                Span::styled(
                    format!(
                        "▸ {} ",
                        item.n_anuncio.as_deref().unwrap_or(&item.id_anuncio)
                    ),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "({}) ",
                    item.data_publicacao.as_deref().unwrap_or("-")
                )),
            ];
            if let Some(pb) = item.preco_base {
                ahead.push(Span::styled(
                    format!("{} ", fmt_eur(pb)),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            if let Some(lim) = item.data_limite_propostas.as_deref() {
                ahead.push(Span::styled(
                    format!("[lim. {lim}] "),
                    Style::default().fg(Color::Gray),
                ));
            }
            ahead.push(Span::raw(clean(
                item.descricao
                    .as_deref()
                    .or(item.modelo_anuncio.as_deref())
                    .unwrap_or("-"),
            )));
            lines.push(Line::from(ahead));
        }
    }

    lines
}
