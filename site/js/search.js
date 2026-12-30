"use strict";

function showProfile(p, recordVisit = false) {
  state.profile = p;
  state.indicatorReq?.abort();
  state.indicatorReq = null;
  network?.destroy();
  network = null;
  $("explore").open = false;
  $("explore-body").replaceChildren();
  delete $("explore-body").dataset.loaded;
  if (p && recordVisit) remember(p);
  else library();
  state.ineReq?.abort();
  state.ineReq = null;
  $("ine-result").hidden = true;
  $("ine-result").textContent = "";
  $("check-ine").hidden = !state.live;
  $("check-ine").disabled = false;
  state.viesReq?.abort();
  state.viesReq = null;
  actionsMenu(false);
  $("vies-result").hidden = true;
  $("vies-result").textContent = "";
  $("check-vies").disabled = false;
  $("check-vies").textContent = "Validar IVA UE (VIES)";
  $("entity").hidden = !p;
  $("examples-bar").hidden = !!p || state.loading;
  for (const button of $("results").querySelectorAll(".hit")) {
    if (button.dataset.nif === p?.nif) button.setAttribute("aria-current", "true");
    else button.removeAttribute("aria-current");
  }
  if (p) {
    const base = p.portal_base;
    const perAdj = base.como_adjudicatario?.total_no_periodo || 0;
    const perBuy = base.como_adjudicante?.total_no_periodo || 0;
    if (perAdj || perBuy) {
      state.buyer = perBuy > perAdj;
    } else {
      const h = base.resumo_historico;
      state.buyer = !!(h && h.tot_adjudicante > h.tot_adjudicatario);
    }
    $("name").textContent = cleanText(p.nome_principal);
    const g = p.gleif;
    const metaParts = [
      esc(p.nif),
      esc(kinds[p.kind] || p.kind),
      p.sede && esc(p.sede + (p.contexto?.sede_fonte ? ` (${p.contexto.sede_fonte})` : "")),
      p.cae && `CAE ${esc(p.cae)}${p.contexto?.caes_prr?.length === 1 ? " (PRR)" : ""}`,
      p.pme != null && (p.pme ? "PME" : "Não PME") + (p.contexto?.pme_ano ? ` (BASE ${esc(p.contexto.pme_ano)})` : ""),
      g && `LEI ${esc(g.lei)}${g.entity_status && g.entity_status !== "ACTIVE" ? " (" + esc(g.entity_status) + ")" : ""}`
    ].filter(Boolean);
    const metaTags = [
      p.startup && `<span class="meta-tag">${esc(p.startup.estatuto)}</span>`,
      p.consignacao_irs && `<span class="meta-tag">${esc(p.consignacao_irs.ativo_ultimo_ano_disponivel ? `Consignação IRS (${p.consignacao_irs.ultimo_ano})` : `Consignação IRS (até ${p.consignacao_irs.ultimo_ano})`)}</span>`
    ].filter(Boolean);
    $("meta").innerHTML = metaParts.join('<span class="sep">·</span>') + (metaTags.length ? " " + metaTags.join(" ") : "");
    const counts = computeTabCounts(p);
    if (state.tab !== 0 && state.tab !== sourcesTab && counts[state.tab] === 0) {
      state.tab = 0;
    }
  }
  showTab(state.tab);
}

$("check-ine").onclick = async () => {
  actionsMenu(false);
  if (!state.live || !state.profile) return;
  const controller = new AbortController();
  state.ineReq = controller;
  const box = $("ine-result");
  box.hidden = false;
  box.textContent = "A consultar o WebInq do INE…";
  $("check-ine").disabled = true;
  try {
    const res = await get("entities/" + encodeURIComponent(state.profile.nif) + "/ine-cae", controller.signal);
    if (state.ineReq !== controller) return;
    box.textContent = [res.nome, `CAE Rev. ${res.revisao} · ${res.cae}`, res.designacao, "INE · WebInq"].filter(Boolean).join(" — ");
  } catch (e) {
    if (state.ineReq === controller) box.textContent = e.message || "Consulta do INE indisponível.";
  } finally {
    if (state.ineReq === controller) {
      state.ineReq = null;
      $("check-ine").disabled = false;
      const link = document.createElement("a");
      link.href = "https://www.sicae.pt/consulta.aspx";
      link.target = "_blank";
      link.rel = "noopener noreferrer";
      link.textContent = "Confirmar os CAE no SICAE ↗";
      box.append(" · ", link);
    }
  }
};

