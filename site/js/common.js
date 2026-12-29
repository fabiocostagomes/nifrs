"use strict";

const $ = id => document.getElementById(id);
const embedded = location.pathname.startsWith("/ui");
const apiBase = embedded ? "" : "http://127.0.0.1:8080";
const demo = window.NIFRS_DEMO;
const examples = [...document.querySelectorAll(".examples button")];
const views = ["Resumo", "PRR", "PT2030", "PT2020", "UE", "BASE", "IGF", "Fiscal", "Análise", "Fontes"];
const sourcesTab = views.length - 1;
const kinds = {
  pessoa_coletiva: "Pessoa coletiva",
  administracao_publica: "Administração pública",
  entidade_especial_coletiva: "Entidade especial coletiva",
  entidade_coletiva_outros: "Outra entidade coletiva"
};
const state = {
  live: false, status: null, profile: null, tab: 0, buyer: false,
  request: null, rkReq: null, cmpReq: null, aggReq: null, callReq: null, call: null, viesReq: null, ineReq: null,
  loading: false, appMode: "entities",
  compareNifs: ["500391670", "504615947"]
};

// === Tema Claro / Escuro ===
const sunIcon = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2M4.93 19.07l1.41-1.41m11.32-11.32 1.41-1.41"/></svg>';
const moonIcon = '<svg class="icon" viewBox="0 0 24 24" aria-hidden="true"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>';
function applyTheme(theme) {
  const isLight = theme === "light";
  document.documentElement.dataset.theme = isLight ? "light" : "dark";
  $("theme-toggle").innerHTML = isLight ? moonIcon : sunIcon;
  $("theme-toggle").title = isLight ? "Mudar para tema escuro" : "Mudar para tema claro";
  $("theme-toggle").setAttribute("aria-label", $("theme-toggle").title);
  try { localStorage.setItem("nifrs_theme", isLight ? "light" : "dark"); } catch {}
}
(() => {
  let saved = "dark";
  try { saved = localStorage.getItem("nifrs_theme") || "dark"; } catch {}
  applyTheme(saved);
})();
$("theme-toggle").onclick = () => {
  applyTheme(document.documentElement.dataset.theme === "light" ? "dark" : "light");
};

// === Sanitização CP1252, XSS e Formatação pt-PT ===
const cp1252Map = {
  0x80: "\u20AC", 0x82: "\u201A", 0x83: "\u0192", 0x84: "\u201E", 0x85: "\u2026",
  0x86: "\u2020", 0x87: "\u2021", 0x88: "\u02C6", 0x89: "\u2030", 0x8A: "\u0160",
  0x8B: "\u2039", 0x8C: "\u0152", 0x8E: "\u017D", 0x91: "\u2018", 0x92: "\u2019",
  0x93: "\u201C", 0x94: "\u201D", 0x95: "\u2022", 0x96: "\u2013", 0x97: "\u2014",
  0x98: "\u02DC", 0x99: "\u2122", 0x9A: "\u0161", 0x9B: "\u203A", 0x9C: "\u0153",
  0x9E: "\u017E", 0x9F: "\u0178"
};
const cleanText = s => String(s ?? "").replace(/[\u0080-\u009F]/g, ch => cp1252Map[ch.charCodeAt(0)] || "");
const esc = s => cleanText(s).replace(/[&<>"']/g, c => ({
  "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"
}[c]));

