use nifrs_core::query::EntityProfile;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::{clean, section_header};
use crate::format::{fmt_bar, fmt_eur, fmt_int};

pub(super) fn build_igf_lines(p: &EntityProfile) -> Vec<Line<'static>> {
    let mut lines = vec![section_header("Subvenções & Doações — IGF")];
    if p.subvencoes.total_recebidas == 0 && p.subvencoes.total_concedidas == 0 {
        lines.push(Line::from(Span::styled(
            "Sem subvenções ou doações registadas na IGF.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    lines.push(Line::from(format!(
        "Recebidas: {} ({})  |  Concedidas: {} ({})",
        fmt_int(p.subvencoes.total_recebidas),
        fmt_eur(p.subvencoes.valor_total_recebido),
        fmt_int(p.subvencoes.total_concedidas),
        fmt_eur(p.subvencoes.valor_total_concedido),
    )));
    lines.push(Line::from(""));

    for s in &p.subvencoes.recebidas {
        lines.push(Line::from(vec![
            Span::styled(
                format!("▸ [{} · {}] ", s.ano, s.tipo),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                fmt_eur(s.valor.unwrap_or(0.0)),
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                " — de {} ({})",
                clean(s.contraparte_nome.as_deref().unwrap_or("-")),
                s.data_decisao.as_deref().unwrap_or("-")
            )),
        ]));
        if let Some(fin) = &s.finalidade {
            lines.push(Line::from(Span::styled(
                format!("    {}", clean(fin)),
                Style::default().fg(Color::Gray),
            )));
        }
    }
    lines
}

pub(super) fn build_bf_lines(p: &EntityProfile) -> Vec<Line<'static>> {
    let bf = &p.beneficios_fiscais;
    let mut lines = vec![section_header(
        "Benefícios Fiscais — Autoridade Tributária (Art.º 15.º-A do EBF)",
    )];
    if bf.total_registos == 0 {
        lines.push(Line::from(Span::styled(
            "Sem benefícios fiscais publicados pela AT para esta entidade.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    lines.push(Line::from(vec![
        Span::raw("Total líquido acumulado: "),
        Span::styled(
            fmt_eur(bf.valor_total),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            "  ({} registos em {} ano(s))",
            fmt_int(bf.total_registos),
            bf.anos_abrangidos.len()
        )),
    ]));
    lines.push(Line::from(""));

    if !bf.totais_por_imposto.is_empty() {
        lines.push(section_header("Totais por Imposto"));
        let max_imp = bf
            .totais_por_imposto
            .iter()
            .map(|i| i.valor_total.abs())
            .fold(0.0_f64, f64::max);
        for i in &bf.totais_por_imposto {
            let pct = if max_imp > 0.005 {
                (i.valor_total.abs() / max_imp) * 100.0
            } else {
                0.0
            };
            let bar_col = if i.valor_total < 0.0 {
                Color::LightRed
            } else {
                Color::Cyan
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  • {:<5} ", i.imposto),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(fmt_bar(pct, 12), Style::default().fg(bar_col)),
                Span::raw(format!(
                    "  {}  ({} reg.)",
                    fmt_eur(i.valor_total),
                    fmt_int(i.num_registos)
                )),
            ]));
        }
        lines.push(Line::from(""));
    }

    if !bf.totais_por_ano.is_empty() {
        lines.push(section_header("Evolução Anual"));
        for a in &bf.totais_por_ano {
            let mut spans = vec![
                Span::styled(
                    format!("  • {}  ", a.ano),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "{}  ({} registos)",
                    fmt_eur(a.valor_total),
                    fmt_int(a.num_registos)
                )),
            ];
            if a.retgs == Some(true) {
                spans.push(Span::styled(
                    "  [RETGS]",
                    Style::default()
                        .fg(Color::LightMagenta)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            lines.push(Line::from(spans));
        }
        lines.push(Line::from(""));
    }

    lines.push(section_header("Detalhe dos Benefícios Fiscais"));
    for b in &bf.registos {
        let imp = match &b.sub_imposto {
            Some(sub) => format!("{}/{}", b.imposto, sub),
            None => b.imposto.clone(),
        };
        let val_color = if b.valor < 0.0 {
            Color::LightRed
        } else {
            Color::Green
        };
        let mut head = vec![
            Span::styled(
                format!("▸ [{} · {}] ", b.ano, imp),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                fmt_eur(b.valor),
                Style::default().fg(val_color).add_modifier(Modifier::BOLD),
            ),
        ];
        if let Some(cat) = &b.categoria {
            head.push(Span::styled(
                format!("  [{}]", clean(cat)),
                Style::default().fg(Color::Cyan),
            ));
        }
        if b.retgs == Some(true) {
            head.push(Span::styled(
                " [RETGS]",
                Style::default().fg(Color::LightMagenta),
            ));
        }
        lines.push(Line::from(head));
        lines.push(Line::from(Span::styled(
            format!("    {}", clean(&b.beneficio)),
            Style::default().fg(Color::Gray),
        )));
    }

    lines
}
