"use strict";

// === Avisos do Portugal 2030 e do PRR ===
const callSources = {
  pt2030: { nome: "Portugal 2030", lista: "https://portugal2030.pt/avisos/" },
  prr: { nome: "PRR", lista: "https://recuperarportugal.gov.pt/candidaturas-prr/" }
};
const officialCalls = source => `<a class="link-btn" href="${callSources[source].lista}" target="_blank" rel="noopener noreferrer">lista oficial do ${callSources[source].nome}</a>`;
const callEdition = (source, day) => callSources[source].nome + (day ? " com dados de " + date(day) : "");
const plural = (n, one, many) => `${intNum(n)} ${n === 1 ? one : many}`;
const prrName = "Nos avisos do PRR, a designação é a do investimento. A fonte não publica o nome do aviso.";

function callsTable(calls, common) {
  return table(
    ["Aviso", "Designação", "Operações", "Fundo aprovado", "Mediana", "Pago", ...(common ? ["Entidades em comum"] : [])],
    calls.map((c, i) => [
      state.live || demo?.avisos?.[c.codigo]
        ? `<button type="button" class="link-btn mono" data-open-call="${esc(c.codigo)}">${esc(c.codigo)}</button>`
        : `<code>${esc(c.codigo)}</code>`,
      esc(c.designacao || "—"),
      intNum(c.total_operacoes),
      `<span title="${esc(eur(c.fundo_aprovado))}">${compactEur(c.fundo_aprovado)}</span>`,
      compactEur(c.fundo_mediano),
      percent(c.pago_pct),
      ...(common ? [intNum(common[i])] : [])
    ]),
    [2, 3, 4, 5, 6], { nowrap: [0], wrap: [1], cardFull: [1] }
  );
}

function callsView(found, text) {
  if (!found.total) {
    return `<p class="empty">Nenhum aviso com operações aprovadas corresponde a «${esc(text)}». ` +
      (state.live
        ? `Pode ainda não haver aprovações. Confirma na ${officialCalls("pt2030")} ou na ${officialCalls("prr")}.`
        : "A demonstração contém apenas alguns avisos. Liga a API local para pesquisar todos.") + "</p>";
  }
  const hidden = found.total - found.avisos.length;
  return callsTable(found.avisos) +
    (hidden ? `<p class="note">E mais ${plural(hidden, "aviso", "avisos")}. Aumenta o limite ou acrescenta termos à pesquisa.</p>` : "") +
    (found.avisos.some(c => c.fonte === "prr") ? `<p class="omitted-note">${prrName}</p>` : "");
}

const plannedCalls = () => $("call-mode").value === "planned";
const planPage = "https://portugal2030.pt/plano-anual-de-avisos/";
const noBreakdown = "Há fundo aprovado nas operações, mas a base regista 0 € para cada entidade.";
const missingShares = (aviso, entidades) =>
  aviso.fonte === "pt2030" && aviso.fundo_aprovado > 0 && entidades[0]?.fundo_aprovado === 0;

function planBeneficiaries({ aviso, entidades, total_entidades }, nif) {
  if (!entidades.length) return "—";
  if (nif) {
    const e = entidades[0];
    return `<button type="button" class="link-btn" data-open-nif="${esc(e.nif)}">${esc(e.nome || e.nif)}</button>` +
      `<small>${plural(e.operacoes, "operação", "operações")} deste NIF · ${plural(total_entidades, "entidade", "entidades")} na edição</small>`;
  }
  const hidden = total_entidades - entidades.length;
  const note = missingShares(aviso, entidades) ? `<small>${noBreakdown}</small>` : "";
  return note + '<ul>' + entidades.map(e =>
    `<li><button type="button" class="link-btn" data-open-nif="${esc(e.nif)}" title="${esc(e.nif)} · ${esc(eur(e.fundo_aprovado))}">${esc(e.nome || e.nif)}</button></li>`
  ).join("") + "</ul>" + (hidden > 0
    ? `<button type="button" class="link-btn" data-open-call="${esc(aviso.codigo)}">Ver mais no retrato · ${plural(total_entidades, "entidade", "entidades")}</button>`
    : "");
}

