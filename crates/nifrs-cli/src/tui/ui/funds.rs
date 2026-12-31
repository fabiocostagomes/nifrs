use nifrs_core::query::EntityProfile;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::{clean, exec_bar_line, section_header};
use crate::format::{fmt_amount, fmt_eur, fmt_int, fmt_pct};

pub(super) fn build_prr_lines(p: &EntityProfile) -> Vec<Line<'_>> {
    let mut lines = vec![section_header(
        "PRR — Recuperar Portugal (Totais por Papel)",
    )];
    if p.prr.totais_por_papel.is_empty() && p.prr.contratualizacao.is_empty() {
        lines.push(Line::from(Span::styled(
            "Sem registos no PRR para esta entidade.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    for r in &p.prr.totais_por_papel {
        let color = if r.papel.contains("Intermediário") {
            Color::Magenta
        } else {
            Color::Green
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("• {} ", clean(&r.papel)),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                "({} projetos) — Contratado: {} | Pago: {}",
                fmt_int(r.num_projetos),
                fmt_eur(r.valor_contratado),
                fmt_eur(r.valor_pago)
            )),
        ]));
        if let Some(bar) = exec_bar_line("Taxa de pagamento", r.valor_pago, r.valor_contratado) {
            lines.push(bar);
        }
    }
    if p.prr.totais_por_papel.len() > 1 {
        lines.push(Line::from(Span::styled(
            "  Nota: os papéis PRR são distintos (ex.: intermediação vs. beneficiário final) e não devem ser somados.",
            Style::default().fg(Color::DarkGray),
        )));
    }
    lines.push(Line::from(""));

    if !p.prr.contratualizacao.is_empty() {
        lines.push(section_header("Contratualização PRR"));
        for c in &p.prr.contratualizacao {
            lines.push(Line::from(format!(
                "  [{}] {} | contratualizado: {} | pago: {} [{}]",
                c.cd_contrato.as_deref().unwrap_or("-"),
                clean(c.ds_contrato.as_deref().unwrap_or("-")),
                fmt_eur(c.montante_contratualizado.unwrap_or(0.0)),
                fmt_eur(c.valor_pago.unwrap_or(0.0)),
                c.estado.as_deref().unwrap_or("-"),
            )));
        }
        lines.push(Line::from(""));
    }

    lines.push(section_header(
        "Projetos PRR (Valor Entidade vs. Projeto Total)",
    ));
    for proj in &p.prr.projetos {
        let ent_v = proj.entidade_valor_contratado.unwrap_or(0.0);
        let tot_v = proj.projeto_valor_aprovado_total.unwrap_or(0.0);
        let is_consortium = tot_v > 0.0 && ent_v > 0.0 && tot_v > ent_v * 1.01;
        let papel = proj.papel_entidade.as_deref().unwrap_or("-");

        let mut head = vec![
            Span::styled(
                format!("▸ {} ", proj.cd_projeto),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(format!("[{papel}] "), Style::default().fg(Color::Cyan)),
        ];
        if is_consortium {
            head.push(Span::styled(
                "[CONSÓRCIO / PARCIAL] ",
                Style::default()
                    .fg(Color::LightMagenta)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        head.push(Span::raw(clean(proj.ds_projeto.as_deref().unwrap_or("-"))));
        lines.push(Line::from(head));

        lines.push(Line::from(vec![
            Span::raw("    Entidade: "),
            Span::styled(
                fmt_eur(ent_v),
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                " (pago: {})",
                fmt_eur(proj.entidade_valor_pago.unwrap_or(0.0))
            )),
            Span::raw("  |  Projeto total: "),
            Span::styled(
                fmt_eur(tot_v),
                Style::default().fg(if is_consortium {
                    Color::LightMagenta
                } else {
                    Color::Gray
                }),
            ),
            Span::raw(format!(
                "  |  Início: {}{}",
                proj.dt_inicio.as_deref().unwrap_or("-"),
                proj.nota_final_candidatura
                    .map(|n| format!("  |  Nota: {}", format!("{n:.2}").replace('.', ",")))
                    .unwrap_or_default()
            )),
        ]));
    }
    lines
}

pub(super) fn build_pt2030_lines(p: &EntityProfile) -> Vec<Line<'_>> {
    let mut lines = vec![section_header("PT2030 — AD&C")];
    if p.pt2030.total_operacoes == 0 {
        lines.push(Line::from(Span::styled(
            "Sem operações no PT2030.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    lines.push(Line::from(format!(
        "Operações: {} | Contratualizado: {} | Fundo aprovado: {} | Executado: {} | Pago: {}",
        fmt_int(p.pt2030.total_operacoes),
        fmt_eur(p.pt2030.entidade_valor_contratualizado_total),
        fmt_eur(p.pt2030.entidade_fundo_aprovado_total),
        fmt_eur(p.pt2030.entidade_fundo_executado_total),
        fmt_eur(p.pt2030.entidade_fundo_pago_total),
    )));
    if let Some(bar) = exec_bar_line(
        "Execução paga",
        p.pt2030.entidade_fundo_pago_total,
        p.pt2030.entidade_fundo_aprovado_total,
    ) {
        lines.push(bar);
    }
    lines.push(Line::from(""));

    for op in &p.pt2030.operacoes {
        let perc = op
            .percentagem
            .map(fmt_pct)
            .unwrap_or_else(|| "quota desconhecida".to_owned());
        let is_consortium = op.percentagem.is_some_and(|p| p < 99.9);
        let mut head = vec![
            Span::styled(
                format!("▸ {} ", op.codigo_operacao),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("[{} · {}] ", op.papel.as_deref().unwrap_or("-"), perc),
                Style::default().fg(if is_consortium {
                    Color::LightMagenta
                } else {
                    Color::Cyan
                }),
            ),
        ];
        if is_consortium {
            head.push(Span::styled(
                "[CONSÓRCIO] ",
                Style::default()
                    .fg(Color::LightMagenta)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        head.push(Span::raw(clean(op.nome.as_deref().unwrap_or("-"))));
        lines.push(Line::from(head));

        lines.push(Line::from(vec![
            Span::raw("    Fundo entidade: "),
            Span::styled(
                fmt_eur(op.entidade_fundo_aprovado.unwrap_or(0.0)),
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                " (pago: {})  |  Operação total: {}  |  {} [{}]{}{}",
                fmt_eur(op.entidade_fundo_pago.unwrap_or(0.0)),
                fmt_eur(op.operacao_fundo_aprovado_total.unwrap_or(0.0)),
                op.fundo_sigla.as_deref().unwrap_or("-"),
                op.estado.as_deref().unwrap_or("-"),
                op.cofinanciamento_pct
                    .map(|v| format!("  |  Cofin: {}", fmt_pct(v)))
                    .unwrap_or_default(),
                op.nota_candidatura
                    .map(|n| format!("  |  Nota: {}", format!("{n:.2}").replace('.', ",")))
                    .unwrap_or_default(),
            )),
        ]));
    }
    lines
}

pub(super) fn build_pt2020_lines(p: &EntityProfile) -> Vec<Line<'_>> {
    let mut lines = vec![section_header("PT2020 + MAR2020 — AD&C")];
    if p.pt2020.total_operacoes == 0 {
        lines.push(Line::from(Span::styled(
            "Sem operações no PT2020 ou MAR2020.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    lines.push(Line::from(format!(
        "Operações: {} | Apoio aprovado (quota estimada): {} | Executado: {}",
        fmt_int(p.pt2020.total_operacoes),
        fmt_amount(p.pt2020.aprovado_estimado()),
        fmt_amount(p.pt2020.executado_estimado()),
    )));
    if let Some(nota) = p.pt2020.nota_cobertura() {
        lines.push(Line::from(nota));
    } else if let Some(bar) = exec_bar_line(
        "Execução estimada",
        p.pt2020.apoio_executado_proporcional_estimado,
        p.pt2020.apoio_aprovado_proporcional_estimado,
    ) {
        lines.push(bar);
    }
    lines.push(Line::from(""));
    for op in &p.pt2020.operacoes {
        let perc = op
            .percentagem
            .map(fmt_pct)
            .unwrap_or_else(|| "quota desconhecida".to_owned());
        let is_consortium = op.percentagem.is_some_and(|p| p < 99.9);
        let mut head = vec![
            Span::styled(
                format!("▸ [{}] {} ", op.programa_fonte, op.codigo_operacao),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "({}{}) ",
                    perc,
                    if op.principal.unwrap_or(false) {
                        " · Principal"
                    } else {
                        ""
                    }
                ),
                Style::default().fg(if is_consortium {
                    Color::LightMagenta
                } else {
                    Color::Cyan
                }),
            ),
        ];
        if is_consortium {
            head.push(Span::styled(
                "[CONSÓRCIO] ",
                Style::default()
                    .fg(Color::LightMagenta)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        head.push(Span::raw(clean(op.designacao.as_deref().unwrap_or("-"))));
        lines.push(Line::from(head));

        let geo = op
            .concelho
            .as_deref()
            .or(op.distrito.as_deref())
            .or(op.nuts2.as_deref())
            .map(|g| format!(" | {}", clean(g)))
            .unwrap_or_default();
        lines.push(Line::from(format!(
            "    Parte estimada: {} | Apoio operação: {} (executado: {}) | {} | {} [{}]{}",
            fmt_amount(op.aprovado_estimado()),
            fmt_amount(op.operacao_apoio_aprovado),
            fmt_amount(op.operacao_apoio_executado),
            op.fundo_sigla.as_deref().unwrap_or("-"),
            clean(op.programa_operacional.as_deref().unwrap_or("-")),
            op.estado.as_deref().unwrap_or("-"),
            geo,
        )));
    }
    lines
}

pub(super) fn build_eu_fts_lines(p: &EntityProfile) -> Vec<Line<'_>> {
    let mut lines = vec![section_header(
        "Fundos UE — EU Financial Transparency System (Comissão Europeia)",
    )];
    let fts = &p.eu_fts;
    if fts.total_registos == 0 {
        lines.push(Line::from(Span::styled(
            "Sem fundos europeus de gestão direta registados no EU FTS para esta entidade.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    lines.push(Line::from(format!(
        "Registos: {} ({} projetos) | Contratado ou estimado: {} | Consumido: {}",
        fmt_int(fts.total_registos),
        fmt_int(fts.total_projetos_distintos),
        fts.format_contracted(fmt_eur),
        fts.format_consumed(fmt_eur),
    )));
    if fts.comparable()
        && let Some(bar) = exec_bar_line(
            "Taxa de consumo",
            fts.montante_consumido_total,
            fts.montante_contratado_total,
        )
    {
        lines.push(bar);
    }
    lines.push(Line::from(""));

    if !fts.totais_por_programa.is_empty() {
        lines.push(section_header("Por programa europeu"));
        for pr in &fts.totais_por_programa {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  • {} ", clean(&pr.programa)),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "({} reg.) — contratado: {} | consumido: {}",
                    fmt_int(pr.num_registos),
                    nifrs_core::query::covered_amount(
                        pr.montante_contratado,
                        pr.num_registos,
                        pr.sem_contratado_ou_estimado,
                        fmt_eur
                    ),
                    nifrs_core::query::covered_amount(
                        pr.montante_consumido,
                        pr.num_registos,
                        pr.sem_consumido,
                        fmt_eur
                    )
                )),
            ]));
        }
        lines.push(Line::from(""));
    }

    lines.push(section_header("Projetos e contratos UE detalhados"));
    for g in &fts.registos {
        let mut head = vec![
            Span::styled(
                format!("▸ [{}] ", g.ano),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("{} ", clean(g.programa.as_deref().unwrap_or("-"))),
                Style::default().fg(Color::Cyan),
            ),
        ];
        if g.coordenador == Some(true) {
            head.push(Span::styled(
                "[COORD] ",
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        if g.nfpo == Some(true) {
            head.push(Span::styled("[NFPO] ", Style::default().fg(Color::Magenta)));
        }
        if g.ngo == Some(true) {
            head.push(Span::styled("[NGO] ", Style::default().fg(Color::Magenta)));
        }
        let title = g
            .acronimo
            .as_deref()
            .or(g.assunto.as_deref())
            .unwrap_or("-");
        head.push(Span::raw(clean(title)));
        lines.push(Line::from(head));

        let val = g.format_contracted(fmt_eur);
        let period = match (g.data_inicio.as_deref(), g.data_fim.as_deref()) {
            (Some(s), Some(e)) => format!(" | {s} → {e}"),
            (Some(s), None) => format!(" | início {s}"),
            _ => String::new(),
        };
        lines.push(Line::from(vec![
            Span::raw("    Contratado: "),
            Span::styled(
                val,
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                " | Consumido: {} | {}{}",
                g.format_consumed(fmt_eur),
                clean(
                    g.departamento
                        .as_deref()
                        .or(g.tipo_contrato.as_deref())
                        .unwrap_or("-")
                ),
                period
            )),
        ]));
        if let Some(assunto) = &g.assunto
            && g.acronimo.as_deref() != Some(assunto.as_str())
        {
            lines.push(Line::from(Span::styled(
                format!("    {}", clean(assunto)),
                Style::default().fg(Color::Gray),
            )));
        }
    }
    lines
}
