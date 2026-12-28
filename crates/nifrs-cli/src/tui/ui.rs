use std::borrow::Cow;

use nifrs_core::nif::sanitize_cp1252_cow;
use nifrs_core::query::{BaseProcurementSignals, BpstatBenchmarkInfo, EntityProfile};
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState, Tabs, Wrap,
};

use crate::format::{
    fmt_bar, fmt_compact_eur, fmt_dec1, fmt_eur, fmt_eur_signed, fmt_int, fmt_mb, fmt_opt_eur,
    fmt_pct, fmt_pct_signed,
};
use crate::tui::app::{App, BaseRoleFilter, DetailTab, Focus};

fn clean(s: &str) -> Cow<'_, str> {
    sanitize_cp1252_cow(s)
}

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

    let left_pct = if frame.area().width < 100 { 36 } else { 31 };
    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage(left_pct),
            Constraint::Percentage(100 - left_pct),
        ])
        .split(root[1]);

    render_results_list(frame, app, body[0]);
    render_detail_pane(frame, app, body[1]);
    render_footer(frame, app, root[2]);

    if app.show_help {
        render_help_modal(frame);
    }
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

    let loading_tag = if app.is_profile_pending() {
        " · a carregar…"
    } else {
        ""
    };
    let title = format!(
        " nifrs v{} — NIF, nome, cae:62, cpv:722 ou freguesias:Porto ({} entidades){} ",
        nifrs_core::VERSION,
        fmt_int(app.status.total_entities),
        loading_tag,
    );

    let prompt_text = if app.query.is_empty() && !focused {
        Line::from(Span::styled(
            "Prima '/' para pesquisar (ex.: 504615947 ou agua fastio) · '?' ajuda",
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
            .border_type(BorderType::Rounded)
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

    let pos_tag = if !app.hits.is_empty() {
        format!(" {}/{} ", app.selected + 1, app.hits.len())
    } else {
        " 0 ".to_string()
    };
    let title = format!(" Resultados ({pos_tag}) ");
    let block = Block::default()
        .borders(Borders::ALL)
        .border_type(BorderType::Rounded)
        .border_style(border_style)
        .title(title);

    if app.hits.is_empty() {
        let msg = if app.query.trim().is_empty() {
            "Introduza um NIF de 9 dígitos ou nome de empresa/entidade pública.\n\nAtalhos principais:\n  /        Pesquisar\n  1..9, 0  Separadores\n  a        Papel Portal BASE\n  g / G    Topo / Fundo\n  e / c / r JSON / CSV / Relatório HTML\n  ?        Ver todos os atalhos"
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
                Span::raw(clean(&h.nome_principal)),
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
                    " [IRS]",
                    Style::default()
                        .fg(Color::Magenta)
                        .add_modifier(Modifier::BOLD),
                ));
            }
            if let Some(sede) = &h.sede {
                spans.push(Span::styled(
                    format!(" · {}", clean(sede)),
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

fn tab_count(app: &App, tab: DetailTab) -> Option<u64> {
    if tab == DetailTab::Fontes {
        return Some(app.status.sources.len() as u64);
    }
    let p = app.profile.as_ref()?;
    match tab {
        DetailTab::Resumo => None,
        DetailTab::Prr => {
            let n: u64 = p.prr.totais_por_papel.iter().map(|r| r.num_projetos).sum();
            Some(if n > 0 {
                n
            } else {
                p.prr.contratualizacao.len() as u64
            })
        }
        DetailTab::Pt2030 => Some(p.pt2030.total_operacoes),
        DetailTab::Pt2020 => Some(p.pt2020.total_operacoes),
        DetailTab::FundosUe => Some(p.eu_fts.total_registos),
        DetailTab::Base => {
            let period = p.portal_base.como_adjudicatario.total_no_periodo
                + p.portal_base.como_adjudicante.total_no_periodo;
            let hist = p
                .portal_base
                .resumo_historico
                .as_ref()
                .map(|h| h.num_contratos)
                .unwrap_or(0);
            Some(if period > 0 {
                period
            } else if hist > 0 {
                hist
            } else if p.portal_base.anuncios.total_anuncios > 0 {
                p.portal_base.anuncios.total_anuncios
            } else {
                p.portal_base.modificacoes.total_modificacoes
            })
        }
        DetailTab::Igf => Some(p.subvencoes.total_recebidas + p.subvencoes.total_concedidas),
        DetailTab::BeneficiosFiscais => Some(p.beneficios_fiscais.total_registos),
        DetailTab::Analise => Some(u64::from(
            !p.analise.is_empty() || p.financas_municipais.is_some(),
        )),
        DetailTab::Fontes => unreachable!(),
    }
}

fn format_tab_badge(n: u64) -> String {
    if n >= 10_000 {
        format!("{}k", n / 1000)
    } else {
        n.to_string()
    }
}

fn render_detail_pane(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Tab bar
            Constraint::Min(6),    // Tab content
        ])
        .split(area);

    // Em terminais muito estreitos (ex.: 80x24 -> ~49 cols no detalhe), mostra apenas o atalho nas abas
    // inativas e o título curto na aba ativa para que todas as 10 abas fiquem sempre visíveis.
    let ultra_compact_tabs = area.width < 66;
    let compact_tabs = area.width < 92;
    let tab_titles: Vec<Line<'_>> = DetailTab::ALL
        .iter()
        .map(|&t| {
            let is_active = t == app.tab;
            let base = if ultra_compact_tabs {
                if is_active {
                    t.short_title()
                } else {
                    match t {
                        DetailTab::Resumo => "1",
                        DetailTab::Prr => "2",
                        DetailTab::Pt2030 => "3",
                        DetailTab::Pt2020 => "4",
                        DetailTab::FundosUe => "5",
                        DetailTab::Base => "6",
                        DetailTab::Igf => "7",
                        DetailTab::BeneficiosFiscais => "8",
                        DetailTab::Analise => "9",
                        DetailTab::Fontes => "0",
                    }
                }
            } else if compact_tabs {
                t.short_title()
            } else {
                t.title()
            };
            let cnt = tab_count(app, t);
            let is_empty = cnt == Some(0) && t != DetailTab::Resumo && t != DetailTab::Fontes;
            let text_style = if is_empty {
                Style::default().fg(Color::DarkGray)
            } else {
                Style::default().fg(Color::Gray)
            };
            let mut spans = vec![Span::styled(base, text_style)];
            if !compact_tabs {
                match (t, cnt) {
                    (DetailTab::Analise, Some(1)) => {
                        spans.push(Span::styled(" ●", Style::default().fg(Color::Green)));
                    }
                    (DetailTab::Analise, _) => {}
                    (_, Some(n)) if n > 0 => {
                        spans.push(Span::styled(
                            format!(" {}", format_tab_badge(n)),
                            Style::default().fg(Color::DarkGray),
                        ));
                    }
                    _ => {}
                }
            }
            Line::from(spans)
        })
        .collect();

    let tabs = Tabs::new(tab_titles)
        .select(app.tab.index())
        .divider("│")
        .padding("", "")
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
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

    let base_period = app.base_period_label();
    let (panel_base_title, lines) = if app.tab == DetailTab::Fontes {
        (
            "Proveniência e Licenças (dados.gov.pt)".to_string(),
            build_sources_lines(app),
        )
    } else if let Some(profile) = &app.profile {
        let lines = match app.tab {
            DetailTab::Resumo => build_resumo_lines(profile, &base_period),
            DetailTab::Prr => build_prr_lines(profile),
            DetailTab::Pt2030 => build_pt2030_lines(profile),
            DetailTab::Pt2020 => build_pt2020_lines(profile),
            DetailTab::FundosUe => build_eu_fts_lines(profile),
            DetailTab::Base => build_base_lines(profile, app.base_role, &base_period),
            DetailTab::Igf => build_igf_lines(profile),
            DetailTab::BeneficiosFiscais => build_bf_lines(profile),
            DetailTab::Analise => build_analise_lines(profile),
            DetailTab::Fontes => unreachable!(),
        };
        (
            format!("{} [{}]", clean(&profile.nome_principal), profile.nif),
            lines,
        )
    } else {
        app.max_detail_scroll.set(0);
        let placeholder = if app.is_profile_pending() {
            "A pesquisar e carregar perfil da entidade selecionada…"
        } else {
            "Selecione uma entidade à esquerda para consultar PRR, PT2030, PT2020/MAR2020, Fundos UE (EU FTS), Portal BASE, Subvenções IGF, Benefícios Fiscais AT, GLEIF, BPstat e Finanças Municipais INE."
        };
        let p = Paragraph::new(placeholder)
            .style(Style::default().fg(Color::DarkGray))
            .wrap(Wrap { trim: true })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(border_style)
                    .title(" Detalhe "),
            );
        frame.render_widget(p, chunks[1]);
        return;
    };

    let viewport_h = chunks[1].height.saturating_sub(2) as usize;
    let inner_w = chunks[1].width.saturating_sub(2).max(1);
    let base_para = Paragraph::new(lines).wrap(Wrap { trim: false });
    // Usa o word-wrapper oficial do Ratatui para garantir que o último conteúdo é sempre acessível
    let rendered_lines = base_para.line_count(inner_w);
    let max_scroll = rendered_lines
        .saturating_sub(viewport_h)
        .min(u16::MAX as usize) as u16;
    app.max_detail_scroll.set(max_scroll);
    let clamped_scroll = app.detail_scroll.min(max_scroll);

    let scroll_indicator = if max_scroll > 0 {
        let pct = ((clamped_scroll as u32 * 100) / max_scroll as u32).min(100);
        format!(" · {pct}%")
    } else {
        String::new()
    };
    let focus_tag = if detail_focused { " · scroll" } else { "" };
    let panel_title = format!(" {panel_base_title}{scroll_indicator}{focus_tag} ");

    let p = base_para.scroll((clamped_scroll, 0)).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(border_style)
            .title(panel_title),
    );
    frame.render_widget(p, chunks[1]);

    if max_scroll > 0 && chunks[1].height > 3 {
        let scrollbar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
            .begin_symbol(None)
            .end_symbol(None)
            .track_symbol(Some("│"))
            .thumb_symbol("█")
            .thumb_style(Style::default().fg(if detail_focused {
                Color::Cyan
            } else {
                Color::DarkGray
            }))
            .track_style(Style::default().fg(Color::DarkGray));
        let mut sb_state =
            ScrollbarState::new(max_scroll as usize + 1).position(clamped_scroll as usize);
        let sb_area = Rect {
            x: chunks[1].x,
            y: chunks[1].y.saturating_add(1),
            width: chunks[1].width,
            height: chunks[1].height.saturating_sub(2),
        };
        frame.render_stateful_widget(scrollbar, sb_area, &mut sb_state);
    }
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

fn section_header(title: &'static str) -> Line<'static> {
    Line::from(vec![
        Span::styled(
            "▸ ",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            title,
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        ),
    ])
}

fn exec_bar_line(label: &str, executed: f64, total: f64) -> Option<Line<'static>> {
    if !executed.is_finite() || !total.is_finite() || total <= 0.005 {
        return None;
    }
    let raw_pct = (executed / total) * 100.0;
    if !raw_pct.is_finite() {
        return None;
    }
    let pct_color = if raw_pct < 0.0 {
        Color::LightRed
    } else {
        Color::Green
    };
    Some(Line::from(vec![
        Span::styled(format!("  {label}: "), Style::default().fg(Color::DarkGray)),
        Span::styled(fmt_bar(raw_pct, 16), Style::default().fg(pct_color)),
        Span::styled(
            format!(" {} ", fmt_pct(raw_pct)),
            Style::default().fg(pct_color).add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(
                "({} / {})",
                fmt_compact_eur(executed),
                fmt_compact_eur(total)
            ),
            Style::default().fg(Color::Gray),
        ),
    ]))
}

fn build_resumo_lines(p: &EntityProfile, base_period: &str) -> Vec<Line<'static>> {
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
            "  {} registos ({} projetos) | contratado: {} | consumido: {}",
            fmt_int(p.eu_fts.total_registos),
            fmt_int(p.eu_fts.total_projetos_distintos),
            fmt_eur(p.eu_fts.montante_contratado_total),
            fmt_eur(p.eu_fts.montante_consumido_total),
        )));
        if let Some(bar) = exec_bar_line(
            "Consumo EU FTS",
            p.eu_fts.montante_consumido_total,
            p.eu_fts.montante_contratado_total,
        ) {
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
            fmt_eur(an.preco_base_total),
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

fn build_prr_lines(p: &EntityProfile) -> Vec<Line<'_>> {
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

fn build_pt2030_lines(p: &EntityProfile) -> Vec<Line<'_>> {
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
                format!(
                    "[{} · {}] ",
                    op.papel.as_deref().unwrap_or("-"),
                    fmt_pct(perc)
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

fn build_pt2020_lines(p: &EntityProfile) -> Vec<Line<'_>> {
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
        fmt_eur(p.pt2020.apoio_aprovado_proporcional_estimado),
        fmt_eur(p.pt2020.apoio_executado_proporcional_estimado),
    )));
    if let Some(bar) = exec_bar_line(
        "Execução estimada",
        p.pt2020.apoio_executado_proporcional_estimado,
        p.pt2020.apoio_aprovado_proporcional_estimado,
    ) {
        lines.push(bar);
    }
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
                    "({}{}) ",
                    fmt_pct(perc),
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
            "    Apoio operação: {} (executado: {}) | {} | {} [{}]{}",
            fmt_eur(op.operacao_apoio_aprovado.unwrap_or(0.0)),
            fmt_eur(op.operacao_apoio_executado.unwrap_or(0.0)),
            op.fundo_sigla.as_deref().unwrap_or("-"),
            clean(op.programa_operacional.as_deref().unwrap_or("-")),
            op.estado.as_deref().unwrap_or("-"),
            geo,
        )));
    }
    lines
}