const currency = new Intl.NumberFormat("pt-PT", { style: "currency", currency: "EUR", useGrouping: true });
const decimal = new Intl.NumberFormat("pt-PT", { maximumFractionDigits: 1, useGrouping: true });
const decimal2 = new Intl.NumberFormat("pt-PT", { maximumFractionDigits: 2, useGrouping: true });
const intFmt = new Intl.NumberFormat("pt-PT", { maximumFractionDigits: 0, useGrouping: true });
const cleanZero = (n, eps = 0.005) => (n == null || !Number.isFinite(n)) ? null : (Math.abs(n) < eps ? 0 : n);
const eur = n => { const v = cleanZero(n, 0.005); return v == null ? "—" : currency.format(v); };
const eurSigned = n => { const v = cleanZero(n, 0.005); return v == null ? "—" : (v > 0 ? "+" : "") + currency.format(v); };
const compactEur = n => {
  const v = cleanZero(n, 0.005);
  if (v == null) return "—";
  const sign = v < 0 ? "-" : "";
  const a = Math.abs(v);
  if (a >= 1e9) return sign + decimal2.format(a / 1e9) + " mil M€";
  if (a >= 1e6) return sign + decimal.format(a / 1e6) + " M€";
  if (a >= 1e4) return sign + decimal.format(a / 1e3) + " k€";
  return currency.format(v);
};
const num = n => { const v = cleanZero(n, 1e-6); return v == null ? "—" : decimal.format(v); };
const intNum = n => n == null ? "—" : intFmt.format(Math.round(n));
const percent = n => { const v = cleanZero(n, 0.05); return v == null ? "—" : decimal.format(v) + " %"; };
const percentSigned = n => {
  const v = cleanZero(n, 0.05);
  if (v == null) return "—";
  return (v > 0 ? "+" : "") + decimal.format(v) + " %";
};
const join = parts => parts.filter(Boolean).map(esc).join(" · ");
const empty = text => '<p class="empty">' + esc(text) + '</p>';
const tag = (text, cls = "") => `<span class="tag${cls ? " " + cls : ""}">${esc(text)}</span>`;
const date = value => {
  if (!value) return "";
  const d = new Date(value);
  return isNaN(d) ? cleanText(value) : d.toLocaleDateString("pt-PT", { timeZone: "UTC" });
};
const dated = (value, label) => value ? `<span>${label} <time>${esc(date(value))}</time></span>` : "";
const arrow = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 12h16m-6-6 6 6-6 6"/></svg>';

function period() {
  const years = (state.status?.sources || []).map(s => /^base_contratos_(\d{4})$/.exec(s.fonte)?.[1]).filter(Boolean).sort();
  if (!years.length) return "Período disponível";
  return years.length === 1 ? years[0] : years[0] + "–" + years.at(-1);
}

// === Componentes reutilizáveis ===
function kpiGrid(cards) {
  const multi = cards.length > 4 ? " multi" : "";
  return `<div class="kpi-grid${multi}">${cards.map(c => {
        const tone = c.tone ? ` tone-${c.tone}` : "";
        const wide = c.wide ? " wide" : "";
        const valCls = c.wrapVal ? "kpi-val wrap-val" : "kpi-val";
        const titleAttr = c.title ? ` title="${esc(c.title)}"` : "";
        const body = `<span class="kpi-label">${esc(c.label)}</span>` +
          `<span class="${valCls}"${titleAttr}>${esc(c.value)}</span>` +
          (c.sub ? `<span class="kpi-sub">${esc(c.sub)}</span>` : "");
        if (c.tab != null) {
          return `<button type="button" class="kpi-card clickable${tone}${wide}" data-tab="${c.tab}">${body}</button>`;
        }
        return `<div class="kpi-card${tone}${wide}">${body}</div>`;
      }).join("")}</div>`;
}

function execBar(label, executed, total) {
  if (!Number.isFinite(executed) || !Number.isFinite(total) || total <= 0.005) return "";
  const rawPct = (executed / total) * 100;
  const barPct = Math.max(0, Math.min(100, rawPct));
  return `<div class="exec-bar">
        <div class="exec-head"><span>${esc(label)}</span><span class="mono">${eur(executed)} / ${eur(total)} · <strong class="accent">${percent(rawPct)}</strong></span></div>
        <div class="exec-track"><div class="exec-fill" style="width:${barPct.toFixed(1)}%"></div></div>
      </div>`;
}

function barCell(text, value, maxVal, sub = "") {
  const pct = maxVal > 0 ? Math.max(2, Math.min(100, (Math.max(0, value) / maxVal) * 100)) : 0;
  return `<div class="bar-cell"><span>${text}</span>${value > 0 && maxVal > 0 ? `<div class="bar-inline"><span style="width:${pct.toFixed(1)}%"></span></div>` : ""}${sub ? `<small>${sub}</small>` : ""}</div>`;
}

