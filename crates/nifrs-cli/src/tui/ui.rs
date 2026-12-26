use nifrs_core::query::EntityProfile;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph, Tabs, Wrap};

use crate::format::{fmt_eur, fmt_mb};
use crate::tui::app::{App, BaseRoleFilter, DetailTab, Focus};

pub fn render(frame: &mut Frame<'_>, app: &App) {
    let root = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Search bar + metadata
            Constraint::Min(10),   // Main split (results + detail)
            Constraint::Length(2), // Toast / Keybindings footer
        ])
        .split(frame.area());

    render_search_bar(frame, app, root[0]);

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(33), Constraint::Percentage(67)])
        .split(root[1]);

    render_results_list(frame, app, body[0]);
    render_detail_pane(frame, app, body[1]);
    render_footer(frame, app, root[2]);
}

fn render_search_bar(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let focused = app.focus == Focus::Search;
    let border_style = if focused {
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let title = format!(
        " nifrs v{} — Pesquisar por NIF ou Nome ({} entidades) ",
        nifrs_core::VERSION,
        app.status.total_entities
    );

    let prompt_text = if app.query.is_empty() && !focused {
        Line::from(Span::styled(
            "Prima '/' para pesquisar (ex.: 504615947 ou agua fastio)...",
            Style::default().fg(Color::DarkGray),
        ))
    } else {
        let cursor = if focused { "▌" } else { "" };
        Line::from(vec![
            Span::styled(
                "❯ ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(&app.query),
            Span::styled(cursor, Style::default().fg(Color::Cyan)),
        ])
    };

    let widget = Paragraph::new(prompt_text).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(border_style)
            .title(title),
    );
    frame.render_widget(widget, area);
}

fn render_results_list(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let focused = app.focus == Focus::Results;
    let border_style = if focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    let title = format!(" Resultados ({}) ", app.hits.len());
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(border_style)
        .title(title);

    if app.hits.is_empty() {
        let msg = if app.query.trim().is_empty() {
            "Introduza um NIF de 9 dígitos ou nome de empresa/entidade pública.\n\nAtalhos:\n  /       Pesquisar\n  1..9,0  Separadores\n  5       Fundos UE (FTS)\n  9       Análise & parceiros\n  0       Ver fontes locais"
        } else {
            "Nenhuma entidade coletiva ou pública encontrada."
        };
        let p = Paragraph::new(msg)
            .style(Style::default().fg(Color::DarkGray))
            .wrap(Wrap { trim: true })
            .block(block);
        frame.render_widget(p, area);
        return;
    }

    let items: Vec<ListItem<'_>> = app
        .hits
        .iter()
        .map(|h| {
            let mut spans = vec![
                Span::styled(
                    format!("{} ", h.nif),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(&h.nome_principal),
            ];
            if h.is_startup {
                spans.push(Span::styled(
                    " [Startup]",
                    Style::default()
                        .fg(Color::Green)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            if h.is_consignacao_irs {
                spans.push(Span::styled(
                    " [IRS/IVA]",
                    Style::default()
                        .fg(Color::Magenta)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            if let Some(sede) = &h.sede {
                spans.push(Span::styled(
                    format!(" · {sede}"),
                    Style::default().fg(Color::DarkGray),
                ));
            }
            ListItem::new(Line::from(spans))
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(
            Style::default()
                .bg(Color::DarkGray)
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");

    let mut state = ListState::default().with_selected(Some(app.selected));
    frame.render_stateful_widget(list, area, &mut state);
}

fn render_detail_pane(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Tab bar
            Constraint::Min(6),    // Tab content
        ])
        .split(area);

    let tab_titles: Vec<Line<'_>> = DetailTab::ALL
        .iter()
        .map(|t| Line::from(t.title()))
        .collect();

    let tabs = Tabs::new(tab_titles)
        .select(app.tab.index())
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::DarkGray))
                .title(" Fontes "),
        )
        .highlight_style(
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
        );
    frame.render_widget(tabs, chunks[0]);

    let detail_focused = app.focus == Focus::Detail;
    let border_style = if detail_focused {
        Style::default().fg(Color::Cyan)
    } else {
        Style::default().fg(Color::DarkGray)
    };

    if app.tab == DetailTab::Fontes {
        let lines = build_sources_lines(app);
        let p = Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .scroll((app.detail_scroll, 0))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(border_style)
                    .title(" Proveniência e Licenças (dados.gov.pt) "),
            );
        frame.render_widget(p, chunks[1]);
        return;
    }

    let Some(profile) = &app.profile else {
        let p = Paragraph::new(
            "Selecione uma entidade à esquerda para consultar PRR, PT2030, PT2020/MAR2020, Portal BASE, Subvenções IGF, Benefícios Fiscais AT e Startup Portugal.",
        )
        .style(Style::default().fg(Color::DarkGray))
        .wrap(Wrap { trim: true })
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border_style)
                .title(" Detalhe "),
        );
        frame.render_widget(p, chunks[1]);
        return;
    };

    let lines = match app.tab {
        DetailTab::Resumo => build_resumo_lines(profile),
        DetailTab::Prr => build_prr_lines(profile),
        DetailTab::Pt2030 => build_pt2030_lines(profile),
        DetailTab::Pt2020 => build_pt2020_lines(profile),
        DetailTab::FundosUe => build_eu_fts_lines(profile),
        DetailTab::Base => build_base_lines(profile, app.base_role),
        DetailTab::Igf => build_igf_lines(profile),
        DetailTab::BeneficiosFiscais => build_bf_lines(profile),
        DetailTab::Analise => build_analise_lines(profile),
        DetailTab::Fontes => unreachable!(),
    };

    let panel_title = format!(
        " {} [{}] {} ",
        profile.nome_principal,
        profile.nif,
        if detail_focused { "(scroll ativo)" } else { "" }
    );

    let p = Paragraph::new(lines)
        .wrap(Wrap { trim: false })
        .scroll((app.detail_scroll, 0))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(border_style)
                .title(panel_title),
        );
    frame.render_widget(p, chunks[1]);
}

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
        badges.push(Span::raw(format!("· CAE {cae} ")));
    }
    if let Some(sede) = &p.sede {
        badges.push(Span::raw(format!("· Sede: {sede} ")));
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
            format!("· ★ {} ", st.estatuto),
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
        lines.push(Line::from(vec![
            Span::styled("Outros nomes: ", Style::default().fg(Color::DarkGray)),
            Span::styled(
                p.nomes_alternativos.join(" ; "),
                Style::default().fg(Color::Gray),
            ),
        ]));
    }
    lines.push(Line::from(""));
    lines
}