function planView(plan, nif) {
  const source = plan.fonte.startsWith("https://portugal2030.pt/") ? plan.fonte : planPage;
  const hidden = plan.total - plan.avisos.length;
  const heading = `<p class="callout">As datas do <a class="link-btn" href="${esc(source)}" target="_blank" rel="noopener noreferrer">Plano Anual de Avisos</a> são previsões. Confirma a abertura na ${officialCalls("pt2030")}.</p>` +
    (nif ? `<p class="note">NIF ${esc(nif)} · Apenas edições com a mesma designação e os mesmos programas. A participação anterior não confirma elegibilidade.</p>` : "");
  if (!plan.total) return heading + empty("Nenhuma previsão corresponde aos filtros.");
  return heading + plan.avisos.map(item => {
    const history = item.historico.length ? table(
      ["Aviso anterior", "Comparação", nif ? "Operações da edição" : "Operações", "Mediana por operação", nif ? "Participação da entidade" : "Entidades beneficiárias"],
      item.historico.map(entry => {
        const { aviso, correspondencia } = entry;
        return [
          `<button type="button" class="link-btn mono" data-open-call="${esc(aviso.codigo)}">${esc(aviso.codigo)}</button>`,
          correspondencia === "mesma_designacao" ? "Mesma designação" :
            correspondencia === "sugestao_programas" ? "Sugestão · aprovações em parte dos programas" :
            `Sugestão a confirmar<small>${esc(aviso.designacao)}</small>`,
          intNum(aviso.total_operacoes),
          eur(aviso.fundo_mediano),
          planBeneficiaries(entry, nif)
        ];
      }),
      [2, 3], { nowrap: [0], wrap: [1, 4], cardFull: [1, 4] }
    ) : '<p class="note">Sem histórico comparável na base.</p>';
    return `<article class="record planned-call">
      <div class="flex">
        <code>${esc(date(item.inicio_previsto) || "Sem data")} → ${esc(date(item.fim_previsto) || "—")}</code>
        ${tag("ID " + item.id)}${esc(item.programa)}
        <strong title="${esc(eur(item.dotacao_fundo))}">Dotação ${join([compactEur(item.dotacao_fundo), item.fundo])}</strong>
      </div>
      <h4>${esc(item.designacao)}</h4>
      <p class="note">${join([item.natureza, item.tipo_beneficiario, item.modalidade, item.regioes])}</p>
      ${item.objetivo_especifico ? `<p class="note">${esc(item.objetivo_especifico)}</p>` : ""}
      ${history}
    </article>`;
  }).join("") + (hidden ? `<p class="note">E mais ${plural(hidden, "previsão", "previsões")}. Aumenta o limite ou filtra a pesquisa.</p>` : "");
}