$("check-vies").onclick = async () => {
  actionsMenu(false);
  const p = state.profile;
  if (!p) return;
  const box = $("vies-result");
  if (!state.live) {
    box.hidden = false;
    box.textContent = "A validação em tempo real no EU VIES requer a API local ligada (executa `nifrs serve`).";
    return;
  }
  state.viesReq?.abort();
  const controller = new AbortController();
  state.viesReq = controller;
  const timer = setTimeout(() => controller.abort("timeout"), 12000);
  $("check-vies").disabled = true;
  $("check-vies").textContent = "A validar…";
  box.hidden = false;
  box.textContent = "A consultar EU VIES em tempo real…";
  try {
    const res = await get("entities/" + encodeURIComponent(p.nif) + "/vies", controller.signal);
    if (controller !== state.viesReq) return;
    const prefix = res.status === "valid" ? "✓ IVA UE válido" : (res.status === "invalid" ? "✗ Não registado no VIES" : "⚠ EU VIES indisponível");
    const details = [res.vat_number, res.name, res.address, res.message].filter(Boolean).join(" · ");
    box.innerHTML = `<span class="${res.status === "valid" ? "accent" : ""}">${esc(prefix)}</span> — ${esc(details)}`;
  } catch (e) {
    if (controller !== state.viesReq) return;
    box.textContent = e.message || "Falha ao consultar o serviço EU VIES.";
  } finally {
    clearTimeout(timer);
    if (controller === state.viesReq) {
      state.viesReq = null;
      $("check-vies").disabled = false;
      $("check-vies").textContent = "Validar IVA UE (VIES)";
    }
  }
};

function expand(open) {
  $("results-rail").classList.toggle("open", open);
  $("expand").setAttribute("aria-expanded", open);
  $("expand").firstElementChild.textContent = open ? "Fechar lista" : "Ver lista";
}
$("expand").onclick = () => expand($("expand").getAttribute("aria-expanded") !== "true");

function showHits(hits, initial = false) {
  const showRail = hits.length > 1;
  $("results-rail").hidden = !showRail;
  $("workspace").classList.toggle("has-rail", showRail);
  $("rail-title").textContent = initial ? "Entidades" : "Resultados";
  $("count").textContent = intNum(hits.length);
  $("expand").hidden = !showRail;
  expand(false);
  $("results").innerHTML = hits.map(h => `
        <li><button class="hit" data-nif="${esc(h.nif)}">
          <span class="split"><code>${esc(h.nif)}</code>${arrow}</span>
          <span class="hit-name">${esc(h.nome_principal)}</span>
          <small>${join([h.sede, (h.is_startup || h.startup) && "Startup", (h.is_consignacao_irs || h.consignacao_irs) && "Consignação IRS"])}</small>
        </button></li>`).join("");
  $("results").scrollTop = 0;
}

function error(message = "") {
  $("error").textContent = message;
  $("error").hidden = !message;
}

function popover(open) {
  $("popover").hidden = !open;
  $("mode").setAttribute("aria-expanded", open);
}
$("mode").onclick = () => popover($("popover").hidden);
document.addEventListener("click", event => {
  if (!event.target.closest(".connection")) popover(false);
  if (!event.target.closest(".identity-actions")) actionsMenu(false);
});
document.addEventListener("focusin", event => {
  if (!event.target.closest(".connection")) popover(false);
  if (!event.target.closest(".identity-actions")) actionsMenu(false);
});