fn build_eu_fts_lines(p: &EntityProfile) -> Vec<Line<'_>> {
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
        fmt_int(fts.total_registos),
        fmt_int(fts.total_projetos_distintos),
        fmt_eur(fts.montante_contratado_total),
        fmt_eur(fts.montante_consumido_total),
    )));
    if let Some(bar) = exec_bar_line(
        "Taxa de consumo",
        fts.montante_consumido_total,
        fts.montante_contratado_total,
    ) {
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

fn build_base_lines<'a>(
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

fn build_igf_lines(p: &EntityProfile) -> Vec<Line<'static>> {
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

fn stacked_bar_line(
    label: &str,
    ad_pct: f64,
    cp_pct: f64,
    cc_pct: f64,
    width: usize,
) -> Line<'static> {
    let w = width as f64;
    let n_ad = ((ad_pct.clamp(0.0, 100.0) / 100.0) * w).round() as usize;
    let n_cp = ((cp_pct.clamp(0.0, 100.0) / 100.0) * w).round() as usize;
    let n_cc = ((cc_pct.clamp(0.0, 100.0) / 100.0) * w).round() as usize;
    let n_ad = n_ad.min(width);
    let n_cp = n_cp.min(width - n_ad);
    let n_cc = n_cc.min(width - n_ad - n_cp);
    let n_ot = width.saturating_sub(n_ad + n_cp + n_cc);
    Line::from(vec![
        Span::styled(
            format!("    {label:<10} "),
            Style::default().fg(Color::DarkGray),
        ),
        Span::styled("█".repeat(n_ad), Style::default().fg(Color::Yellow)),
        Span::styled("█".repeat(n_cp), Style::default().fg(Color::Blue)),
        Span::styled("█".repeat(n_cc), Style::default().fg(Color::Green)),
        Span::styled("░".repeat(n_ot), Style::default().fg(Color::Magenta)),
    ])
}