fn section_header(title: &'static str) -> Line<'static> {
    Line::from(Span::styled(
        title,
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    ))
}

fn build_resumo_lines(p: &EntityProfile) -> Vec<Line<'static>> {
    let mut lines = entity_header_lines(p);

    if let Some(st) = &p.startup {
        lines.push(section_header("★ Estatuto Startup Portugal"));
        lines.push(Line::from(format!(
            "  {} — {} (certificado: {})",
            st.estatuto,
            st.firma,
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
                .map(|l| format!(" | {l}"))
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
        lines.push(Line::from(format!("  {}", parts.join(" | "))));
        let addr: Vec<&str> = [
            g.legal_address.as_deref(),
            g.legal_postal_code.as_deref(),
            g.legal_city.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !addr.is_empty() {
            lines.push(Line::from(format!("  Morada legal: {}", addr.join(", "))));
        }
        lines.push(Line::from(""));
    }

    if let Some(fm) = &p.financas_municipais {
        let u = &fm.ultimo;
        lines.push(section_header("Finanças Municipais — INE"));
        lines.push(Line::from(format!(
            "  {} (DICO {} · {}) | Receitas: {} | Despesas: {}",
            fm.municipio_nome,
            fm.dico,
            fm.ultimo_ano,
            u.receitas_total_eur
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into()),
            u.despesas_total_eur
                .map(fmt_eur)
                .unwrap_or_else(|| "-".into()),
        )));
        let mut r_parts = Vec::new();
        if let Some(v) = u.receitas_proprias_pct {
            r_parts.push(format!("Rec. próprias: {v:.1}%"));
        }
        if let Some(v) = u.despesas_pessoal_pct {
            r_parts.push(format!("Pessoal: {v:.1}%"));
        }
        if let Some(v) = u.racio_rec_desp_nf_pct {
            r_parts.push(format!("Rec./Desp. NF: {v:.1}%"));
        }
        if let Some(v) = u.receita_nf_por_habitante_eur {
            r_parts.push(format!("Rec./hab.: {}", fmt_eur(v)));
        }
        if !r_parts.is_empty() {
            lines.push(Line::from(format!("  {}", r_parts.join(" | "))));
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
                    format!("{}: ", r.papel),
                    Style::default().fg(role_color).add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "{} projetos | contratado entidade: {} | pago: {}",
                    r.num_projetos,
                    fmt_eur(r.valor_contratado),
                    fmt_eur(r.valor_pago)
                )),
            ]));
        }
        if !p.prr.contratualizacao.is_empty() {
            lines.push(Line::from(format!(
                "  • Contratualização direta: {} contrato(s) macro",
                p.prr.contratualizacao.len()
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
            "  {} operações | contratualizado entidade: {} | fundo aprovado: {} | pago: {}",
            p.pt2030.total_operacoes,
            fmt_eur(p.pt2030.entidade_valor_contratualizado_total),
            fmt_eur(p.pt2030.entidade_fundo_aprovado_total),
            fmt_eur(p.pt2030.entidade_fundo_pago_total)
        )));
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
            p.pt2020.total_operacoes,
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
            "  {} registos ({} projetos) | contratado: {} | consumido: {}",
            p.eu_fts.total_registos,
            p.eu_fts.total_projetos_distintos,
            fmt_eur(p.eu_fts.montante_contratado_total),
            fmt_eur(p.eu_fts.montante_consumido_total),
        )));
    }
    lines.push(Line::from(""));

    // Portal BASE
    lines.push(section_header("Portal BASE — IMPIC"));
    if let Some(h) = &p.portal_base.resumo_historico {
        lines.push(Line::from(vec![
            Span::raw("  Histórico total: "),
            Span::styled(
                format!("{} contratos", h.num_contratos),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw(" | "),
            Span::styled("Adjudicatário: ", Style::default().fg(Color::Green)),
            Span::raw(format!(
                "{} ({}) ",
                h.tot_adjudicatario,
                fmt_eur(h.tot_valor_adjudicatario)
            )),
            Span::raw("| "),
            Span::styled("Adjudicante: ", Style::default().fg(Color::Yellow)),
            Span::raw(format!(
                "{} ({})",
                h.tot_adjudicante,
                fmt_eur(h.tot_valor_adjudicante)
            )),
        ]));
        lines.push(Line::from(format!(
            "  Detalhe 2024–2026: {} como adjudicatário ({}) | {} como adjudicante ({})",
            p.portal_base.como_adjudicatario.total_no_periodo,
            fmt_eur(
                p.portal_base
                    .como_adjudicatario
                    .valor_total_contratos_no_periodo
            ),
            p.portal_base.como_adjudicante.total_no_periodo,
            fmt_eur(
                p.portal_base
                    .como_adjudicante
                    .valor_total_contratos_no_periodo
            ),
        )));
    } else if p.portal_base.como_adjudicatario.total_no_periodo == 0
        && p.portal_base.como_adjudicante.total_no_periodo == 0
    {
        lines.push(Line::from(Span::styled(
            "  Sem contratos no Portal BASE.",
            Style::default().fg(Color::DarkGray),
        )));
    }
    lines.push(Line::from(""));

    // IGF
    lines.push(section_header("Subvenções & Doações — IGF (2020–2025)"));
    if p.subvencoes.total_recebidas == 0 && p.subvencoes.total_concedidas == 0 {
        lines.push(Line::from(Span::styled(
            "  Sem registos na IGF.",
            Style::default().fg(Color::DarkGray),
        )));
    } else {
        if p.subvencoes.total_recebidas > 0 {
            lines.push(Line::from(format!(
                "  Recebidas: {} registos | total: {}",
                p.subvencoes.total_recebidas,
                fmt_eur(p.subvencoes.valor_total_recebido)
            )));
        }
        if p.subvencoes.total_concedidas > 0 {
            lines.push(Line::from(format!(
                "  Concedidas (entidade pública): {} registos | total: {}",
                p.subvencoes.total_concedidas,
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
            bf.total_registos,
            bf.anos_abrangidos.len()
        )));
        if !impostos.is_empty() {
            lines.push(Line::from(format!("  Impostos: {}", impostos.join(" | "))));
        }
    }

    lines
}

fn build_prr_lines(p: &EntityProfile) -> Vec<Line<'static>> {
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
                format!("• {} ", r.papel),
                Style::default().fg(color).add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                "({} projetos) — Entidade contratado: {} | pago: {}",
                r.num_projetos,
                fmt_eur(r.valor_contratado),
                fmt_eur(r.valor_pago)
            )),
        ]));
    }
    lines.push(Line::from(""));

    if !p.prr.contratualizacao.is_empty() {
        lines.push(section_header("Contratualização PRR"));
        for c in &p.prr.contratualizacao {
            lines.push(Line::from(format!(
                "  [{}] {} | contratualizado: {} | pago: {} [{}]",
                c.cd_contrato.as_deref().unwrap_or("-"),
                c.ds_contrato.as_deref().unwrap_or("-"),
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
        head.push(Span::raw(
            proj.ds_projeto.as_deref().unwrap_or("-").to_string(),
        ));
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
                    .map(|n| format!("  |  Nota: {n:.2}"))
                    .unwrap_or_default()
            )),
        ]));
    }
    lines
}