function setMode(live, status) {
  state.live = live;
  resetOperations();
  $("mode-operations").hidden = !live;
  if (!live && state.appMode === "operations") setAppMode("entities");
  $("search-sector").hidden = true;
  $("query").placeholder = live ? "NIF, nome, cae:62, cpv:722 ou freguesias:Porto" : "Pesquisar por NIF ou nome da entidade";
  $("query").setAttribute("aria-label", $("query").placeholder);
  state.status = status;
  loadNotebook();
  state.tab = 0;
  $("mode-label").textContent = live ? "Local" : "Demo";
  $("mode").classList.toggle("live", live);
  $("mode-title").textContent = live ? "API local ligada" : "Ligar à API local";
  const server = embedded ? esc(location.origin) : "http://127.0.0.1:8080";
  const localNote = embedded ? "" : " <code>127.0.0.1</code> é o teu próprio computador.";
  $("mode-info").innerHTML = live
    ? `As consultas são enviadas para <code>${server}</code>.${localNote}`
    : `Executa <code>nifrs serve</code> para consultar a base local em <code>${server}</code>.${localNote}`;
  $("switch").textContent = live ? "Usar demonstração" : "Ligar à API local";
  $("scope").textContent = live ? intNum(status.total_entities) + " entidades · " + intNum(status.sources.length) + " fontes"
    : demo ? intNum(Object.keys(demo.profiles).length) + " entidades de exemplo" : "";
  $("query").value = "";
  updateTabBadges();
  syncRankingFilters();
  // As outras vistas mostravam os dados da ligação anterior.
  if (state.appMode === "calls") reloadCalls();
  else if (!["entities", "watch"].includes(state.appMode)) setAppMode(state.appMode);
}

function loadDemo() {
  setMode(false, demo?.status);
  const hits = demo ? examples.map(b => demo.profiles[b.textContent]).filter(Boolean) : [];
  showHits(hits, true);
  showProfile(hits[0]);
  if (!hits.length) error("Não foi possível carregar os dados de demonstração.");
}

async function get(path, signal) {
  const response = await fetch(apiBase + "/api/v1/" + path, { signal, redirect: "error", credentials: "omit" });
  const data = await response.json();
  if (!response.ok) {
    throw Object.assign(new Error(data.error || "Erro da API local (HTTP " + response.status + ")."), { status: response.status });
  }
  return data;
}

async function run(task, connecting = false) {
  state.request?.abort();
  const controller = new AbortController();
  state.request = controller;
  const timer = setTimeout(() => controller.abort("timeout"), 12000);
  error();
  state.loading = true;
  if (connecting) {
    $("mode-label").textContent = "A ligar…";
    $("mode").disabled = true;
  }
  showProfile(null);
  try {
    await task(controller.signal);
  } catch (e) {
    if (controller !== state.request) return;
    if (connecting && !state.live) loadDemo();
    const unavailable = e instanceof TypeError || e instanceof SyntaxError || controller.signal.aborted;
    error(unavailable ? "Não foi possível contactar a API local. Confirma que o comando nifrs serve está em execução." : e.message);
  } finally {
    clearTimeout(timer);
    if (controller === state.request) {
      state.loading = false;
      state.request = null;
      $("mode").disabled = false;
      $("mode-label").textContent = state.live ? "Local" : "Demo";
      $("examples-bar").hidden = !!state.profile;
      showTab(state.tab);
    }
  }
}

const profile = (nif, signal) => get("entities/" + encodeURIComponent(nif) + "?limit=30", signal);

function connect() {
  run(async signal => {
    const status = await get("status", signal);
    if (!Array.isArray(status.sources) || !Number.isFinite(status.total_entities)) {
      throw new Error("A resposta da API local não é válida.");
    }
    setMode(true, status);
    showHits([], true);
    const first = await profile(examples[0].textContent, signal);
    showHits([first], true);
    showProfile(first);
  }, true);
}
$("switch").onclick = () => {
  popover(false);
  $("mode").focus();
  if (state.live) run(loadDemo);
  else connect();
};

