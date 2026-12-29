use std::fmt::Write as _;

use super::escape_html;
use crate::query::{BpstatBenchmarkInfo, IneFinancasMunicipaisSummary};
use crate::report::formatting::{fmt_compact_eur, fmt_dec1, fmt_eur, fmt_int, fmt_pct};

pub(super) fn write_html_financas_municipais(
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

pub(super) fn write_html_benchmark(out: &mut String, bm: &BpstatBenchmarkInfo) {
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
