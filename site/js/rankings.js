"use strict";

// === Modos globais (Entidades | Rankings | Comparação | Setores & Concelhos) ===
function setAppMode(mode, call) {
  state.appMode = mode;
  for (const btn of document.querySelectorAll("[data-app-mode]")) {
    btn.setAttribute("aria-selected", btn.dataset.appMode === mode);
  }
  $("watch-history").hidden = mode !== "watch";
  $("view-entities").hidden = mode !== "entities";
  $("view-rankings").hidden = mode !== "rankings";
  $("view-compare").hidden = mode !== "compare";
  $("view-aggregates").hidden = mode !== "aggregates";
  $("view-calls").hidden = mode !== "calls";
  $("view-operations").hidden = mode !== "operations";
  if (mode === "operations") $("operation-code").focus({ preventScroll: true });
  if (mode === "rankings") {
    syncRankingFilters();
    loadRankings();
  }
  if (mode === "compare") {
    renderCompareChips();
    loadCompare();
  }
  if (mode === "aggregates") loadAggregates();
  if (mode === "calls") loadCalls(call);
}
for (const btn of document.querySelectorAll("[data-app-mode]")) {
  btn.onclick = () => setAppMode(btn.dataset.appMode);
}

function openEntityFromAnalytics(nif) {
  setAppMode("entities");
  $("query").value = nif;
  search();
}

// === Filtros dinâmicos de Rankings ===
const roleOptionsBySource = {
  base: [["adjudicatario", "Adjudicatário (Fornecedor)"], ["adjudicante", "Adjudicante (Comprador)"]],
  "base-mod": [["adjudicatario", "Adjudicatário (Fornecedor)"], ["adjudicante", "Adjudicante (Comprador)"]],
  igf: [["recebidas", "Recebidas (Beneficiário)"], ["concedidas", "Concedidas (Concedente)"]],
  prr: [
    ["Beneficiário Final", "Beneficiário Final"],
    ["Beneficiário Direto", "Beneficiário Direto"],
    ["Beneficiário Intermediário", "Beneficiário Intermediário"],
    ["Fornecedor", "Fornecedor"]
  ]
};

function syncRankingFilters() {
  const fonte = $("rk-fonte").value;
  $("rk-imposto-wrap").hidden = fonte !== "bf";
  // Em modo demonstração, o snapshot não contém agregados de modificações BASE por papel
  const opts = (fonte === "base-mod" && !state.live) ? null : roleOptionsBySource[fonte];
  const wrap = $("rk-papel-wrap");
  const sel = $("rk-papel");
  if (!opts) {
    wrap.hidden = true;
    sel.innerHTML = "";
    sel.dataset.fonte = "";
  } else {
    const prev = sel.dataset.fonte === fonte ? sel.value : opts[0][0];
    sel.innerHTML = opts.map(([val, lbl]) => `<option value="${esc(val)}">${esc(lbl)}</option>`).join("");
    sel.value = opts.some(([v]) => v === prev) ? prev : opts[0][0];
    sel.dataset.fonte = fonte;
    wrap.hidden = false;
  }
}
syncRankingFilters();