const normalize = s => cleanText(s).normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
function search() {
  const raw = $("query").value.trim();
  const q = /^(?:PT\s*)?[\d .-]+$/i.test(raw) ? raw.replace(/\D/g, "") : raw;
  $("query").blur();
  const sector = /^cae:\s*(\d{2,5})$/i.exec(raw)?.[1];
  $("search-sector").hidden = !state.live || !sector;
  if (sector) {
    $("search-sector").textContent = `Ver indicadores do setor e dados do INE para o CAE ${sector} →`;
    $("search-sector").onclick = () => {
      $("agg-kind").value = "sector";
      $("agg-query").value = sector;
      setAppMode("aggregates");
    };
  }
  if (state.tab === sourcesTab) state.tab = 0;
  run(async signal => {
    showHits([]);
    if (!q) {
      if (!state.live) loadDemo();
      return;
    }
    if (/^\d+$/.test(q) && q.length !== 9) throw new Error("O NIF deve ter 9 dígitos.");
    let hits;
    let selected;
    if (!state.live) {
      const words = normalize(q).split(/\s+/);
      hits = Object.values(demo?.profiles || {}).filter(p => {
        const text = normalize([p.nif, p.nome_principal, ...p.nomes_alternativos].join(" "));
        return words.every(word => text.includes(word));
      });
      selected = hits[0];
    } else if (/^\d{9}$/.test(q)) {
      selected = await profile(q, signal);
      hits = [selected];
    } else {
      const filter = /^(cae|cpv|freguesias):\s*(.*)$/i.exec(q);
      const params = new URLSearchParams({ limit: "30" });
      if (filter) {
        const key = filter[1].toLowerCase();
        const value = filter[2].trim();
        if (!value) throw new Error("Indica um código, uma categoria CPV ou um concelho após o prefixo.");
        if (key === "freguesias") {
          params.set("fonte", key);
          params.set("sede", value);
          params.set("limit", "200");
        } else {
          params.set(key, value);
        }
      } else {
        params.set("q", q);
      }
      hits = await get("search?" + params, signal);
    }
    showHits(hits);
    if (!hits.length) {
      error(state.live ? "Não foram encontradas entidades." :
        "Sem resultados na demonstração. Escolhe um exemplo ou liga a API local para pesquisar a base completa.");
      return;
    }
    showProfile(selected || await profile(hits[0].nif, signal), true);
  });
}
document.querySelector(".search-form").onsubmit = event => {
  event.preventDefault();
  search();
};
$("query").oninput = () => {
  $("search-sector").hidden = true;
  if (!$("query").value) {
    run(() => state.live ? showHits([]) : loadDemo());
  }
};
$("query").onfocus = () => { $("shortcut").textContent = "Esc"; };
$("query").onblur = () => { $("shortcut").textContent = "/"; };
examples.forEach(button => {
  button.onclick = () => {
    $("query").value = button.textContent;
    search();
  };
});
$("results").onclick = event => {
  const button = event.target.closest(".hit");
  if (!button) return;
  const nif = button.dataset.nif;
  if ($("expand").getAttribute("aria-expanded") === "true") $("expand").focus();
  expand(false);
  if (state.tab === sourcesTab) state.tab = 0;
  if ($("entity").getBoundingClientRect().top < 0) $("entity").scrollIntoView();
  run(async signal => showProfile(state.live ? await profile(nif, signal) : demo.profiles[nif], true));
};

