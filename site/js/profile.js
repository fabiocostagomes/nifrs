"use strict";

// === Vistas da Ficha de Entidade ===
function computeTabCounts(p) {
  if (!p) return Array(views.length).fill(null);
  const prrCnt = (p.prr?.totais_por_papel || []).reduce((s, r) => s + (r.num_projetos || 0), 0) || (p.prr?.contratualizacao?.length || 0);
  const base = p.portal_base || {};
  const baseCnt = (base.como_adjudicatario?.total_no_periodo || 0) + (base.como_adjudicante?.total_no_periodo || 0)
    || (base.resumo_historico?.num_contratos || 0)
    || (base.anuncios?.total_anuncios || 0)
    || (base.modificacoes?.total_modificacoes || 0);
  const igfCnt = (p.subvencoes?.total_recebidas || 0) + (p.subvencoes?.total_concedidas || 0);
  const a = p.analise;
  const hasAnalytics = !!(p.financas_municipais || (a && (
    a.base_como_adjudicatario || a.base_como_adjudicante || a.benchmark_setor ||
    a.grupo_economico || a.indicadores_contratacao ||
    a.convites_base || a.categorias_cpv?.length ||
    a.top_compradores_base?.length || a.top_fornecedores_base?.length ||
    a.top_parceiros_consorcio?.length || a.top_concedentes_igf?.length
  )));
  return [
    null,
    prrCnt,
    p.pt2030?.total_operacoes || 0,
    p.pt2020?.total_operacoes || 0,
    p.eu_fts?.total_registos || 0,
    baseCnt,
    igfCnt,
    p.beneficios_fiscais?.total_registos || 0,
    hasAnalytics ? "•" : 0,
    state.status?.sources?.length ?? null
  ];
}

function updateTabBadges() {
  const counts = computeTabCounts(state.profile);
  const hasProfile = !!state.profile;
  tabs.forEach((btn, i) => {
    const badge = btn.querySelector(".tab-count");
    const c = counts[i];
    if (i === sourcesTab) {
      btn.hidden = hasProfile && state.tab !== sourcesTab;
    } else if (hasProfile && i !== 0) {
      btn.hidden = c === 0 && state.tab !== i;
    } else {
      btn.hidden = false;
    }
    if (c == null || c === 0 || c === "•") {
      badge.hidden = true;
    } else {
      badge.hidden = false;
      badge.textContent = c >= 10000 ? `${Math.round(c / 1000)}k` : intNum(c);
    }
  });
}

