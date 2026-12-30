"use strict";

// As fichas do modo de demonstração não incluem operações completas.
const operationLink = code => state.live && code
  ? `<button type="button" class="link-btn" data-open-operation="${esc(code)}" aria-label="Ver operação ${esc(code)}">Ver operação</button>` : "";

const operationSources = { pt2030: "Portugal 2030", prr: "PRR", pt2020: "Portugal 2020", mar2020: "MAR 2020" };
let operationRequest;
let operationOrigin;

function resetOperations() {
  operationRequest?.abort();
  operationRequest = null;
  operationOrigin = null;
  $("operation-return").hidden = true;
  $("operation-body").replaceChildren();
  $("operation-status").textContent = "";
  $("operation-code").value = "";
  $("operation-error").hidden = true;
  $("operation-error").textContent = "";
}

function participationTable(op, participants) {
  const prr = op.fonte === "prr";
  const headers = ["Entidade", "Papel", ...(prr ? ["Contratado", "Pago"]
    : op.quotas_estimadas ? ["Quota", "Parte estimada", "Executado estimado"]
    : ["Quota", "Aprovado", "Executado", "Pago"])];
  const cells = participants.map(p => [
    `<button type="button" class="link-btn" data-open-nif="${esc(p.nif)}">${esc(p.nome || p.nif)}</button>` +
      `<small class="mono">${esc(p.nif)}</small>`,
    esc(p.papel || "—") + (p.parcelas > 1 ? `<small>${intNum(p.parcelas)} parcelas</small>` : ""),
    ...(prr ? [eur(p.contratado), eur(p.pago)] :
      [percent(p.percentagem), eur(p.aprovado), eur(p.executado), ...(op.quotas_estimadas ? [] : [eur(p.pago)])])
  ]);
  if (!cells.length) return empty("Nenhum participante corresponde a este filtro.");
  return table(headers, cells, headers.map((_, i) => i).slice(2), { wrap: [0], cardFull: [0] });
}

function showOperation(op, origin) {
  const body = $("operation-body");
  const source = operationSources[op.fonte];
  const title = !op.beneficiario_identificado
    ? "Sem beneficiário coletivo identificado. A designação foi omitida."
    : op.designacao && op.designacao !== "--" ? op.designacao : "Sem designação publicada";
  const previous = op.quotas_estimadas;
  const prr = op.fonte === "prr";
  const hasCall = op.aviso_codigo && (prr || op.fonte === "pt2030");
  const amounts = [
    { label: "Aprovado", value: eur(op.aprovado), tone: "accent" },
    ...(!prr ? [{ label: "Executado", value: eur(op.executado) }] : []),
    ...(!previous ? [{ label: "Pago", value: eur(op.pago) }] : []),
    ...(!prr ? [{ label: "Custo elegível", value: eur(op.custo_elegivel) }] : []),
    ...(prr ? [{ label: "Subvenções", value: eur(op.subvencoes) }, { label: "Empréstimos", value: eur(op.emprestimos) }] : [])
  ];
  const details = [
    ["Início previsto", date(op.inicio_previsto)], ["Início", date(op.inicio)],
    ["Conclusão prevista", date(op.conclusao_prevista)], ["Conclusão", date(op.conclusao)],
    ["Nota", op.nota != null ? num(op.nota) : ""],
    ["Cofinanciamento", op.cofinanciamento_pct != null ? percent(op.cofinanciamento_pct) : ""]
  ].filter(([, value]) => value);
  const note = prr ? "O mesmo financiamento pode constar de vários papéis. Não somes os participantes."
    : previous ? "Estimativas proporcionais ao apoio. O MAR 2020 atribui 100 % ao beneficiário principal identificado."
    : "O fundo individual publicado pode não cobrir todo o apoio à operação.";
  const participants = [...op.participacoes];
  if (origin) participants.sort((a, b) => Number(b.nif === origin) - Number(a.nif === origin));
  const summary = [
    op.codigo, op.estado, op.programa, op.fundo, op.investimento, op.concelho, op.cae && "CAE " + op.cae
  ];
  $("operation-status").textContent = `Edições · Operação ${date(op.edicao) || "—"} · Participantes ${date(op.edicao_entidades) || "—"}`;
  body.innerHTML = `<div class="flex">${tag(source)}${hasCall ? callLink(op.aviso_codigo) : ""}</div>
    <h2 tabindex="-1">${esc(title)}</h2><p class="note">${join(summary)}</p>
    <h3>Montantes da operação</h3>${kpiGrid(amounts)}
    ${details.length ? values(details) : ""}
    <h3>Participações individuais · ${plural(op.total_entidades, "entidade", "entidades")}</h3>
    <p class="note">${esc(note)} O traço indica um valor desconhecido.</p>` +
    (participants.length ? `
      <div class="field" id="operation-filter">
        <label for="operation-member">Filtrar por NIF, nome ou papel</label>
        <input id="operation-member" type="search" autocomplete="off">
      </div>
      <p class="note" role="status" id="operation-count"></p>
      <div id="operation-rows"></div>` : empty("Sem participações coletivas identificadas nesta edição."));
  if (participants.length) {
    const filter = $("operation-member");
    const renderRows = () => {
      const compact = filter.value.replace(/[\s.-]/g, "").replace(/^PT/i, "");
      const terms = /^\d{9}$/.test(compact) ? [compact] : normalize(filter.value).split(/\s+/).filter(Boolean);
      const subset = participants.filter(p => {
        const match = normalize([p.nif, p.nome, p.papel].join(" "));
        return terms.every(t => match.includes(t));
      });
      $("operation-count").textContent = `${intNum(subset.length)} de ${plural(participants.length, "participação", "participações")}`;
      $("operation-rows").innerHTML = participationTable(op, subset);
    };
    filter.oninput = renderRows;
    renderRows();
  }
  if (state.appMode === "operations") body.querySelector("h2").focus({ preventScroll: true });
}