function callView(c, back) {
  const prr = c.fonte === "prr";
  const fund = c.fundo_por_operacao;
  const grade = c.nota;
  const cards = [{
    label: "Operações aprovadas", value: intNum(c.total_operacoes),
    sub: c.total_entidades
      ? `${plural(c.total_entidades, "entidade", "entidades")}, ${intNum(c.entidades_pt2020)} já com fundos do Portugal 2020` : ""
  }, {
    label: "Fundo aprovado", value: compactEur(c.fundo_aprovado), title: eur(c.fundo_aprovado),
    sub: c.custo_elegivel_aprovado == null ? "" : `${percent(c.cofinanciamento_pct)} de ${compactEur(c.custo_elegivel_aprovado)} de custo elegível`
  }];
  if (fund) {
    cards.push({
      label: "Fundo por operação · mediana", value: compactEur(fund.mediana), title: eur(fund.mediana),
      sub: fund.operacoes < 4 ? `de ${compactEur(fund.minimo)} a ${compactEur(fund.maximo)}`
        : `metade entre ${compactEur(fund.q1)} e ${compactEur(fund.q3)}`
    });
  }
  cards.push(grade ? {
    label: "Nota das aprovadas · mediana", value: decimal2.format(grade.mediana),
    sub: `de ${decimal2.format(grade.minimo)} a ${decimal2.format(grade.maximo)}` +
      (grade.operacoes < c.total_operacoes ? ` · em ${plural(grade.operacoes, "operação", "operações")}` : "")
  } : { label: "Nota das aprovadas", value: "—", sub: "Não publicada" });

  const top = 10;
  let out = (back ? `<button type="button" class="link-btn note" data-call-list>← ${plannedCalls() ? "Plano Anual de Avisos" : "Lista de avisos"}</button>` : "") +
    `<div class="meta" style="margin-top:12px"><code>${esc(c.codigo)}</code>${tag(callSources[c.fonte].nome)}</div>` +
    `<h2 id="call-name" tabindex="-1" style="margin:4px 0 20px">${esc(c.designacao || c.codigo)}</h2>` +
    kpiGrid(cards) +
    execBar("Executado sobre o fundo aprovado", c.fundo_executado, c.fundo_aprovado) +
    execBar("Pago sobre o fundo aprovado", c.fundo_pago, c.fundo_aprovado);
  if (c.operacoes_sem_entidade) {
    out += `<p class="callout">${c.operacoes_sem_entidade === 1
          ? "Uma operação não tem entidade identificada na fonte. Conta para os totais, mas fica fora da lista."
          : `${intNum(c.operacoes_sem_entidade)} operações não têm entidade identificada na fonte. Contam para os totais, mas ficam fora da lista.`}</p>`;
  }
  if (c.operacoes_sem_atividade > 0) {
    out += `<p class="note">Com atividade identificada em ${intNum(c.total_operacoes - c.operacoes_sem_atividade)} de ${intNum(c.total_operacoes)} operações.</p>`;
  }
  if (c.atividades.length) {
    const rows = c.atividades.slice(0, top);
    out += `<h3>${prr ? "Operações por atividade da entidade (CAE)" : "Atividade das operações (CAE)"}</h3>` + table(
      ["CAE", "Atividade", "Operações", "Parte"],
      rows.map(a => [`<code>${esc(a.cae_divisao)}</code>`, esc(a.designacao), intNum(a.operacoes),
        barCell(percent(a.operacoes_pct), a.operacoes_pct, rows[0].operacoes_pct)]),
      [2, 3], { nowrap: [0], wrap: [1], cardFull: [1] }
    );
    if (prr && c.atividades.length > 1) out += '<p class="note">Um projeto pode ter beneficiários finais de várias atividades.</p>';
    if (c.atividades.length > top) out += `<p class="note">E mais ${plural(c.atividades.length - top, "atividade", "atividades")}.</p>`;
  }
  if (c.entidades.length) {
    const hidden = c.total_entidades - c.entidades.length;
    const open = (e, text, cls = "") => state.live || demo?.profiles?.[e.nif]
      ? `<button type="button" class="link-btn${cls}" data-open-nif="${esc(e.nif)}">${esc(text)}</button>`
      : cls ? `<code>${esc(text)}</code>` : esc(text);
    out += missingShares(c, c.entidades)
      ? `<h3>Entidades beneficiárias</h3><p class="note">${noBreakdown}</p>`
      : "<h3>Entidades com mais fundo aprovado</h3>";
    out += table(
      ["NIF", "Entidade", "Operações", "Fundo aprovado"],
      c.entidades.map(e => [open(e, e.nif, " mono"), open(e, e.nome), intNum(e.operacoes),
        barCell(eur(e.fundo_aprovado), e.fundo_aprovado, c.entidades[0].fundo_aprovado)]),
      [2, 3], { nowrap: [0], wrap: [1], cardFull: [1] }
    );
    if (hidden > 0) out += `<p class="note">E mais ${plural(hidden, "entidade", "entidades")}.${state.live ? " Aumenta o limite para ver mais." : ""}</p>`;
  }
  if (c.avisos_relacionados.length) {
    const rows = c.avisos_relacionados.slice(0, top);
    out += `<h3>${prr ? "Outros avisos do mesmo investimento" : "Outros avisos com a mesma designação"}</h3>` +
      callsTable(rows.map(r => r.aviso), rows.map(r => r.entidades_comuns));
    if (c.avisos_relacionados.length > top) out += `<p class="note">E mais ${plural(c.avisos_relacionados.length - top, "aviso", "avisos")}.</p>`;
  }
  return out + `<p class="omitted-note">A fonte só inclui operações aprovadas. A nota mais baixa não é a nota de corte. ` +
    `${prr ? prrName + " " : ""}Consulta os avisos abertos e as regras na ${officialCalls(c.fonte)}.</p>`;
}