fn build_pt2030_lines(p: &EntityProfile) -> Vec<Line<'static>> {
    let mut lines = vec![section_header("PT2030 — AD&C")];
    if p.pt2030.total_operacoes == 0 {
        lines.push(Line::from(Span::styled(
            "Sem operações no PT2030.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    lines.push(Line::from(format!(
        "Operações: {} | Contratualizado entidade: {} | Fundo aprovado: {} | Executado: {} | Pago: {}",
        p.pt2030.total_operacoes,
        fmt_eur(p.pt2030.entidade_valor_contratualizado_total),
        fmt_eur(p.pt2030.entidade_fundo_aprovado_total),
        fmt_eur(p.pt2030.entidade_fundo_executado_total),
        fmt_eur(p.pt2030.entidade_fundo_pago_total),
    )));
    lines.push(Line::from(""));

    for op in &p.pt2030.operacoes {
        let perc = op.percentagem.unwrap_or(100.0);
        let is_consortium = perc < 99.9;
        let mut head = vec![
            Span::styled(
                format!("▸ {} ", op.codigo_operacao),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("[{} · {:.1}%] ", op.papel.as_deref().unwrap_or("-"), perc),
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
        head.push(Span::raw(op.nome.as_deref().unwrap_or("-").to_string()));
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
                " (pago: {})  |  Fundo total operação: {}  |  {} [{}]{}{}",
                fmt_eur(op.entidade_fundo_pago.unwrap_or(0.0)),
                fmt_eur(op.operacao_fundo_aprovado_total.unwrap_or(0.0)),
                op.fundo_sigla.as_deref().unwrap_or("-"),
                op.estado.as_deref().unwrap_or("-"),
                op.cofinanciamento_pct
                    .map(|v| format!("  |  Cofin: {v:.0}%"))
                    .unwrap_or_default(),
                op.nota_candidatura
                    .map(|n| format!("  |  Nota: {n:.2}"))
                    .unwrap_or_default(),
            )),
        ]));
    }
    lines
}

fn build_pt2020_lines(p: &EntityProfile) -> Vec<Line<'static>> {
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
        p.pt2020.total_operacoes,
        fmt_eur(p.pt2020.apoio_aprovado_proporcional_estimado),
        fmt_eur(p.pt2020.apoio_executado_proporcional_estimado),
    )));
    lines.push(Line::from(""));

    for op in &p.pt2020.operacoes {
        let perc = op.percentagem.unwrap_or(100.0);
        let is_consortium = perc < 99.9;
        let mut head = vec![
            Span::styled(
                format!("▸ [{}] {} ", op.programa_fonte, op.codigo_operacao),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(
                    "({:.1}%{}) ",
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
        head.push(Span::raw(
            op.designacao.as_deref().unwrap_or("-").to_string(),
        ));
        lines.push(Line::from(head));

        let geo = op
            .concelho
            .as_deref()
            .or(op.distrito.as_deref())
            .or(op.nuts2.as_deref())
            .map(|g| format!(" | {g}"))
            .unwrap_or_default();
        lines.push(Line::from(format!(
            "    Apoio operação: {} (executado: {}) | {} | {} [{}]{}",
            fmt_eur(op.operacao_apoio_aprovado.unwrap_or(0.0)),
            fmt_eur(op.operacao_apoio_executado.unwrap_or(0.0)),
            op.fundo_sigla.as_deref().unwrap_or("-"),
            op.programa_operacional.as_deref().unwrap_or("-"),
            op.estado.as_deref().unwrap_or("-"),
            geo,
        )));
    }
    lines
}

fn build_eu_fts_lines(p: &EntityProfile) -> Vec<Line<'static>> {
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
        "Registos: {} ({} projetos) | Contratado: {} | Consumido: {}",
        fts.total_registos,
        fts.total_projetos_distintos,
        fmt_eur(fts.montante_contratado_total),
        fmt_eur(fts.montante_consumido_total),
    )));
    lines.push(Line::from(""));

    if !fts.totais_por_programa.is_empty() {
        lines.push(section_header("Por programa europeu"));
        for pr in &fts.totais_por_programa {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  • {} ", pr.programa),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "({} reg.) — contratado: {} | consumido: {}",
                    pr.num_registos,
                    fmt_eur(pr.montante_contratado),
                    fmt_eur(pr.montante_consumido)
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
                format!("{} ", g.programa.as_deref().unwrap_or("-")),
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
        head.push(Span::raw(title.to_string()));
        lines.push(Line::from(head));

        let val = g.montante_contratado.or(g.montante_estimado).unwrap_or(0.0);
        let period = match (g.data_inicio.as_deref(), g.data_fim.as_deref()) {
            (Some(s), Some(e)) => format!(" | {s} → {e}"),
            (Some(s), None) => format!(" | início {s}"),
            _ => String::new(),
        };
        lines.push(Line::from(vec![
            Span::raw("    Contratado: "),
            Span::styled(
                fmt_eur(val),
                Style::default()
                    .fg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                " | Consumido: {} | {}{}",
                fmt_eur(g.montante_consumido.unwrap_or(0.0)),
                g.departamento
                    .as_deref()
                    .or(g.tipo_contrato.as_deref())
                    .unwrap_or("-"),
                period
            )),
        ]));
        if let Some(assunto) = &g.assunto
            && g.acronimo.as_deref() != Some(assunto.as_str())
        {
            lines.push(Line::from(Span::styled(
                format!("    {assunto}"),
                Style::default().fg(Color::Gray),
            )));
        }
    }
    lines
}

