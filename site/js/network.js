"use strict";

// === Rede de relações ===
// O grafo resulta sempre das fichas já lidas. Expandir ou recolher uma
// entidade só altera a lista de fichas a combinar.
const relationKinds = {
  contrato: "Contratos", parceria: "Parcerias em fundos",
  subvencao: "Subvenções IGF", grupo: "Grupo económico"
};
const relationNames = {
  contrato: ["contratos", "contrato"], parceria: ["registos", "registo"], subvencao: ["subvenções", "subvenção"]
};
const MAX_NET_NODES = 60;
let network = null;

function relationsOf(report, limit) {
  const a = report.analise || {}, me = { id: report.nif, nif: report.nif, nome: report.nome || report.nome_principal };
  const out = [];
  const add = (kind, from, to, other, x, loose = kind === "parceria") => out.push({
    kind, loose, from: from.id, to: to.id, other, count: x.contagem, value: x.valor_total,
    note: x.rel_label_pt || (kind === "parceria" ? (x.fontes || []).join(", ") : "")
  });
  const each = (list, use) => (list || []).slice(0, limit).forEach(x => {
    const other = { id: x.nif || "lei:" + x.lei, nif: x.nif, nome: x.nome, pais: x.pais };
    if (other.id !== me.id) use(other, x);
  });
  each(a.top_compradores_base, (o, x) => add("contrato", o, me, o, x));
  each(a.top_fornecedores_base, (o, x) => add("contrato", me, o, o, x));
  each(a.top_parceiros_consorcio, (o, x) => add("parceria", ...[me, o].sort((p, q) => p.id < q.id ? -1 : 1), o, x));
  each(a.top_concedentes_igf, (o, x) => add("subvencao", o, me, o, x));
  const g = a.grupo_economico || {};
  each(g.empresa_mae_direta, (o, x) => add("grupo", o, me, o, x));
  each(g.empresa_mae_ultima, (o, x) => add("grupo", o, me, o, x));
  each(g.subsidiarias, (o, x) => add("grupo", me, o, o, x));
  each(g.outras_relacoes, (o, x) => add("grupo", me, o, o, x, true));
  return { me, relations: out };
}

function relationText(e) {
  const names = relationNames[e.kind];
  return [
    names && e.count != null ? `${intNum(e.count)} ${names[e.count === 1 ? 1 : 0]}` : "",
    e.value > 0 ? compactEur(e.value) + (e.kind === "parceria" ? " em projetos comuns" : "") : "", e.note
  ].filter(Boolean).join(" · ");
}