function overview(p) {
  const { prr, pt2030: a, pt2020: b, portal_base: base, subvencoes: igf, startup } = p;
  const fts = p.eu_fts || { total_registos: 0, total_projetos_distintos: 0, montante_contratado_total: 0, montante_consumido_total: 0, anos_abrangidos: [], totais_por_programa: [], registos: [] };
  const bf = p.beneficios_fiscais || { total_registos: 0, valor_total: 0, anos_abrangidos: [], totais_por_ano: [], totais_por_imposto: [], registos: [] };
  const cons = p.consignacao_irs;

  // Architectural metric strip no topo de Resumo (zero bordas coloridas)
  const hero = [];
  const h = base.resumo_historico;
  const sup = base.como_adjudicatario, buy = base.como_adjudicante;
  const adjV = h ? h.tot_valor_adjudicatario : sup.valor_total_contratos_no_periodo;
  const adjN = h ? h.tot_adjudicatario : sup.total_no_periodo;
  const buyV = h ? h.tot_valor_adjudicante : buy.valor_total_contratos_no_periodo;
  const buyN = h ? h.tot_adjudicante : buy.total_no_periodo;
  if (buyN || adjN) {
    if (buyV >= adjV && buyN > 0) {
      hero.push({
        label: "Portal BASE · Adjudicante",
        value: compactEur(buyV),
        sub: `${intNum(buyN)} contratos${adjN ? ` · Forn. ${compactEur(adjV)}` : ""}`,
        tab: 5
      });
    } else {
      hero.push({
        label: "Portal BASE · Adjudicatário",
        value: compactEur(adjV),
        sub: `${intNum(adjN)} contratos${buyN ? ` · Comp. ${compactEur(buyV)}` : ""}`,
        tab: 5
      });
    }
  }
  // Separa estritamente verbas recebidas como Beneficiário Final das verbas geridas como
  // Beneficiário Intermediário e nunca soma `contratualizacao` limitada por `limit=30`.
  const prrBfTot = (prr.totais_por_papel || [])
    .filter(r => r.papel === "Beneficiário Final")
    .reduce((s, r) => s + (r.valor_contratado || 0), 0);
  const prrIntermRows = (prr.totais_por_papel || []).filter(r => (r.papel || "").includes("Intermediário"));
  const prrIntermTot = prrIntermRows.reduce((s, r) => s + (r.valor_contratado || 0), 0);
  const prrIntermProj = prrIntermRows.reduce((s, r) => s + (r.num_projetos || 0), 0);
  const euTot = prrBfTot + (a.entidade_fundo_aprovado_total || 0) + (b.apoio_aprovado_proporcional_estimado || 0) + (fts.montante_contratado_total || 0);
  if (euTot > 0) {
    const parts = [];
    if (prrBfTot > 0) parts.push("PRR (Benef. Final) " + compactEur(prrBfTot));
    if (a.entidade_fundo_aprovado_total > 0) parts.push("PT2030 " + compactEur(a.entidade_fundo_aprovado_total));
    if (b.apoio_aprovado_proporcional_estimado > 0) parts.push("PT2020 " + compactEur(b.apoio_aprovado_proporcional_estimado));
    if (fts.montante_contratado_total > 0) parts.push("UE " + compactEur(fts.montante_contratado_total));
    hero.push({
      label: "Fundos Europeus & PRR",
      value: compactEur(euTot),
      sub: parts.join(" · "),
      tab: prrBfTot > 0 ? 1 : (a.total_operacoes ? 2 : (b.total_operacoes ? 3 : 4))
    });
  }
  if (prrIntermTot > 0 && hero.length < 4) {
    hero.push({
      label: "PRR · Intermediação",
      value: compactEur(prrIntermTot),
      sub: `${intNum(prrIntermProj)} projetos (Benef. Intermediário)`,
      tab: 1
    });
  }
  if (p.financas_municipais?.ultimo?.receitas_total_eur != null) {
    const fm = p.financas_municipais;
    const u = fm.ultimo;
    hero.push({
      label: `Receitas (${fm.ultimo_ano})`,
      value: compactEur(u.receitas_total_eur),
      sub: [u.despesas_total_eur != null && "Desp. " + compactEur(u.despesas_total_eur), u.receitas_proprias_pct != null && percent(u.receitas_proprias_pct) + " próprias"].filter(Boolean).join(" · "),
      tab: 8
    });
  }
  if (bf.total_registos > 0 && hero.length < 4) {
    hero.push({
      label: "Benefícios Fiscais",
      value: compactEur(bf.valor_total),
      sub: `${intNum(bf.total_registos)} registos · ${bf.totais_por_imposto.slice(0, 3).map(i => i.imposto).join(", ")}`,
      tab: 7
    });
  } else if (igf.total_recebidas > 0 && hero.length < 4) {
    hero.push({
      label: "Subvenções IGF",
      value: compactEur(igf.valor_total_recebido),
      sub: `${intNum(igf.total_recebidas)} registos`,
      tab: 6
    });
  }

  const microExec = (done, total) => {
    if (!Number.isFinite(done) || !Number.isFinite(total) || total <= 0.005) return "—";
    const rawPct = (done / total) * 100;
    const barPct = Math.max(0, Math.min(100, rawPct));
    return `<span class="exec-inline"><span class="exec-mini"><i style="width:${barPct.toFixed(1)}%"></i></span>${percent(rawPct)}</span>`;
  };

  const rows = [];
  const omitted = [];
  function addRow(tab, title, subtitle, execHtml, count, amountHtml) {
    const name = tab
      ? `<button data-tab="${tab}">${esc(title)}${arrow}</button>${subtitle ? `<small>${subtitle}</small>` : ""}`
      : `${esc(title)}${subtitle ? `<small>${subtitle}</small>` : ""}`;
    rows.push([name, execHtml || "—", intNum(count), amountHtml]);
  }

  // Apenas fontes com dados reais na tabela principal; fontes vazias vão para uma linha discreta no fundo
  let hasBaseRow = false;
  if (h?.tot_adjudicante) {
    hasBaseRow = true;
    const perSub = buy.total_no_periodo ? `${period()}: ${compactEur(buy.valor_total_contratos_no_periodo)}` : "—";
    addRow(5, "Portal BASE", "Adjudicante · histórico acumulado", `<span class="muted">${esc(perSub)}</span>`, h.tot_adjudicante, eur(h.tot_valor_adjudicante));
  } else if (buy.total_no_periodo) {
    hasBaseRow = true;
    addRow(5, "Portal BASE", `Adjudicante · ${period()}`, "—", buy.total_no_periodo, eur(buy.valor_total_contratos_no_periodo));
  }
  if (h?.tot_adjudicatario) {
    hasBaseRow = true;
    const perSub = sup.total_no_periodo ? `${period()}: ${compactEur(sup.valor_total_contratos_no_periodo)}` : "—";
    addRow(5, "Portal BASE", "Adjudicatário · histórico acumulado", `<span class="muted">${esc(perSub)}</span>`, h.tot_adjudicatario, eur(h.tot_valor_adjudicatario));
  } else if (sup.total_no_periodo) {
    hasBaseRow = true;
    addRow(5, "Portal BASE", `Adjudicatário · ${period()}`, "—", sup.total_no_periodo, eur(sup.valor_total_contratos_no_periodo));
  }
  if (p.analise?.convites_base) {
    addRow(8, "Convites · BASE", "Procedimentos distintos", "—", p.analise.convites_base.procedimentos, "—");
  }
  if (!hasBaseRow && base.modificacoes?.total_modificacoes) {
    hasBaseRow = true;
    const m = base.modificacoes;
    addRow(5, "Portal BASE", "Modificações contratuais", `<span class="muted">${intNum(m.total_contratos_modificados)} contr.</span>`, m.total_modificacoes, eurSigned(m.delta_preco_total));
  }
  if (!hasBaseRow && base.anuncios?.total_anuncios) {
    hasBaseRow = true;
    const an = base.anuncios;
    addRow(5, "Portal BASE", "Anúncios publicados", `<span class="muted">Preço base</span>`, an.total_anuncios, knownAmount(an.preco_base_total, an.total_anuncios, an.sem_preco_base));
  }
  if (!hasBaseRow) {
    omitted.push("Portal BASE");
  }

  if (p.financas_municipais) {
    const fm = p.financas_municipais;
    const u = fm.ultimo;
    const exec = u.receitas_proprias_pct != null
      ? `<span class="exec-inline"><span class="exec-mini"><i style="width:${Math.max(0, Math.min(100, u.receitas_proprias_pct)).toFixed(1)}%"></i></span>${percent(u.receitas_proprias_pct)} próprias</span>`
      : "—";
    addRow(8, "Finanças Municipais", `INE · ${esc(fm.municipio_nome)} (${esc(fm.ultimo_ano)})`, exec, fm.evolucao_anual?.length || 1,
      eur(u.receitas_total_eur) + (u.despesas_total_eur != null ? `<small>Despesas ${eur(u.despesas_total_eur)}</small>` : ""));
  }

  if (prr.totais_por_papel.length) {
    for (const r of prr.totais_por_papel) {
      addRow(1, "PRR", `${esc(r.papel)} · contratado`, microExec(r.valor_pago, r.valor_contratado), r.num_projetos,
        eur(r.valor_contratado) + `<small>Pago ${eur(r.valor_pago)}</small>`);
    }
  } else {
    omitted.push("PRR");
  }

  if (a.total_operacoes) {
    addRow(2, "PT2030", "Fundo aprovado", microExec(a.entidade_fundo_pago_total, a.entidade_fundo_aprovado_total), a.total_operacoes,
      eur(a.entidade_fundo_aprovado_total) + `<small>Pago ${eur(a.entidade_fundo_pago_total)}</small>`);
  } else {
    omitted.push("PT2030");
  }

  if (b.total_operacoes) {
    const q = pt2020Coverage(b);
    addRow(3, "PT2020 / MAR2020", "Quota aprovada estimada", q.note ? "" : microExec(q.executed, q.approved), b.total_operacoes,
      eur(q.approved) + `<small>Executado ${eur(q.executed)}</small>` + (q.note ? `<small>${esc(q.note)}</small>` : ""));
  } else {
    omitted.push("PT2020");
  }

  if (fts.total_registos) {
    addRow(4, "Fundos UE (FTS)", "Comissão Europeia · gestão direta", ftsComplete(fts) ? microExec(fts.montante_consumido_total, fts.montante_contratado_total) : "Cobertura parcial", fts.total_registos,
      knownAmount(fts.montante_contratado_total, fts.total_registos, fts.sem_contratado_ou_estimado) + `<small>Consumido ${knownAmount(fts.montante_consumido_total, fts.total_registos, fts.sem_consumido)}</small>`);
  } else {
    omitted.push("Fundos UE");
  }

  if (igf.total_recebidas) {
    addRow(6, "Subvenções IGF", "Recebidas", "—", igf.total_recebidas, eur(igf.valor_total_recebido));
  }
  if (igf.total_concedidas) {
    addRow(6, "Subvenções IGF", "Concedidas", "—", igf.total_concedidas, eur(igf.valor_total_concedido));
  }
  if (!igf.total_recebidas && !igf.total_concedidas) omitted.push("IGF");

  if (bf.total_registos) {
    const bfYears = bf.anos_abrangidos?.length
      ? (bf.anos_abrangidos.length === 1 ? String(bf.anos_abrangidos[0]) : `${Math.min(...bf.anos_abrangidos)}–${Math.max(...bf.anos_abrangidos)}`)
      : "";
    const impTxt = bf.totais_por_imposto?.length ? bf.totais_por_imposto.slice(0, 4).map(i => i.imposto).join(", ") : "—";
    addRow(7, "Benefícios Fiscais", `AT · Art.º 15.º-A EBF${bfYears ? " · " + esc(bfYears) : ""}`, `<span class="muted">${esc(impTxt)}</span>`, bf.total_registos, eur(bf.valor_total));
  } else {
    omitted.push("Benefícios Fiscais");
  }

  if (startup) {
    addRow(0, "Startup Portugal", esc(startup.estatuto) + (startup.file_date ? ` · ${esc(date(startup.file_date))}` : ""), "—", 1, "Ativo");
  } else {
    omitted.push("Startup Portugal");
  }

  if (cons) {
    const minY = Math.min(...cons.anos_autorizados);
    const span = minY === cons.ultimo_ano ? String(cons.ultimo_ano) : `${minY}–${cons.ultimo_ano}`;
    const stLabel = cons.ativo_ultimo_ano_disponivel ? `Autorizada (${cons.ultimo_ano})` : `Histórico (até ${cons.ultimo_ano})`;
    addRow(0, "Consignação IRS/IVA", `${esc(stLabel)} · ${esc(span)}${cons.localidade ? " · " + esc(cons.localidade) : ""}`, "—", cons.anos_autorizados.length, "—");
  }

  if (p.gleif) {
    const g = p.gleif;
    const addr = [g.legal_address, g.legal_postal_code, g.legal_city].filter(Boolean).join(", ");
    const sub = [g.entity_status, g.forma_juridica, g.creation_date && "Criação da entidade em " + date(g.creation_date),
      g.legal_form_elf && "ELF " + g.legal_form_elf, g.bic && "BIC " + g.bic, addr].filter(Boolean).join(" · ");
    addRow(0, "GLEIF (LEI)", `<code>${esc(g.lei)}</code>${sub ? " · " + esc(sub) : ""}`, "—", 1, "—");
  }

  const ctx = p.contexto;
  if (ctx?.freguesia) {
    const f = ctx.freguesia;
    addRow(0, "Freguesia · DGAL", `${esc(f.nome)} · INE ${esc(f.codigo_ine)} · Município de
          <button class="link-btn" data-open-nif="${esc(f.municipio_nif)}">${esc(f.municipio)} (${esc(f.municipio_nif)})</button>`, "—", 1, "—");
  }
  if (ctx?.total_freguesias) {
    addRow(0, "Município · DGAL", state.live ? `<button class="link-btn" data-search="freguesias:${esc(p.nif)}">Ver freguesias do concelho</button>` : "Freguesias do concelho", "—", ctx.total_freguesias, "—");
  }
  const notes = [
    ctx?.caes_prr?.length === 1 && "CAE indicado no PRR · pode diferir da atividade principal registada no INE",
    ctx?.caes_prr?.length > 1 && "CAE divergentes no PRR · " + ctx.caes_prr.join(", "),
    ctx?.caes_operacoes_pt2030?.length && "CAE das operações PT2030 · " + ctx.caes_operacoes_pt2030.join(", "),
    ctx?.regioes_base?.length && "Regiões NUTS do BASE · " + ctx.regioes_base.join(", "),
    ctx?.pme_ano && p.pme == null && "Indicações contraditórias de PME no BASE em " + ctx.pme_ano
  ].filter(Boolean);
  const aliases = p.nomes_alternativos;
  return (hero.length ? kpiGrid(hero) : "") +
    (rows.length
      ? table(["Fonte", "Execução", "Registos", "Montante"], rows, [1, 2, 3], { type: "overview" })
      : empty("Sem registos nas fontes incluídas neste resumo.")) +
    notes.map(note => `<p class="note">${esc(note)}</p>`).join("") +
    (omitted.length ? `<div class="omitted-note">Sem registos em: ${esc(omitted.join(" · "))}</div>` : "") +
    (aliases.length ? `<details><summary>Outros nomes registados · ${intNum(aliases.length)}</summary>
          <ul>${aliases.map(n => `<li>${esc(n)}</li>`).join("")}</ul></details>` : "");
}

