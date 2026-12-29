"use strict";

// O painel não usa o armazenamento do navegador nem as listas de favoritos.
let watchSession;
function showHistory(token) {
  watchSession?.abort();
  const session = watchSession = new AbortController();
  const entity = $("watch-nif"), days = $("watch-days"), kind = $("watch-kind"), source = $("watch-source");
  const status = $("watch-status"), events = $("watch-events"), totals = $("watch-totals");
  const minimum = $("watch-min"), target = $("watch-target"), message = $("watch-message");
  const mode = $("watch-mode"), threshold = $("watch-threshold"), controls = $("watch-controls");
  const names = {
    entidade:"Identificação", base:"BASE", base_modificacoes:"BASE · Modificações", prr:"PRR",
    pt2030:"Portugal 2030", pt2020:"Portugal 2020", eu_fts:"Fundos UE", igf:"IGF",
    beneficios_fiscais:"Benefícios fiscais", gleif:"GLEIF", gleif_relacoes:"GLEIF · Relações",
    acss:"ACSS", cordis:"CORDIS", ted:"TED"
  };
  const labels = {
    award:"Adjudicação como fornecedor", purchase:"Compra", contract:"Novo contrato",
    contract_changed:"Contrato alterado", amendment:"Modificação contratual",
    indicator_added:"Novo indicador", indicator_changed:"Indicador alterado",
    added:"Primeira observação", changed:"Registo alterado"
  };
  const fields = {
    preco:"Preço", preco_final:"Preço final", adjudicatario:"Fornecedor", adjudicante:"Comprador",
    requisicoes:"Requisições", pais_comprador:"País do comprador", publicacao:"Publicação",
    inicio:"Início", cae:"CAE", pme:"PME", bic:"BIC", aprovado_operacao:"Aprovado na operação",
    executado_operacao:"Executado na operação"
  };
  const money = new Set(["preco","preco_final","aprovado","contratado","executado","pago",
    "aprovado_operacao","executado_operacao","valor","consumido"]);
  const pageSize = 200;
  let report, request, editing = false;
  function options(select, initial, pairs) {
    const items = initial ? [new Option(initial, "")] : [];
    for (const [value,text] of pairs) items.push(new Option(text, value));
    select.replaceChildren(...items);
  }
  options(source, "Todas as fontes", Object.entries(names));
  options(kind, "Todos os tipos", Object.entries(labels));
  const euroInput = input => Math.round(Number(input.value) * 100);
  function validate(input) {
    input.setCustomValidity(Number.isSafeInteger(euroInput(input)) ? "" : "Indica um montante mais baixo.");
    return input.reportValidity();
  }
  function describe(records) {
    return records.map(row => Object.entries(row).filter(([,v]) => v != null).map(([k,v]) => {
      const key = fields[k] || k.replaceAll("_", " ");
      const value = ["adjudicante","adjudicatario"].includes(k) ? (v ? "Sim" : "Não")
        : money.has(k) ? eur(v) : v;
      return esc(key[0].toUpperCase() + key.slice(1)) + " · " + esc(value);
    }).join(" &nbsp; / &nbsp; ")).join("<br>");
  }
  function eventCard(item, name, cents) {
    let key = item.key;
    if (key.startsWith("[")) {
      try { key = JSON.parse(key).filter(x => x != null).join(" · "); } catch { /* chave de texto */ }
    }
    const detected = new Date(item.detected_at).toLocaleString("pt-PT", {dateStyle:"short", timeStyle:"short"});
    return `<details><summary>
          <span><strong>${esc(labels[item.kind])}</strong><small>${esc(names[item.source] || item.source)}</small></span>
          <span>${esc(name)}<small>${esc(item.nif)}</small></span>
          <span class="number">${cents == null ? "—" : esc(eur(cents / 100))}<small>${esc(detected)}</small></span>
          </summary>
          ${key !== item.nif ? `<p>Referência · ${esc(key)}</p>` : ""}
          ${item.previous ? `<p><b>Antes</b> · ${describe(item.previous)}</p>` : ""}
          <p><b>Agora</b> · ${describe(item.current)}</p></details>`;
  }

  function plot({series, summary}) {
    $("watch-charts").hidden = !summary.total;
    if (!summary.total) return;
    const day = 86400000, end = Date.parse(new Date().toISOString().slice(0,10));
    const start = end - summary.days * day, step = Math.ceil((summary.days + 1) / 14);
    const short = t => new Date(t).toLocaleDateString("pt-PT",{day:"2-digit",month:"2-digit",timeZone:"UTC"});
    const buckets = [];
    for (let t=start; t<=end; t+=step*day) {
      const until = Math.min(end,t+(step-1)*day);
      const range = short(t) + (until===t ? "" : " – " + short(until));
      buckets.push({range, values:[0,0,0], total:0});
    }
    for (const [date, counts] of Object.entries(series)) {
      const b = buckets[Math.floor((Date.parse(date)-start)/day/step)];
      if (b) counts.forEach((v,i) => {b.values[i]+=v; b.total+=v;});
    }
    const peak = Math.max(1,...buckets.map(b=>b.total));
    const trend = $("watch-trend"), hint = $("watch-bucket");
    trend.replaceChildren();
    const legend = ["contratos BASE", "financiamentos", "outras"];
    buckets.forEach(({range, values}) => {
      const bar = document.createElement("button");
      const detail = range+" · "+values.map((v,i)=>intNum(v)+" "+legend[i]).join(" · ");
      bar.type = "button";
      bar.setAttribute("aria-label", detail);
      bar.onfocus = bar.onmouseenter = bar.onclick = () => { hint.textContent = detail; };
      bar.innerHTML = values.map((v,i) => v ? `<i class="${["contracts","funding","other"][i]}" style="height:${v*100/peak}%"></i>` : "").join("");
      trend.append(bar);
    });
    $("watch-range").innerHTML = `<span>${short(start)}</span><span>Máximo · ${intNum(peak)}</span><span>${short(end)}</span>`;
    hint.textContent = "Seleciona uma coluna para ver as contagens.";
    const sums = new Map();
    for (const g of summary.groups) sums.set(g.source,(sums.get(g.source)||0)+g.count);
    const ranking = [...sums].sort((a,b)=>b[1]-a[1]).slice(0,5);
    $("watch-breakdown").replaceChildren(...ranking.map(([key,count])=>{
      const row = document.createElement("button");
      row.innerHTML = `<span>${esc(names[key] || key)}</span><span>${intNum(count)}</span><i><b style="width:${100*count/ranking[0][1]}%"></b></i>`;
      row.title = "Filtrar por fonte";
      row.onclick = () => {source.value = source.value === key ? "" : key; refresh();};
      return row;
    }));
  }

  function download(format) {
    if (!report?.summary.total) return;
    const {summary} = report;
    const headings = ["NIF", "Entidade", "Fonte", "Alteração", "Registos"];
    const rows = summary.groups.map(g=>[g.nif,g.name,names[g.source]||g.source,labels[g.kind],g.count]);
    let content;
    if (format === "csv") {
      const cell = v => {
        const text = String(v);
        const prefix = /^[\s\u0000-\u001f]*[=+@-]/.test(text) ? "'" : "";
        return '"' + prefix + text.replaceAll('"','""') + '"';
      };
      const context = ["Dias","Mínimo (€)"];
      const {minimum} = report.filters;
      content = "\ufeff"+[[...headings,...context],...rows.map(r=>[...r,summary.days,minimum])]
        .map(r=>r.map(cell).join(";")).join("\r\n")+"\r\n";
    } else {
      const filters = report.filters;
      const scope = [filters.entity,filters.source,filters.kind,filters.minimum && "Desde "+filters.minimum+" €"];
      content = `<!doctype html><html lang="pt-PT"><meta charset="utf-8">
            <meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
            <title>nifrs · Resumo de alterações</title><style>
            body{font:15px/1.5 system-ui,sans-serif;max-width:980px;margin:5% auto;padding:16px;color:#182133}
            table{width:100%;border-collapse:collapse}th,td{text-align:left;padding:9px;border-bottom:1px solid #d5d9df;overflow-wrap:anywhere}
            th:last-child,td:last-child{text-align:right}small{color:#53647a}tr{break-inside:avoid}
            </style><body><small>nifrs · Resumo privado · ${esc(report.generated)}</small><h1>${intNum(summary.total)} ${summary.total === 1 ? "alteração" : "alterações"} nos últimos ${summary.days} dias</h1>
            <p>${join(scope)}</p><table><thead><tr>${headings.map(h=>`<th>${esc(h)}</th>`).join("")}</tr></thead>
            <tbody>${rows.map(r=>`<tr>${r.map(v=>`<td>${esc(v)}</td>`).join("")}</tr>`).join("")}</tbody></table>
            <p>Contagens por data de deteção no histórico local.</p></body></html>`;
    }
    const link = document.createElement("a");
    link.href = URL.createObjectURL(new Blob([content],{type:`text/${format};charset=utf-8`}));
    link.download = "nifrs-resumo-"+summary.days+"d."+format;
    link.click();
    setTimeout(()=>URL.revokeObjectURL(link.href),1000);
  }
  function manage(open) {
    controls.hidden = !open;
    $("watch-manage").setAttribute("aria-expanded",String(open));
  }
  function showMinimum() {
    threshold.setCustomValidity("");
    threshold.value = (report?.thresholds[target.value] || 0) / 100;
  }
  function render(data, params) {
    const {watched,summary,changes,amounts,offset,editable} = data;
    const byId = new Map(watched.map(w => [w.nif, w.name]));
    const list = watched.map(w => [w.nif,w.name+" · "+w.nif]);
    const selected = params.get("nif") || "";
    const managed = target.value || selected;
    options(entity,"Todas as entidades",list);
    if (selected && !byId.has(selected)) return refresh();
    entity.value = selected;
    if (offset && !changes.length) return refresh();
    data.generated = new Date().toLocaleString("pt-PT");
    data.filters = {
      entity:entity.selectedOptions[0].textContent, source:source.selectedOptions[0].textContent,
      kind:kind.selectedOptions[0].textContent, minimum:minimum.value.replace(".",",")
    };
    report = data;
    $("watch-access").textContent = "Painel privado · " + (editable ? "Edição" : "Só leitura");
    $("watch-count").textContent = intNum(watched.length) + (watched.length === 1 ? " entidade" : " entidades") +
      " · Avisos " + ({on:"após sincronizar",weekly:"semanais",off:"desligados"})[data.mode];
    $("watch-manage").hidden = $("watch-sync").hidden = !editable;
    $("watch-help").hidden = editable;
    if (editable) {
      options(target,null,list);
      if (byId.has(managed)) target.value = managed;
      mode.value = data.mode;
      showMinimum();
      $("watch-subscription").hidden = !watched.length;
      if (!watched.length) manage(true);
    } else manage(false);
    const count = (...kinds) => intNum(summary.groups.reduce((n,g) => n + (kinds.includes(g.kind) ? g.count : 0), 0));
    totals.innerHTML = kpiGrid([
      {label:"Novidades", value:intNum(summary.total)},
      {label:"Adjudicações", value:count("award")},
      {label:"Alterações contratuais", value:count("contract_changed","amendment")},
      {label:"Indicadores", value:count("indicator_added","indicator_changed")}
    ]);
    plot(data);
    $("watch-csv").disabled = $("watch-html").disabled = !summary.total;
    status.textContent = !watched.length ? (editable ? "Adiciona o primeiro NIF para estabelecer uma referência." : "Para começar, usa nifrs watch add <NIF> no terminal.")
      : !changes.length ? "Sem novidades para estes filtros."
      : "Abre uma alteração para comparar os valores. As datas indicam quando o nifrs detetou a alteração.";
    events.innerHTML = changes.map((item,i) => eventCard(item,byId.get(item.nif),amounts[i])).join("");
    $("watch-pages").hidden = summary.total <= pageSize;
    $("watch-page").textContent = intNum(offset+1)+"–"+intNum(offset+changes.length)+" de "+intNum(summary.total);
    $("watch-prev").disabled = offset===0;
    $("watch-next").disabled = offset+changes.length>=summary.total;
  }
  function api(options) {
    return {mode:"same-origin",redirect:"error",cache:"no-store",credentials:"omit",...options,
      headers:{Authorization:"Bearer "+token, ...options.headers}};
  }
  function setBusy(busy) {
    controls.inert = busy;
    $("watch-sync").disabled = busy;
    $("watch-refresh").disabled = $("watch-filters").inert = editing;
  }
  function clearData() {
    report = null;
    events.replaceChildren();
    totals.replaceChildren();
    $("watch-charts").hidden = $("watch-pages").hidden = true;
    $("watch-csv").disabled = $("watch-html").disabled = true;
  }
  async function refresh(offset=0) {
    request?.abort();
    request = new AbortController();
    const signal = AbortSignal.any([request.signal,session.signal]);
    clearData();
    setBusy(true);
    if (!validate(minimum)) {
      status.textContent = "Corrige o mínimo para ver os resultados.";
      return;
    }
    const params = new URLSearchParams({days:days.value});
    if (entity.value) params.set("nif", entity.value);
    if (source.value) params.set("source",source.value);
    if (kind.value) params.set("kind",kind.value);
    if (minimum.value) params.set("min_cents",euroInput(minimum));
    if (offset) params.set("offset",offset);
    status.textContent = "A consultar o histórico local…";
    try {
      const r = await fetch("/local/watch?" + params, api({signal}));
      if (!r.ok) throw new Error();
      const data = await r.json();
      if (!signal.aborted) {
        setBusy(editing);
        render(data,params);
      }
    } catch {
      if (signal.aborted) return;
      clearData();
      manage(false);
      $("watch-sync").hidden = $("watch-manage").hidden = true;
      status.textContent = "Histórico indisponível. Volta a abrir a ligação privada do terminal.";
    }
  }
  async function edit(action, done) {
    if (editing || !report?.editable) return;
    editing = true;
    message.textContent = "A guardar…";
    setBusy(true);
    try {
      const r = await fetch("/local/watch",api({method:"POST",headers:{"Content-Type":"application/json"},
        body:JSON.stringify(action),signal:session.signal}));
      if (!r.ok) {
        message.textContent = r.status===400 ? "Indica um NIF coletivo válido ou verifica o montante."
          : r.status===404 && action.action==="add" ? "NIF ausente da base atual. Verifica o número e a sessão."
          : "Não foi possível guardar. Confirma a ligação privada e tenta novamente.";
        return;
      }
      const result = await r.json();
      if (session.signal.aborted) return;
      message.textContent = done(result);
      await refresh();
    } catch {
      if (!session.signal.aborted) message.textContent = "Sem resposta. Atualiza a lista antes de repetir a operação.";
    } finally {
      if (!session.signal.aborted) {
        editing = false;
        setBusy(!report);
      }
    }
  }
  $("watch-add").onsubmit = e => {
    e.preventDefault();
    const nif = $("watch-new").value.trim();
    edit({action:"add",nif}, result => {
      $("watch-new").value = "";
      target.replaceChildren(new Option(nif,nif));
      entity.value = "";
      return result.added ? "Entidade adicionada. A edição atual serve de referência." : "A entidade já está na lista.";
    });
  };
  $("watch-subscription").onsubmit = e => {
    e.preventDefault();
    if (validate(threshold)) edit({action:"threshold",nif:target.value,cents:euroInput(threshold)}, r =>
      r.saved ? "Mínimo guardado para novos avisos." : "A entidade já não está na lista.");
  };
  $("watch-notifications").onsubmit = e => {
    e.preventDefault();
    if (!report || mode.value===report.mode) return;
    if (report.mode!=="off" && !confirm("Mudar de modo limpa os avisos pendentes e preserva o histórico. Continuar?")) {
      mode.value = report.mode;
      return;
    }
    edit({action:"notifications",mode:mode.value},()=> "Modo de notificação guardado.");
  };
  $("watch-remove").onclick = () => {
    const w = report?.watched.find(x=>x.nif===target.value);
    if (!w || !confirm(`Deixar de acompanhar ${w.name} (${w.nif})? O histórico e os avisos desta entidade serão apagados definitivamente.`)) return;
    edit({action:"remove",nif:w.nif,since:w.since}, r => {
      if (entity.value===w.nif) entity.value="";
      return r.removed ? "Entidade e histórico removidos." : "A subscrição mudou. Verifica a lista.";
    });
  };
  $("watch-sync").onclick = () => edit({action:"sync"}, r => "Sincronização concluída · Novidades detetadas · "+r.changes);
  $("watch-manage").onclick = () => manage(controls.hidden);
  $("watch-refresh").onclick = () => refresh();
  $("watch-filters").onsubmit = e => {e.preventDefault(); refresh();};
  $("watch-clear").onclick = () => {
    entity.value = source.value = kind.value = minimum.value = "";
    days.value = "7";
    refresh();
  };
  $("watch-prev").onclick = () => {if (report) refresh(Math.max(0,report.offset-pageSize));};
  $("watch-next").onclick = () => {if (report) refresh(report.offset+pageSize);};
  $("watch-csv").onclick = () => download("csv");
  $("watch-html").onclick = () => download("html");
  target.onchange = showMinimum;
  threshold.oninput = () => threshold.setCustomValidity("");
  minimum.oninput = () => {minimum.setCustomValidity(""); $("watch-csv").disabled = $("watch-html").disabled = true;};
  entity.onchange = () => {
    if (entity.value) target.value = entity.value;
    refresh();
  };
  for (const input of [days,source,kind,minimum]) input.onchange = () => refresh();
  options(entity,"Todas as entidades",[]);
  target.replaceChildren();
  $("watch-filters").reset();
  $("watch-new").value = threshold.value = message.textContent = $("watch-count").textContent = "";
  $("watch-access").textContent = "Sessão privada";
  $("watch-sync").hidden = $("watch-manage").hidden = $("watch-help").hidden = true;
  setBusy(true);
  $("mode-watch").hidden = false;
  setAppMode("watch");
  manage(false);
  refresh();
}
