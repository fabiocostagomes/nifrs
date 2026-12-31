mod analytics;
mod base;
mod benefits;
mod funds;
mod summary;

use std::borrow::Cow;

use nifrs_core::nif::sanitize_cp1252_cow;
use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Borders, Clear, List, ListItem, ListState, Paragraph, Scrollbar,
    ScrollbarOrientation, ScrollbarState, Tabs, Wrap,
};

use analytics::build_analise_lines;
use base::build_base_lines;
use benefits::{build_bf_lines, build_igf_lines};
use funds::{build_eu_fts_lines, build_prr_lines, build_pt2020_lines, build_pt2030_lines};
use summary::build_resumo_lines;

use crate::format::{fmt_bar, fmt_compact_eur, fmt_int, fmt_mb, fmt_pct};
use crate::tui::app::{App, DetailTab, Focus};

fn clean(s: &str) -> Cow<'_, str> {
    sanitize_cp1252_cow(s)
}

pub fn render(frame: &mut Frame<'_>, app: &App) {
    if let Some(operations) = &app.operations {
        operations.render(frame);
        return;
    }
    if let Some(plan) = app.planner.as_ref().filter(|plan| plan.visible) {
        plan.render(
            frame,
            app.status
                .sources
                .iter()
                .any(|s| s.fonte == "pt2020_beneficiarios"),
        );
        return;
    }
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
            "Introduza um NIF de 9 dígitos ou nome de empresa/entidade pública.\n\nAtalhos principais:\n  F2       Avisos previstos\n  F4       Operações por NIF ou código\n  /        Pesquisar\n  1..9, 0  Separadores\n  a        Papel Portal BASE\n  g / G    Topo / Fundo\n  e / c / r JSON / CSV / Relatório HTML\n  ?        Ver todos os atalhos"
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
        " F2 Avisos previstos · F4 Operações · Enter Resultados · Tab Abas · Ctrl+C Sair"
    } else {
        " F2 Plano · F3 Avisos do NIF · F4 Operações · / Pesquisar · Enter Foco · ? · q"
    };
    let line2 = Line::from(Span::styled(help, Style::default().fg(Color::Cyan)));

    let footer = Paragraph::new(vec![line1, line2]);
    frame.render_widget(footer, area);
}

fn render_help_modal(frame: &mut Frame<'_>) {
    let area = frame.area();
    let w = area.width.saturating_sub(6).min(68);
    let h = area.height.saturating_sub(4).min(20);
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
        Line::from("  F2                 Alternar entre avisos previstos e entidades"),
        Line::from("  F3                 Cruzar a entidade selecionada com o plano"),
        Line::from("  F4                 Operações da ficha ou pesquisa por código"),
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
mod tests;