// A demonstração só abre os avisos incluídos nos exemplos.
const callLink = code => code && (state.live || demo?.avisos?.[code])
  ? `<button type="button" class="link-btn" data-open-call="${esc(code)}">Aviso ${esc(code)}</button>` : "";

function prrView({ prr }) {
  const roles = prr.totais_por_papel;
  if (!roles.length && !prr.contratualizacao.length && !prr.projetos.length) return empty("Sem registos no PRR.");
  let html = "";
  if (roles.length === 1) {
    const r = roles[0];
    const isInterm = (r.papel || "").includes("Intermediário");
    html += kpiGrid([
      { label: `PRR · ${r.papel} (Contratado)`, value: eur(r.valor_contratado), sub: `${intNum(r.num_projetos)} projetos`, tone: isInterm ? "violet" : "accent" },
      { label: `PRR · ${r.papel} (Pago)`, value: eur(r.valor_pago), sub: r.valor_contratado > 0 ? `Execução ${percent((r.valor_pago / r.valor_contratado) * 100)}` : "", tone: "blue" }
    ]) + execBar(`Taxa de pagamento PRR (${r.papel})`, r.valor_pago, r.valor_contratado);
  } else if (roles.length > 1) {
    // Nunca misturar verbas de papéis heterogéneos (ex.: Beneficiário Final vs. Intermediário vs. Fornecedor)
    html += kpiGrid(roles.map(r => {
      const isInterm = (r.papel || "").includes("Intermediário");
      const execTxt = r.valor_contratado > 0 ? ` · ${percent((r.valor_pago / r.valor_contratado) * 100)} pago` : "";
      return {
        label: `PRR · ${r.papel}`,
        value: compactEur(r.valor_contratado),
        title: eur(r.valor_contratado),
        sub: `${intNum(r.num_projetos)} proj. · Pago ${compactEur(r.valor_pago)}${execTxt}`,
        tone: isInterm ? "violet" : (r.papel === "Beneficiário Final" ? "accent" : "blue")
      };
    }));
    for (const r of roles) {
      if (r.valor_contratado > 0.005) {
        html += execBar(`Taxa de pagamento PRR (${r.papel})`, r.valor_pago, r.valor_contratado);
      }
    }
  }
  if (roles.length) {
    html += table(
      ["Papel", "Projetos", "Contratado", "Pago"],
      roles.map(r => [esc(r.papel), intNum(r.num_projetos), eur(r.valor_contratado), eur(r.valor_pago)]),
      [1, 2, 3], { nowrap: [0] }
    );
  }
  if (prr.contratualizacao.length) {
    html += records("Contratualização", prr.contratualizacao, c =>
      record(c.cd_contrato || c.cd_investimento, c.ds_contrato, [c.estado], [
        ["Contratualizado", eur(c.montante_contratualizado)], ["Transferido", eur(c.valor_transferido)], ["Pago", eur(c.valor_pago)]
      ], dated(c.dt_assinatura, "Assinatura")));
  }
  return html + records("Projetos", prr.projetos, x => {
    const partial = x.entidade_valor_contratado > 0 && x.entidade_valor_contratado < x.projeto_valor_aprovado_total;
    return record(x.cd_projeto, x.ds_projeto, [x.papel_entidade, x.nota_final_candidatura != null && "Nota " + num(x.nota_final_candidatura)], [
      ["Entidade · contratado", eur(x.entidade_valor_contratado)], ["Entidade · pago", eur(x.entidade_valor_pago)],
      ["Projeto · aprovado", eur(x.projeto_valor_aprovado_total)], ["Projeto · pago", eur(x.projeto_valor_pago_total)]
    ], dated(x.dt_inicio, "Início") + dated(x.dt_efetiva_conclusao, "Conclusão") + (partial ? tag("Consórcio · valor parcial") : "") + callLink(x.aviso_codigo) + operationLink(x.cd_projeto));
  });
}

function share(op) {
  return `<code>${percent(op.percentagem)}</code>` +
    (op.percentagem != null && op.percentagem < 100 ? tag("Consórcio") : "");
}