fn push_base_signals_lines(
    lines: &mut Vec<Line<'static>>,
    label: &str,
    s: &BaseProcurementSignals,
) {
    let has_monetary = s.valor_total.is_finite() && s.valor_total > 0.005;
    let total_val_str = if has_monetary {
        fmt_eur(s.valor_total)
    } else {
        "preço indisponível".to_string()
    };
    lines.push(Line::from(vec![
        Span::styled(
            format!("▸ {label} "),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw(format!(
            "({} contratos · {total_val_str})",
            fmt_int(s.total_contratos),
        )),
    ]));
    lines.push(stacked_bar_line(
        "Contratos",
        s.ajustes_diretos_pct,
        s.consultas_previas_pct,
        s.concursos_pct,
        32,
    ));
    if has_monetary {
        lines.push(stacked_bar_line(
            "Valor (€)",
            s.ajustes_diretos_valor_pct,
            s.consultas_previas_valor_pct,
            s.concursos_valor_pct,
            32,
        ));
    } else {
        lines.push(Line::from(vec![
            Span::styled(
                format!("    {:<10} ", "Valor (€)"),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                "indisponível (contratos sem preço publicado)",
                Style::default().fg(Color::DarkGray),
            ),
        ]));
    }
    let fmt_val_part = |pct: f64| -> String {
        if has_monetary {
            format!(" · {} €", fmt_pct(pct))
        } else {
            String::new()
        }
    };
    lines.push(Line::from(vec![
        Span::raw("    "),
        Span::styled("■ ", Style::default().fg(Color::Yellow)),
        Span::raw(format!(
            "AD {} ({}{})  ",
            fmt_pct(s.ajustes_diretos_pct),
            fmt_int(s.ajustes_diretos_count),
            fmt_val_part(s.ajustes_diretos_valor_pct)
        )),
        Span::styled("■ ", Style::default().fg(Color::Blue)),
        Span::raw(format!(
            "CP {} ({}{})  ",
            fmt_pct(s.consultas_previas_pct),
            fmt_int(s.consultas_previas_count),
            fmt_val_part(s.consultas_previas_valor_pct)
        )),
        Span::styled("■ ", Style::default().fg(Color::Green)),
        Span::raw(format!(
            "Conc. {} ({}{})",
            fmt_pct(s.concursos_pct),
            fmt_int(s.concursos_count),
            fmt_val_part(s.concursos_valor_pct)
        )),
    ]));
    let mut extras = Vec::new();
    if let Some(v) = s.variacao_media_vs_base_pct {
        extras.push(format!("Var. média vs base: {}", fmt_pct_signed(v)));
    }
    if let Some(c) = s.media_concorrentes {
        extras.push(format!("Média conc.: {}", fmt_dec1(c)));
    }
    if let Some(inv) = s.media_convidados {
        extras.push(format!("Média conv.: {}", fmt_dec1(inv)));
    }
    if s.contratos_modificados_count > 0 {
        extras.push(format!(
            "Modificados: {} ({})",
            fmt_int(s.contratos_modificados_count),
            fmt_pct(s.contratos_modificados_pct)
        ));
    }
    if s.contratos_ecologicos_count > 0 {
        extras.push(format!(
            "Ecológicos: {} ({})",
            fmt_int(s.contratos_ecologicos_count),
            fmt_pct(s.contratos_ecologicos_pct)
        ));
    }
    if let Some(t1) = s.concentracao_top1_pct {
        let t3 = s
            .concentracao_top3_pct
            .map(|v| format!(" / Top-3: {}", fmt_pct(v)))
            .unwrap_or_default();
        extras.push(format!("Concentração Top-1: {}{t3}", fmt_pct(t1)));
    }
    if !extras.is_empty() {
        lines.push(Line::from(Span::styled(
            format!("    {}", extras.join(" · ")),
            Style::default().fg(Color::Cyan),
        )));
    }
    lines.push(Line::from(""));
}

fn push_benchmark_lines(lines: &mut Vec<Line<'static>>, bm: &BpstatBenchmarkInfo) {
    let s = &bm.setor;
    let nat = bm.media_nacional_snf.as_ref();
    lines.push(section_header(
        "Benchmark do Setor (Banco de Portugal · CAE do PRR vs. Média SNF)",
    ));
    lines.push(Line::from(format!(
        "  {} (CAE {} · ano {} · {} empresas · VN médio: {})",
        clean(&bm.setor_nome),
        bm.cae_entidade,
        bm.ano,
        s.num_empresas
            .map(|n| fmt_int(n as u64))
            .unwrap_or_else(|| "-".into()),
        s.volume_negocios_medio_eur
            .map(fmt_compact_eur)
            .unwrap_or_else(|| "-".into()),
    )));
    let ratios: Vec<(&str, f64, Option<f64>)> = [
        (
            "Margem EBITDA",
            s.margem_ebitda_pct,
            nat.and_then(|n| n.margem_ebitda_pct),
        ),
        (
            "Autonomia fin.",
            s.autonomia_financeira_pct,
            nat.and_then(|n| n.autonomia_financeira_pct),
        ),
        (
            "ROE",
            s.rendibilidade_cp_pct,
            nat.and_then(|n| n.rendibilidade_cp_pct),
        ),
        (
            "Endividamento",
            s.endividamento_pct,
            nat.and_then(|n| n.endividamento_pct),
        ),
        (
            "Gastos pessoal",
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

    let max_abs = ratios
        .iter()
        .flat_map(|(_, sv, nv)| [Some(sv.abs()), nv.map(f64::abs)])
        .flatten()
        .fold(100.0_f64, f64::max);
    let track_w = 18usize;
    for (lbl, sv, nv) in ratios {
        let fill = ((sv.abs() / max_abs) * track_w as f64).round() as usize;
        let fill = fill.min(track_w);
        let marker = nv.and_then(|n| {
            let same_sign = (sv >= 0.0 && n >= 0.0) || (sv < 0.0 && n < 0.0);
            if same_sign {
                Some((((n.abs() / max_abs) * track_w as f64).round() as usize).min(track_w - 1))
            } else {
                None
            }
        });
        let mut bar_spans: Vec<Span<'static>> = vec![Span::raw(format!("  {lbl:<15} "))];
        for pos in 0..track_w {
            if marker == Some(pos) {
                bar_spans.push(Span::styled(
                    "┃",
                    Style::default()
                        .fg(Color::White)
                        .add_modifier(Modifier::BOLD),
                ));
            } else if pos < fill {
                bar_spans.push(Span::styled(
                    "━",
                    Style::default().fg(if sv < 0.0 { Color::Red } else { Color::Green }),
                ));
            } else {
                bar_spans.push(Span::styled("─", Style::default().fg(Color::DarkGray)));
            }
        }
        let snf_txt = match nv {
            Some(n) => {
                let d = sv - n;
                let norm = if d.abs() < 0.05 { 0.0 } else { d };
                let sign = if norm > 0.0 { "+" } else { "" };
                format!(" (SNF {} · {sign}{} pp)", fmt_pct(n), fmt_dec1(norm))
            }
            None => String::new(),
        };
        bar_spans.push(Span::styled(
            format!(" {:>6}", fmt_pct(sv)),
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ));
        bar_spans.push(Span::styled(snf_txt, Style::default().fg(Color::DarkGray)));
        lines.push(Line::from(bar_spans));
    }
    lines.push(Line::from(""));
}

fn build_analise_lines(p: &EntityProfile) -> Vec<Line<'static>> {
    let a = &p.analise;
    let mut lines = vec![section_header("Análise de Contratação & Rede de Parceiros")];
    for (label, value) in a.detalhes_base(5) {
        lines.push(Line::from(format!("  {label} · {}", clean(&value))));
    }
    if a.is_empty() && p.financas_municipais.is_none() {
        lines.push(Line::from(Span::styled(
            "Sem indicadores de contratação BASE nem relações de parceiros suficientes.",
            Style::default().fg(Color::DarkGray),
        )));
        return lines;
    }

    if let Some(fm) = &p.financas_municipais {
        lines.push(section_header("Finanças Municipais (INE · Evolução Anual)"));
        let max_rec = fm
            .evolucao_anual
            .iter()
            .filter_map(|y| y.receitas_total_eur)
            .fold(0.0_f64, f64::max);
        for y in &fm.evolucao_anual {
            let (bar, bar_color) = match (y.receitas_total_eur, max_rec > 0.005) {
                (Some(r), true) => (fmt_bar((r / max_rec) * 100.0, 10), Color::Green),
                (Some(_), false) => ("░".repeat(10), Color::Green),
                (None, _) => ("  s/ dados".to_string(), Color::DarkGray),
            };
            lines.push(Line::from(vec![
                Span::styled(
                    format!("  [{}] ", y.ano),
                    Style::default()
                        .fg(Color::Cyan)
                        .add_modifier(Modifier::BOLD),
                ),
                Span::styled(bar, Style::default().fg(bar_color)),
                Span::raw(format!(
                    " Rec.: {} | Desp.: {} | Próprias: {} | Pessoal: {} | NF: {}",
                    y.receitas_total_eur
                        .map(fmt_compact_eur)
                        .unwrap_or_else(|| "-".into()),
                    y.despesas_total_eur
                        .map(fmt_compact_eur)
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
                )),
            ]));
        }
        lines.push(Line::from(""));
    }

    if let Some(bm) = &a.benchmark_setor {
        push_benchmark_lines(&mut lines, bm);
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
        if let Some(s) = sig_opt {
            push_base_signals_lines(&mut lines, label, s);
        }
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
                    "{} de {} ({}) · {}",
                    fmt_int(sb.concursos_1_concorrente),
                    fmt_int(sb.total_concursos_com_dados),
                    fmt_pct(sb.pct_1_concorrente),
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
                    "{} de {} ({}) · {}",
                    fmt_int(sb.concursos_1_concorrente),
                    fmt_int(sb.total_concursos_com_dados),
                    fmt_pct(sb.pct_1_concorrente),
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
                    "{} ({}/{} · {}) com {} {}",
                    fmt_pct(c.quota_valor_pct),
                    fmt_int(c.num_contratos_parceiro),
                    fmt_int(c.total_contratos_papel),
                    fmt_eur(c.valor_parceiro),
                    c.contraparte_nif,
                    clean(&c.contraparte_nome)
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
                    clean(&cl.contraparte_nome)
                )),
            ]));
        }
        for d in ind.derrapagens_relevantes.iter().take(6) {
            let mut tags = Vec::new();
            if let (Some(dp), Some(pct)) = (d.delta_preco, d.delta_preco_pct) {
                tags.push(format!("{} ({})", fmt_eur_signed(dp), fmt_pct_signed(pct)));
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
                    clean(d.objeto.as_deref().unwrap_or("-"))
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
                .map(|q| format!(" ({})", fmt_pct(q)))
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
                Span::raw(format!(
                    "({}x) {}{fontes}",
                    fmt_int(partner.contagem),
                    clean(&partner.nome)
                )),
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
                    .map(|p| format!(" ({})", fmt_pct(p)))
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
                    Span::raw(format!("{}{pct} — {}", clean(&n.nome), n.rel_label_pt)),
                ]));
            }
        };
        push_group("Empresa-mãe direta", &grp.empresa_mae_direta);
        push_group("Empresa-mãe última", &grp.empresa_mae_ultima);
        if !grp.subsidiarias.is_empty() {
            let lbl = if grp.total_subsidiarias > grp.subsidiarias.len() as u64 {
                format!(
                    "Subsidiárias ({} de {})",
                    fmt_int(grp.subsidiarias.len() as u64),
                    fmt_int(grp.total_subsidiarias)
                )
            } else {
                format!("Subsidiárias ({})", fmt_int(grp.total_subsidiarias))
            };
            push_group(&lbl, &grp.subsidiarias);
        }
        push_group("Outras relações (fundos / sucursais)", &grp.outras_relacoes);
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
            fmt_int(st.total_entities),
            st.built_at.as_deref().unwrap_or("-")
        )),
        Line::from(""),
        section_header("Fontes ingeridas (dados.gov.pt, AT, UE, GLEIF, BdP & INE)"),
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
                "mantidas: {:>9} | rgpd: {:>7} | órfãos: {} | {}",
                fmt_int(s.rows_kept),
                fmt_int(s.rows_filtered_rgpd),
                s.orphans,
                clean(&s.entidade_oficial)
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
            " Fontes: dados.gov.pt, AT, Comissão Europeia, GLEIF, BdP & INE · Apenas pessoas coletivas e entidades públicas",
            Style::default().fg(Color::DarkGray),
        ))
    };

    let help = if app.focus == Focus::Search {
        " [PESQUISA] Enter/Esc: ir para resultados · Tab: separador seguinte · Ctrl+C: sair"
    } else {
        " /: pesquisar · ↑/↓/PgUp/PgDn: navegar · g/G: topo/fundo · Enter: scroll · 1-9,0/←/→: abas · a: papel BASE · e/c/r: JSON/CSV/HTML · ?: ajuda · q: sair"
    };
    let line2 = Line::from(Span::styled(help, Style::default().fg(Color::Cyan)));

    let footer = Paragraph::new(vec![line1, line2]);
    frame.render_widget(footer, area);
}