document.addEventListener("keydown", event => {
  if (document.body.inert || event.ctrlKey || event.altKey || event.metaKey || event.isComposing) return;
  if (event.key === "Escape") {
    if (!$("actions-menu").hidden) {
      actionsMenu(false);
      $("more-actions-btn").focus();
    } else if (!$("popover").hidden) {
      popover(false);
      $("mode").focus();
    } else if (event.target === $("query")) {
      event.preventDefault();
      $("query").blur();
    }
  }
  if (event.target.matches("input, textarea, select, [contenteditable]")) return;
  if (event.key === "/") {
    event.preventDefault();
    if (state.appMode !== "entities") setAppMode("entities");
    $("query").focus();
    $("query").select();
  } else if (state.appMode === "entities" && /^[1-9]$/.test(event.key)) {
    event.preventDefault();
    showTab(Number(event.key) - 1, true);
  } else if (state.appMode === "entities" && event.key === "0" && tabs.length >= 10) {
    event.preventDefault();
    showTab(9, true);
  }
});

function buildClientReportMarkdown(p) {
  const lines = [`# ${cleanText(p.nome_principal)} (NIF ${p.nif}) — Resumo (Modo Demonstração)`, ""];
  lines.push(`- **Tipo:** ${kinds[p.kind] || p.kind || "-"}`);
  if (p.cae) lines.push(`- **CAE:** ${p.cae}`);
  if (p.sede) lines.push(`- **Sede:** ${p.sede}`);
  if (p.gleif?.lei) lines.push(`- **GLEIF LEI:** ${p.gleif.lei} (${p.gleif.entity_status || "-"})`);
  if (p.startup?.estatuto) lines.push(`- **Startup Portugal:** ${p.startup.estatuto}`);
  if (p.consignacao_irs) lines.push(`- **Consignação IRS/IVA:** último ano ${p.consignacao_irs.ultimo_ano}`);
  lines.push("", "## Resumo", "");
  for (const r of (p.prr?.totais_por_papel || [])) {
    lines.push(`- **PRR (${r.papel}):** ${eur(r.valor_contratado)} (${intNum(r.num_projetos)} proj. · pago ${eur(r.valor_pago)})`);
  }
  if (p.pt2030?.total_operacoes) lines.push(`- **PT2030:** ${eur(p.pt2030.entidade_fundo_aprovado_total)} (${intNum(p.pt2030.total_operacoes)} op.)`);
  if (p.pt2020?.total_operacoes) {
    const q = pt2020Coverage(p.pt2020);
    lines.push(`- **PT2020 / MAR2020:** ${eur(q.approved)} estimados (${intNum(p.pt2020.total_operacoes)} op.)` + (q.note ? " " + q.note : ""));
  }
  if (p.eu_fts?.total_registos) lines.push(`- **Fundos UE (EU FTS):** ${eur(p.eu_fts.montante_contratado_total)} (${intNum(p.eu_fts.total_registos)} reg.)`);
  if (p.portal_base?.resumo_historico) {
    const h = p.portal_base.resumo_historico;
    lines.push(`- **Portal BASE Adjudicatário:** ${eur(h.tot_valor_adjudicatario)} (${intNum(h.tot_adjudicatario)} contratos)`);
    lines.push(`- **Portal BASE Adjudicante:** ${eur(h.tot_valor_adjudicante)} (${intNum(h.tot_adjudicante)} contratos)`);
  }
  if (p.subvencoes?.total_recebidas) lines.push(`- **Subvenções IGF (Recebidas):** ${eur(p.subvencoes.valor_total_recebido)} (${intNum(p.subvencoes.total_recebidas)} reg.)`);
  if (p.beneficios_fiscais?.total_registos) lines.push(`- **Benefícios Fiscais AT:** ${eur(p.beneficios_fiscais.valor_total)} (${intNum(p.beneficios_fiscais.total_registos)} reg.)`);
  if (p.financas_municipais?.ultimo) {
    const u = p.financas_municipais.ultimo;
    lines.push(`- **Finanças Municipais (${p.financas_municipais.ultimo_ano}):** Receitas ${eur(u.receitas_total_eur)} | Despesas ${eur(u.despesas_total_eur)}`);
  }
  const ind = p.analise?.indicadores_contratacao;
  if (ind && (ind.ajustes_diretos_acima_limiar?.length || ind.derrapagens_relevantes?.length || ind.concursos_concorrente_unico_adjudicante || ind.concursos_concorrente_unico_adjudicatario)) {
    lines.push("", "## Indicadores Objetivos (Portal BASE)", "");
    if (ind.concursos_concorrente_unico_adjudicante) {
      const s = ind.concursos_concorrente_unico_adjudicante;
      lines.push(`- **Concursos c/ 1 concorrente (adjudicante):** ${intNum(s.concursos_1_concorrente)}/${intNum(s.total_concursos_com_dados)} (${percent(s.pct_1_concorrente)})`);
    }
    if (ind.ajustes_diretos_acima_limiar?.length) {
      lines.push(`- **Ajustes diretos sucessivos acima do limiar CCP:** ${intNum(ind.ajustes_diretos_acima_limiar.length)} par(es)`);
    }
    if (ind.derrapagens_relevantes?.length) {
      lines.push(`- **Modificações c/ derrapagem relevante:** ${intNum(ind.derrapagens_relevantes.length)} contrato(s)`);
    }
  }
  lines.push("", `*Resumo parcial gerado no modo demonstração da interface web nifrs (snapshot: ${p.built_at || "-"}). Para o dossiê integral, usa \`nifrs report ${p.nif}\` ou liga a \`nifrs serve\`.*`);
  return lines.join("\n");
}