function createNetwork(box, profile) {
  const reports = new Map([[profile.nif, profile]]);
  const places = new Map(), positions = new Map();
  const hidden = new Set();
  let open = [], selected = profile.nif, width = 0, message = "", graph, request = null;

  box.innerHTML = `<h3>Rede de relações</h3>
        <p class="note">Mostra as principais entidades de cada tipo. Seleciona uma para ver as ligações. As setas vão do comprador para o fornecedor, de quem concede para quem recebe e da empresa-mãe para a subsidiária.</p>
        <div class="net-bar" id="net-bar" role="group" aria-label="Tipos de ligação"></div>
        <div id="net-graph"></div>
        <div id="net-detail" aria-live="polite"></div>
        <details><summary class="note">Ver ligações em tabela</summary><div id="net-table"></div></details>`;
  const canOpen = nif => nif && (state.live || !!demo?.profiles?.[nif]);

  function build() {
    const limit = width < 520 ? 4 : 6;
    const nodes = new Map(), edges = new Map(), present = new Set();
    let skipped = 0;
    nodes.set(profile.nif, { id: profile.nif, nif: profile.nif, nome: profile.nome_principal, depth: 0 });
    // Uma entidade expandida pode ter deixado de estar visível.
    open = open.filter(nif => reports.has(nif));
    for (const nif of [profile.nif, ...open]) {
      const parent = nodes.get(nif);
      if (!parent) continue;
      for (const r of relationsOf(reports.get(nif), limit).relations) {
        present.add(r.kind);
        if (hidden.has(r.kind)) continue;
        if (!nodes.has(r.other.id)) {
          if (nodes.size >= MAX_NET_NODES) { skipped++; continue; }
          nodes.set(r.other.id, { ...r.other, depth: parent.depth + 1, parent: nif });
        }
        const key = `${r.kind}:${r.from}>${r.to}`;
        if (!edges.has(key)) edges.set(key, r);
      }
    }
    if (!nodes.has(selected)) selected = profile.nif;
    return { nodes, edges: [...edges.values()], present, skipped };
  }

  function layout() {
    const nodes = [...graph.nodes.values()];
    const height = Math.min(700, Math.max(width < 520 ? 400 : 360, 250 + nodes.length * 13));
    // Compradores à esquerda e fornecedores à direita. As restantes
    // relações começam em cima e em baixo.
    const groups = new Map();
    for (const n of nodes) {
      if (n.id === profile.nif || places.has(n.id)) continue;
      const e = graph.edges.find(x => (x.from === n.id && x.to === n.parent) || (x.to === n.id && x.from === n.parent));
      const side = n.parent !== profile.nif ? "volta" : e.kind === "contrato" ? (e.to === n.id ? "direita" : "esquerda") : e.kind === "parceria" ? "baixo" : "cima";
      const key = n.parent + side;
      if (!groups.has(key)) groups.set(key, { side, parent: n.parent, items: [] });
      groups.get(key).items.push(n);
    }
    if (!places.has(profile.nif)) places.set(profile.nif, { x: 0, y: 0 });
    const base = { direita: 0, baixo: Math.PI / 2, esquerda: Math.PI, cima: -Math.PI / 2 };
    for (const { side, parent, items } of groups.values()) {
      const from = places.get(parent) || { x: 0, y: 0 }, outward = Math.atan2(from.y, from.x);
      items.forEach((n, i) => {
        const angle = (base[side] ?? outward) + (i - (items.length - 1) / 2) * .4;
        const far = i % 2 ? 1.35 : 1;
        places.set(n.id, { x: from.x + Math.cos(angle) * far, y: from.y + Math.sin(angle) * far });
      });
    }
    // A simulação usa unidades próprias. O resultado é ajustado à área no
    // fim, para que as entidades não se acumulem nas margens.
    const at = nodes.map(n => places.get(n.id)), index = new Map(nodes.map((n, i) => [n.id, i]));
    for (let step = 0; step < 260; step++) {
      const heat = .12 * (1 - step / 260) + .002, move = at.map(() => ({ x: 0, y: 0 }));
      for (let i = 0; i < at.length; i++) for (let j = i + 1; j < at.length; j++) {
        const dx = at[i].x - at[j].x || .001 * (i + 1), dy = at[i].y - at[j].y || .001 * (j + 1);
        const f = .32 / Math.max(.01, dx * dx + dy * dy);
        move[i].x += dx * f; move[i].y += dy * f;
        move[j].x -= dx * f; move[j].y -= dy * f;
      }
      for (const e of graph.edges) {
        const i = index.get(e.from), j = index.get(e.to);
        const dx = at[i].x - at[j].x, dy = at[i].y - at[j].y, f = Math.hypot(dx, dy);
        move[i].x -= dx * f; move[i].y -= dy * f;
        move[j].x += dx * f; move[j].y += dy * f;
      }
      at.forEach((p, i) => {
        if (nodes[i].id === profile.nif) return;
        const d = Math.hypot(move[i].x, move[i].y) || 1, s = Math.min(d, heat) / d;
        p.x += move[i].x * s;
        p.y += move[i].y * s;
      });
    }
    const margin = Math.min(74, width * .14);
    const fit = (axis, low, high) => {
      const all = at.map(p => p[axis]), min = Math.min(...all), max = Math.max(...all);
      const scale = Math.min(230, (high - low) / Math.max(.001, max - min));
      return v => (low + high) / 2 + (v - (min + max) / 2) * scale;
    };
    const fx = fit("x", margin, width - margin), fy = fit("y", 28, height - 34);
    positions.clear();
    nodes.forEach((n, i) => positions.set(n.id, { x: fx(at[i].x), y: fy(at[i].y) }));
    return height;
  }

  const radius = n => n.id === profile.nif ? 9 : 6;
  const linked = id => graph.edges.filter(e => e.from === id || e.to === id);
  const nameOf = id => graph.nodes.get(id)?.nome || id;

  function labels(height) {
    const near = new Set(linked(selected).flatMap(e => [e.from, e.to]));
    const order = [...graph.nodes.values()].sort((a, b) =>
      (b.id === selected) - (a.id === selected) || a.depth === 0 && -1 || b.depth === 0 && 1 || near.has(b.id) - near.has(a.id) || a.depth - b.depth);
    const used = [...graph.nodes.values()].map(n => {
      const p = positions.get(n.id), r = radius(n) + 1;
      return { id: n.id, x1: p.x - r, x2: p.x + r, y1: p.y - r, y2: p.y + r };
    });
    const out = new Map();
    for (const n of order) {
      const p = positions.get(n.id), full = cleanText(n.nome), max = width < 520 ? 17 : 24;
      const text = full.length > max ? full.slice(0, max - 1).trimEnd() + "…" : full;
      const w = text.length * 6.3 + 6, x = Math.max(w / 2, Math.min(width - w / 2, p.x));
      let best = null;
      for (const y of [p.y + radius(n) + 14, p.y - radius(n) - 7]) {
        const box = { id: n.id, x1: x - w / 2, x2: x + w / 2, y1: y - 10, y2: y + 3 };
        if (box.y2 > height || box.y1 < 0) continue;
        best ??= { x, y, text, quiet: true };
        if (!used.some(u => u.id !== n.id && u.x1 < box.x2 && u.x2 > box.x1 && u.y1 < box.y2 && u.y2 > box.y1)) {
          used.push({ ...box, id: null });
          best = { x, y, text, quiet: false };
          break;
        }
      }
      out.set(n.id, best || { x, y: p.y + 20, text, quiet: true });
    }
    return out;
  }

  function edgePath(e, siblings) {
    const a = positions.get(e.from), b = positions.get(e.to);
    const dx = b.x - a.x, dy = b.y - a.y, d = Math.hypot(dx, dy) || 1;
    // Várias relações entre as mesmas entidades ficam em curvas separadas.
    const sign = e.from < e.to ? 1 : -1, bend = (siblings.indexOf(e) - (siblings.length - 1) / 2) * 34 * sign;
    const mx = (a.x + b.x) / 2 - dy / d * bend, my = (a.y + b.y) / 2 + dx / d * bend;
    const cut = (p, r) => { const l = Math.hypot(mx - p.x, my - p.y) || 1; return [p.x + (mx - p.x) / l * r, p.y + (my - p.y) / l * r]; };
    const s = cut(a, radius(graph.nodes.get(e.from)) + 2), t = cut(b, radius(graph.nodes.get(e.to)) + (e.loose ? 2 : 7));
    return `M${s.map(v => v.toFixed(1))}Q${mx.toFixed(1)},${my.toFixed(1)} ${t.map(v => v.toFixed(1))}`;
  }

  let height = 0;
  function draw(focus = false) {
    const text = labels(height), pairs = new Map();
    for (const e of graph.edges) {
      const key = [e.from, e.to].sort().join("|");
      pairs.set(key, [...(pairs.get(key) || []), e]);
    }
    const line = kind => `<svg class="net-key" viewBox="0 0 26 8" aria-hidden="true"><line class="net-${kind}" x1="1" y1="4" x2="25" y2="4"/></svg>`;
    $("net-bar").innerHTML = Object.entries(relationKinds).filter(([k]) => graph.present.has(k)).map(([k, label]) =>
      `<button type="button" data-net-kind="${k}" aria-pressed="${!hidden.has(k)}">${line(k)}${label}</button>`).join("") +
      (open.length || hidden.size ? '<button type="button" class="link-btn" data-net-reset>Repor</button>' : "");
    $("net-graph").innerHTML = `<svg viewBox="0 0 ${width} ${height}" role="group" aria-label="Rede de relações com ${intNum(graph.nodes.size)} entidades. Usa as setas do teclado para mudar de entidade.">
          <defs><marker id="net-arrow" viewBox="0 0 8 8" refX="1" refY="4" markerWidth="8" markerHeight="8" markerUnits="userSpaceOnUse" orient="auto"><path d="M0 0 8 4 0 8z"/></marker></defs>
          ${graph.edges.map(e => {
            const on = e.from === selected || e.to === selected;
            return `<path class="net-edge net-${e.kind} ${on ? "on" : "off"}" d="${edgePath(e, pairs.get([e.from, e.to].sort().join("|")))}"${e.loose ? "" : ' marker-end="url(#net-arrow)"'}><title>${esc(`${nameOf(e.from)} → ${nameOf(e.to)}\n${relationKinds[e.kind]} · ${relationText(e)}`)}</title></path>`;
          }).join("")}
          ${[...graph.nodes.values()].map(n => {
            const p = positions.get(n.id), t = text.get(n.id), count = linked(n.id).length;
            const cls = ["net-node", n.id === profile.nif && "root", open.includes(n.id) && "open", t.quiet && "quiet"].filter(Boolean).join(" ");
            return `<g class="${cls}" role="button" data-net-node="${esc(n.id)}" tabindex="${n.id === selected ? 0 : -1}" aria-pressed="${n.id === selected}" aria-label="${esc(`${n.nome}, ${n.nif || "sem NIF"}, ${count} ${count === 1 ? "ligação" : "ligações"}`)}">
              <title>${esc(n.nome)}</title><circle class="halo" cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="14"/><circle class="dot" cx="${p.x.toFixed(1)}" cy="${p.y.toFixed(1)}" r="${radius(n)}"/>
              <text x="${t.x.toFixed(1)}" y="${t.y.toFixed(1)}">${esc(t.text)}</text></g>`;
          }).join("")}</svg>`;
    detail();
    $("net-table").innerHTML = table(["De", "Relação", "Para", "Detalhe"], graph.edges.map(e =>
      [esc(nameOf(e.from)), esc(relationKinds[e.kind]), esc(nameOf(e.to)), esc(relationText(e) || "—")]));
    if (focus) box.querySelector(`[data-net-node="${CSS.escape(selected)}"]`)?.focus({ preventScroll: true });
  }

  function detail() {
    const n = graph.nodes.get(selected), mine = linked(selected), root = n.id === profile.nif;
    const sentence = e => {
      const other = nameOf(e.from === n.id ? e.to : e.from), out = e.from === n.id;
      const verb = { contrato: out ? "Compra a" : "Fornece a", parceria: "Parceria com", subvencao: out ? "Concede a" : "Recebe de", grupo: e.loose ? "Relacionada com" : out ? "Empresa-mãe de" : "Subsidiária de" }[e.kind];
      const text = e.kind === "grupo" && !e.loose ? "" : relationText(e);
      return `<li>${verb} <b>${esc(other)}</b>${text ? " · " + esc(text) : ""}</li>`;
    };
    const buttons = [];
    if (!root && canOpen(n.nif)) {
      buttons.push(open.includes(n.nif)
        ? `<button type="button" class="btn-ghost" data-net-close="${esc(n.nif)}">Recolher ligações</button>`
        : `<button type="button" class="btn-ghost" data-net-open="${esc(n.nif)}"${request ? " disabled" : ""}>Mostrar ligações</button>`);
      buttons.push(`<button type="button" class="btn-ghost" data-open-nif="${esc(n.nif)}">Abrir ficha</button>`);
    }
    const notes = [
      message,
      graph.skipped && `Limite de ${MAX_NET_NODES} entidades atingido. Recolhe ligações ou oculta um tipo para ver as restantes.`,
      !n.nif && `Entidade estrangeira sem NIF português${n.pais ? " (" + n.pais + ")" : ""}.`,
      n.nif && !root && !canOpen(n.nif) && "Liga a API local para mostrar as ligações desta entidade."
    ].filter(Boolean);
    $("net-detail").innerHTML = `<b>${esc(n.nome)}</b>${n.nif ? ` <span class="mono muted">${esc(n.nif)}</span>` : ""}
          <ul>${mine.slice(0, 8).map(sentence).join("")}</ul>
          ${mine.length > 8 ? `<p class="note">Mais ${intNum(mine.length - 8)} na tabela.</p>` : ""}
          ${notes.map(x => `<p class="note">${esc(x)}</p>`).join("")}
          ${buttons.length ? `<div class="net-actions">${buttons.join("")}</div>` : ""}`;
  }

  function refresh(focus) {
    graph = build();
    height = layout();
    draw(focus);
  }

  async function expand(nif) {
    message = "";
    if (!reports.has(nif)) {
      const ctrl = request = new AbortController();
      message = "A procurar ligações…";
      detail();
      try {
        reports.set(nif, state.live ? await get("entities/" + encodeURIComponent(nif) + "/analytics?top=6", ctrl.signal) : demo.profiles[nif]);
        if (ctrl !== request) return;
        message = "";
      } catch (e) {
        if (ctrl !== request) return;
        message = e.message || "Ligações indisponíveis.";
      }
      request = null;
      if (message) { detail(); return; }
    }
    const before = graph.nodes.size + graph.edges.length;
    if (!open.includes(nif)) open.push(nif);
    graph = build();
    if (graph.nodes.size + graph.edges.length === before && !graph.skipped) message = "Sem outras ligações para mostrar.";
    height = layout();
    draw(true);
    message = "";
  }

  function select(id, focus) {
    selected = id;
    message = "";
    draw(focus);
  }

  function reset() {
    open = [];
    hidden.clear();
    places.clear();
    selected = profile.nif;
    message = "";
    refresh(true);
  }

  const onclick = e => {
    const target = e.target.closest("[data-net-node],[data-net-kind],[data-net-open],[data-net-close],[data-net-reset]");
    if (!target) return;
    const d = target.dataset;
    if (d.netNode) select(d.netNode, true);
    else if (d.netOpen) expand(d.netOpen);
    else if (d.netClose) { open = open.filter(x => x !== d.netClose); refresh(true); }
    else if (d.netKind) {
      if (!hidden.delete(d.netKind)) hidden.add(d.netKind);
      refresh();
      box.querySelector(`[data-net-kind="${d.netKind}"]`)?.focus({ preventScroll: true });
    } else reset();
  };
  const onkeydown = e => {
    const node = e.target.closest?.("[data-net-node]");
    if (!node) return;
    if (e.key === "Enter" || e.key === " ") { e.preventDefault(); select(node.dataset.netNode, true); return; }
    const way = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!way) return;
    e.preventDefault();
    const from = positions.get(node.dataset.netNode);
    let best = null, score = Infinity;
    for (const id of graph.nodes.keys()) {
      const p = positions.get(id), along = (p.x - from.x) * way[0] + (p.y - from.y) * way[1];
      const across = Math.abs((p.x - from.x) * way[1]) + Math.abs((p.y - from.y) * way[0]);
      if (id !== node.dataset.netNode && along > 1 && along + across * 2 < score) { best = id; score = along + across * 2; }
    }
    if (best) select(best, true);
  };
  box.addEventListener("click", onclick);
  box.addEventListener("keydown", onkeydown);
  const observer = new ResizeObserver(() => {
    const next = Math.round($("net-graph")?.clientWidth || 0);
    if (next < 200 || Math.abs(next - width) < 24) return;
    width = next;
    refresh();
  });
  observer.observe($("net-graph"));
  return {
    destroy() {
      request?.abort();
      request = null;
      observer.disconnect();
    }
  };
}