// As mesmas regras da API para reconhecer um código completo.
function callKey(text) {
  const raw = text.trim().toUpperCase().replace(/[‐‑–—]/g, "-").replace(/\s*\/\s*/g, "/");
  const prr = /^\D*?0*(\d+)\/(C\d+-I\d+[A-Z0-9.-]*)\/(\d{4})$/.exec(raw);
  if (prr) return `${prr[1]}/${prr[2].replaceAll(".", "-")}/${prr[3]}`;
  const pt2030 = /^([A-Z0-9]+)\s*-\s*(\d{4})\s*-\s*0*(\d+[A-Z]?)$/.exec(raw);
  return pt2030 ? pt2030.slice(1).join("-") : null;
}

function demoCalls(text, limit) {
  const key = callKey(text);
  const words = normalize(text).split(/\s+/).filter(Boolean);
  const avisos = Object.values(demo?.avisos || {})
    .filter(c => {
      if (key) return callKey(c.codigo) === key;
      const own = normalize([callSources[c.fonte].nome, c.codigo, c.designacao].join(" "));
      return words.every(word => own.includes(word));
    })
    .map(c => ({ ...c, fundo_mediano: c.fundo_por_operacao?.mediana }));
  const day = source => avisos.find(c => c.fonte === source)?.edicao;
  return { edicoes: { pt2030: day("pt2030"), prr: day("prr") }, total: avisos.length, avisos: avisos.slice(0, limit) };
}

const callText = () => $("call-query").value.trim();
const callNif = () => plannedCalls() ? $("call-nif").value.trim() : "";
const callLimit = () => Math.max(1, Math.min(200, Number($("call-limit").value) || 20));