fn build_base_lines(p: &EntityProfile, role: BaseRoleFilter) -> Vec<Line<'static>> {
    let mut lines = vec![section_header(
        "Portal BASE — IMPIC (Prima 'a' para alternar Adjudicatário / Adjudicante)",
    )];

    if let Some(h) = &p.portal_base.resumo_historico {
        lines.push(Line::from(vec![
            Span::raw("Histórico acumulado (todos os anos): "),
            Span::styled(
                format!("{} contratos", h.num_contratos),
                Style::default().add_modifier(Modifier::BOLD),
            ),
            Span::raw(" | "),
            Span::styled("Adjudicatário: ", Style::default().fg(Color::Green)),
            Span::raw(format!(
                "{} ({}) ",
                h.tot_adjudicatario,
                fmt_eur(h.tot_valor_adjudicatario)
            )),
            Span::raw("| "),
            Span::styled("Adjudicante: ", Style::default().fg(Color::Yellow)),
            Span::raw(format!(
                "{} ({})",
                h.tot_adjudicante,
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
            "— {} contratos no período 2024–2026 (soma: {})",
            bucket.total_no_periodo,
            fmt_eur(bucket.valor_total_contratos_no_periodo)
        )),
    ]));
    lines.push(Line::from(""));

    if bucket.contratos.is_empty() {
        lines.push(Line::from(Span::styled(
            "Sem contratos detalhados 2024–2026 neste papel. Prima 'a' para alternar o papel.",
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
                fmt_eur(c.preco_contratual.unwrap_or(0.0)),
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
                format!("[MOD {pct:+.1}%] "),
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
        head.push(Span::raw(c.objeto.as_deref().unwrap_or("-").to_string()));
        lines.push(Line::from(head));

        let mut meta_parts = vec![
            c.tipo_procedimento.as_deref().unwrap_or("-").to_string(),
            format!("CPV: {}", c.cpv.as_deref().unwrap_or("-")),
        ];
        if let Some(pb) = c.preco_base {
            let var = c
                .variacao_vs_base_pct
                .map(|v| format!(" ({v:+.1}%)"))
                .unwrap_or_default();
            meta_parts.push(format!("Base: {}{var}", fmt_eur(pb)));
        }
        if let Some(n) = c.num_concorrentes {
            meta_parts.push(format!("{n} conc."));
        }
        if let Some(n) = c.num_convidados {
            meta_parts.push(format!("{n} conv."));
        }
        if c.ecologico == Some(true) {
            meta_parts.push("Ecológico".to_string());
        }
        if let Some(est) = c.estado.as_deref().filter(|s| !s.is_empty()) {
            meta_parts.push(format!("Estado: {est}"));
        }
        lines.push(Line::from(Span::styled(
            format!("    {}", meta_parts.join(" | ")),
            Style::default().fg(Color::DarkGray),
        )));
    }

    if p.portal_base.modificacoes.total_modificacoes > 0 {
        let m = &p.portal_base.modificacoes;
        lines.push(Line::from(""));
        lines.push(section_header("Modificações Contratuais — Portal BASE"));
        lines.push(Line::from(format!(
            "Modificações: {} ({} contratos) | Desvio preço líquido: {} | Desvio prazo: {:+} dias",
            m.total_modificacoes,
            m.total_contratos_modificados,
            fmt_eur(m.delta_preco_total),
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
                    .map(|v| format!(" ({v:+.1}%)"))
                    .unwrap_or_default();
                mhead.push(Span::styled(
                    format!("{}{} ", fmt_eur(dp), pct),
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
                    format!("    {fund}"),
                    Style::default().fg(Color::Gray),
                )));
            }
            if let Some(sub) = item.subcontratados.as_deref() {
                lines.push(Line::from(Span::styled(
                    format!("    Subcontratados: {sub}"),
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
            an.total_anuncios,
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
            ahead.push(Span::raw(
                item.descricao
                    .as_deref()
                    .or(item.modelo_anuncio.as_deref())
                    .unwrap_or("-")
                    .to_string(),
            ));
            lines.push(Line::from(ahead));
        }
    }

    lines
}

fn build_igf_lines(p: &EntityProfile) -> Vec<Line<'static>> {
    let mut lines = vec![section_header("Subvenções & Doações — IGF (2020–2025)")];
    if p.subvencoes.total_recebidas == 0 && p.subvencoes.total_concedidas == 0 {
        lines.push(Line::from(Span::styled(
            "Sem subvenções ou doações registadas na IGF.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    lines.push(Line::from(format!(
        "Recebidas: {} ({})  |  Concedidas: {} ({})",
        p.subvencoes.total_recebidas,
        fmt_eur(p.subvencoes.valor_total_recebido),
        p.subvencoes.total_concedidas,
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
                s.contraparte_nome.as_deref().unwrap_or("-"),
                s.data_decisao.as_deref().unwrap_or("-")
            )),
        ]));
        if let Some(fin) = &s.finalidade {
            lines.push(Line::from(Span::styled(
                format!("    {fin}"),
                Style::default().fg(Color::Gray),
            )));
        }
    }
    lines
}

fn build_bf_lines(p: &EntityProfile) -> Vec<Line<'static>> {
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
            bf.total_registos,
            bf.anos_abrangidos.len()
        )),
    ]));
    lines.push(Line::from(""));

    if !bf.totais_por_imposto.is_empty() {
        lines.push(section_header("Totais por Imposto"));
        for i in &bf.totais_por_imposto {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  • {:<5} ", i.imposto),
                    Style::default()
                        .fg(Color::Yellow)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::raw(format!(
                    "{}  ({} registos)",
                    fmt_eur(i.valor_total),
                    i.num_registos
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
                    a.num_registos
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
                format!("  [{cat}]"),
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
            format!("    {}", b.beneficio),
            Style::default().fg(Color::Gray),
        )));
    }

    lines
}