// Only the cell contents below contain markup. Escape source text at the point of use.
function table(headers, rows, numeric = [], opts = {}) {
  const type = typeof opts === "string" ? opts : (opts.type || "");
  const labels = (typeof opts === "object" && opts.labels) || headers;
  const nowrapCols = (typeof opts === "object" && opts.nowrap) || [];
  const wrapCols = (typeof opts === "object" && opts.wrap) || [];
  const fullCardCols = (typeof opts === "object" && opts.cardFull) || [];
  const wrapClass = type === "compare-table" ? "compare-wrap" : "table-wrap";
  const tableClass = type === "compare-table" ? "compare-table" : `compact ${type}`.trim();
  return `<div class="${wrapClass}"><table class="${tableClass}"><thead><tr>
        ${headers.map((h, i) => `<th scope="col"${numeric.includes(i) ? ' class="number"' : ""}>${h}</th>`).join("")}</tr></thead>
        <tbody>${rows.map(row => `<tr>${row.map((cell, i) => {
          const isCompare = type === "compare-table";
          const label = !isCompare && i && (type !== "overview" || i === 2) ? ` data-label="${esc(labels[i])}"` : "";
          const rawCell = typeof cell === "object" && cell !== null && "html" in cell ? cell : { html: cell, extraClass: "" };
          const baseCls = [];
          if (numeric.includes(i)) baseCls.push("number");
          if (nowrapCols.includes(i)) baseCls.push("col-nowrap");
          if (wrapCols.includes(i)) baseCls.push("col-wrap");
          if (fullCardCols.includes(i)) baseCls.push("card-full");
          if (rawCell.extraClass) baseCls.push(rawCell.extraClass);
          const clsAttr = baseCls.length ? ` class="${baseCls.join(" ")}"` : "";
          return `<td${clsAttr}${label}>${rawCell.html}</td>`;
        }).join("")}</tr>`).join("")}</tbody></table></div>`;
}

function values(pairs) {
  return `<dl class="values">${pairs.map(([label, value]) =>
        `<div><dt>${esc(label)}</dt><dd>${esc(value)}</dd></div>`).join("")}</dl>`;
}

function records(title, items, render, total) {
  const count = total > items.length ? `${intNum(items.length)} de ${intNum(total)}` : intNum(items.length);
  return `<h3>${esc(title)} · ${count}</h3>` +
    (items.length ? items.map(render).join("") : empty("Sem registos disponíveis."));
}

function record(code, title, description, amounts, extra = "") {
  return `<article class="record">
        <div class="flex"><code>${esc(code)}</code>${extra}</div>
        ${title && title !== "--" ? `<h4>${esc(title)}</h4>` : ""}
        ${description.filter(Boolean).length ? `<p class="note">${join(description)}</p>` : ""}
        ${amounts.length ? values(amounts) : ""}
      </article>`;
}

