use nifrs_core::query::{BaseProcurementSignals, BpstatBenchmarkInfo, EntityProfile};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::{clean, section_header};
use crate::format::{
    fmt_bar, fmt_compact_eur, fmt_dec1, fmt_eur, fmt_eur_signed, fmt_int, fmt_pct, fmt_pct_signed,
};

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

pub(super) fn build_analise_lines(p: &EntityProfile) -> Vec<Line<'static>> {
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