function profileToCompact(p) {
  const prrBf = (p.prr?.totais_por_papel || []).find(r => r.papel === "Beneficiário Final");
  const bf = p.beneficios_fiscais || { total_registos: 0, valor_total: 0 };
  const fts = p.eu_fts || { total_registos: 0, montante_contratado_total: 0, montante_consumido_total: 0 };
  const mod = p.portal_base?.modificacoes || { total_modificacoes: 0, delta_preco_total: 0 };
  const an = p.portal_base?.anuncios || { total_anuncios: 0, preco_base_total: 0 };
  return {
    nif: p.nif,
    kind: p.kind,
    nome_principal: p.nome_principal,
    sede: p.sede,
    cae: p.cae,
    pme: p.pme,
    is_startup: !!p.startup,
    is_consignacao_irs: !!p.consignacao_irs,
    lei: p.gleif?.lei || null,
    prr_projetos_count: prrBf ? prrBf.num_projetos : 0,
    prr_beneficiario_final_eur: prrBf ? prrBf.valor_contratado : 0,
    pt2030_operacoes_count: p.pt2030?.total_operacoes || 0,
    pt2030_fundo_aprovado_eur: p.pt2030?.entidade_fundo_aprovado_total || 0,
    pt2020_operacoes_count: p.pt2020?.total_operacoes || 0,
    pt2020_sem_estimativa_count: p.pt2020?.operacoes_sem_aprovado_estimado ?? 0,
    pt2020_quota_estimada_eur: p.pt2020?.apoio_aprovado_proporcional_estimado || 0,
    eu_fts_registos_count: fts.total_registos || 0,
    eu_fts_contratado_eur: fts.montante_contratado_total || 0,
    eu_fts_consumido_eur: fts.montante_consumido_total || 0,
    base_hist_adjudicatario_count: p.portal_base?.resumo_historico?.tot_adjudicatario || 0,
    base_hist_adjudicatario_eur: p.portal_base?.resumo_historico?.tot_valor_adjudicatario || 0,
    base_hist_adjudicante_count: p.portal_base?.resumo_historico?.tot_adjudicante || 0,
    base_hist_adjudicante_eur: p.portal_base?.resumo_historico?.tot_valor_adjudicante || 0,
    base_mod_count: mod.total_modificacoes || 0,
    base_mod_delta_preco_eur: mod.delta_preco_total || 0,
    base_anuncios_count: an.total_anuncios || 0,
    base_anuncios_preco_base_eur: an.preco_base_total || 0,
    igf_recebido_count: p.subvencoes?.total_recebidas || 0,
    igf_recebido_eur: p.subvencoes?.valor_total_recebido || 0,
    igf_concedido_count: p.subvencoes?.total_concedidas || 0,
    igf_concedido_eur: p.subvencoes?.valor_total_concedido || 0,
    bf_registos_count: bf.total_registos || 0,
    bf_total_eur: bf.valor_total || 0
  };
}