function pt2030View({ pt2030: p, nif }) {
  if (!p.total_operacoes && !p.operacoes.length) return empty("Sem operações registadas no PT2030.");
  const planned = state.live ? `<p><button class="link-btn" type="button" data-entity-plan="${esc(nif)}">Avisos previstos com histórico deste NIF →</button></p>` : "";
  return planned + kpiGrid([
    { label: "Contratualizado", value: eur(p.entidade_valor_contratualizado_total), tone: "blue" },
    { label: "Fundo aprovado", value: eur(p.entidade_fundo_aprovado_total), tone: "accent" },
    { label: "Fundo executado", value: eur(p.entidade_fundo_executado_total) },
    { label: "Fundo pago", value: eur(p.entidade_fundo_pago_total) }
  ]) + execBar("Execução paga sobre fundo aprovado (PT2030)", p.entidade_fundo_pago_total, p.entidade_fundo_aprovado_total) +
  records("Operações PT2030", p.operacoes, op =>
    record(op.codigo_operacao, op.nome, [
      op.papel, op.fundo_sigla, op.estado, op.programa,
      op.objetivo_especifico || op.objetivo_estrategico,
      op.cofinanciamento_pct != null && "Cofinanciamento " + percent(op.cofinanciamento_pct),
      op.nota_candidatura != null && "Nota " + num(op.nota_candidatura)
    ], [
      ["Entidade · aprovado", eur(op.entidade_fundo_aprovado)],
      ["Entidade · pago", eur(op.entidade_fundo_pago)],
      ["Operação · aprovado", eur(op.operacao_fundo_aprovado_total)]
    ], share(op) + callLink(op.aviso_codigo) + operationLink(op.codigo_operacao)), p.total_operacoes);
}

function pt2020Coverage(p) {
  const total = p.total_operacoes;
  const missing = p.operacoes_sem_percentagem ?? 0;
  const approved = total - (p.operacoes_sem_aprovado_estimado ?? missing);
  const executed = total - (p.operacoes_sem_executado_estimado ?? missing);
  const note = approved < total || executed < total
    ? `Estimativas em ${intNum(approved)}/${intNum(total)} operações para o aprovado e ${intNum(executed)}/${intNum(total)} para o executado.` +
      (missing ? ` Sem percentagem em ${intNum(missing)} de ${intNum(total)} operações.` : "")
    : "";
  return { approved: approved ? p.apoio_aprovado_proporcional_estimado : null,
    executed: executed ? p.apoio_executado_proporcional_estimado : null, note };
}

function pt2020View({ pt2020: p }) {
  if (!p.total_operacoes && !p.operacoes.length) return empty("Sem operações registadas no PT2020 / MAR2020.");
  const q = pt2020Coverage(p);
  return kpiGrid([
    { label: "Quota aprovada estimada", value: eur(q.approved), sub: `${intNum(p.total_operacoes)} operações`, tone: "accent" },
    { label: "Quota executada estimada", value: eur(q.executed), tone: "blue" }
  ]) + (q.note ? `<p>${esc(q.note)}</p>` : execBar("Execução estimada sobre quota aprovada (PT2020)", q.executed, q.approved)) +
  records("Operações PT2020 / MAR2020", p.operacoes, op =>
    record(join([op.programa_fonte, op.codigo_operacao]), op.designacao, [
      op.programa_operacional, op.fundo_sigla, op.estado, op.natureza_investimento,
      op.concelho || op.distrito || op.nuts2
    ], [
      ["Parte estimada", eur(op.operacao_apoio_aprovado == null || op.percentagem == null ? null : op.operacao_apoio_aprovado * op.percentagem / 100)],
      ["Operação · aprovado", eur(op.operacao_apoio_aprovado)],
      ["Operação · executado", eur(op.operacao_apoio_executado)]
    ], share(op) + operationLink(op.codigo_operacao)), p.total_operacoes);
}

function knownAmount(value, count, missing = 0) {
  if (!missing) return eur(value);
  return missing >= count ? "Sem valor" : eur(value) + " (" + intNum(count - missing) + " de " + intNum(count) + ")";
}
function ftsComplete(fts) {
  return !fts.sem_consumido && !fts.sem_contratado_ou_estimado;
}

function euFtsView(p) {
  const fts = p.eu_fts || { total_registos: 0, total_projetos_distintos: 0, montante_contratado_total: 0, montante_consumido_total: 0, anos_abrangidos: [], totais_por_programa: [], registos: [] };
  if (!fts.total_registos) return empty("Sem fundos europeus de gestão direta registados no EU FTS.");
  const yearsSpan = fts.anos_abrangidos.length === 1
    ? String(fts.anos_abrangidos[0])
    : `${Math.min(...fts.anos_abrangidos)}–${Math.max(...fts.anos_abrangidos)}`;
  let html = kpiGrid([
    { label: "Contratado ou estimado", value: knownAmount(fts.montante_contratado_total, fts.total_registos, fts.sem_contratado_ou_estimado), tone: "accent" },
    { label: "Montante consumido", value: knownAmount(fts.montante_consumido_total, fts.total_registos, fts.sem_consumido), tone: "blue" },
    { label: "Registos / Projetos", value: `${intNum(fts.total_registos)} / ${intNum(fts.total_projetos_distintos)}`, sub: `Período ${yearsSpan}` }
  ]) + (ftsComplete(fts) ? execBar("Taxa de consumo EU FTS", fts.montante_consumido_total, fts.montante_contratado_total) : "");
  if (fts.totais_por_programa?.length) {
    const maxProg = Math.max(...fts.totais_por_programa.map(pr => pr.montante_contratado || 0));
    html += "<h3>Por programa europeu</h3>" + table(
      ["Programa", "Registos", "Contratado ou estimado", "Consumido"],
      fts.totais_por_programa.map(pr => [
        esc(pr.programa),
        intNum(pr.num_registos),
        barCell(knownAmount(pr.montante_contratado, pr.num_registos, pr.sem_contratado_ou_estimado), pr.montante_contratado, maxProg),
        knownAmount(pr.montante_consumido, pr.num_registos, pr.sem_consumido)
      ]),
      [1, 2, 3], { wrap: [0], cardFull: [0] }
    );
  }
  return html + records("Projetos e contratos UE (EU FTS)", fts.registos, g => {
    const val = g.montante_contratado ?? g.montante_estimado;
    const execPct = (val > 0 && g.montante_consumido != null) ? (g.montante_consumido / val) * 100 : null;
    const extra = (g.coordenador ? tag("Coordenador") : "") +
      (g.nfpo ? tag("NFPO") : "") +
      (g.ngo ? tag("NGO") : "") +
      dated(g.data_inicio, "Início") +
      dated(g.data_fim, "Fim");
    const amts = [
      [g.montante_contratado == null && val != null ? "Estimado" : "Contratado", eur(val)],
      ["Consumido", eur(g.montante_consumido)]
    ];
    if (execPct != null) amts.push(["Execução", percent(Math.min(100, execPct))]);
    return record(
      [g.ano, g.project_id || g.ref_compromisso_legal, g.programa].filter(Boolean).join(" · "),
      g.acronimo || g.assunto,
      [
        g.acronimo && g.assunto && g.acronimo !== g.assunto ? g.assunto : "",
        g.departamento,
        g.tipo_contrato,
        g.tipo_gestao,
        [g.cidade, g.codigo_postal, g.nuts2].filter(Boolean).join(" · ")
      ],
      amts,
      extra
    );
  }, fts.total_registos);
}