/** Com um código abre o aviso. Sem ele, pesquisa o texto do formulário. */
async function loadCalls(code, { back = !!code, focus = back } = {}) {
  state.callReq?.abort();
  const controller = new AbortController();
  state.callReq = controller;
  const timer = setTimeout(() => controller.abort("timeout"), 15000);
  const text = callText();
  const limit = callLimit();
  const desde = $("call-from").value;
  const beneficiary = callNif();
  // O aviso fica escolhido durante o pedido, para resistir a mudanças seguidas do limite.
  const choose = () => { state.call = code ? { code, text, desde, beneficiary, limit, back } : null; };
  choose();
  const fetchCalls = path => get("funding-calls" + path, controller.signal);
  $("call-error").hidden = true;
  $("call-meta").textContent = "";
  $("call-body").innerHTML = empty("A consultar os avisos…");
  try {
    if (!code) {
      const params = new URLSearchParams({ limit });
      if (text) params.set("q", text);
      if (plannedCalls()) {
        if (!state.live) {
          $("call-body").innerHTML = empty("Liga a API local para consultar as previsões do Portugal 2030 e comparar edições anteriores.");
          return;
        }
        if (desde) params.set("desde", desde);
        const nif = beneficiary.replace(/^pt/i, "").replace(/[\s.\-‐‑–—]/g, "");
        if (beneficiary) {
          // Não incluir NIFs pessoais no URL. A API valida o dígito de controlo.
          if (!/^(?:[56]\d|7[12789]|9[0189])\d{7}$/.test(nif))
            throw new Error("Indica o NIF de uma pessoa coletiva ou entidade pública.");
          params.set("beneficiario", nif);
        }
        const plan = await fetchCalls("/planned?" + params);
        if (controller !== state.callReq) return;
        if (nif && plan.avisos.some(p => !p.historico.length || p.historico.some(h =>
          h.correspondencia !== "mesma_designacao" || h.entidades.length !== 1 || h.entidades[0].nif !== nif)))
          throw new Error("A API ligada não aplicou o filtro de beneficiário. Atualiza o nifrs.");
        $("call-meta").textContent = [
          plural(plan.total, "aviso previsto", "avisos previstos"),
          "Portugal 2030" + (plan.edicao ? " · Plano de " + date(plan.edicao) : ""),
          plan.edicao_operacoes && "Aprovações publicadas em " + date(plan.edicao_operacoes)
        ].filter(Boolean).join(" · ");
        $("call-body").innerHTML = planView(plan, nif);
        return;
      }
      const found = state.live ? await fetchCalls("?" + params) : demoCalls(text, limit);
      if (controller !== state.callReq) return;
      if (text && found.total === 1) {
        code = found.avisos[0].codigo;
        choose();
      } else {
        const editions = Object.keys(callSources)
          .filter(source => found.avisos.some(c => c.fonte === source))
          .map(source => callEdition(source, found.edicoes[source]));
        $("call-meta").textContent = found.total
          ? [plural(found.total, "aviso com operações aprovadas", "avisos com operações aprovadas"), ...editions].join(" · ") +
            (state.live ? "" : " · Modo demonstração")
          : "";
        $("call-body").innerHTML = callsView(found, text);
        return;
      }
    }
    const call = state.live ? await fetchCalls(`/${encodeURIComponent(code)}?limit=${limit}`) : { ...demo.avisos[code], entidades: demo.avisos[code].entidades.slice(0, limit) };
    if (controller !== state.callReq) return;
    const [program, ...others] = call.programas;
    $("call-meta").textContent = [
      program && program + (others.length ? ` e mais ${plural(others.length, "programa", "programas")}` : ""),
      callEdition(call.fonte, call.edicao)
    ].filter(Boolean).join(" · ");
    $("call-body").innerHTML = callView(call, back);
    // Quem abre um aviso a meio da página volta ao início do retrato.
    if (focus) {
      $("call-name").focus({ preventScroll: true });
      if ($("view-calls").getBoundingClientRect().top < 0) $("view-calls").scrollIntoView();
    }
  } catch (e) {
    if (controller !== state.callReq) return;
    const old = !code && e.status === 404;
    $("call-body").innerHTML = "";
    $("call-error").textContent = controller.signal.aborted || e instanceof TypeError || e instanceof SyntaxError
      ? "Não foi possível contactar a API local. Confirma que o comando nifrs serve está em execução."
      : old ? "O nifrs em execução é anterior a esta vista. Instala a versão mais recente para consultar os avisos." : e.message;
    $("call-error").hidden = false;
  } finally {
    clearTimeout(timer);
    if (controller === state.callReq) state.callReq = null;
  }
}
/** Atualiza o aviso aberto. Sem um aviso aberto, repete a pesquisa. */
function reloadCalls() {
  const { code, back } = state.call || {};
  if (code && (state.live || demo?.avisos?.[code])) loadCalls(code, { back, focus: false });
  else loadCalls();
}
function submitCalls(event) {
  // Com o mesmo texto, o limite aplica-se às entidades do aviso aberto.
  const same = state.call?.text === callText() && state.call.desde === $("call-from").value &&
    state.call.beneficiary === callNif();
  if (same && (event.target.id === "call-limit" || state.call.limit !== callLimit())) reloadCalls();
  else loadCalls();
}
$("call-run").onclick = submitCalls;
const historyHint = $("call-query").placeholder;
function syncCallFilters() {
  const plan = plannedCalls();
  $("call-date").hidden = !plan;
  $("call-entity").hidden = !plan;
  $("call-query-label").textContent = plan ? "ID, tema, programa ou região" : "Código ou tema do aviso";
  $("call-query").placeholder = plan ? "ex.: internacionalização PME" : historyHint;
  $("call-recent").textContent = plan ? "Limpar" : "Recentes";
}
function openEntityPlan(nif) {
  $("call-mode").value = "planned";
  $("call-query").value = "";
  $("call-from").value = "";
  $("call-nif").value = nif;
  syncCallFilters();
  setAppMode("calls");
  $("call-nif").focus();
}
$("call-mode").onchange = () => {
  syncCallFilters();
  if (callKey(callText())) $("call-query").value = "";
  loadCalls();
};
$("call-recent").onclick = () => { $("call-query").value = ""; $("call-from").value = ""; $("call-nif").value = ""; loadCalls(); };
for (const id of ["call-query", "call-limit", "call-from", "call-nif"]) {
  $(id).addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); submitCalls(e); } });
}
$("call-body").onclick = event => {
  const button = event.target.closest("button");
  if (!button) return;
  if (button.dataset.openNif) openEntityFromAnalytics(button.dataset.openNif);
  else if (button.dataset.openCall) loadCalls(button.dataset.openCall);
  else if (button.hasAttribute("data-call-list")) loadCalls();
};
