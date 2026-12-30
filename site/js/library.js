"use strict";

const renderers = [overview, prrView, pt2030View, pt2020View, euFtsView, baseView, igfView, bfView, analyticsView, sourcesView];
const tabs = views.map((label, index) => {
  const key = index === 9 ? "0" : String(index + 1);
  const button = document.createElement("button");
  button.id = "view-" + index;
  button.setAttribute("role", "tab");
  button.setAttribute("aria-controls", "content");
  button.setAttribute("aria-keyshortcuts", key);
  button.innerHTML = `<span>${label}</span><sup class="tab-count" hidden></sup>`;
  button.onclick = () => showTab(index, true);
  $("tabs").append(button);
  return button;
});

function showTab(index, focus = false) {
  state.tab = index;
  updateTabBadges();
  tabs.forEach((tab, i) => {
    tab.setAttribute("aria-selected", i === index);
    tab.tabIndex = i === index ? 0 : -1;
  });
  if (focus) tabs[index].focus();
  if (index > 0 || focus) {
    tabs[index].scrollIntoView({ behavior: focus ? "smooth" : "instant", block: "nearest", inline: "nearest" });
  } else {
    $("tabs").scrollLeft = 0;
  }
  const panel = $("content");
  panel.setAttribute("aria-labelledby", tabs[index].id);
  if (state.loading) panel.innerHTML = empty("A consultar…");
  else if (index === sourcesTab || state.profile) panel.innerHTML = renderers[index](state.profile);
  else panel.innerHTML = empty("Pesquisa por NIF ou nome para consultar uma entidade.");
}

$("tabs").onkeydown = event => {
  const visible = tabs.map((t, i) => (!t.hidden ? i : -1)).filter(i => i >= 0);
  if (!visible.length) return;
  const cur = Math.max(0, visible.indexOf(state.tab));
  const next = {
    ArrowRight: visible[(cur + 1) % visible.length],
    ArrowLeft: visible[(cur + visible.length - 1) % visible.length],
    Home: visible[0],
    End: visible[visible.length - 1]
  };
  if (Object.hasOwn(next, event.key)) {
    event.preventDefault();
    showTab(next[event.key], true);
  }
};
$("content").onclick = event => {
  const button = event.target.closest("button");
  if (!button) return;
  if (button.dataset.search) {
    $("query").value = button.dataset.search;
    state.tab = 0;
    search();
    return;
  }
  if (button.dataset.openNif) {
    openEntityFromAnalytics(button.dataset.openNif);
    return;
  }
  if (button.dataset.entityPlan) {
    openEntityPlan(button.dataset.entityPlan);
    return;
  }
  if (button.dataset.openOperation) {
    setAppMode("operations");
    openOperation(button.dataset.openOperation, button);
    return;
  }
  if (button.dataset.openCall) {
    setAppMode("calls", button.dataset.openCall);
    return;
  }
  if (button.dataset.tab) showTab(Number(button.dataset.tab), true);
  if (button.hasAttribute("data-buyer")) {
    state.buyer = button.dataset.buyer === "true";
    showTab(state.tab);
    $("content").querySelector('[aria-pressed="true"]')?.focus({ preventScroll: true });
  }
};

function actionsMenu(open) {
  $("actions-menu").hidden = !open;
  $("more-actions-btn").setAttribute("aria-expanded", open);
}
$("more-actions-btn").onclick = () => actionsMenu($("actions-menu").hidden);
$("open-sources").onclick = () => {
  if (state.appMode !== "entities") setAppMode("entities");
  showTab(sourcesTab, true);
  $("tabs").scrollIntoView({ behavior: "smooth", block: "nearest" });
};