// === Micro-visualizações SVG/CSS puras ===
function renderMunicipalCharts(fm) {
  let out = "";
  // 1. Evolução anual Receitas vs Despesas (SVG agrupado)
  const series = [...(fm.evolucao_anual || [])]
    .filter(y => y.receitas_total_eur != null || y.despesas_total_eur != null)
    .sort((a, b) => a.ano - b.ano)
    .slice(-6);
  if (series.length >= 2) {
    const maxVal = Math.max(1, ...series.flatMap(y => [y.receitas_total_eur || 0, y.despesas_total_eur || 0]));
    const W = 640, padL = 96, padR = 14, padT = 18, plotH = 118, baseY = padT + plotH;
    const plotW = W - padL - padR;
    const gW = plotW / series.length;
    const bW = Math.max(14, Math.min(34, gW * 0.29));
    const gap = 4;
    let svg = "";
    for (let s = 0; s <= 3; s++) {
      const frac = s / 3;
      const y = baseY - plotH * frac;
      svg += `<line x1="${padL}" y1="${y.toFixed(1)}" x2="${W - padR}" y2="${y.toFixed(1)}" stroke="var(--line)" stroke-width="1"/>`;
      svg += `<text x="${padL - 8}" y="${(y + 4).toFixed(1)}" text-anchor="end" font-size="11" fill="var(--muted)" font-family="var(--sans)">${esc(compactEur(maxVal * frac))}</text>`;
    }
    let hasMissing = false;
    series.forEach((yrow, idx) => {
      const cx = padL + gW * (idx + 0.5);
      const rx = cx - bW - gap / 2;
      const dx = cx + gap / 2;
      if (yrow.receitas_total_eur != null) {
        const rec = Math.max(0, yrow.receitas_total_eur);
        const rh = Math.max(rec <= 0 ? 1.5 : 0, (rec / maxVal) * plotH);
        svg += `<rect x="${rx.toFixed(1)}" y="${(baseY - rh).toFixed(1)}" width="${bW.toFixed(1)}" height="${rh.toFixed(1)}" rx="2" fill="var(--bar-1)"><title>${yrow.ano} · Receitas: ${esc(eur(rec))}</title></rect>`;
      } else {
        hasMissing = true;
        svg += `<rect x="${rx.toFixed(1)}" y="${(baseY - 20).toFixed(1)}" width="${bW.toFixed(1)}" height="20" rx="2" fill="none" stroke="var(--muted)" stroke-dasharray="2,2"><title>${yrow.ano} · Receitas: sem dados</title></rect>`;
        svg += `<text x="${(rx + bW / 2).toFixed(1)}" y="${(baseY - 6).toFixed(1)}" text-anchor="middle" font-size="9" fill="var(--muted)" font-family="var(--sans)">s/d</text>`;
      }
      if (yrow.despesas_total_eur != null) {
        const desp = Math.max(0, yrow.despesas_total_eur);
        const dh = Math.max(desp <= 0 ? 1.5 : 0, (desp / maxVal) * plotH);
        svg += `<rect x="${dx.toFixed(1)}" y="${(baseY - dh).toFixed(1)}" width="${bW.toFixed(1)}" height="${dh.toFixed(1)}" rx="2" fill="var(--bar-3)"><title>${yrow.ano} · Despesas: ${esc(eur(desp))}</title></rect>`;
      } else {
        hasMissing = true;
        svg += `<rect x="${dx.toFixed(1)}" y="${(baseY - 20).toFixed(1)}" width="${bW.toFixed(1)}" height="20" rx="2" fill="none" stroke="var(--muted)" stroke-dasharray="2,2"><title>${yrow.ano} · Despesas: sem dados</title></rect>`;
        svg += `<text x="${(dx + bW / 2).toFixed(1)}" y="${(baseY - 6).toFixed(1)}" text-anchor="middle" font-size="9" fill="var(--muted)" font-family="var(--sans)">s/d</text>`;
      }
      svg += `<text x="${cx.toFixed(1)}" y="${(baseY + 19).toFixed(1)}" text-anchor="middle" font-size="11.5" fill="var(--secondary)" font-family="var(--sans)" font-weight="500">${yrow.ano}</text>`;
    });
    out += `<div class="viz-card">
          <div class="viz-head">
            <span class="viz-title">Evolução Orçamental · Receitas vs. Despesas (${series[0].ano}–${series.at(-1).ano})</span>
            <span class="viz-meta">INE · ${esc(fm.municipio_nome)}</span>
          </div>
          <svg class="viz-svg" viewBox="0 0 ${W} 162" role="img" aria-label="Evolução de receitas e despesas municipais">${svg}</svg>
          <div class="viz-legend">
            <span class="viz-legend-item"><span class="swatch" style="background:var(--bar-1)"></span>Receitas totais</span>
            <span class="viz-legend-item"><span class="swatch" style="background:var(--bar-3)"></span>Despesas totais</span>
            ${hasMissing ? '<span class="viz-legend-item"><span class="swatch" style="background:none;border:1px dashed var(--muted)"></span>s/d = sem dados publicados</span>' : ""}
          </div>
        </div>`;
  }
  // 2. Composição fiscal municipal (IMT / IMI / Derrama / IUC)
  const u = fm.ultimo || {};
  const taxes = [
    { lbl: "IMT", val: u.imt_eur, col: "var(--bar-1)" },
    { lbl: "IMI", val: u.imi_eur, col: "var(--bar-2)" },
    { lbl: "Derrama", val: u.derrama_eur, col: "var(--bar-3)" },
    { lbl: "IUC", val: u.iuc_eur, col: "var(--bar-4)" }
  ].filter(t => t.val != null && t.val > 0);
  if (taxes.length) {
    const sum = taxes.reduce((s, t) => s + t.val, 0);
    out += `<div class="viz-card">
          <div class="viz-head">
            <span class="viz-title">Composição dos Impostos Municipais (${esc(fm.ultimo_ano)})</span>
            <span class="viz-meta">Total: ${eur(sum)}</span>
          </div>
          <div class="stack-track">${taxes.map(t =>
            `<div class="stack-seg" style="width:${((t.val / sum) * 100).toFixed(2)}%;background:${t.col}" title="${t.lbl}: ${esc(eur(t.val))}"></div>`
          ).join("")}</div>
          <div class="viz-legend">${taxes.map(t =>
            `<span class="viz-legend-item"><span class="swatch" style="background:${t.col}"></span>${t.lbl}: <strong>${compactEur(t.val)}</strong> (${percent((t.val / sum) * 100)})</span>`
          ).join("")}</div>
        </div>`;
  }
  return out;
}

