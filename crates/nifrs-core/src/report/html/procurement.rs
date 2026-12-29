use std::fmt::Write as _;

use super::escape_html;
use crate::query::{BaseProcurementSignals, ProcurementIndicators};
use crate::report::formatting::{
    fmt_dec1, fmt_eur, fmt_eur_signed, fmt_int, fmt_pct, fmt_pct_signed,
};

pub(super) fn write_html_base_signals(out: &mut String, heading: &str, s: &BaseProcurementSignals) {
    let _ = writeln!(out, "<h3>{}</h3>", escape_html(heading));

    // Barra SVG empilhada: distribuição por contagem e (quando há valor > 0) por valor
    let has_monetary = s.valor_total.is_finite() && s.valor_total > 0.005;
    let other_cnt_pct =
        (100.0 - s.ajustes_diretos_pct - s.consultas_previas_pct - s.concursos_pct).max(0.0);
    let other_val_pct = if has_monetary {
        (100.0
            - s.ajustes_diretos_valor_pct
            - s.consultas_previas_valor_pct
            - s.concursos_valor_pct)
            .max(0.0)
    } else {
        0.0
    };

    let bar_w = 560.0_f64;
    let draw_row = |y: f64, label: &str, ad: f64, cp: f64, cc: f64, ot: f64| -> String {
        let sum = (ad + cp + cc + ot).max(1.0);
        let w1 = bar_w * (ad / sum);
        let w2 = bar_w * (cp / sum);
        let w3 = bar_w * (cc / sum);
        let w4 = (bar_w - w1 - w2 - w3).max(0.0);
        let x0 = 96.0;
        let x1 = x0 + w1;
        let x2 = x1 + w2;
        let x3 = x2 + w3;
        let mut segs = String::new();
        if w1 > 0.05 {
            let _ = write!(
                segs,
                r##"<rect x="{x0:.1}" y="{y:.1}" width="{w1:.1}" height="8" rx="1.5" fill="#52525b"/>"##
            );
        }
        if w2 > 0.05 {
            let _ = write!(
                segs,
                r##"<rect x="{x1:.1}" y="{y:.1}" width="{w2:.1}" height="8" fill="#a1a1aa"/>"##
            );
        }
        if w3 > 0.05 {
            let _ = write!(
                segs,
                r##"<rect x="{x2:.1}" y="{y:.1}" width="{w3:.1}" height="8" fill="#0a0a0b"/>"##
            );
        }
        if w4 > 0.05 {
            let _ = write!(
                segs,
                r##"<rect x="{x3:.1}" y="{y:.1}" width="{w4:.1}" height="8" rx="1.5" fill="#d4d4d8"/>"##
            );
        }
        format!(
            r##"<text x="0" y="{yt:.1}" font-size="10.5" fill="#52525b" font-weight="500">{lbl}</text>
<rect x="{x0:.1}" y="{y:.1}" width="{bar_w:.1}" height="8" rx="4" fill="#f4f4f5"/>
{segs}"##,
            yt = y + 7.5,
            lbl = escape_html(label),
        )
    };

    let val_row_svg = if has_monetary {
        draw_row(
            22.0,
            "Valor (€)",
            s.ajustes_diretos_valor_pct,
            s.consultas_previas_valor_pct,
            s.concursos_valor_pct,
            other_val_pct,
        )
    } else {
        r##"<text x="0" y="29.5" font-size="10.5" fill="#52525b" font-weight="500">Valor (€)</text>
<rect x="96.0" y="22.0" width="560.0" height="8" rx="4" fill="#fafafa" stroke="#d4d4d8" stroke-dasharray="3,2"/>
<text x="376.0" y="29.0" text-anchor="middle" font-size="9" fill="#71717a">Distribuição monetária indisponível (sem valor publicado)</text>"##
            .to_string()
    };
    let fmt_val_share = |pct: f64| -> String {
        if has_monetary {
            format!("{} €", fmt_pct(pct))
        } else {
            "indisp. €".to_string()
        }
    };

    let _ = writeln!(
        out,
        r#"<div class="chart-box">
  <div class="chart-title">
    <span>Distribuição por tipo de procedimento</span>
    <span>{} contratos · {}</span>
  </div>
  <svg class="svg-full" viewBox="0 0 660 36" role="img" aria-label="Distribuição de procedimentos Portal BASE">
    {}
    {}
  </svg>
  <div class="legend">
    <span class="legend-item"><span class="swatch" style="background:#0a0a0b"></span>Concursos: {} ({} · {})</span>
    <span class="legend-item"><span class="swatch" style="background:#52525b"></span>Ajuste direto: {} ({} · {})</span>
    <span class="legend-item"><span class="swatch" style="background:#a1a1aa"></span>Consulta prévia: {} ({} · {})</span>
    <span class="legend-item"><span class="swatch" style="background:#d4d4d8"></span>Outros: {} ({})</span>
  </div>
</div>"#,
        fmt_int(s.total_contratos),
        escape_html(&fmt_eur(s.valor_total)),
        draw_row(
            4.0,
            "Contratos",
            s.ajustes_diretos_pct,
            s.consultas_previas_pct,
            s.concursos_pct,
            other_cnt_pct
        ),
        val_row_svg,
        escape_html(&fmt_pct(s.concursos_pct)),
        fmt_int(s.concursos_count),
        escape_html(&fmt_val_share(s.concursos_valor_pct)),
        escape_html(&fmt_pct(s.ajustes_diretos_pct)),
        fmt_int(s.ajustes_diretos_count),
        escape_html(&fmt_val_share(s.ajustes_diretos_valor_pct)),
        escape_html(&fmt_pct(s.consultas_previas_pct)),
        fmt_int(s.consultas_previas_count),
        escape_html(&fmt_val_share(s.consultas_previas_valor_pct)),
        escape_html(&fmt_pct(other_cnt_pct)),
        escape_html(&fmt_val_share(other_val_pct)),
    );

    // Métricas complementares em cartões limpos
    let mut extras: Vec<(&str, String, String)> = Vec::new();
    if let Some(v) = s.variacao_media_vs_base_pct {
        extras.push((
            "Var. média vs. base",
            fmt_pct_signed(v),
            "Preço contratual face ao preço base".into(),
        ));
    }
    if s.media_concorrentes.is_some() || s.media_convidados.is_some() {
        let mc = s
            .media_concorrentes
            .map(fmt_dec1)
            .unwrap_or_else(|| "—".into());
        let mv = s
            .media_convidados
            .map(fmt_dec1)
            .unwrap_or_else(|| "—".into());
        extras.push((
            "Concorrentes / Convidados",
            format!("{mc} / {mv}"),
            "Média por procedimento com dados".into(),
        ));
    }
    if s.contratos_modificados_count > 0 {
        extras.push((
            "Contratos modificados",
            fmt_pct(s.contratos_modificados_pct),
            format!("{} contratos", fmt_int(s.contratos_modificados_count)),
        ));
    }
    if s.contratos_ecologicos_count > 0 {
        extras.push((
            "Contratos ecológicos",
            fmt_pct(s.contratos_ecologicos_pct),
            format!("{} contratos", fmt_int(s.contratos_ecologicos_count)),
        ));
    }
    if let Some(t1) = s.concentracao_top1_pct {
        let val = match s.concentracao_top3_pct {
            Some(t3) => format!("{} / {}", fmt_pct(t1), fmt_pct(t3)),
            None => fmt_pct(t1),
        };
        extras.push((
            "Concentração Top-1 / Top-3",
            val,
            "Quota do valor nos principais parceiros".into(),
        ));
    }
    if !extras.is_empty() {
        let _ = writeln!(out, r#"<div class="kpi-grid">"#);
        for (lbl, val, sub) in extras {
            let _ = writeln!(
                out,
                r#"  <div class="kpi-card"><div class="kpi-label">{}</div><div class="kpi-val">{}</div><div class="kpi-sub">{}</div></div>"#,
                escape_html(lbl),
                escape_html(&val),
                escape_html(&sub),
            );
        }
        let _ = writeln!(out, "</div>");
    }
}

pub(super) fn write_html_procurement_indicators(out: &mut String, ind: &ProcurementIndicators) {
    let _ = writeln!(
        out,
        "<h3>Indicadores Objetivos de Contratação Pública (Portal BASE)</h3>"
    );
    let _ = writeln!(
        out,
        r#"<div class="callout"><strong>Nota metodológica:</strong> os indicadores abaixo refletem exclusivamente padrões factuais nos registos públicos do Portal BASE e não constituem juízo de ilegalidade ou irregularidade.</div>"#
    );

    let mut alerts: Vec<(String, String)> = Vec::new();
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicatario {
        alerts.push((
            "Concursos 1 concorrente · Adjudicatário".into(),
            format!(
                "{} de {} ({}) · {}",
                fmt_int(sb.concursos_1_concorrente),
                fmt_int(sb.total_concursos_com_dados),
                fmt_pct(sb.pct_1_concorrente),
                fmt_eur(sb.valor_1_concorrente),
            ),
        ));
    }
    if let Some(sb) = &ind.concursos_concorrente_unico_adjudicante {
        alerts.push((
            "Concursos 1 concorrente · Adjudicante".into(),
            format!(
                "{} de {} ({}) · {}",
                fmt_int(sb.concursos_1_concorrente),
                fmt_int(sb.total_concursos_com_dados),
                fmt_pct(sb.pct_1_concorrente),
                fmt_eur(sb.valor_1_concorrente),
            ),
        ));
    }
    for c in &ind.concentracoes_elevadas {
        alerts.push((
            format!("Concentração elevada ({})", c.papel_entidade),
            format!(
                "{} ({} de {} contr. · {}) com {} — {}",
                fmt_pct(c.quota_valor_pct),
                fmt_int(c.num_contratos_parceiro),
                fmt_int(c.total_contratos_papel),
                fmt_eur(c.valor_parceiro),
                c.contraparte_nif,
                c.contraparte_nome,
            ),
        ));
    }
    if !alerts.is_empty() {
        let _ = writeln!(out, r#"<div class="alert-grid">"#);
        for (title, body) in alerts {
            let _ = writeln!(
                out,
                r#"  <div class="alert-card"><strong>{}</strong><span>{}</span></div>"#,
                escape_html(&title),
                escape_html(&body),
            );
        }
        let _ = writeln!(out, "</div>");
    }

    if !ind.ajustes_diretos_acima_limiar.is_empty() {
        let _ = writeln!(
            out,
            "<h3>Ajustes Diretos Sucessivos Acima do Limiar CCP (Soma Anual)</h3><table><thead><tr><th>Ano</th><th>Papel</th><th>Contraparte</th><th>Categoria</th><th class=\"num\">Contratos</th><th class=\"num\">Soma Anual</th></tr></thead><tbody>"
        );
        for cl in &ind.ajustes_diretos_acima_limiar {
            let cat = if cl.categoria == "empreitada" {
                "Empreitada (>30k €)"
            } else {
                "Bens/Serv. (>20k €)"
            };
            let _ = writeln!(
                out,
                "<tr><td class=\"mono nowrap\">{}</td><td class=\"nowrap\">{}</td><td class=\"desc\"><span class=\"mono nowrap\">{}</span> {}</td><td class=\"nowrap\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td></tr>",
                cl.ano,
                escape_html(&cl.papel_entidade),
                escape_html(&cl.contraparte_nif),
                escape_html(&cl.contraparte_nome),
                cat,
                fmt_int(cl.num_contratos),
                escape_html(&fmt_eur(cl.valor_total)),
            );
        }
        let _ = writeln!(out, "</tbody></table>");
    }

    if !ind.derrapagens_relevantes.is_empty() {
        let _ = writeln!(
            out,
            "<h3>Modificações com Derrapagem Relevante (Δ Preço ≥ +25% ou Δ Prazo ≥ +180d)</h3><table><thead><tr><th>Contrato</th><th>Ano</th><th>Papel</th><th class=\"num\">Δ Preço</th><th class=\"num\">Δ Prazo</th><th>Objeto</th></tr></thead><tbody>"
        );
        for d in &ind.derrapagens_relevantes {
            let dp = match (d.delta_preco, d.delta_preco_pct) {
                (Some(v), Some(pct)) => {
                    format!("{} ({})", fmt_eur_signed(v), fmt_pct_signed(pct))
                }
                (Some(v), None) => fmt_eur_signed(v),
                _ => "-".into(),
            };
            let dd = d
                .delta_prazo_dias
                .map(|x| format!("{x:+}d"))
                .unwrap_or_else(|| "-".into());
            let _ = writeln!(
                out,
                "<tr><td class=\"mono nowrap\">#{}</td><td class=\"mono nowrap\">{}</td><td class=\"nowrap\">{}</td><td class=\"num\">{}</td><td class=\"num\">{}</td><td class=\"desc\">{}</td></tr>",
                escape_html(&d.id_contrato),
                escape_html(&d.ano.map(|x| x.to_string()).unwrap_or_else(|| "-".into())),
                escape_html(&d.papel_entidade),
                escape_html(&dp),
                escape_html(&dd),
                escape_html(d.objeto.as_deref().unwrap_or("-")),
            );
        }
        let _ = writeln!(out, "</tbody></table>");
    }
}