// === Concentração e comparação ===
const marketNames = p => p === "adjudicante"
  ? { title: "Como comprador", many: "Fornecedores", one: "fornecedor", trade: "Compras" }
  : { title: "Como fornecedor", many: "Compradores", one: "comprador", trade: "Vendas" };
const entityLink = (nif, nome) => `<button class="link-btn" data-open-nif="${esc(nif)}">${esc(nome)}</button>`;

function concentrationView(m) {
  if (!m.concentracao.length) return "";
  return "<h3>Concentração por ano · Portal BASE</h3>" + m.concentracao.map(role => {
    const names = marketNames(role.papel), rows = [...role.anos, ...(role.anos.length > 1 ? [role.periodo] : [])];
    const unknown = role.periodo.contratos_sem_contraparte;
    return `<p class="section-sub">${names.title}</p>` + table(
      ["Ano", "Contratos", "Valor", `Peso do principal ${names.one}`, "Peso dos três principais", `Principal ${names.one}`],
      rows.map(y => [
        y.ano == null ? "Total" : `${esc(y.ano)}${y.parcial ? "<small>Incompleto</small>" : ""}`,
        intNum(y.contratos), eur(y.valor_total),
        y.top1_pct == null ? "—" : barCell(percent(y.top1_pct), y.top1_pct, 100),
        y.top3_pct == null ? "—" : barCell(percent(y.top3_pct), y.top3_pct, 100),
        y.principal ? entityLink(y.principal.nif, y.principal.nome) : "—"
      ]), [1, 2], { nowrap: [0], wrap: [5] }) +
      (unknown ? `<p class="note">${intNum(unknown)} ${unknown === 1 ? "contrato não identifica" : "contratos não identificam"} o ${names.one}. ${unknown === 1 ? "Conta" : "Contam"} para o valor total.</p>` : "");
  }).join("");
}