fn build_analise_lines(p: &EntityProfile) -> Vec<Line<'static>> {
    let a = &p.analise;
    let mut lines = vec![section_header("Análise de Contratação & Rede de Parceiros")];
    if a.is_empty() && p.financas_municipais.is_none() {
        lines.push(Line::from(Span::styled(
            "Sem indicadores de contratação BASE nem relações de parceiros suficientes.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    for (label, sig_opt) in [
        (
            "Portal BASE — Adjudicatário (Fornecedor)",
            &a.base_como_adjudicatario,
        ),
        (
            "Portal BASE — Adjudicante (Comprador)",
            &a.base_como_adjudicante,
        ),
    ] {
        let Some(s) = sig_opt else {
            continue;
        };
        lines.push(Line::from(vec![
            Span::styled(
                format!("▸ {label} "),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw(format!(
                "({} contratos · {})",
                s.total_contratos,
                fmt_eur(s.valor_total)
            )),
        ]));
        lines.push(Line::from(format!(
            "    Ajuste direto: {:.1}% ({} · {:.1}% €) | Consulta prévia: {:.1}% ({} · {:.1}% €) | Concurso: {:.1}% ({} · {:.1}% €)",
            s.ajustes_diretos_pct,
            s.ajustes_diretos_count,
            s.ajustes_diretos_valor_pct,
            s.consultas_previas_pct,
            s.consultas_previas_count,
            s.consultas_previas_valor_pct,
            s.concursos_pct,
            s.concursos_count,
            s.concursos_valor_pct,
        )));
        let mut extras = Vec::new();
        if let Some(v) = s.variacao_media_vs_base_pct {
            extras.push(format!("Var. média vs base: {v:+.1}%"));
        }
        if let Some(c) = s.media_concorrentes {
            extras.push(format!("Média conc.: {c:.1}"));
        }
        if let Some(inv) = s.media_convidados {
            extras.push(format!("Média conv.: {inv:.1}"));
        }
        if s.contratos_modificados_count > 0 {
            extras.push(format!(
                "Modificados: {} ({:.1}%)",
                s.contratos_modificados_count, s.contratos_modificados_pct
            ));
        }
        if s.contratos_ecologicos_count > 0 {
            extras.push(format!(
                "Ecológicos: {} ({:.1}%)",
                s.contratos_ecologicos_count, s.contratos_ecologicos_pct
            ));
        }
        if let Some(t1) = s.concentracao_top1_pct {
            let t3 = s
                .concentracao_top3_pct
                .map(|v| format!(" / Top-3: {v:.1}%"))
                .unwrap_or_default();
            extras.push(format!("Concentração Top-1: {t1:.1}%{t3}"));
        }
        if !extras.is_empty() {
            lines.push(Line::from(Span::styled(
                format!("    {}", extras.join(" | ")),
                Style::default().fg(Color::Cyan),
            )));
        }
        lines.push(Line::from(""));
    }

    if let Some(ind) = &a.indicadores_contratacao
        && !ind.is_empty()
    {
        lines.push(section_header(
            "Indicadores Objetivos de Contratação (BASE · sinais factuais)",
        ));
        if let Some(sb) = &ind.concursos_concorrente_unico_adjudicatario {
            lines.push(Line::from(vec![
                Span::styled(
                    "  Concursos 1 conc. (adj.): ",
                    Style::default().fg(Color::Yellow),
                ),
                Span::raw(format!(
                    "{} de {} ({:.1}%) · {}",
                    sb.concursos_1_concorrente,
                    sb.total_concursos_com_dados,
                    sb.pct_1_concorrente,
                    fmt_eur(sb.valor_1_concorrente)
                )),
            ]));
        }
        if let Some(sb) = &ind.concursos_concorrente_unico_adjudicante {
            lines.push(Line::from(vec![
                Span::styled(
                    "  Concursos 1 conc. (comp.): ",
                    Style::default().fg(Color::Yellow),
                ),
                Span::raw(format!(
                    "{} de {} ({:.1}%) · {}",
                    sb.concursos_1_concorrente,
                    sb.total_concursos_com_dados,
                    sb.pct_1_concorrente,
                    fmt_eur(sb.valor_1_concorrente)
                )),
            ]));
        }
        for c in &ind.concentracoes_elevadas {
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  Concentração ({}): ", c.papel_entidade),
                    Style::default().fg(Color::Yellow),
                ),
                Span::raw(format!(
                    "{:.1}% ({}/{} · {}) com {} {}",
                    c.quota_valor_pct,
                    c.num_contratos_parceiro,
                    c.total_contratos_papel,
                    fmt_eur(c.valor_parceiro),
                    c.contraparte_nif,
                    c.contraparte_nome
                )),
            ]));
        }
        for cl in ind.ajustes_diretos_acima_limiar.iter().take(6) {
            let lim = if cl.categoria == "empreitada" {
                ">30k€"
            } else {
                ">20k€"
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  AD sucessivos [{} {lim}]: ", cl.ano),
                    Style::default().fg(Color::LightRed),
                ),
                Span::raw(format!(
                    "{}x {} ({}) com {} {}",
                    cl.num_contratos,
                    fmt_eur(cl.valor_total),
                    cl.papel_entidade,
                    cl.contraparte_nif,
                    cl.contraparte_nome
                )),
            ]));
        }
        for d in ind.derrapagens_relevantes.iter().take(6) {
            let mut tags = Vec::new();
            if let (Some(dp), Some(pct)) = (d.delta_preco, d.delta_preco_pct) {
                tags.push(format!("{} ({pct:+.1}%)", fmt_eur(dp)));
            }
            if let Some(dd) = d.delta_prazo_dias {
                tags.push(format!("{dd:+}d"));
            }
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  Derrapagem #{}: ", d.id_contrato),
                    Style::default().fg(Color::LightRed),
                ),
                Span::raw(format!(
                    "{} — {}",
                    tags.join(" · "),
                    d.objeto.as_deref().unwrap_or("-")
                )),
            ]));
        }
        lines.push(Line::from(""));
    }

    for (title, partners) in [
        (
            "Principais Compradores (Portal BASE)",
            &a.top_compradores_base,
        ),
        (
            "Principais Fornecedores (Portal BASE)",
            &a.top_fornecedores_base,
        ),
        (
            "Principais Parceiros em Consórcios (PRR / PT2030 / PT2020 / EU FTS)",
            &a.top_parceiros_consorcio,
        ),
        (
            "Principais Concedentes (Subvenções IGF)",
            &a.top_concedentes_igf,
        ),
    ] {
        if partners.is_empty() {
            continue;
        }
        lines.push(section_header(title));
        for partner in partners {
            let quota = partner
                .quota_valor_pct
                .map(|q| format!(" ({q:.1}%)"))
                .unwrap_or_default();
            let fontes = if partner.fontes.len() > 1
                || partner.fontes.first().map(String::as_str) != Some("Portal BASE")
            {
                format!(" [{}]", partner.fontes.join(", "))
            } else {
                String::new()
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  {} ", partner.nif),
                    Style::default().fg(Color::Yellow),
                ),
                Span::styled(
                    format!("{:>16}{quota} ", fmt_eur(partner.valor_total)),
                    Style::default().fg(Color::Green),
                ),
                Span::raw(format!("({}x) {}{fontes}", partner.contagem, partner.nome)),
            ]));
        }
        lines.push(Line::from(""));
    }

    if let Some(grp) = &a.grupo_economico {
        lines.push(section_header("Grupo Económico (GLEIF Level 2)"));
        let mut push_group = |label: &str, nodes: &[nifrs_core::query::GleifRelationNode]| {
            if nodes.is_empty() {
                return;
            }
            lines.push(Line::from(Span::styled(
                format!("  {label}:"),
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            )));
            for n in nodes {
                let id = n
                    .nif
                    .as_deref()
                    .map(|x| format!("NIF {x}"))
                    .unwrap_or_else(|| format!("LEI {}", n.lei));
                let pct = n
                    .ownership_pct
                    .map(|p| format!(" ({p:.1}%)"))
                    .unwrap_or_default();
                let country = if n.pais.is_empty() {
                    String::new()
                } else {
                    format!(" [{}]", n.pais)
                };
                lines.push(Line::from(vec![
                    Span::styled(
                        format!("    {id}{country} "),
                        Style::default().fg(Color::Cyan),
                    ),
                    Span::raw(format!("{}{pct} — {}", n.nome, n.rel_label_pt)),
                ]));
            }
        };
        push_group("Empresa-mãe direta", &grp.empresa_mae_direta);
        push_group("Empresa-mãe última", &grp.empresa_mae_ultima);
        if !grp.subsidiarias.is_empty() {
            let lbl = if grp.total_subsidiarias > grp.subsidiarias.len() as u64 {
                format!(
                    "Subsidiárias ({} de {})",
                    grp.subsidiarias.len(),
                    grp.total_subsidiarias
                )
            } else {
                format!("Subsidiárias ({})", grp.total_subsidiarias)
            };
            push_group(&lbl, &grp.subsidiarias);
        }
        push_group("Outras relações (fundos / sucursais)", &grp.outras_relacoes);
        lines.push(Line::from(""));
    }

    if let Some(bm) = &a.benchmark_setor {
        let s = &bm.setor;
        let nat = bm.media_nacional_snf.as_ref();
        lines.push(section_header(
            "Benchmark do Setor (Banco de Portugal · CAE)",
        ));
        lines.push(Line::from(format!(
            "  {} (CAE {} · ano {} · {} empresas)",
            bm.setor_nome,
            bm.cae_entidade,
            bm.ano,
            s.num_empresas
                .map(|n| n.to_string())
                .unwrap_or_else(|| "-".into()),
        )));
        let fmt_cmp = |lbl: &str, v: Option<f64>, nv: Option<f64>| -> Option<String> {
            let val = v?;
            match nv {
                Some(n) => Some(format!("{lbl}: {val:.1}% (SNF {n:.1}%)")),
                None => Some(format!("{lbl}: {val:.1}%")),
            }
        };
        let row1: Vec<String> = [
            fmt_cmp(
                "Margem EBITDA",
                s.margem_ebitda_pct,
                nat.and_then(|n| n.margem_ebitda_pct),
            ),
            fmt_cmp(
                "Autonomia fin.",
                s.autonomia_financeira_pct,
                nat.and_then(|n| n.autonomia_financeira_pct),
            ),
            fmt_cmp(
                "ROE",
                s.rendibilidade_cp_pct,
                nat.and_then(|n| n.rendibilidade_cp_pct),
            ),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !row1.is_empty() {
            lines.push(Line::from(format!("  {}", row1.join(" | "))));
        }
        let row2: Vec<String> = [
            fmt_cmp(
                "Endividamento",
                s.endividamento_pct,
                nat.and_then(|n| n.endividamento_pct),
            ),
            fmt_cmp(
                "Gastos pessoal",
                s.peso_gastos_pessoal_pct,
                nat.and_then(|n| n.peso_gastos_pessoal_pct),
            ),
            s.volume_negocios_medio_eur
                .map(|v| format!("VN médio: {}", fmt_eur(v))),
        ]
        .into_iter()
        .flatten()
        .collect();
        if !row2.is_empty() {
            lines.push(Line::from(format!("  {}", row2.join(" | "))));
        }
        lines.push(Line::from(""));
    }

    if let Some(fm) = &p.financas_municipais {
        lines.push(section_header("Finanças Municipais (INE · Evolução Anual)"));
        for y in &fm.evolucao_anual {
            lines.push(Line::from(format!(
                "  [{}] Rec.: {} | Desp.: {} | Rec. próprias: {} | Pessoal: {} | Rácio NF: {}",
                y.ano,
                y.receitas_total_eur
                    .map(fmt_eur)
                    .unwrap_or_else(|| "-".into()),
                y.despesas_total_eur
                    .map(fmt_eur)
                    .unwrap_or_else(|| "-".into()),
                y.receitas_proprias_pct
                    .map(|v| format!("{v:.1}%"))
                    .unwrap_or_else(|| "-".into()),
                y.despesas_pessoal_pct
                    .map(|v| format!("{v:.1}%"))
                    .unwrap_or_else(|| "-".into()),
                y.racio_rec_desp_nf_pct
                    .map(|v| format!("{v:.1}%"))
                    .unwrap_or_else(|| "-".into()),
            )));
        }
        lines.push(Line::from(""));
    }

    lines
}