$("report-html").onclick = () => {
  const p = state.profile;
  if (!p) return;
  if (state.live) {
    const url = `${apiBase}/api/v1/entities/${encodeURIComponent(p.nif)}/report?format=html&limit=25`;
    window.open(url, "_blank", "noopener,noreferrer");
    return;
  }
  const md = buildClientReportMarkdown(p);
  const htmlDoc = `<!doctype html><html lang="pt-PT"><head><meta charset="utf-8"><title>${esc(p.nome_principal)} (NIF ${esc(p.nif)}) — Resumo</title><style>@page{size:A4;margin:14mm}body{font-family:system-ui,sans-serif;max-width:860px;margin:28px auto;padding:0 20px;line-height:1.5;color:#111}pre{white-space:pre-wrap;font-family:inherit}button{padding:7px 14px;margin-bottom:16px;background:#0f766e;color:#fff;border:0;border-radius:5px;cursor:pointer}@media print{button{display:none}}</style></head><body><button onclick="window.print()">Imprimir / Guardar PDF</button><pre>${esc(md)}</pre></body></html>`;
  const blobUrl = URL.createObjectURL(new Blob([htmlDoc], { type: "text/html;charset=utf-8" }));
  window.open(blobUrl, "_blank", "noopener,noreferrer");
  setTimeout(() => URL.revokeObjectURL(blobUrl), 60000);
};

$("report-md").onclick = async () => {
  actionsMenu(false);
  const p = state.profile;
  if (!p) return;
  $("error").hidden = true;
  let md;
  let filename = `nifrs-${p.nif}.md`;
  if (state.live) {
    try {
      const resp = await fetch(`${apiBase}/api/v1/entities/${encodeURIComponent(p.nif)}/report?format=md&limit=25`, { redirect: "error", credentials: "omit" });
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      md = await resp.text();
    } catch (err) {
      $("error").textContent = `Não foi possível obter o relatório completo da API local (${err.message || "erro de rede"}). Tenta novamente.`;
      $("error").hidden = false;
      return;
    }
  } else {
    md = buildClientReportMarkdown(p);
    filename = `nifrs-${p.nif}-demo-resumo.md`;
  }
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([md], { type: "text/markdown;charset=utf-8" }));
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
};

$("export").onclick = () => {
  actionsMenu(false);
  const p = state.profile;
  if (!p) return;
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([JSON.stringify(p, null, 2)], { type: "application/json" }));
  link.download = `nifrs-${p.nif}.json`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
};