function computeDemoRanking(fonte, ano, imposto, papel, sede, cae, pme, startup, limit) {
  const profiles = Object.values(demo?.profiles || {});
  const sedeNorm = sede ? normalize(sede) : "";
  const anoNum = ano ? Number(ano) : null;
  const impUp = imposto ? imposto.toUpperCase() : "";
  const filtered = profiles.filter(p => {
    if (sedeNorm && !normalize(p.sede || "").includes(sedeNorm)) return false;
    if (cae && !(p.cae || "").startsWith(cae)) return false;
    if (pme === "true" && p.pme !== true) return false;
    if (pme === "false" && p.pme !== false) return false;
    if (startup && !p.startup) return false;
    return true;
  });
  const metrics = {
    bf: ["Valor líquido de benefícios fiscais (EUR)", (p, c) => {
      if (!anoNum && !impUp) return [c.bf_registos_count, c.bf_total_eur];
      const regs = (p.beneficios_fiscais?.registos || []).filter(r =>
        (!anoNum || Number(r.ano) === anoNum) && (!impUp || String(r.imposto || "").toUpperCase() === impUp)
      );
      return [regs.length, regs.reduce((s, r) => s + (Number(r.valor) || 0), 0)];
    }],
    base: [`Soma contratual no Portal BASE — ${papel === "adjudicante" ? "Adjudicante" : "Adjudicatário"} (EUR)`, (p, c) => {
      const isBuy = papel === "adjudicante";
      if (!anoNum) return isBuy ? [c.base_hist_adjudicante_count, c.base_hist_adjudicante_eur] : [c.base_hist_adjudicatario_count, c.base_hist_adjudicatario_eur];
      const bucket = isBuy ? p.portal_base?.como_adjudicante : p.portal_base?.como_adjudicatario;
      const regs = (bucket?.contratos || []).filter(r => Number(r.ano) === anoNum);
      return [regs.length, regs.reduce((s, r) => s + (Number(r.preco_contratual) || 0), 0)];
    }],
    "base-mod": ["Derrapagem líquida acumulada em modificações BASE — todos os papéis (EUR)", (_p, c) => {
      // O snapshot de demonstração inclui apenas o agregado completo global (não desagregado por ano/papel)
      if (anoNum) return [0, 0];
      return [c.base_mod_count, c.base_mod_delta_preco_eur];
    }],
    "base-anuncios": ["Preço base acumulado em anúncios BASE (EUR)", (p, c) => {
      if (!anoNum) return [c.base_anuncios_count, c.base_anuncios_preco_base_eur];
      const regs = (p.portal_base?.anuncios?.registos || []).filter(r => Number(r.ano) === anoNum);
      return [regs.length, regs.reduce((s, r) => s + (Number(r.preco_base) || 0), 0)];
    }],
    prr: [`Valor contratado PRR — ${papel || "Beneficiário Final"} (EUR)`, (p) => {
      const target = papel || "Beneficiário Final";
      const row = (p.prr?.totais_por_papel || []).find(r => r.papel === target);
      return row ? [row.num_projetos, row.valor_contratado] : [0, 0];
    }],
    pt2030: ["Fundo aprovado PT2030 (EUR)", (_p, c) => [c.pt2030_operacoes_count, c.pt2030_fundo_aprovado_eur]],
    pt2020: ["Quota proporcional estimada PT2020 (EUR)", (_p, c) => [c.pt2020_operacoes_count, c.pt2020_quota_estimada_eur]],
    "eu-fts": ["Montante contratado em Fundos UE — EU FTS (EUR)", (p, c) => {
      if (!anoNum) return [c.eu_fts_registos_count, c.eu_fts_contratado_eur];
      const regs = (p.eu_fts?.registos || []).filter(r => Number(r.ano) === anoNum);
      return [regs.length, regs.reduce((s, r) => s + (Number(r.montante_contratado ?? r.montante_estimado) || 0), 0)];
    }],
    igf: [papel === "concedidas" ? "Subvenções concedidas IGF (EUR)" : "Subvenções recebidas IGF (EUR)", (p, c) => {
      if (papel === "concedidas") {
        // O snapshot de demonstração inclui apenas o total histórico de concedidas (sem detalhe anual)
        if (anoNum) return [0, 0];
        return [c.igf_concedido_count, c.igf_concedido_eur];
      }
      if (!anoNum) return [c.igf_recebido_count, c.igf_recebido_eur];
      const regs = (p.subvencoes?.recebidas || []).filter(r => Number(r.ano) === anoNum);
      return [regs.length, regs.reduce((s, r) => s + (Number(r.valor) || 0), 0)];
    }]
  };
  if (fonte === "base-mod" && anoNum) {
    return {
      fonte,
      metrica: "O filtro por ano em modificações BASE requer a API local (nifrs serve)",
      entries: [],
      emptyMessage: "O filtro por ano ou papel em modificações BASE requer a API local ligada (executa `nifrs serve`). Limpa o campo Ano para consultar o agregado completo da demonstração."
    };
  }
  if (fonte === "igf" && papel === "concedidas" && anoNum) {
    return {
      fonte,
      metrica: "O filtro por ano em subvenções IGF concedidas requer a API local (nifrs serve)",
      entries: [],
      emptyMessage: "O snapshot de demonstração não inclui detalhe anual para subvenções IGF concedidas. Limpa o campo Ano ou liga à API local (`nifrs serve`)."
    };
  }
  const [metrica, extract] = metrics[fonte] || metrics.bf;
  const entries = filtered.map(p => {
    const c = profileToCompact(p);
    const [registos, valor_principal] = extract(p, c);
    return { ...c, registos, valor_principal };
  }).filter(e => e.registos > 0)
    .sort((a, b) => b.valor_principal - a.valor_principal)
    .slice(0, limit)
    .map((e, i) => ({ ...e, rank: i + 1 }));
  return { fonte, metrica: metrica + " (modo demonstração)", entries };
}