// Os favoritos e recentes são independentes da sessão privada.
const notebook = { favorites: [], recent: [] };
const storageKey = () => "nifrs_library_" + (state.live ? "local" : "demo");
let editionNews = "";
function editionChanges(status) {
  if (!status?.built_at || !status.variant) return "";
  const key = "nifrs_edition_" + status.variant;
  const current = {
    date: status.built_at, count: status.total_entities,
    files: Object.fromEntries(status.sources.map(s => [s.fonte, s.sha256]))
  };
  try {
    const last = JSON.parse(localStorage.getItem(key));
    if (last?.date === current.date) return typeof last.news === "string" ? last.news : "";
    if (last?.date && Date.parse(current.date) < Date.parse(last.date)) return "A visualizar uma edição anterior.";
    if (last?.files && Number.isInteger(last.count)) {
      const delta = current.count - last.count;
      const changed = Object.keys(current.files).filter(k => current.files[k] !== last.files[k]).length;
      const removed = Object.keys(last.files).filter(k => !(k in current.files)).length;
      current.news = "Desde " + date(last.date) + " · variação de entidades " +
        (delta > 0 ? "+" : "") + delta.toLocaleString("pt-PT") +
        " · fontes novas ou atualizadas " + changed + (removed ? " · fontes retiradas " + removed : "");
    }
    localStorage.setItem(key, JSON.stringify(current));
  } catch {}
  return current.news || "";
}
function loadNotebook() {
  editionNews = state.live ? editionChanges(state.status) : "";
  $("storage-notice").hidden = true;
  let saved;
  try { saved = JSON.parse(localStorage.getItem(storageKey())); } catch {}
  for (const key of ["favorites", "recent"]) {
    notebook[key] = Array.isArray(saved?.[key]) ? saved[key].filter(x =>
      /^\d{9}$/.test(x?.nif) && typeof x?.name === "string").slice(0, key === "recent" ? 8 : 50) : [];
  }
  library();
}
function storeNotebook() {
  $("storage-notice").hidden = true;
  try { localStorage.setItem(storageKey(), JSON.stringify(notebook)); }
  catch {
    $("storage-notice").textContent = "O navegador não permitiu guardar estas alterações.";
    $("storage-notice").hidden = false;
  }
  library();
}
function library() {
  const status = state.status;
  const warnings = status?.warnings || [];
  $("library-summary").textContent = [
    state.live ? intNum(status.total_entities) + " entidades" : "Demonstração",
    status?.built_at && date(status.built_at),
    notebook.favorites.length ? "★ " + notebook.favorites.length : "Favoritos e recentes",
    warnings.length && warnings.length + (warnings.length === 1 ? " aviso" : " avisos")
  ].filter(Boolean).join("  ·  ");
  $("edition-note").textContent = state.live
    ? [intNum(status.sources.length) + " fontes", status.variant, editionNews, ...warnings].filter(Boolean).join(" · ")
    : "A demonstração contém apenas entidades de exemplo.";
  const coverage = status?.indicator_coverage || [];
  $("indicator-coverage").hidden = !coverage.length;
  $("coverage-table").innerHTML = coverage.length ? table(
    ["Fonte", "Período", "NIF na base", "Correspondência", "Registos"],
    coverage.map(c => [esc(c.source.toUpperCase()), esc(c.period),
      intNum(c.matched_entities) + " de " + intNum(c.eligible_entities),
      Number(c.match_pct).toLocaleString("pt-PT") + "%", intNum(c.observations)]), [2,3,4]) : "";
  for (const key of ["favorites", "recent"]) {
    $(key).innerHTML = notebook[key].map(item =>
      `<button type="button" class="bookmark" data-open-nif="${esc(item.nif)}"><b>${esc(item.name)}</b><small>${esc(item.nif)}</small></button>`
    ).join("") || '<span class="note">Sem entidades nesta lista.</span>';
  }
  $("clear-recent").hidden = !notebook.recent.length;
  const saved = notebook.favorites.some(x => x.nif === state.profile?.nif);
  $("favorite").textContent = saved ? "★" : "☆";
  $("favorite").setAttribute("aria-pressed", String(saved));
  $("favorite").title = saved ? "Remover dos favoritos" : "Guardar nos favoritos";
  $("favorite").setAttribute("aria-label", $("favorite").title);
}
function remember(p) {
  notebook.recent = [{nif:p.nif, name:p.nome_principal}, ...notebook.recent.filter(x => x.nif !== p.nif)].slice(0,8);
  storeNotebook();
}
$("favorite").onclick = () => {
  const p = state.profile;
  if (!p) return;
  if (notebook.favorites.some(x => x.nif === p.nif)) {
    notebook.favorites = notebook.favorites.filter(x => x.nif !== p.nif);
  } else {
    if (notebook.favorites.length >= 50) {
      $("library").open = true;
      $("storage-notice").textContent = "A lista já tem 50 favoritos. Remove um para guardar outro.";
      $("storage-notice").hidden = false;
      return;
    }
    notebook.favorites.unshift({nif:p.nif,name:p.nome_principal});
  }
  storeNotebook();
};
$("clear-recent").onclick = () => {
  notebook.recent = [];
  storeNotebook();
};
$("library").onclick = e => {
  const button = e.target.closest("[data-open-nif]");
  if (button) {
    $("library").open = false;
    openEntityFromAnalytics(button.dataset.openNif);
  }
};