async function openOperation(raw, button) {
  if (!state.live) return;
  const code = raw.trim();
  resetOperations();
  $("operation-code").value = code;
  operationOrigin = button;
  $("operation-return").hidden = !button;
  const controller = new AbortController();
  operationRequest = controller;
  const timer = setTimeout(() => controller.abort("timeout"), 15000);
  try {
    if (!/[a-z]/i.test(code) || !/\d/.test(code) || new TextEncoder().encode(code).length > 160 ||
        !/^[\p{L}\p{N}_.+ /-]+$/u.test(code) || code.split("/").some(part => ["", ".", ".."].includes(part))) {
      throw new Error("Indica o código completo da operação. Confirma as barras e as maiúsculas.");
    }
    $("operation-status").textContent = "A consultar a base local…";
    const op = await get("funding-operations/" + encodeURIComponent(code), controller.signal);
    if (operationRequest !== controller || !state.live) return;
    if (op.codigo !== code || !Object.hasOwn(operationSources, op.fonte) || !Array.isArray(op.participacoes)) {
      throw new Error("A resposta da base local não corresponde à operação pedida.");
    }
    showOperation(op, button?.isConnected && state.profile?.nif);
  } catch (e) {
    if (operationRequest !== controller) return;
    $("operation-status").textContent = "";
    $("operation-body").replaceChildren();
    $("operation-error").hidden = false;
    $("operation-error").textContent = controller.signal.reason === "timeout" ? "A consulta excedeu 15 segundos."
      : e.status === 404 ? "Operação ausente desta edição. Confirma o código e a fonte."
      : e instanceof SyntaxError ? "A API local não inclui fichas de operações. Confirma a versão do nifrs." : e.message;
  } finally {
    clearTimeout(timer);
    if (operationRequest === controller) operationRequest = null;
  }
}

$("operation-form").onsubmit = event => {
  event.preventDefault();
  openOperation($("operation-code").value);
};
$("operation-body").onclick = event => {
  const button = event.target.closest("button");
  if (!button) return;
  if (button.dataset.openNif) {
    operationOrigin = null;
    $("operation-return").hidden = true;
    openEntityFromAnalytics(button.dataset.openNif);
  } else if (button.dataset.openCall) setAppMode("calls", button.dataset.openCall);
};
$("operation-return").onclick = () => {
  setAppMode("entities");
  if (operationOrigin?.isConnected) operationOrigin.focus();
  else $("query").focus();
};