async function loadRankings() {
  state.rkReq?.abort();
  const controller = new AbortController();
  state.rkReq = controller;
  const timer = setTimeout(() => controller.abort("timeout"), 12000);
  const fonte = $("rk-fonte").value;
  const ano = $("rk-ano").value.trim();
  const imposto = $("rk-imposto-wrap").hidden ? "" : $("rk-imposto").value;
  const papel = $("rk-papel-wrap").hidden ? "" : $("rk-papel").value;
  const sede = $("rk-sede").value.trim();
  const cae = $("rk-cae").value.trim();
  const pme = $("rk-pme").value;
  const startup = $("rk-startup").checked;
  const limit = Math.max(1, Math.min(200, Number($("rk-limit").value) || 20));
  $("rk-error").hidden = true;
  $("rk-table").innerHTML = empty("A calcular ranking…");
  try {
    let data;
    if (!state.live) {
      data = computeDemoRanking(fonte, ano, imposto, papel, sede, cae, pme, startup, limit);
    } else {
      const qs = new URLSearchParams({ fonte, limit: String(limit) });
      if (ano) qs.set("ano", ano);
      if (imposto && fonte === "bf") qs.set("imposto", imposto);
      if (papel) qs.set("papel", papel);
      if (sede) qs.set("sede", sede);
      if (cae) qs.set("cae", cae);
      if (pme) qs.set("pme", pme);
      if (startup) qs.set("startup", "true");
      data = await get("rankings?" + qs.toString(), controller.signal);
    }
    if (controller !== state.rkReq) return;
    $("rk-meta").textContent = `${data.metrica} · ${intNum(data.entries.length)} entidade(s)`;
    if (!data.entries.length) {
      $("rk-table").innerHTML = empty(data.emptyMessage || "Nenhuma entidade encontrada para os filtros selecionados.");
      return;
    }
    const maxVal = Math.max(...data.entries.map(e => Math.abs(e.valor_principal || 0)));
    $("rk-table").innerHTML = table(
      ["#", "NIF", "Entidade", "Registos", "Valor"],
      data.entries.map(e => [
        `<code>${intNum(e.rank)}</code>`,
        `<button class="link-btn mono" data-open-nif="${esc(e.nif)}">${esc(e.nif)}</button>`,
        `<button class="link-btn" data-open-nif="${esc(e.nif)}">${esc(e.nome_principal)}</button>` +
          `<small>${join([e.sede, e.cae && "CAE " + e.cae, e.is_startup && "Startup"])}</small>`,
        intNum(e.registos),
        barCell(eur(e.valor_principal), e.valor_principal, maxVal)
      ]),
      [0, 3, 4], { nowrap: [0, 1], wrap: [2], cardFull: [2] }
    );
  } catch (e) {
    if (controller !== state.rkReq) return;
    $("rk-table").innerHTML = "";
    $("rk-error").textContent = e.message || "Erro ao carregar ranking.";
    $("rk-error").hidden = false;
  } finally {
    clearTimeout(timer);
    if (controller === state.rkReq) state.rkReq = null;
  }
}
$("rk-fonte").onchange = () => { syncRankingFilters(); loadRankings(); };
$("rk-imposto").onchange = loadRankings;
$("rk-papel").onchange = loadRankings;
$("rk-pme").onchange = loadRankings;
$("rk-startup").onchange = loadRankings;
$("rk-run").onclick = loadRankings;
for (const id of ["rk-ano", "rk-sede", "rk-cae", "rk-limit"]) {
  $(id).addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); loadRankings(); } });
}
$("rk-table").onclick = event => {
  const btn = event.target.closest("[data-open-nif]");
  if (btn) openEntityFromAnalytics(btn.dataset.openNif);
};

