use std::fmt::Write as _;
use std::sync::OnceLock;

use super::escape_html;
use crate::query::EntityProfile;
use crate::report::formatting::{
    fmt_compact_eur, fmt_compact_eur_signed, fmt_int, fmt_pct, format_gleif_address,
    format_year_range,
};

const DM_SANS_LATIN_WOFF2: &[u8] = include_bytes!("../../../assets/dm-sans-latin.woff2");

fn dm_sans_font_face_css() -> &'static str {
    static CSS: OnceLock<String> = OnceLock::new();
    CSS.get_or_init(|| {
        let b64 = encode_base64(DM_SANS_LATIN_WOFF2);
        format!(
            "@font-face{{font-family:'DM Sans';font-style:normal;font-weight:400 700;font-display:swap;src:url(data:font/woff2;base64,{b64}) format('woff2');}}"
        )
    })
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(TABLE[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(TABLE[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub(super) fn write_html_header(out: &mut String, p: &EntityProfile) {
    let title = format!("{} (NIF {}) — Dossiê nifrs", p.nome_principal, p.nif);
    let snapshot_date = p
        .built_at
        .as_deref()
        .map(|s| s.get(..10).unwrap_or(s))
        .unwrap_or("—");

    let _ = writeln!(
        out,
        r#"<!doctype html>
<html lang="pt-PT">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{}</title>
<style>
  {}
  @page {{ size: A4; margin: 14mm 13mm 15mm 13mm; }}
  :root {{
    --ink: #0a0a0b;
    --secondary: #48484f;
    --muted: #636369;
    --subtle: #a1a1aa;
    --line: #e4e4e7;
    --edge: #d4d4d8;
    --bg: #ffffff;
    --tint: #fafafa;
    --bar-1: #0a0a0b;
    --bar-2: #52525b;
    --bar-3: #a1a1aa;
    --bar-4: #d4d4d8;
    --danger: #b91c1c;
    --sans: "DM Sans", "SF Pro Display", "Inter", "Adwaita Sans", "Helvetica Neue", -apple-system, sans-serif;
    --mono: ui-monospace, "SFMono-Regular", Menlo, Consolas, monospace;
  }}
  * {{ box-sizing: border-box; }}
  html {{ background: #f4f4f5; }}
  body {{
    font-family: var(--sans);
    color: var(--ink);
    background: var(--bg);
    margin: 24px auto;
    max-width: 960px;
    padding: 0;
    line-height: 1.5;
    font-size: 13px;
    font-variant-numeric: tabular-nums;
    border-top: 2px solid var(--ink);
    box-shadow: 0 1px 2px rgba(0, 0, 0, 0.05), 0 16px 40px rgba(0, 0, 0, 0.05);
    -webkit-font-smoothing: antialiased;
    -webkit-print-color-adjust: exact;
    print-color-adjust: exact;
  }}
  .wrap {{ padding: 30px 36px 32px; }}
  header {{
    padding-bottom: 18px;
    margin-bottom: 20px;
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 16px;
    flex-wrap: wrap;
  }}
  .eyebrow {{
    font-size: 10px;
    font-weight: 500;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
    margin-bottom: 6px;
  }}
  h1 {{
    margin: 0 0 6px;
    font-size: 26px;
    font-weight: 500;
    line-height: 1.15;
    letter-spacing: -0.03em;
    color: var(--ink);
  }}
  h2 {{
    font-size: 14px;
    font-weight: 600;
    letter-spacing: -0.015em;
    margin: 28px 0 10px;
    padding-bottom: 6px;
    border-bottom: 1px solid var(--ink);
    color: var(--ink);
    display: flex;
    align-items: baseline;
    gap: 8px;
    break-after: avoid;
    page-break-after: avoid;
  }}
  .sec-num {{
    font-size: 11px;
    font-weight: 500;
    color: var(--muted);
    letter-spacing: 0.03em;
  }}
  h3 {{
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    margin: 20px 0 8px;
    color: var(--secondary);
    break-after: avoid;
    page-break-after: avoid;
  }}
  p {{ margin: 6px 0; }}
  .meta-line {{
    font-size: 12px;
    color: var(--secondary);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
  }}
  .meta-line .sep {{ color: var(--subtle); }}
  .meta-tag {{
    font-size: 11px;
    font-weight: 500;
    color: var(--ink);
    border: 1px solid var(--edge);
    border-radius: 999px;
    padding: 0 7px;
    line-height: 1.55;
  }}
  .mono {{ font-family: var(--mono); font-variant-numeric: tabular-nums; }}
  .nowrap {{ white-space: nowrap; }}
  .num {{ text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }}
  .muted {{ color: var(--muted); }}
  .small {{ font-size: 11px; color: var(--muted); }}
  .print-btn {{
    padding: 7px 14px;
    border: 1px solid var(--ink);
    background: var(--ink);
    color: #fff;
    border-radius: 7px;
    cursor: pointer;
    font-family: inherit;
    font-size: 12px;
    font-weight: 500;
    white-space: nowrap;
  }}
  .print-btn:hover {{ background: #27272a; border-color: #27272a; }}

  /* Architectural Executive KPI strip (zero colored top borders) */
  .kpi-grid {{
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    margin: 0 0 22px;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .kpi-card {{
    padding: 13px 14px;
    border-right: 1px solid var(--line);
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .kpi-card:first-child {{ padding-left: 0; }}
  .kpi-card:last-child {{ border-right: none; padding-right: 0; }}
  .kpi-label {{
    font-size: 10.5px;
    font-weight: 500;
    color: var(--muted);
    margin-bottom: 5px;
  }}
  .kpi-val {{
    font-size: 20px;
    font-weight: 500;
    letter-spacing: -0.03em;
    line-height: 1.15;
    color: var(--ink);
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }}
  .kpi-sub {{
    margin-top: 4px;
    font-size: 11px;
    color: var(--muted);
    line-height: 1.35;
  }}

  /* Meta grid */
  .meta-grid {{
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(215px, 1fr));
    gap: 8px 20px;
    padding: 0 0 16px;
    border-bottom: 1px solid var(--line);
    margin: 0 0 18px;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .meta-item dt {{
    font-size: 10px;
    font-weight: 500;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
  }}
  .meta-item dd {{ margin: 2px 0 0; font-size: 12px; color: var(--ink); overflow-wrap: break-word; }}

  /* Tables */
  table {{ width: 100%; border-collapse: collapse; margin: 6px 0 16px; font-size: 12.5px; }}
  thead {{ display: table-header-group; }}
  tfoot {{ display: table-footer-group; }}
  tr {{ break-inside: avoid; page-break-inside: avoid; }}
  th, td {{ border-bottom: 1px solid var(--line); padding: 7px 8px; text-align: left; vertical-align: top; }}
  tr > :first-child {{ padding-left: 0; }}
  tr > :last-child {{ padding-right: 0; }}
  th {{
    font-size: 10px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    border-bottom: 1px solid var(--edge);
    white-space: nowrap;
    padding-top: 4px;
    padding-bottom: 7px;
  }}
  td.desc {{ overflow-wrap: break-word; word-break: normal; }}

  /* Subtle methodology note & charts */
  .callout {{
    border-left: 1.5px solid var(--secondary);
    padding: 4px 0 4px 12px;
    font-size: 11.5px;
    color: var(--secondary);
    margin: 8px 0 14px;
    break-inside: avoid;
    page-break-inside: avoid;
    break-after: avoid;
    page-break-after: avoid;
  }}
  .chart-box {{
    border-top: 1px solid var(--line);
    border-bottom: 1px solid var(--line);
    padding: 12px 0;
    margin: 8px 0 16px;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .chart-title {{
    font-size: 10.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--muted);
    margin-bottom: 10px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }}
  .legend {{
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    font-size: 11px;
    color: var(--secondary);
    margin-top: 8px;
  }}
  .legend-item {{ display: inline-flex; align-items: center; gap: 5px; white-space: nowrap; }}
  .swatch {{ width: 8px; height: 8px; border-radius: 2px; display: inline-block; flex: none; }}
  .mini-bar-wrap {{
    display: inline-flex;
    align-items: center;
    gap: 7px;
    justify-content: flex-end;
    white-space: nowrap;
  }}
  .mini-track {{
    width: 48px;
    height: 3.5px;
    background: var(--line);
    border-radius: 99px;
    overflow: hidden;
    display: inline-block;
    vertical-align: middle;
  }}
  .mini-fill {{
    height: 100%;
    background: var(--ink);
    border-radius: 99px;
    display: block;
  }}
  .alert-grid {{
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    gap: 10px;
    margin: 8px 0 14px;
    break-inside: avoid;
    page-break-inside: avoid;
  }}
  .alert-card {{
    border: 1px solid var(--line);
    border-left: 2px solid var(--ink);
    padding: 9px 12px;
    font-size: 12px;
    break-inside: avoid;
  }}
  .alert-card strong {{ display: block; font-size: 10.5px; font-weight: 600; color: var(--ink); text-transform: uppercase; letter-spacing: 0.04em; margin-bottom: 3px; }}
  .svg-full {{ width: 100%; height: auto; display: block; }}

  footer {{
    margin-top: 26px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
    font-size: 10.5px;
    color: var(--muted);
    display: flex;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 6px 16px;
    break-inside: avoid;
  }}

  @media (max-width: 720px) {{
    body {{ margin: 0; box-shadow: none; }}
    .wrap {{ padding: 18px 16px 24px; }}
    table {{ font-size: 11.5px; }}
    th, td {{ padding: 5px 5px; }}
    .kpi-card {{ border-right: none; padding: 10px 0; border-bottom: 1px solid var(--line); }}
    .kpi-card:last-child {{ border-bottom: none; }}
  }}
  @media print {{
    html {{ background: #ffffff; }}
    body {{
      margin: 0;
      max-width: none;
      box-shadow: none;
      font-size: 10.5px;
      line-height: 1.44;
    }}
    .wrap {{ padding: 10px 0 0; }}
    .no-print {{ display: none !important; }}
    header {{ break-after: avoid; page-break-after: avoid; padding-bottom: 10px; margin-bottom: 14px; }}
    h1 {{ font-size: 20px; }}
    h2 {{ font-size: 12.5px; margin: 18px 0 7px; }}
    h3 {{ font-size: 10.5px; margin: 12px 0 6px; }}
    table {{ font-size: 10px; margin: 4px 0 10px; }}
    th, td {{ padding: 4.5px 6px; }}
    .kpi-grid {{ grid-template-columns: repeat(auto-fit, minmax(135px, 1fr)); margin-bottom: 14px; }}
    .kpi-card {{ padding: 8px 10px; }}
    .kpi-val {{ font-size: 15px; }}
    .chart-box {{ padding: 9px 0; margin: 6px 0 10px; }}
  }}
</style>
</head>
<body>
<div class="wrap">
<header>
  <div>
    <div class="eyebrow">nifrs v{} · Dossiê Oficial de Entidade · Portugal · {}</div>
    <h1>{}</h1>
    <div class="meta-line">
      <span>NIF {}</span><span class="sep">·</span><span>{}</span>"#,
        escape_html(&title),
        dm_sans_font_face_css(),
        escape_html(crate::VERSION),
        escape_html(snapshot_date),
        escape_html(&p.nome_principal),
        escape_html(&p.nif),
        escape_html(p.kind.label_pt()),
    );

    if let Some(cae) = &p.cae {
        let _ = writeln!(
            out,
            r#"      <span class="sep">·</span><span>CAE {}</span>"#,
            escape_html(cae)
        );
    }
    if let Some(sede) = &p.sede {
        let _ = writeln!(
            out,
            r#"      <span class="sep">·</span><span>{}</span>"#,
            escape_html(sede)
        );
    }
    if let Some(pme) = p.pme {
        let _ = writeln!(
            out,
            r#"      <span class="sep">·</span><span>{}</span>"#,
            if pme { "PME" } else { "Não PME" }
        );
    }
    if let Some(g) = &p.gleif {
        let _ = writeln!(
            out,
            r#"      <span class="sep">·</span><span class="mono">LEI {}</span>"#,
            escape_html(&g.lei)
        );
    }
    if let Some(st) = &p.startup {
        let _ = writeln!(
            out,
            r#"      <span class="meta-tag">{}</span>"#,
            escape_html(&st.estatuto)
        );
    }
    if let Some(c) = &p.consignacao_irs {
        let lbl = if c.ativo_ultimo_ano_disponivel {
            format!("Consignação IRS/IVA ({})", c.ultimo_ano)
        } else {
            format!("Consignação IRS/IVA (até {})", c.ultimo_ano)
        };
        let _ = writeln!(
            out,
            r#"      <span class="meta-tag">{}</span>"#,
            escape_html(&lbl)
        );
    }

    let _ = writeln!(
        out,
        r#"    </div>
  </div>
  <button class="print-btn no-print" onclick="window.print()">Imprimir / Guardar PDF</button>
</header>"#
    );

    // Executive KPI Strip (Página 1)
    write_html_hero_kpis(out, p);

    // Metadados adicionais (GLEIF / morada / nomes alternativos)
    let mut extras = p.detalhes_identidade();
    if let Some(g) = &p.gleif {
        if let Some(st) = &g.entity_status {
            extras.push(("Estado GLEIF", st.clone()));
        }
        if let Some(addr) = format_gleif_address(g) {
            extras.push(("Morada Legal (GLEIF)", addr));
        }
        if let Some(bic) = &g.bic {
            extras.push(("BIC (SWIFT)", bic.clone()));
        }
    }
    if let Some(c) = &p.consignacao_irs {
        extras.push((
            "Anos Consignação IRS/IVA",
            format_year_range(&c.anos_autorizados),
        ));
    }
    if !p.nomes_alternativos.is_empty() {
        extras.push(("Nomes Alternativos", p.nomes_alternativos.join(" ; ")));
    }
    if !extras.is_empty() {
        let _ = writeln!(out, r#"<dl class="meta-grid">"#);
        for (k, v) in extras {
            let _ = writeln!(
                out,
                r#"  <div class="meta-item"><dt>{}</dt><dd>{}</dd></div>"#,
                escape_html(k),
                escape_html(&v)
            );
        }
        let _ = writeln!(out, "</dl>");
    }
}

fn write_html_hero_kpis(out: &mut String, p: &EntityProfile) {
    struct KpiCard {
        label: String,
        value: String,
        sub: String,
        tone: &'static str,
    }
    let mut cards: Vec<KpiCard> = Vec::new();

    // 1. Portal BASE (papel dominante histórico ou período)
    let base_hist = p.portal_base.resumo_historico.as_ref();
    let (adj_n, adj_v, buy_n, buy_v) = match base_hist {
        Some(h) => (
            h.tot_adjudicatario,
            h.tot_valor_adjudicatario,
            h.tot_adjudicante,
            h.tot_valor_adjudicante,
        ),
        None => (
            p.portal_base.como_adjudicatario.total_no_periodo,
            p.portal_base
                .como_adjudicatario
                .valor_total_contratos_no_periodo,
            p.portal_base.como_adjudicante.total_no_periodo,
            p.portal_base
                .como_adjudicante
                .valor_total_contratos_no_periodo,
        ),
    };
    if buy_n > 0 || adj_n > 0 {
        if buy_v >= adj_v && buy_n > 0 {
            let mut sub = format!("{} contratos", fmt_int(buy_n));
            if adj_n > 0 {
                let _ = write!(sub, " · Forn.: {}", fmt_compact_eur(adj_v));
            }
            cards.push(KpiCard {
                label: "Portal BASE · Adjudicante".into(),
                value: fmt_compact_eur(buy_v),
                sub,
                tone: "blue",
            });
        } else {
            let mut sub = format!("{} contratos", fmt_int(adj_n));
            if buy_n > 0 {
                let _ = write!(sub, " · Comp.: {}", fmt_compact_eur(buy_v));
            }
            cards.push(KpiCard {
                label: "Portal BASE · Adjudicatário".into(),
                value: fmt_compact_eur(adj_v),
                sub,
                tone: "blue",
            });
        }
    }

    // 2. Fundos Europeus acumulados (PRR Beneficiário Final + PT2030 + PT2020 + EU FTS)
    // Separa estritamente verbas recebidas como Beneficiário Final das verbas geridas como
    // Beneficiário Intermediário (docs/phase0-fontes.md) e nunca soma `contratualizacao`
    // limitada por `--limit` nos totais agregados.
    let prr_bf_total: f64 = p
        .prr
        .totais_por_papel
        .iter()
        .filter(|r| r.papel == "Beneficiário Final")
        .map(|r| r.valor_contratado)
        .sum();
    let prr_interm_total: f64 = p
        .prr
        .totais_por_papel
        .iter()
        .filter(|r| r.papel.contains("Intermediário"))
        .map(|r| r.valor_contratado)
        .sum();
    let prr_interm_proj: u64 = p
        .prr
        .totais_por_papel
        .iter()
        .filter(|r| r.papel.contains("Intermediário"))
        .map(|r| r.num_projetos)
        .sum();
    let eu_total = prr_bf_total
        + p.pt2030.entidade_fundo_aprovado_total
        + p.pt2020.apoio_aprovado_proporcional_estimado
        + p.eu_fts.montante_contratado_total;
    if eu_total > 0.0 {
        let mut parts: Vec<String> = Vec::new();
        if prr_bf_total > 0.0 {
            parts.push(format!(
                "PRR (Benef. Final) {}",
                fmt_compact_eur(prr_bf_total)
            ));
        }
        if p.pt2030.entidade_fundo_aprovado_total > 0.0 {
            parts.push(format!(
                "PT2030 {}",
                fmt_compact_eur(p.pt2030.entidade_fundo_aprovado_total)
            ));
        }
        if p.pt2020.apoio_aprovado_proporcional_estimado > 0.0 {
            parts.push(format!(
                "PT2020 {}",
                fmt_compact_eur(p.pt2020.apoio_aprovado_proporcional_estimado)
            ));
        }
        if p.eu_fts.montante_contratado_total > 0.0 {
            parts.push(format!(
                "UE FTS {}",
                fmt_compact_eur(p.eu_fts.montante_contratado_total)
            ));
        }
        cards.push(KpiCard {
            label: "Fundos Europeus & PRR".into(),
            value: fmt_compact_eur(eu_total),
            sub: parts.join(" · "),
            tone: "",
        });
    }
    if prr_interm_total > 0.0 && cards.len() < 4 {
        cards.push(KpiCard {
            label: "PRR · Intermediação".into(),
            value: fmt_compact_eur(prr_interm_total),
            sub: format!(
                "{} projetos (verbas geridas como Benef. Intermediário)",
                fmt_int(prr_interm_proj)
            ),
            tone: "violet",
        });
    }

    // 3. Finanças Municipais (se município)
    if let Some(fm) = &p.financas_municipais
        && let Some(rec) = fm.ultimo.receitas_total_eur
    {
        let mut sub_parts: Vec<String> = Vec::new();
        if let Some(desp) = fm.ultimo.despesas_total_eur {
            sub_parts.push(format!("Desp. {}", fmt_compact_eur(desp)));
        }
        if let Some(rp) = fm.ultimo.receitas_proprias_pct {
            sub_parts.push(format!("Rec. próprias {}", fmt_pct(rp)));
        }
        cards.push(KpiCard {
            label: format!("Receitas Municipais ({})", fm.ultimo_ano),
            value: fmt_compact_eur(rec),
            sub: sub_parts.join(" · "),
            tone: "violet",
        });
    }

    // 4. Benefícios Fiscais AT ou Subvenções IGF
    if p.beneficios_fiscais.total_registos > 0 && cards.len() < 4 {
        let years = format_year_range(&p.beneficios_fiscais.anos_abrangidos);
        cards.push(KpiCard {
            label: "Benefícios Fiscais (AT)".into(),
            value: fmt_compact_eur(p.beneficios_fiscais.valor_total),
            sub: format!(
                "{} registos · {years}",
                fmt_int(p.beneficios_fiscais.total_registos)
            ),
            tone: "amber",
        });
    } else if p.subvencoes.total_recebidas > 0 && cards.len() < 4 {
        cards.push(KpiCard {
            label: "Subvenções IGF (Recebidas)".into(),
            value: fmt_compact_eur(p.subvencoes.valor_total_recebido),
            sub: format!("{} registos", fmt_int(p.subvencoes.total_recebidas)),
            tone: "amber",
        });
    }

    // 5. Fallback para modificações ou anúncios se poucos cartões
    if p.portal_base.modificacoes.total_modificacoes > 0 && cards.len() < 4 {
        let m = &p.portal_base.modificacoes;
        cards.push(KpiCard {
            label: "Modificações BASE".into(),
            value: fmt_compact_eur_signed(m.delta_preco_total),
            sub: format!(
                "{} adendas · Δ prazo {:+}d",
                fmt_int(m.total_modificacoes),
                m.delta_prazo_dias_total
            ),
            tone: "rose",
        });
    }

    if cards.is_empty() {
        return;
    }

    let _ = writeln!(out, r#"<div class="kpi-grid">"#);
    for c in cards.into_iter().take(4) {
        let cls = if c.tone.is_empty() {
            "kpi-card".to_string()
        } else {
            format!("kpi-card {}", c.tone)
        };
        let _ = writeln!(
            out,
            r#"  <div class="{cls}"><div class="kpi-label">{}</div><div class="kpi-val">{}</div><div class="kpi-sub">{}</div></div>"#,
            escape_html(&c.label),
            escape_html(&c.value),
            escape_html(&c.sub),
        );
    }
    let _ = writeln!(out, "</div>");
}