function comparisonView(c, m) {
  const names = marketNames(c.papel);
  const years = [...new Set([m.ano_inicio, m.ano_fim].filter(Boolean))].join("–");
  const options = c.categorias.some(x => x.cpv === c.cpv) ? c.categorias : [{ cpv: c.cpv, descricao: c.descricao }, ...c.categorias];
  const share = c.quota_valor_pct == null ? "—" : c.quota_valor_pct > 0 && c.quota_valor_pct < .05 ? "menos de 0,1 %" : percent(c.quota_valor_pct);
  const labels = {
    contratos: "Contratos", valor_medio: "Valor médio por contrato", contrapartes: names.many,
    top1_pct: `Peso do principal ${names.one}`, ajustes_diretos_pct: "Ajustes diretos"
  };
  const show = (name, v) => v == null ? "—" : name === "valor_medio" ? eur(v) : name.endsWith("_pct") ? percent(v) : num(v);
  const unknown = c.contratos_sem_contraparte;
  let html = `<div class="market-head"><h3>${names.trade} · comparação na mesma categoria</h3>
        <select aria-label="Categoria de ${names.trade.toLowerCase()}" data-market-cpv="${esc(c.papel)}">${options.map(o =>
          `<option value="${esc(o.cpv)}"${o.cpv === c.cpv ? " selected" : ""}>${esc(o.cpv)} · ${esc(o.descricao)}</option>`).join("")}</select></div>
        <p>Posição <strong>${intNum(c.posicao)}</strong> entre ${intNum(c.entidades)} ${c.entidades === 1 ? "entidade" : "entidades"}, com ${share} do valor · ${intNum(c.contratos)} ${c.contratos === 1 ? "contrato" : "contratos"} · ${eur(c.valor_total)} · ${esc(years)}</p>`;
  if (unknown) html += `<p class="note">${intNum(unknown)} ${unknown === 1 ? "contrato não identifica" : "contratos não identificam"} o ${names.one}.</p>`;
  if (!c.metricas.length) return html + '<p class="note">Não há pelo menos cinco entidades com três ou mais contratos e um valor semelhante nesta categoria.</p>';
  return html + table(["Indicador", "Esta entidade", "Mediana", "Metade central"], c.metricas.map(x => [
    esc(labels[x.nome] || x.nome), show(x.nome, x.valor), show(x.nome, x.mediana),
    x.q1 == null ? "—" : `${show(x.nome, x.q1)} a ${show(x.nome, x.q3)}`
  ]), [1, 2, 3]) +
    `<p class="note">Comparação com as ${intNum(c.semelhantes.length)} entidades de valor mais próximo nesta categoria. A semelhança não significa que concorram entre si.</p>
        <details><summary class="note">Ver as entidades comparadas</summary>` +
    table(["Entidade", "Contratos", "Valor", names.many, `Peso do principal ${names.one}`, "Ajustes diretos"], c.semelhantes.map(x => [
      entityLink(x.nif, x.nome), intNum(x.contratos), eur(x.valor_total), x.contrapartes ? intNum(x.contrapartes) : "—", percent(x.top1_pct), percent(x.ajustes_diretos_pct)
    ]), [1, 2, 3, 4, 5], { wrap: [0] }) + "</details>";
}