function baseView({ portal_base: b }) {
  const h = b.resumo_historico;
  const m = b.modificacoes || { total_modificacoes: 0, total_contratos_modificados: 0, delta_preco_total: 0, delta_prazo_dias_total: 0, registos: [] };
  const an = b.anuncios || { total_anuncios: 0, preco_base_total: 0, registos: [] };
  const bucket = state.buyer ? b.como_adjudicante : b.como_adjudicatario;
  const role = (buyer, text, count) => `<button data-buyer="${buyer}" aria-pressed="${state.buyer === buyer}">
        ${text} <code>${intNum(count)}</code></button>`;
  const modSection = m.total_modificacoes ? `<h3>Modificações contratuais · ${intNum(m.total_modificacoes)}</h3>` +
    kpiGrid([
      { label: "Contratos modificados", value: intNum(m.total_contratos_modificados), tone: "amber" },
      { label: "Desvio preço líquido", value: eurSigned(m.delta_preco_total), tone: m.delta_preco_total > 0 ? "rose" : "accent" },
      { label: "Desvio prazo acumulado", value: (m.delta_prazo_dias_total >= 0 ? "+" : "") + intNum(m.delta_prazo_dias_total) + " dias" }
    ]) +
    records("Adendas e derrapagens", m.registos, item => {
      const extra = (item.delta_preco_pct != null ? tag(percentSigned(item.delta_preco_pct) + " preço", item.delta_preco_pct >= 25 ? "warn" : "") : "") +
        (item.delta_prazo_dias != null ? tag((item.delta_prazo_dias >= 0 ? "+" : "") + intNum(item.delta_prazo_dias) + "d prazo", item.delta_prazo_dias >= 180 ? "warn" : "") : "") +
        (item.delta_preco != null ? `<strong>${eurSigned(item.delta_preco)}</strong>` : "");
      return record(join(["#" + item.id_contrato, date(item.data_modificacao), item.papel]),
        item.objeto, [item.tipo_ato, item.fundamento, item.subcontratados && "Subcontratados: " + item.subcontratados],
        [
          ["Preço inicial", eur(item.preco_inicial)],
          ["Preço alterado", eur(item.preco_alterado)]
        ], extra);
    }, m.total_modificacoes) : "";
  const safeUrl = u => (typeof u === "string" && /^https?:\/\//i.test(u)) ? u : "";
  const anSection = an.total_anuncios ? `<h3>Anúncios publicados (adjudicante) · ${intNum(an.total_anuncios)}</h3>` +
    kpiGrid([
      { label: "Anúncios publicados", value: intNum(an.total_anuncios), tone: "blue" },
      { label: "Preço base acumulado", value: knownAmount(an.preco_base_total, an.total_anuncios, an.sem_preco_base), tone: "accent" }
    ]) +
    records("Anúncios de procedimento", an.registos, item => {
      const dr = safeUrl(item.url_dr);
      const extra = (item.criterio_ambiental ? tag("Ambiental") : "") +
        (item.acordo_quadro ? tag("Acordo-quadro") : "") +
        (item.data_limite_propostas ? dated(item.data_limite_propostas, "Limite") : "") +
        (dr ? `<a href="${esc(dr)}" target="_blank" rel="noopener noreferrer" class="accent mono">DR ↗</a>` : "") +
        (item.preco_base != null ? `<strong>${eur(item.preco_base)}</strong>` : "");
      return record(join([item.n_anuncio || "#" + item.id_anuncio, date(item.data_publicacao)]),
        item.descricao, [item.modelo_anuncio, item.tipo_ato, item.tipos_contrato, item.cpv && "CPV " + item.cpv],
        [], extra);
    }, an.total_anuncios) : "";
  return "<h3>Portal BASE · Resumo Histórico</h3>" + (h ? kpiGrid([
    { label: "Contratos históricos", value: intNum(h.num_contratos) },
    { label: "Como Adjudicatário", value: eur(h.tot_valor_adjudicatario), sub: `${intNum(h.tot_adjudicatario)} contratos`, tone: "accent" },
    { label: "Como Adjudicante", value: eur(h.tot_valor_adjudicante), sub: `${intNum(h.tot_adjudicante)} contratos`, tone: "blue" }
  ]) : empty("Sem registos históricos.")) +
    `<h3>Contratos · ${period()}</h3>
        <div class="flex roles" role="group" aria-label="Papel da entidade">
          ${role(false, "Adjudicatário", b.como_adjudicatario.total_no_periodo)}
          ${role(true, "Adjudicante", b.como_adjudicante.total_no_periodo)}
        </div>` + kpiGrid([
      { label: state.buyer ? "Valor contratado como Adjudicante" : "Valor contratado como Adjudicatário",
        value: eur(bucket.valor_total_contratos_no_periodo),
        sub: `${intNum(bucket.total_no_periodo)} contratos em ${period()}`,
        tone: state.buyer ? "blue" : "accent" }
    ]) +
    records("Contratos detalhados", bucket.contratos, c =>
      record(join(["#" + c.id_contrato, date(c.data_celebracao) || c.ano]), c.objeto,
        [
          c.tipo_procedimento, c.estado, c.cpv && "CPV " + c.cpv,
          c.preco_base != null && "Base " + eur(c.preco_base) + (c.variacao_vs_base_pct != null ? " (" + percentSigned(c.variacao_vs_base_pct) + ")" : ""),
          c.num_concorrentes != null && intNum(c.num_concorrentes) + " conc.",
          c.num_convidados != null && intNum(c.num_convidados) + " conv.",
          c.fundamento_ajuste_direto,
          c.tipo_mec || c.regime
        ], [],
        (c.prr_linked ? tag("PRR") : "") +
        (c.ecologico ? tag("Ecológico") : "") +
        (c.num_adjudicatarios > 1 ? tag("Consórcio · " + intNum(c.num_adjudicatarios)) : "") +
        (c.delta_preco_pct != null ? tag("Mod " + percentSigned(c.delta_preco_pct), c.delta_preco_pct >= 25 ? "warn" : "") : "") +
        (c.delta_prazo_dias != null ? tag((c.delta_prazo_dias >= 0 ? "+" : "") + intNum(c.delta_prazo_dias) + "d", c.delta_prazo_dias >= 180 ? "warn" : "") : "") +
        `<strong>${eur(c.preco_contratual)}</strong>`), bucket.total_no_periodo) + modSection + anSection;
}

function igfView({ subvencoes: s }) {
  if (!s.total_recebidas && !s.total_concedidas) return empty("Sem subvenções ou doações registadas na IGF.");
  return kpiGrid([
    { label: "Subvenções recebidas", value: eur(s.valor_total_recebido), sub: `${intNum(s.total_recebidas)} registos`, tone: "accent" },
    { label: "Subvenções concedidas", value: eur(s.valor_total_concedido), sub: `${intNum(s.total_concedidas)} registos`, tone: "blue" }
  ]) + records("Subvenções e doações recebidas", s.recebidas, item => {
    const type = { subvencao: "Subvenção", doacao: "Doação" }[item.tipo] || item.tipo;
    return record(join([item.ano, type, date(item.data_decisao), item.contraparte_nif]), item.contraparte_nome,
      [item.finalidade], [], `<strong>${eur(item.valor)}</strong>`);
  }, s.total_recebidas);
}

function bfView(p) {
  const bf = p.beneficios_fiscais || { total_registos: 0, valor_total: 0, anos_abrangidos: [], totais_por_ano: [], totais_por_imposto: [], registos: [] };
  if (!bf.total_registos) return empty("Sem benefícios fiscais publicados pela Autoridade Tributária.");
  const yearsSpan = bf.anos_abrangidos.length === 1
    ? String(bf.anos_abrangidos[0])
    : `${Math.min(...bf.anos_abrangidos)}–${Math.max(...bf.anos_abrangidos)}`;
  let html = kpiGrid([
    { label: "Total líquido (AT)", value: eur(bf.valor_total), tone: "amber" },
    { label: "Registos publicados", value: intNum(bf.total_registos) },
    { label: "Período abrangido", value: yearsSpan }
  ]);
  if (bf.totais_por_imposto.length) {
    const maxImp = Math.max(...bf.totais_por_imposto.map(i => Math.abs(i.valor_total || 0)));
    html += "<h3>Por imposto</h3>" + table(["Imposto", "Registos", "Valor líquido"],
      bf.totais_por_imposto.map(i => [
        `<code>${esc(i.imposto)}</code>`,
        intNum(i.num_registos),
        barCell(eur(i.valor_total), i.valor_total, maxImp)
      ]), [1, 2], { nowrap: [0] });
  }
  if (bf.totais_por_ano.length) {
    html += "<h3>Evolução anual</h3>" + table(["Ano", "RETGS", "Registos", "Valor líquido"],
      bf.totais_por_ano.map(a => [
        `<code>${esc(a.ano)}</code>`,
        a.retgs == null ? "—" : (a.retgs ? tag("Sim") : "Não"),
        intNum(a.num_registos),
        eur(a.valor_total)
      ]), [2, 3], { nowrap: [0, 1] });
  }
  return html + records("Benefícios fiscais detalhados", bf.registos, item => {
    const imp = item.sub_imposto ? `${item.imposto} / ${item.sub_imposto}` : item.imposto;
    const extra = (item.retgs ? tag("RETGS") : "") +
      (item.valor < 0 ? tag("Correção Art. 92.º", "warn") : "") +
      `<strong>${eur(item.valor)}</strong>`;
    return record(join([item.ano, imp]), item.beneficio, [item.categoria], [], extra);
  }, bf.total_registos);
}

function analyticsView(p) {
  const a = p?.analise;
  const fm = p?.financas_municipais;
  const hasData = (a && (a.base_como_adjudicatario || a.base_como_adjudicante ||
    a.convites_base || a.categorias_cpv?.length ||
    a.top_compradores_base?.length || a.top_fornecedores_base?.length ||
    a.top_parceiros_consorcio?.length || a.top_concedentes_igf?.length ||
    a.grupo_economico || a.benchmark_setor || a.indicadores_contratacao)) || !!fm;
  if (!hasData) {
    return empty(state.live
      ? "Sem indicadores de contratação BASE, grupo económico GLEIF, benchmark setorial nem relações de parceiros suficientes para esta entidade."
      : "Indicadores analíticos completos, grupo económico GLEIF, benchmark do setor (BdP) e rede de parceiros estão disponíveis ao ligar à API local (nifrs serve).");
  }
  let html = "";

  if (a?.categorias_cpv?.length) {
    html += "<h3>Fornecimentos por categoria · BASE</h3>" +
      table(["CPV", "Categoria", "Período", "Contratos"], a.categorias_cpv.map(c => [
        state.live ? `<button class="link-btn mono" data-search="cpv:${esc(c.codigo)}">${esc(c.codigo)}</button>` : esc(c.codigo),
        esc(c.descricao), esc([...new Set([c.ano_inicio, c.ano_fim].filter(Boolean))].join("–")), intNum(c.contratos)
      ]), [3]) + `<p class="note">Um contrato pode incluir várias categorias.${state.live ? " Seleciona o código para ver outros fornecedores." : ""}</p>`;
  }
  if (a?.convites_base) {
    const inv = a.convites_base;
    html += `<h3>Convites recebidos · BASE</h3><p>${intNum(inv.procedimentos)} ${inv.procedimentos === 1 ? "procedimento distinto" : "procedimentos distintos"}</p>
          <p class="note">O convite por si só não confirma a apresentação de uma proposta ou a adjudicação.</p>`;
    if (inv.compradores.length) html += table(["Entidade convidante", "NIF", "Procedimentos"], inv.compradores.map(b => [
      state.live || demo?.profiles?.[b.nif] ? `<button class="link-btn" data-open-nif="${esc(b.nif)}">${esc(b.nome)}</button>` : esc(b.nome),
      esc(b.nif), intNum(b.procedimentos)
    ]), [2]);
  }

  function renderSignals(title, s) {
    if (!s) return "";
    const hasMonetary = Number.isFinite(s.valor_total) && s.valor_total > 0.005;
    const otherCnt = Math.max(0, 100 - s.ajustes_diretos_pct - s.consultas_previas_pct - s.concursos_pct);
    const otherVal = hasMonetary
      ? Math.max(0, 100 - s.ajustes_diretos_valor_pct - s.consultas_previas_valor_pct - s.concursos_valor_pct)
      : 0;
    const valShare = pct => hasMonetary ? `${percent(pct)} €` : "indisp. €";
    let out = `<h3>${esc(title)}</h3>`;
    out += `<div class="viz-card">
          <div class="viz-head">
            <span class="viz-title">Mix de Procedimentos · Portal BASE</span>
            <span class="viz-meta">${intNum(s.total_contratos)} contratos · ${eur(s.valor_total)}</span>
          </div>
          <div class="stack-row">
            <span class="stack-lbl">Contratos</span>
            <div class="stack-track">
              <div class="stack-seg" style="width:${s.concursos_pct.toFixed(2)}%;background:var(--bar-1)" title="Concursos: ${percent(s.concursos_pct)}"></div>
              <div class="stack-seg" style="width:${s.ajustes_diretos_pct.toFixed(2)}%;background:var(--bar-2)" title="Ajuste direto: ${percent(s.ajustes_diretos_pct)}"></div>
              <div class="stack-seg" style="width:${s.consultas_previas_pct.toFixed(2)}%;background:var(--bar-3)" title="Consulta prévia: ${percent(s.consultas_previas_pct)}"></div>
              <div class="stack-seg" style="width:${otherCnt.toFixed(2)}%;background:var(--bar-4)" title="Outros: ${percent(otherCnt)}"></div>
            </div>
          </div>
          <div class="stack-row">
            <span class="stack-lbl">Valor (€)</span>
            ${hasMonetary ? `<div class="stack-track">
              <div class="stack-seg" style="width:${s.concursos_valor_pct.toFixed(2)}%;background:var(--bar-1)" title="Concursos: ${percent(s.concursos_valor_pct)}"></div>
              <div class="stack-seg" style="width:${s.ajustes_diretos_valor_pct.toFixed(2)}%;background:var(--bar-2)" title="Ajuste direto: ${percent(s.ajustes_diretos_valor_pct)}"></div>
              <div class="stack-seg" style="width:${s.consultas_previas_valor_pct.toFixed(2)}%;background:var(--bar-3)" title="Consulta prévia: ${percent(s.consultas_previas_valor_pct)}"></div>
              <div class="stack-seg" style="width:${otherVal.toFixed(2)}%;background:var(--bar-4)" title="Outros: ${percent(otherVal)}"></div>
            </div>` : `<span class="note" style="font-size:11.5px">Distribuição monetária indisponível (sem valor publicado)</span>`}
          </div>
          <div class="viz-legend">
            <span class="viz-legend-item"><span class="swatch" style="background:var(--bar-1)"></span>Concursos <strong>${percent(s.concursos_pct)}</strong> (${intNum(s.concursos_count)} · ${valShare(s.concursos_valor_pct)})</span>
            <span class="viz-legend-item"><span class="swatch" style="background:var(--bar-2)"></span>Ajuste direto <strong>${percent(s.ajustes_diretos_pct)}</strong> (${intNum(s.ajustes_diretos_count)} · ${valShare(s.ajustes_diretos_valor_pct)})</span>
            <span class="viz-legend-item"><span class="swatch" style="background:var(--bar-3)"></span>Consulta prévia <strong>${percent(s.consultas_previas_pct)}</strong> (${intNum(s.consultas_previas_count)} · ${valShare(s.consultas_previas_valor_pct)})</span>
            <span class="viz-legend-item"><span class="swatch" style="background:var(--bar-4)"></span>Outros <strong>${percent(otherCnt)}</strong> (${valShare(otherVal)})</span>
          </div>
        </div>`;

    const cards = [];
    if (s.variacao_media_vs_base_pct != null) {
      cards.push({ label: "Var. média vs. preço base", value: percentSigned(s.variacao_media_vs_base_pct), sub: "Desconto ou acréscimo médio" });
    }
    if (s.media_concorrentes != null || s.media_convidados != null) {
      cards.push({
        label: "Concorrentes / Convidados",
        value: `${s.media_concorrentes != null ? num(s.media_concorrentes) : "—"} / ${s.media_convidados != null ? num(s.media_convidados) : "—"}`,
        sub: "Média nos procedimentos com dados"
      });
    }
    if (s.contratos_modificados_count) {
      cards.push({ label: "Contratos modificados", value: percent(s.contratos_modificados_pct), sub: `${intNum(s.contratos_modificados_count)} contratos`, tone: "amber" });
    }
    if (s.contratos_ecologicos_count) {
      cards.push({ label: "Contratos ecológicos", value: percent(s.contratos_ecologicos_pct), sub: `${intNum(s.contratos_ecologicos_count)} contratos`, tone: "accent" });
    }
    if (s.concentracao_top1_pct != null) {
      cards.push({
        label: "Concentração Top-1 / Top-3",
        value: `${percent(s.concentracao_top1_pct)}${s.concentracao_top3_pct != null ? " / " + percent(s.concentracao_top3_pct) : ""}`,
        sub: "Quota do valor nos principais parceiros",
        tone: s.concentracao_top1_pct >= 50 ? "amber" : "blue"
      });
    }
    if (cards.length) out += kpiGrid(cards);
    return out;
  }

  function renderPartners(title, list) {
    if (!list?.length) return "";
    const maxVal = Math.max(...list.map(it => it.valor_total || 0));
    return `<h3>${esc(title)} · ${intNum(list.length)}</h3>` + table(
      ["NIF", "Entidade", "Registos", "Valor"],
      list.map(it => {
        const canOpen = state.live || !!demo?.profiles?.[it.nif];
        const nifCell = canOpen
          ? `<button class="link-btn mono" data-open-nif="${esc(it.nif)}">${esc(it.nif)}</button>`
          : `<span class="mono" title="Disponível ao ligar à API local (nifrs serve)">${esc(it.nif)}</span>`;
        const nameCell = (canOpen
          ? `<button class="link-btn" data-open-nif="${esc(it.nif)}">${esc(it.nome)}</button>`
          : `<span title="Disponível ao ligar à API local (nifrs serve)">${esc(it.nome)}</span>`) +
          (it.fontes?.length ? `<small>${esc(it.fontes.join(", "))}</small>` : "");
        return [
          nifCell,
          nameCell,
          intNum(it.contagem),
          barCell(eur(it.valor_total), it.valor_total, maxVal, it.quota_valor_pct != null ? percent(it.quota_valor_pct) : "")
        ];
      }),
      [2, 3], { nowrap: [0], wrap: [1], cardFull: [1] }
    );
  }

  function renderGroup(grp) {
    if (!grp) return "";
    const sections = [
      ["Empresa-mãe direta", grp.empresa_mae_direta],
      ["Empresa-mãe última", grp.empresa_mae_ultima],
      [grp.total_subsidiarias > (grp.subsidiarias?.length || 0)
        ? `Subsidiárias (${intNum(grp.subsidiarias.length)} de ${intNum(grp.total_subsidiarias)})`
        : `Subsidiárias (${intNum(grp.total_subsidiarias || grp.subsidiarias?.length || 0)})`, grp.subsidiarias],
      ["Outras relações societárias / fundos", grp.outras_relacoes]
    ].filter(([, list]) => list?.length);
    if (!sections.length) return "";
    let out = `<h3>Grupo Económico (GLEIF Level 2 · <code>${esc(grp.lei)}</code>)</h3>`;
    for (const [heading, list] of sections) {
      out += `<p class="section-sub">${esc(heading)}</p>` + table(
        ["Identificador", "Entidade", "País", "Relação"],
        list.map(n => {
          const canOpen = n.nif && (state.live || !!demo?.profiles?.[n.nif]);
          const idCell = n.nif
            ? (canOpen ? `<button class="link-btn mono" data-open-nif="${esc(n.nif)}">${esc(n.nif)}</button>` : `<span class="mono">${esc(n.nif)}</span>`)
            : `<code title="LEI estrangeiro / sem NIPC PT">${esc(n.lei)}</code>`;
          const nameCell = (canOpen
            ? `<button class="link-btn" data-open-nif="${esc(n.nif)}">${esc(n.nome)}</button>`
            : esc(n.nome)) +
            (n.nif ? `<small class="mono">LEI ${esc(n.lei)}</small>` : "");
          const relCell = esc(n.rel_label_pt) +
            (n.ownership_pct != null ? `<small class="mono">${percent(n.ownership_pct)}</small>` : "");
          return [idCell, nameCell, `<code>${esc(n.pais || "—")}</code>`, relCell];
        }),
        [], { nowrap: [0, 2, 3], wrap: [1], cardFull: [1] }
      );
    }
    return out;
  }

  function renderMunicipal(m) {
    if (!m) return "";
    const u = m.ultimo || {};
    let out = `<h3>Finanças Municipais (INE · ${esc(m.municipio_nome)} · ${esc(m.ultimo_ano)})</h3>` + kpiGrid([
      { label: "Receitas totais", value: compactEur(u.receitas_total_eur), title: eur(u.receitas_total_eur), sub: [eur(u.receitas_total_eur), u.receitas_proprias_pct != null && `Rec. próprias ${percent(u.receitas_proprias_pct)}`].filter(Boolean).join(" · "), tone: "accent" },
      { label: "Despesas totais", value: compactEur(u.despesas_total_eur), title: eur(u.despesas_total_eur), sub: [eur(u.despesas_total_eur), u.despesas_pessoal_pct != null && `Pessoal ${percent(u.despesas_pessoal_pct)}`].filter(Boolean).join(" · "), tone: "amber" },
      { label: "Rec. / Desp. não fin.", value: percent(u.racio_rec_desp_nf_pct), sub: u.peso_impostos_pct != null ? `Peso impostos ${percent(u.peso_impostos_pct)}` : "", tone: "blue" },
      { label: "Receita NF / habitante", value: eur(u.receita_nf_por_habitante_eur), sub: `DICO ${m.dico}` }
    ]);
    out += renderMunicipalCharts(m);
    if (m.evolucao_anual?.length > 1) {
      out += table(
        ["Ano", "Receitas", "Despesas", "Rec. próprias", "Pessoal", "Rácio NF"],
        m.evolucao_anual.map(y => [
          `<code>${esc(y.ano)}</code>`,
          eur(y.receitas_total_eur),
          eur(y.despesas_total_eur),
          percent(y.receitas_proprias_pct),
          percent(y.despesas_pessoal_pct),
          percent(y.racio_rec_desp_nf_pct)
        ]),
        [1, 2, 3, 4, 5], { nowrap: [0] }
      );
    }
    return out;
  }

  function renderProcurementIndicators(ind) {
    if (!ind) return "";
    const hasAny = ind.ajustes_diretos_acima_limiar?.length ||
      ind.derrapagens_relevantes?.length ||
      ind.concursos_concorrente_unico_adjudicatario ||
      ind.concursos_concorrente_unico_adjudicante ||
      ind.concentracoes_elevadas?.length;
    if (!hasAny) return "";
    let out = `<h3>Indicadores Objetivos de Contratação Pública (Portal BASE)</h3>` +
      `<div class="callout"><strong>Nota metodológica:</strong> sinais puramente factuais derivados dos registos publicados no Portal BASE — não constituem juízo de ilegalidade ou irregularidade.</div>`;
    const kpis = [];
    if (ind.concursos_concorrente_unico_adjudicatario) {
      const s = ind.concursos_concorrente_unico_adjudicatario;
      kpis.push({
        label: "Concursos 1 concorrente · Adjudicatário",
        value: percent(s.pct_1_concorrente),
        sub: `${intNum(s.concursos_1_concorrente)} de ${intNum(s.total_concursos_com_dados)} concursos · ${eur(s.valor_1_concorrente)}`,
        tone: "amber"
      });
    }
    if (ind.concursos_concorrente_unico_adjudicante) {
      const s = ind.concursos_concorrente_unico_adjudicante;
      kpis.push({
        label: "Concursos 1 concorrente · Adjudicante",
        value: percent(s.pct_1_concorrente),
        sub: `${intNum(s.concursos_1_concorrente)} de ${intNum(s.total_concursos_com_dados)} concursos · ${eur(s.valor_1_concorrente)}`,
        tone: "amber"
      });
    }
    for (const c of (ind.concentracoes_elevadas || [])) {
      kpis.push({
        label: `Concentração elevada (${c.papel_entidade})`,
        value: percent(c.quota_valor_pct),
        sub: `${intNum(c.num_contratos_parceiro)}/${intNum(c.total_contratos_papel)} contr. · ${eur(c.valor_parceiro)} · ${c.contraparte_nif} ${c.contraparte_nome}`,
        tone: "rose",
        wide: true
      });
    }
    if (kpis.length) out += kpiGrid(kpis);
    if (ind.ajustes_diretos_acima_limiar?.length) {
      out += `<p class="section-sub">Ajustes diretos sucessivos abaixo do limiar CCP cuja soma anual o ultrapassa</p>` + table(
        ["Ano", "Papel", "Contraparte", "Categoria", "Contratos", "Soma Anual"],
        ind.ajustes_diretos_acima_limiar.map(cl => {
          const canOpen = state.live || !!demo?.profiles?.[cl.contraparte_nif];
          const cpCell = (canOpen
            ? `<button class="link-btn" data-open-nif="${esc(cl.contraparte_nif)}">${esc(cl.contraparte_nome)}</button>`
            : esc(cl.contraparte_nome)) + `<small class="mono">${esc(cl.contraparte_nif)}</small>`;
          return [
            `<code>${esc(cl.ano)}</code>`,
            esc(cl.papel_entidade),
            cpCell,
            cl.categoria === "empreitada" ? "Empreitada (>30k €)" : "Bens/Serv. (>20k €)",
            intNum(cl.num_contratos),
            eur(cl.valor_total)
          ];
        }),
        [4, 5], { nowrap: [0, 1, 3], wrap: [2], cardFull: [2] }
      );
    }
    if (ind.derrapagens_relevantes?.length) {
      out += `<p class="section-sub">Modificações com derrapagem relevante (Δ preço ≥ +25% ou Δ prazo ≥ +180d)</p>` + table(
        ["Contrato", "Ano", "Papel", "Δ Preço", "Δ Prazo", "Objeto"],
        ind.derrapagens_relevantes.map(d => [
          `<code>#${esc(d.id_contrato)}</code>`,
          `<code>${esc(d.ano ?? "—")}</code>`,
          esc(d.papel_entidade),
          d.delta_preco != null
            ? `${eurSigned(d.delta_preco)}${d.delta_preco_pct != null ? `<small class="mono">${percentSigned(d.delta_preco_pct)}</small>` : ""}`
            : "—",
          d.delta_prazo_dias != null ? `${d.delta_prazo_dias >= 0 ? "+" : ""}${intNum(d.delta_prazo_dias)}d` : "—",
          esc(d.objeto || "—")
        ]),
        [3, 4], { nowrap: [0, 1, 2], wrap: [5], cardFull: [5] }
      );
    }
    return out;
  }

  html += renderMunicipal(fm);
  html += renderBenchmarkBlock(a?.benchmark_setor);
  html += renderGroup(a?.grupo_economico);
  html += renderSignals("Portal BASE · Adjudicatário (Fornecedor)", a?.base_como_adjudicatario);
  html += renderSignals("Portal BASE · Adjudicante (Comprador)", a?.base_como_adjudicante);
  html += renderProcurementIndicators(a?.indicadores_contratacao);
  html += renderPartners("Principais Compradores (Portal BASE)", a?.top_compradores_base);
  html += renderPartners("Principais Fornecedores (Portal BASE)", a?.top_fornecedores_base);
  html += renderPartners("Parceiros em Consórcios (PRR / PT2030 / PT2020 / EU FTS)", a?.top_parceiros_consorcio);
  html += renderPartners("Principais Concedentes (Subvenções IGF)", a?.top_concedentes_igf);
  return html;
}

function sourcesView() {
  const s = state.status;
  if (!s) return empty("Sem informação sobre as fontes.");
  return `<h3>Fontes oficiais · dados.gov.pt, AT, UE, GLEIF, Banco de Portugal &amp; INE</h3>
        <p class="note">${intNum(s.sources.length)} fontes · ${intNum(s.total_entities)} entidades na base integral
        ${s.built_at ? " · Atualização <time>" + esc(date(s.built_at)) + "</time>" : ""}</p>` +
    table(["Fonte", "Licença", "Mantidas", "Filtro RGPD", "Órfãs"], s.sources.map(source => [
      `<code>${esc(source.fonte)}</code><small>${esc(source.entidade_oficial)}</small>`,
      `<code>${esc(source.license)}</code>`, intNum(source.rows_kept), intNum(source.rows_filtered_rgpd), intNum(source.orphans)
    ]), [2, 3, 4], { type: "sources", nowrap: [1], cardFull: [0] });
}