function renderBenchmarkBlock(bm) {
  if (!bm) return "";
  const s = bm.setor || {};
  const nat = bm.media_nacional_snf;
  const ratios = [
    ["Margem EBITDA", s.margem_ebitda_pct, nat?.margem_ebitda_pct],
    ["Autonomia financeira", s.autonomia_financeira_pct, nat?.autonomia_financeira_pct],
    ["ROE (Cap. próprios)", s.rendibilidade_cp_pct, nat?.rendibilidade_cp_pct],
    ["Endividamento", s.endividamento_pct, nat?.endividamento_pct],
    ["Peso gastos c/ pessoal", s.peso_gastos_pessoal_pct, nat?.peso_gastos_pessoal_pct],
    ["Margem líquida", s.margem_liquida_pct, nat?.margem_liquida_pct]
  ].filter(([, sv]) => sv != null);

  let out = `<h3>Benchmark do Setor (Banco de Portugal · BPstat ${esc(bm.ano)} · CAE do PRR)</h3>`;
  const metaCards = [
    { label: `Setor BdP · CAE ${bm.cae_entidade}`, value: bm.setor_nome, wrapVal: true, wide: true, tone: "blue",
      sub: s.num_empresas != null ? `${intNum(s.num_empresas)} empresas no setor` : "" },
    { label: "VN médio / empresa", value: eur(s.volume_negocios_medio_eur),
      sub: nat?.volume_negocios_medio_eur != null ? `Média SNF: ${compactEur(nat.volume_negocios_medio_eur)}` : "" },
    { label: "Prazos médios (Rec. / Pag.)",
      value: `${s.prazo_medio_receb_dias != null ? num(s.prazo_medio_receb_dias) + "d" : "—"} / ${s.prazo_medio_pag_dias != null ? num(s.prazo_medio_pag_dias) + "d" : "—"}`,
      sub: nat?.prazo_medio_receb_dias != null ? `SNF: ${num(nat.prazo_medio_receb_dias)}d / ${num(nat.prazo_medio_pag_dias)}d` : "" }
  ];
  out += kpiGrid(metaCards);

  if (ratios.length) {
    const maxAbs = Math.max(100, ...ratios.flatMap(([, sv, nv]) => [Math.abs(sv), nv != null ? Math.abs(nv) : 0]));
    out += `<div class="viz-card">
          <div class="viz-head">
            <span class="viz-title">Rácios do Setor vs. Média Nacional SNF</span>
            <span class="viz-meta">${esc(bm.ano)}</span>
          </div>
          <div class="bench-list">${ratios.map(([lbl, sv, nv]) => {
            const w = Math.max(0, Math.min(100, (Math.abs(sv) / maxAbs) * 100));
            const sameSign = nv != null && ((sv >= 0 && nv >= 0) || (sv < 0 && nv < 0));
            const marker = sameSign
              ? `<span class="bench-marker" style="left:${Math.min(100, (Math.abs(nv) / maxAbs) * 100).toFixed(1)}%" title="Média nacional SNF: ${percent(nv)}"></span>`
              : "";
            const diff = nv != null ? cleanZero(sv - nv, 0.05) : null;
            const diffTxt = diff != null ? `(${diff > 0 ? "+" : ""}${num(diff)} pp)` : "";
            return `<div class="bench-row">
              <span class="bench-name">${esc(lbl)}</span>
              <div class="bench-track"><div class="bench-fill${sv < 0 ? " neg" : ""}" style="width:${w.toFixed(1)}%"></div>${marker}</div>
              <span class="bench-nums">${percent(sv)}${nv != null ? `<small>SNF ${percent(nv)} ${diffTxt}</small>` : ""}</span>
            </div>`;
          }).join("")}</div>
          <div class="viz-legend">
            <span class="viz-legend-item"><span class="swatch" style="background:var(--bar-1)"></span>Setor CAE</span>
            <span class="viz-legend-item"><span class="swatch" style="background:var(--secondary);width:2px;height:11px"></span>Média Nacional SNF</span>
          </div>
        </div>`;
  }
  return out;
}