fn render_help_modal(frame: &mut Frame<'_>) {
    let area = frame.area();
    let w = area.width.saturating_sub(6).min(68);
    let h = area.height.saturating_sub(4).min(19);
    let x = area.x + (area.width.saturating_sub(w)) / 2;
    let y = area.y + (area.height.saturating_sub(h)) / 2;
    let popup = Rect {
        x,
        y,
        width: w,
        height: h,
    };

    let rows = vec![
        Line::from(Span::styled(
            "Navegação & Pesquisa",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from("  /                  Focar pesquisa por NIF ou nome (FTS5)"),
        Line::from("  Enter              Alternar foco entre Resultados e Detalhe (scroll)"),
        Line::from("  ↑/↓  ou  j/k       Mover seleção (Resultados) ou rolar (Detalhe)"),
        Line::from("  PgUp / PgDn        Saltar 10 resultados ou 12 linhas no detalhe"),
        Line::from("  g/Home · G/End     Ir para o topo ou fundo"),
        Line::from(""),
        Line::from(Span::styled(
            "Separadores & Ações",
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from("  1–9, 0  ou  ←/→    Alternar separadores (Resumo → Fontes)"),
        Line::from("  a                  Alternar Adjudicatário / Adjudicante (na aba BASE)"),
        Line::from("  e / c / r          Exportar JSON completo / CSV / Relatório HTML/PDF"),
        Line::from("  ? / Esc / q        Abrir/fechar esta ajuda · q ou Ctrl+C para sair"),
    ];

    frame.render_widget(Clear, popup);
    let modal = Paragraph::new(rows).wrap(Wrap { trim: false }).block(
        Block::default()
            .borders(Borders::ALL)
            .border_type(BorderType::Rounded)
            .border_style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .title(" Ajuda — Atalhos da TUI (Esc ou ? para fechar) "),
    );
    frame.render_widget(modal, popup);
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
            contexto: None,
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
            financas_municipais: Some(IneFinancasMunicipaisSummary {
                dico: "0310".into(),
                municipio_nome: "Terras de Bouro".into(),
                ultimo_ano: 2025,
                ultimo: IneFinancasMunicipaisAno {
                    ano: 2025,
                    receitas_total_eur: Some(15_000_000.0),
                    receitas_correntes_eur: None,
                    receitas_capital_eur: None,
                    imi_eur: Some(1_000_000.0),
                    imt_eur: Some(500_000.0),
                    iuc_eur: Some(100_000.0),
                    derrama_eur: None,
                    despesas_total_eur: Some(14_000_000.0),
                    despesas_correntes_eur: None,
                    despesas_pessoal_eur: None,
                    despesas_capital_eur: None,
                    investimento_bens_cap_eur: None,
                    receitas_proprias_pct: Some(45.2),
                    despesas_pessoal_pct: Some(28.4),
                    racio_rec_desp_nf_pct: Some(102.1),
                    peso_impostos_pct: Some(22.0),
                    receita_nf_por_habitante_eur: Some(2100.0),
                },
                evolucao_anual: vec![IneFinancasMunicipaisAno {
                    ano: 2025,
                    receitas_total_eur: Some(15_000_000.0),
                    receitas_correntes_eur: None,
                    receitas_capital_eur: None,
                    imi_eur: None,
                    imt_eur: None,
                    iuc_eur: None,
                    derrama_eur: None,
                    despesas_total_eur: Some(14_000_000.0),
                    despesas_correntes_eur: None,
                    despesas_pessoal_eur: None,
                    despesas_capital_eur: None,
                    investimento_bens_cap_eur: None,
                    receitas_proprias_pct: Some(45.2),
                    despesas_pessoal_pct: Some(28.4),
                    racio_rec_desp_nf_pct: Some(102.1),
                    peso_impostos_pct: Some(22.0),
                    receita_nf_por_habitante_eur: Some(2100.0),
                }],
            }),
            pt2030: Pt2030Summary {
                total_operacoes: 1,
                entidade_valor_contratualizado_total: 100_000.0,
                entidade_fundo_aprovado_total: 50_000.0,
                entidade_fundo_executado_total: 20_000.0,
                entidade_fundo_pago_total: 10_000.0,
                operacoes: vec![Pt2030Operation {
                    aviso_codigo: None,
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
                    aviso_codigo: None,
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
            analise: EntityAnalytics {
                base_como_adjudicatario: Some(BaseProcurementSignals {
                    total_contratos: 20,
                    valor_total: 400_000.0,
                    ajustes_diretos_count: 8,
                    ajustes_diretos_pct: 40.0,
                    ajustes_diretos_valor_pct: 25.0,
                    consultas_previas_count: 4,
                    consultas_previas_pct: 20.0,
                    consultas_previas_valor_pct: 25.0,
                    concursos_count: 6,
                    concursos_pct: 30.0,
                    concursos_valor_pct: 45.0,
                    variacao_media_vs_base_pct: Some(-12.4),
                    media_concorrentes: Some(2.8),
                    media_convidados: Some(3.0),
                    contratos_modificados_count: 2,
                    contratos_modificados_pct: 10.0,
                    contratos_ecologicos_count: 1,
                    contratos_ecologicos_pct: 5.0,
                    contratos_regime_especial_count: 0,
                    concentracao_top1_pct: Some(30.0),
                    concentracao_top3_pct: Some(60.0),
                }),
                benchmark_setor: Some(BpstatBenchmarkInfo {
                    cae_entidade: "11071".into(),
                    cae_cat_id: "11".into(),
                    setor_nome: "Indústria das bebidas".into(),
                    ano: 2024,
                    setor: BpstatSectorMetrics {
                        num_empresas: Some(850),
                        num_pessoas: None,
                        margem_ebitda_pct: Some(22.1),
                        margem_liquida_pct: Some(11.4),
                        autonomia_financeira_pct: Some(48.0),
                        endividamento_pct: Some(52.0),
                        rendibilidade_cp_pct: Some(18.5),
                        rendibilidade_ativo_pct: None,
                        peso_gastos_pessoal_pct: Some(19.2),
                        cobertura_gastos_fin: None,
                        custo_financiamento_pct: None,
                        financiamentos_ativo_pct: None,
                        prazo_medio_receb_dias: Some(50.0),
                        prazo_medio_pag_dias: Some(45.0),
                        pct_cp_negativo: None,
                        pct_rl_negativo: None,
                        pct_gastos_fin_gt_ebitda: None,
                        volume_negocios_medio_eur: Some(1_500_000.0),
                    },
                    media_nacional_snf: Some(BpstatSectorMetrics {
                        num_empresas: Some(450_000),
                        num_pessoas: None,
                        margem_ebitda_pct: Some(13.2),
                        margem_liquida_pct: Some(5.9),
                        autonomia_financeira_pct: Some(45.3),
                        endividamento_pct: Some(54.7),
                        rendibilidade_cp_pct: Some(9.1),
                        rendibilidade_ativo_pct: None,
                        peso_gastos_pessoal_pct: Some(17.0),
                        cobertura_gastos_fin: None,
                        custo_financiamento_pct: None,
                        financiamentos_ativo_pct: None,
                        prazo_medio_receb_dias: None,
                        prazo_medio_pag_dias: None,
                        pct_cp_negativo: None,
                        pct_rl_negativo: None,
                        pct_gastos_fin_gt_ebitda: None,
                        volume_negocios_medio_eur: Some(1_000_000.0),
                    }),
                    serie_historica: vec![],
                }),
                ..Default::default()
            },
            built_at: Some("2026-12-26T14:00:00Z".into()),
        };

        App::from_test_parts(
            "agua fastio".into(),
            vec![SearchHit {
                nif: "500391670".into(),
                kind: EntityKind::PessoaColetiva,
                nome_principal: "ÁGUA DO FASTIO, S.A.".into(),
                sede: Some("Terras de Bouro".into()),
                cae: Some("11071".into()),
                is_startup: true,
                is_consignacao_irs: false,
            }],
            Some(profile),
            DatabaseStatus {
                db_path: "/tmp/nifrs.sqlite".into(),
                db_size_bytes: 1_000_000,
                built_at: Some("2026-12-26T14:00:00Z".into()),
                total_entities: 347_966,
                sources: vec![
                    SourceSyncInfo {
                        fonte: "base_contratos_2024".into(),
                        entidade_oficial: "IMPIC".into(),
                        dataset_slug: String::new(),
                        resource_title: String::new(),
                        resource_url: String::new(),
                        license: "other-pd".into(),
                        last_modified: None,
                        sha256: None,
                        rows_total: 100,
                        rows_kept: 100,
                        rows_filtered_rgpd: 0,
                        orphans: 0,
                        synced_at: String::new(),
                    },
                    SourceSyncInfo {
                        fonte: "base_contratos_2026".into(),
                        entidade_oficial: "IMPIC".into(),
                        dataset_slug: String::new(),
                        resource_title: String::new(),
                        resource_url: String::new(),
                        license: "other-pd".into(),
                        last_modified: None,
                        sha256: None,
                        rows_total: 100,
                        rows_kept: 100,
                        rows_filtered_rgpd: 0,
                        orphans: 0,
                        synced_at: String::new(),
                    },
                ],
            },
        )
    }

    #[test]
    fn renders_all_ten_tabs_headlessly_in_narrow_and_wide_terminals_with_help_modal() {
        let mut app = sample_app();
        // 2024 e 2026 sem 2025 não deve ser colapsado como intervalo contínuo
        assert_eq!(app.base_period_label(), "2024, 2026");

        for (w, h) in [(80, 24), (140, 40)] {
            let backend = TestBackend::new(w, h);
            let mut terminal = Terminal::new(backend).unwrap();

            for tab in DetailTab::ALL {
                app.tab = tab;
                terminal.draw(|f| render(f, &app)).unwrap();
            }

            // Verifica também alternância de papel no Portal BASE e modal de ajuda
            app.tab = DetailTab::Base;
            app.base_role = BaseRoleFilter::Adjudicante;
            terminal.draw(|f| render(f, &app)).unwrap();

            app.show_help = true;
            terminal.draw(|f| render(f, &app)).unwrap();
            app.show_help = false;
        }
    }
}