function marketView(m) {
  return concentrationView(m) + m.comparacao.map(c => `<section data-market="${esc(c.papel)}">${comparisonView(c, m)}</section>`).join("");
}
// A página pública também se liga a servidores anteriores à v0.17.
function modernIndicators(r) {
  if (r.anos) return r;
  return {
    anos: (r.annual || []).map(x => ({ ano: x.year, papel: x.role, contratos: x.contracts, valor_total: x.amount })),
    anuncios: r.notices || 0, anuncios_excluidos: r.excluded || 0,
    prazos_assinatura: (r.signing || []).map(x => ({ procedimento: x.procedure, anuncios: x.notices, mediana_dias: x.median_days })),
    fontes: (r.extra || []).map(x => ({ fonte: x.source, edicao: x.edition, url: x.url, valores: x.values,
      origem: x.origin === "public" ? "publica" : "local", atribuicao: x.attribution, licenca_url: x.license_url }))
  };
}
function indicatorView(response) {
  const report = modernIndicators(response), annual = report.anos;
  const max = Math.max(0, ...annual.map(x => x.valor_total));
  let html = "";
  if (annual.length) html += '<h3>Contratos por ano · Portal BASE</h3>' +
    table(["Ano", "Papel", "Contratos", "Valor contratual"], annual.map(x =>
      [esc(x.ano), x.papel === "adjudicante" ? "Comprador" : "Fornecedor",
       intNum(x.contratos), barCell(eur(x.valor_total), x.valor_total, max)]), [2,3]);
  if (report.anuncios) {
    html += '<h3>Tempo até à primeira assinatura</h3>' +
      `<p class="note">${intNum(report.anuncios - report.anuncios_excluidos)} de ${intNum(report.anuncios)} anúncios com ligação e datas válidas.</p>`;
    if (report.prazos_assinatura.length) html += table(["Procedimento", "Anúncios", "Mediana"], report.prazos_assinatura.map(x =>
      [esc(x.procedimento), intNum(x.anuncios), Number(x.mediana_dias).toLocaleString("pt-PT") + " dias"]), [1,2]);
  }
  for (const source of report.fontes) {
    const v = source.valores;
    html += `<h3>${esc(source.fonte.toUpperCase())} · ${esc(source.edicao)}</h3>`;
    if (source.origem === "publica") {
      const link = (url, label) => `<a href="${esc(url)}" target="_blank" rel="noopener noreferrer">${esc(label)}</a>`;
      const pages = {acss:"https://transparencia.sns.gov.pt/explore/dataset/exames-convencionados-e-area-mcdt/",
        cordis:"https://cordis.europa.eu/projects", ted:"https://data.ted.europa.eu/"};
      html += `<p class="note">${esc(source.atribuicao)} ${link(pages[source.fonte], "Fonte")} · ${link(source.licenca_url, "Condições de reutilização")}</p>`;
      if (source.fonte === "acss") {
        html += table(["Ano", "Área MCDT", "Atos", "Requisições"],
          v.map(x => [esc(x.ano), esc(x.area), intNum(x.atos), intNum(x.requisicoes)]), [2,3]);
      } else if (source.fonte === "cordis") {
        const roles = {coordinator:"Coordenação", participant:"Participante", thirdParty:"Terceiro", associatedPartner:"Parceiro associado"};
        html += table(["Projeto", "Participação"], v.map(x =>
          [link("https://cordis.europa.eu/project/id/" + encodeURIComponent(x.projeto), x.projeto), esc(roles[x.papel] || x.papel)]));
      } else if (source.fonte === "ted") {
        html += table(["Anúncio", "Publicação", "País do comprador", "Referência"], v.map(x => [
          link("https://ted.europa.eu/pt/notice/-/detail/" + encodeURIComponent(x.anuncio.replace(/^0+/, "")), x.anuncio),
          esc(date(x.data)), esc(x.pais_comprador), esc(x.contrato)]));
      }
      continue;
    }
    html += '<p class="note">Importação local</p>';
    if (source.fonte === "dgal") html += `<p>Prazo médio de pagamentos em ${esc(date(v.data))} · <strong>${v.prazo_medio_dias == null ? "Sem valor validado" : intNum(v.prazo_medio_dias) + " dias"}</strong></p>`;
    else if (source.fonte === "apa") html += `<p>Registos identificados · ${esc(v.registos.join(", "))}</p>`;
    else if (Array.isArray(v) && v.length) {
      const keys = Object.keys(v[0]);
      html += table(keys.map(k => esc(k.replaceAll("_", " "))), v.map(row => keys.map(k => esc(row[k]))), []);
    }
  }
  return html || empty("Sem indicadores adicionais para esta entidade.");
}
$("explore-body").onclick = e => {
  const button = e.target.closest("[data-open-nif]");
  if (button) openEntityFromAnalytics(button.dataset.openNif);
};
$("explore-body").onchange = async e => {
  const papel = e.target.dataset.marketCpv, p = state.profile, ctrl = state.indicatorReq;
  if (!papel || !p || !ctrl) return;
  const section = e.target.closest("section"), cpv = e.target.value;
  section.style.opacity = ".5";
  section.inert = true;
  try {
    const m = await get(`entities/${encodeURIComponent(p.nif)}/market?cpv=${encodeURIComponent(cpv)}`, ctrl.signal);
    if (ctrl !== state.indicatorReq) return;
    const c = m.comparacao.find(x => x.papel === papel);
    section.innerHTML = c ? comparisonView(c, m) : empty("Sem contratos nesta categoria.");
  } catch (err) {
    if (ctrl !== state.indicatorReq) return;
    section.querySelector(".market-error")?.remove();
    section.insertAdjacentHTML("beforeend", `<p class="note market-error" role="alert">${esc(err.message || "Comparação indisponível.")}</p>`);
  }
  section.style.opacity = "";
  section.inert = false;
  section.querySelector("select")?.focus({ preventScroll: true });
};
$("explore").ontoggle = async () => {
  const p = state.profile, box = $("explore-body");
  if (!$("explore").open || !p || box.dataset.loaded === p.nif) return;
  box.dataset.loaded = p.nif;
  network?.destroy();
  network = null;
  box.innerHTML = '<div id="network-body"></div><div id="market-body" role="status" class="note"></div><div id="indicator-body" role="status" class="note"></div>';
  if (relationsOf(p, 1).relations.length) network = createNetwork($("network-body"), p);
  if (!state.live) {
    $("market-body").textContent = "Liga a API local para ver a concentração por ano, a comparação e os indicadores.";
    return;
  }
  const ctrl = new AbortController();
  state.indicatorReq = ctrl;
  const load = async (target, path, view, wait, failure) => {
    target.textContent = wait;
    try {
      const data = await get("entities/" + encodeURIComponent(p.nif) + path, ctrl.signal);
      if (ctrl !== state.indicatorReq) return;
      target.innerHTML = view(data);
      target.classList.remove("note");
      target.removeAttribute("role");
    } catch (e) {
      if (ctrl !== state.indicatorReq) return;
      delete box.dataset.loaded;
      target.textContent = e.message || failure;
    }
  };
  await Promise.all([
    load($("market-body"), "/market", marketView, "A calcular a concentração e a comparação…", "Comparação indisponível."),
    load($("indicator-body"), "/indicators", indicatorView, "A calcular indicadores…", "Indicadores indisponíveis.")
  ]);
};