fn build_sources_lines(app: &App) -> Vec<Line<'static>> {
    let st = &app.status;
    let mut lines = vec![
        section_header("Base de Dados Local e Proveniência Oficial"),
        Line::from(format!("Ficheiro:  {}", st.db_path)),
        Line::from(format!(
            "Tamanho:   {} | Entidades: {} | Gerada em: {}",
            fmt_mb(st.db_size_bytes),
            st.total_entities,
            st.built_at.as_deref().unwrap_or("-")
        )),
        Line::from(""),
        section_header("Fontes ingeridas (dados.gov.pt)"),
    ];
    for s in &st.sources {
        lines.push(Line::from(vec![
            Span::styled(
                format!("• {:<24} ", s.fonte),
                Style::default().fg(Color::Yellow),
            ),
            Span::styled(
                format!("[{:<12}] ", s.license),
                Style::default().fg(Color::Cyan),
            ),
            Span::raw(format!(
                "mantidas: {:>7} | rgpd: {:>6} | órfãos: {} | {}",
                s.rows_kept, s.rows_filtered_rgpd, s.orphans, s.entidade_oficial
            )),
        ]));
    }
    lines
}

fn render_footer(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let line1 = if let Some(toast) = &app.toast {
        Line::from(Span::styled(
            format!(" {toast}"),
            Style::default()
                .fg(Color::Green)
                .add_modifier(Modifier::BOLD),
        ))
    } else {
        Line::from(Span::styled(
            " Fontes: dados.gov.pt & AT (AD&C, Recuperar Portugal, IMPIC, IGF, Startup Portugal, AT) · Apenas pessoas coletivas/públicas",
            Style::default().fg(Color::DarkGray),
        ))
    };

    let help = if app.focus == Focus::Search {
        " [PESQUISA] Esc/Enter: navegar resultados · Tab: mudar separador · Ctrl+C: sair"
    } else {
        " /: pesquisar · ↑/↓: navegar · Enter: focar scroll · 1-9,0/←/→: separadores · a: papel BASE · e: JSON · c: CSV · q: sair"
    };
    let line2 = Line::from(Span::styled(help, Style::default().fg(Color::Cyan)));

    let footer = Paragraph::new(vec![line1, line2]);
    frame.render_widget(footer, area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use nifrs_core::nif::EntityKind;
    use nifrs_core::query::*;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    fn sample_app() -> App {
        let profile = EntityProfile {
            nif: "500391670".into(),
            kind: EntityKind::PessoaColetiva,
            nome_principal: "ÁGUA DO FASTIO, S.A.".into(),
            nomes_alternativos: vec!["Agua do Fastio".into()],
            cae: Some("11071".into()),
            sede: Some("Terras de Bouro".into()),
            pme: Some(true),
            pais: Some("Portugal".into()),
            startup: Some(StartupInfo {
                firma: "ÁGUA DO FASTIO, S.A.".into(),
                estatuto: "StartUp".into(),
                file_date: Some("2024-02-22".into()),
            }),
            consignacao_irs: None,
            gleif: None,
            financas_municipais: None,
            pt2030: Pt2030Summary {
                total_operacoes: 1,
                entidade_valor_contratualizado_total: 100_000.0,
                entidade_fundo_aprovado_total: 50_000.0,
                entidade_fundo_executado_total: 20_000.0,
                entidade_fundo_pago_total: 10_000.0,
                operacoes: vec![Pt2030Operation {
                    codigo_operacao: "COMPETE2030-01".into(),
                    nome: Some("Projeto Consórcio".into()),
                    programa: Some("COMPETE2030".into()),
                    fundo_sigla: Some("FEDER".into()),
                    estado: Some("Em Execução".into()),
                    papel: Some("Outros Beneficiários".into()),
                    percentagem: Some(25.0),
                    entidade_valor_contratualizado: Some(100_000.0),
                    entidade_fundo_aprovado: Some(50_000.0),
                    entidade_fundo_executado: Some(20_000.0),
                    entidade_fundo_pago: Some(10_000.0),
                    operacao_fundo_aprovado_total: Some(200_000.0),
                    data_inicio: Some("2024-01-01".into()),
                    data_inicio_prevista: Some("2024-01-01".into()),
                    data_conclusao_prevista: Some("2026-12-31".into()),
                    custo_elegivel_executado: Some(40_000.0),
                    cofinanciamento_pct: Some(50.0),
                    objetivo_estrategico: Some("Europa mais competitiva".into()),
                    objetivo_especifico: Some("Inovação PME".into()),
                    aviso_designacao: Some("Aviso Inovação".into()),
                    nota_candidatura: Some(4.5),
                }],
            },
            pt2020: Pt2020Summary {
                total_operacoes: 1,
                apoio_aprovado_proporcional_estimado: 15_000.0,
                apoio_executado_proporcional_estimado: 15_000.0,
                operacoes: vec![Pt2020Operation {
                    codigo_operacao: "POCI-01".into(),
                    programa_fonte: "PT2020".into(),
                    designacao: Some("Modernização".into()),
                    programa_operacional: Some("COMPETE".into()),
                    fundo_sigla: Some("FEDER".into()),
                    estado: Some("Concluída".into()),
                    percentagem: Some(50.0),
                    principal: Some(true),
                    operacao_apoio_aprovado: Some(30_000.0),
                    operacao_apoio_executado: Some(30_000.0),
                    data_conclusao_efetiva: Some("2022-05-01".into()),
                    natureza_investimento: Some("Investimento produtivo".into()),
                    nuts2: Some("Norte".into()),
                    distrito: Some("Braga".into()),
                    concelho: Some("Terras de Bouro".into()),
                }],
            },
            prr: PrrSummary {
                totais_por_papel: vec![PrrRoleTotal {
                    papel: "Beneficiário Final".into(),
                    num_projetos: 1,
                    valor_contratado: 50_000.0,
                    valor_pago: 25_000.0,
                }],
                projetos: vec![PrrProjectItem {
                    cd_projeto: "C16-01".into(),
                    ds_projeto: Some("Agenda Mobilizadora".into()),
                    cd_investimento: Some("C16-i04".into()),
                    papel_entidade: Some("Beneficiário Final".into()),
                    entidade_valor_contratado: Some(50_000.0),
                    entidade_valor_pago: Some(25_000.0),
                    projeto_valor_aprovado_total: Some(500_000.0),
                    projeto_valor_pago_total: Some(250_000.0),
                    dt_inicio: Some("2024-01-01".into()),
                    dt_efetiva_conclusao: None,
                    nota_final_candidatura: Some(4.7),
                }],
                contratualizacao: vec![],
            },
            eu_fts: EuFtsSummary::default(),
            portal_base: PortalBaseSummary {
                resumo_historico: Some(BaseHistoricalTotals {
                    num_contratos: 2,
                    tot_adjudicatario: 2,
                    tot_valor_adjudicatario: 40_000.0,
                    tot_adjudicante: 0,
                    tot_valor_adjudicante: 0.0,
                }),
                como_adjudicatario: BaseRoleContracts {
                    total_no_periodo: 1,
                    valor_total_contratos_no_periodo: 20_000.0,
                    contratos: vec![BaseContractItem {
                        id_contrato: "12345".into(),
                        ano: Some(2026),
                        tipo_procedimento: Some("Concurso público".into()),
                        objeto: Some("Fornecimento".into()),
                        data_celebracao: Some("2026-01-10".into()),
                        preco_contratual: Some(20_000.0),
                        preco_total_efetivo: None,
                        estado: Some("Em execução".into()),
                        cpv: Some("12340000-0".into()),
                        prr_linked: true,
                        num_adjudicatarios: 2,
                        num_modificacoes: 1,
                        preco_alterado_final: Some(25_000.0),
                        delta_preco: Some(5_000.0),
                        delta_preco_pct: Some(25.0),
                        prazo_alterado_final: Some(120),
                        delta_prazo_dias: Some(30),
                        preco_base: Some(25_000.0),
                        preco_estimado: None,
                        variacao_vs_base_pct: Some(-20.0),
                        data_decisao_adjudicacao: Some("2026-01-05".into()),
                        data_fecho: None,
                        tipo_fim_contrato: None,
                        fundamentacao: Some("Art. 20.º CCP".into()),
                        fundamento_ajuste_direto: None,
                        criterios_materiais: Some(false),
                        regime: Some("Regime geral".into()),
                        tipo_mec: None,
                        id_anuncio: Some("1001".into()),
                        n_anuncio: Some("10/2026".into()),
                        acordo_quadro: None,
                        centralizado: Some(false),
                        compra_conjunta: Some(false),
                        ecologico: Some(true),
                        num_concorrentes: Some(3),
                        num_convidados: None,
                        causas_altera_preco: None,
                        causas_altera_prazo: None,
                        link_pecas: None,
                    }],
                },
                como_adjudicante: BaseRoleContracts {
                    total_no_periodo: 0,
                    valor_total_contratos_no_periodo: 0.0,
                    contratos: vec![],
                },
                modificacoes: BaseModificacoesSummary {
                    total_modificacoes: 1,
                    total_contratos_modificados: 1,
                    delta_preco_total: 5_000.0,
                    delta_prazo_dias_total: 30,
                    registos: vec![BaseModificacaoItem {
                        id_contrato: "12345".into(),
                        papel: "adjudicatario".into(),
                        objeto: Some("Fornecimento".into()),
                        data_modificacao: Some("2026-06-01".into()),
                        tipo_ato: Some("Acordo entre as partes".into()),
                        fundamento: Some("Trabalhos complementares".into()),
                        preco_inicial: Some(20_000.0),
                        preco_alterado: Some(25_000.0),
                        delta_preco: Some(5_000.0),
                        delta_preco_pct: Some(25.0),
                        prazo_inicial: Some(90),
                        prazo_alterado: Some(120),
                        delta_prazo_dias: Some(30),
                        subcontratados: Some("509257585 - Subcontratada SA".into()),
                        justif_nao_escrito: None,
                    }],
                },
                anuncios: BaseAnunciosSummary::default(),
            },
            subvencoes: SubvencoesSummary {
                total_recebidas: 1,
                valor_total_recebido: 10_000.0,
                total_concedidas: 0,
                valor_total_concedido: 0.0,
                recebidas: vec![SubvencaoItem {
                    ano: 2025,
                    tipo: "subvencao".into(),
                    contraparte_nif: Some("501373357".into()),
                    contraparte_nome: Some("IAPMEI".into()),
                    valor: Some(10_000.0),
                    data_decisao: Some("2025-03-01".into()),
                    finalidade: Some("Inovação".into()),
                }],
            },
            beneficios_fiscais: BeneficiosFiscaisSummary {
                total_registos: 2,
                valor_total: 12_500.0,
                anos_abrangidos: vec![2025],
                totais_por_ano: vec![BeneficioFiscalAnoTotal {
                    ano: 2025,
                    num_registos: 2,
                    valor_total: 12_500.0,
                    retgs: Some(false),
                }],
                totais_por_imposto: vec![BeneficioFiscalImpostoTotal {
                    imposto: "IRC".into(),
                    num_registos: 2,
                    valor_total: 12_500.0,
                }],
                registos: vec![
                    BeneficioFiscalItem {
                        ano: 2025,
                        imposto: "IRC".into(),
                        sub_imposto: None,
                        categoria: Some("Deduções à Coleta".into()),
                        beneficio: "RFAI — Regime Fiscal de Apoio ao Investimento".into(),
                        valor: 15_000.0,
                        retgs: Some(false),
                    },
                    BeneficioFiscalItem {
                        ano: 2025,
                        imposto: "IRC".into(),
                        sub_imposto: None,
                        categoria: Some("Correção Art.º 92.º CIRC".into()),
                        beneficio: "Resultado da liquidação (Art.º 92.º do CIRC)".into(),
                        valor: -2_500.0,
                        retgs: Some(false),
                    },
                ],
            },
            analise: EntityAnalytics::default(),
            built_at: Some("2026-12-24T14:00:00Z".into()),
        };

        App {
            query: "agua fastio".into(),
            focus: Focus::Results,
            tab: DetailTab::Resumo,
            base_role: BaseRoleFilter::Adjudicatario,
            hits: vec![SearchHit {
                nif: "500391670".into(),
                kind: EntityKind::PessoaColetiva,
                nome_principal: "ÁGUA DO FASTIO, S.A.".into(),
                sede: Some("Terras de Bouro".into()),
                cae: Some("11071".into()),
                is_startup: true,
                is_consignacao_irs: false,
            }],
            selected: 0,
            profile: Some(profile),
            detail_scroll: 0,
            status: DatabaseStatus {
                db_path: "/tmp/nifrs.sqlite".into(),
                db_size_bytes: 1_000_000,
                built_at: Some("2026-12-24T14:00:00Z".into()),
                total_entities: 254_701,
                sources: vec![],
            },
            toast: None,
            should_quit: false,
        }
    }

    #[test]
    fn renders_all_ten_tabs_headlessly() {
        let backend = TestBackend::new(120, 35);
        let mut terminal = Terminal::new(backend).unwrap();
        let mut app = sample_app();

        for tab in DetailTab::ALL {
            app.tab = tab;
            terminal.draw(|f| render(f, &app)).unwrap();
        }

        // Verifica também alternância de papel no Portal BASE
        app.tab = DetailTab::Base;
        app.base_role = BaseRoleFilter::Adjudicante;
        terminal.draw(|f| render(f, &app)).unwrap();
    }
}