// === Comparação ===
function updateCompareBadge() {
  $("compare-badge").textContent = state.compareNifs.length ? `(${state.compareNifs.length})` : "";
  $("cmp-input").value = state.compareNifs.join(", ");
}
function renderCompareChips() {
  updateCompareBadge();
  $("cmp-chips").innerHTML = state.compareNifs.map(nif =>
    `<span class="chip">${esc(nif)}<button type="button" data-rm-nif="${esc(nif)}" aria-label="Remover ${esc(nif)}">×</button></span>`
  ).join("");
}
$("cmp-chips").onclick = event => {
  const btn = event.target.closest("[data-rm-nif]");
  if (!btn) return;
  state.compareNifs = state.compareNifs.filter(n => n !== btn.dataset.rmNif);
  renderCompareChips();
  if (state.compareNifs.length >= 2) {
    loadCompare();
  } else {
    state.cmpReq?.abort();
    state.cmpReq = null;
    $("cmp-error").hidden = true;
    $("cmp-table").innerHTML = empty("Seleciona pelo menos 2 NIFs para comparar.");
  }
};
$("pin-compare").onclick = () => {
  actionsMenu(false);
  if (!state.profile) return;
  const nif = state.profile.nif;
  if (!state.compareNifs.includes(nif)) {
    if (state.compareNifs.length >= 10) state.compareNifs.shift();
    state.compareNifs.push(nif);
  }
  renderCompareChips();
  setAppMode("compare");
};
$("cmp-clear").onclick = () => {
  state.cmpReq?.abort();
  state.cmpReq = null;
  state.compareNifs = [];
  renderCompareChips();
  $("cmp-error").hidden = true;
  $("cmp-table").innerHTML = empty("Indica 2 a 10 NIFs para comparar lado a lado.");
};
async function loadCompare() {
  state.cmpReq?.abort();
  const controller = new AbortController();
  state.cmpReq = controller;
  const timer = setTimeout(() => controller.abort("timeout"), 12000);
  const parsed = $("cmp-input").value.split(/[\s,;]+/).map(s => s.replace(/\D/g, "")).filter(Boolean);
  const unique = [...new Set(parsed)].slice(0, 10);
  state.compareNifs = unique;
  renderCompareChips();
  $("cmp-error").hidden = true;
  if (unique.length < 2) {
    clearTimeout(timer);
    state.cmpReq = null;
    $("cmp-table").innerHTML = empty("Indica pelo menos 2 NIFs coletivos distintos para comparar.");
    return;
  }
  $("cmp-table").innerHTML = empty("A comparar entidades…");
  try {
    let items;
    if (!state.live) {
      items = unique.map(nif => {
        const p = demo?.profiles?.[nif];
        return { nif, found: !!p, summary: p ? profileToCompact(p) : null };
      });
    } else {
      items = await get("compare?nifs=" + encodeURIComponent(unique.join(",")) + "&cobertura=true", controller.signal);
    }
    if (controller !== state.cmpReq) return;
    const labels = ["Indicador", ...items.map(it => it.summary ? it.summary.nome_principal : it.nif)];
    const headers = ["Indicador", ...items.map(it =>
      it.summary
        ? `<button class="link-btn" data-open-nif="${esc(it.nif)}">${esc(it.summary.nome_principal)}</button><small class="mono">${esc(it.nif)}</small>`
        : `<span class="mono">${esc(it.nif)}</span><small>Sem registo</small>`
    )];
    const val = (it, fn) => it.summary ? fn(it.summary) : "—";
    const moneyRow = (label, eurFn, subFn, total, gap) => {
      const vals = items.map(it => {
        if (!it.summary) return null;
        const missing = it.cobertura?.[gap] || 0;
        if (missing && missing >= it.summary[total]) return null;
        return eurFn(it.summary) ?? null;
      });
      const positives = vals.filter(v => v != null && v > 0);
      const maxV = positives.length >= 1 ? Math.max(...positives) : null;
      const maxCount = maxV != null ? vals.filter(v => v === maxV).length : 0;
      return [label, ...items.map((it, idx) => {
        if (!it.summary) return "—";
        const v = vals[idx];
        const missing = it.cobertura?.[gap] || 0;
        if (v == null) return missing ? "Sem valor" : "—";
        const detail = missing ? intNum(it.summary[total]-missing) + " de " + intNum(it.summary[total]) + " com valor" : subFn(it.summary);
        const isMax = maxV != null && maxCount === 1 && v === maxV;
        return {
          html: barCell(eur(v), v, maxV, detail),
          extraClass: isMax ? "cmp-max" : ""
        };
      })];
    };
    const metricRows = [
      ["Sede / CAE", ...items.map(it => val(it, s => join([s.sede, s.cae && "CAE " + s.cae]) || "—"))],
      ["PME / Startup / IRS", ...items.map(it => val(it, s => join([s.pme == null ? "" : (s.pme ? "PME" : "Não PME"), s.is_startup && "Startup", s.is_consignacao_irs && "Consignação IRS"]) || "—"))],
      ["GLEIF (LEI)", ...items.map(it => val(it, s => s.lei ? `<code>${esc(s.lei)}</code>` : "—"))],
      moneyRow("PRR (Benef. Final)", s => s.prr_beneficiario_final_eur, s => `${intNum(s.prr_projetos_count)} proj.`),
      moneyRow("PT2030 (Fundo aprovado)", s => s.pt2030_fundo_aprovado_eur, s => `${intNum(s.pt2030_operacoes_count)} op.`),
      moneyRow("PT2020 (Quota estimada)",
        s => s.pt2020_operacoes_count && s.pt2020_sem_estimativa_count === s.pt2020_operacoes_count ? null : s.pt2020_quota_estimada_eur,
        s => s.pt2020_sem_estimativa_count ? `${intNum(s.pt2020_operacoes_count - s.pt2020_sem_estimativa_count)}/${intNum(s.pt2020_operacoes_count)} op.` : `${intNum(s.pt2020_operacoes_count)} op.`),
      moneyRow("EU FTS (Contratado ou estimado)", s => s.eu_fts_contratado_eur, s => `${intNum(s.eu_fts_registos_count)} reg.`, "eu_fts_registos_count", "eu_fts_sem_contratado_ou_estimado"),
      moneyRow("EU FTS (Consumido)", s => s.eu_fts_consumido_eur, s => `${intNum(s.eu_fts_registos_count)} reg.`, "eu_fts_registos_count", "eu_fts_sem_consumido"),
      moneyRow("BASE (Adjudicatário)", s => s.base_hist_adjudicatario_eur, s => `${intNum(s.base_hist_adjudicatario_count)} contr.`),
      moneyRow("BASE (Adjudicante)", s => s.base_hist_adjudicante_eur, s => `${intNum(s.base_hist_adjudicante_count)} contr.`),
      moneyRow("BASE (Derrapagem mod.)", s => s.base_mod_delta_preco_eur, s => `${intNum(s.base_mod_count)} mod.`),
      moneyRow("BASE (Anúncios)", s => s.base_anuncios_preco_base_eur, s => `${intNum(s.base_anuncios_count)} anún.`, "base_anuncios_count", "anuncios_sem_preco_base"),
      moneyRow("IGF (Recebido)", s => s.igf_recebido_eur, s => `${intNum(s.igf_recebido_count)} reg.`),
      moneyRow("Benefícios Fiscais (AT)", s => s.bf_total_eur, s => `${intNum(s.bf_registos_count)} reg.`)
    ];
    const numericCols = items.map((_, i) => i + 1);
    $("cmp-table").innerHTML = table(headers, metricRows, numericCols, { type: "compare-table", labels });
  } catch (e) {
    if (controller !== state.cmpReq) return;
    $("cmp-table").innerHTML = "";
    $("cmp-error").textContent = e.message || "Erro ao comparar entidades.";
    $("cmp-error").hidden = false;
  } finally {
    clearTimeout(timer);
    if (controller === state.cmpReq) state.cmpReq = null;
  }
}
$("cmp-run").onclick = loadCompare;
$("cmp-input").addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); loadCompare(); } });
$("cmp-table").onclick = event => {
  const btn = event.target.closest("[data-open-nif]");
  if (btn) openEntityFromAnalytics(btn.dataset.openNif);
};
updateCompareBadge();
