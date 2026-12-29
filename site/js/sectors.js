"use strict";

// === Setores & Concelhos ===
function renderCohortTotalsBlock(t) {
  return kpiGrid([
    { label: "Entidades no universo", value: intNum(t.total_entidades),
      sub: `PME ${intNum(t.entidades_pme)} · Startups ${intNum(t.entidades_startup)} · IRS ${intNum(t.entidades_consignacao_irs)} · LEI ${intNum(t.entidades_gleif)}`,
      tone: "accent", wide: true },
    { label: "BASE · Adjudicatário", value: compactEur(t.base_adjudicatario_eur), sub: `${intNum(t.base_adjudicatario_contratos)} contratos`, tone: "blue" },
    { label: "BASE · Adjudicante", value: compactEur(t.base_adjudicante_eur), sub: `${intNum(t.base_adjudicante_contratos)} contratos`, tone: "blue" },
    { label: "PRR (Benef. Final)", value: compactEur(t.prr_contratado_eur), sub: `${intNum(t.prr_entidades)} entidades` },
    { label: "PT2030 (Fundo aprovado)", value: compactEur(t.pt2030_fundo_aprovado_eur), sub: `${intNum(t.pt2030_entidades)} entidades` },
    { label: "PT2020 / MAR2020", value: compactEur(t.pt2020_quota_estimada_eur), sub: `${intNum(t.pt2020_entidades)} entidades` },
    { label: "Fundos UE (EU FTS)", value: compactEur(t.eu_fts_contratado_eur), sub: `${intNum(t.eu_fts_entidades)} entidades` },
    { label: "Benefícios Fiscais (AT)", value: compactEur(t.bf_total_eur), sub: `${intNum(t.bf_entidades)} entidades`, tone: "amber" },
    { label: "Subvenções IGF", value: compactEur(t.igf_recebido_eur), sub: `${intNum(t.igf_entidades)} entidades` }
  ]);
}

async function loadAggregates(forceList = false) {
  state.aggReq?.abort();
  const controller = new AbortController();
  state.aggReq = controller;
  const timer = setTimeout(() => controller.abort("timeout"), 15000);
  const kind = $("agg-kind").value;
  const rawQ = forceList ? "" : $("agg-query").value.trim();
  const top = Math.max(1, Math.min(50, Number($("agg-top").value) || 15));
  $("agg-error").hidden = true;
  $("agg-body").innerHTML = empty("A calcular análise agregada…");
  try {
    if (!state.live) {
      const profiles = Object.values(demo?.profiles || {});
      if (kind === "sector") {
        const qDigits = rawQ.replace(/\D/g, "");
        const byDiv = new Map();
        for (const p of profiles) {
          const cae = p.cae || "";
          const div = cae.slice(0, 2);
          if (!div) continue;
          if (qDigits && !cae.startsWith(qDigits)) continue;
          const cur = byDiv.get(div) || { cae_divisao: div, designacao: `CAE ${div} (demo)`, total_entidades: 0, entidades_pme: 0, base_adjudicatario_eur: 0 };
          cur.total_entidades++;
          if (p.pme) cur.entidades_pme++;
          cur.base_adjudicatario_eur += Number(p.portal_base?.resumo_historico?.tot_valor_adjudicatario || 0);
          byDiv.set(div, cur);
        }
        const list = [...byDiv.values()].sort((a, b) => b.total_entidades - a.total_entidades).slice(0, top);
        $("agg-meta").textContent = "Modo demonstração (liga a `nifrs serve` para análise integral das 348k entidades)";
        $("agg-body").innerHTML = list.length
          ? table(
              ["CAE", "Setor", "Entidades", "BASE Adjudicatário"],
              list.map(s => [`<code>${esc(s.cae_divisao)}</code>`, esc(s.designacao), intNum(s.total_entidades), eur(s.base_adjudicatario_eur)]),
              [2, 3], { nowrap: [0], wrap: [1], cardFull: [1] }
            )
          : empty("Nenhum setor encontrado nos perfis de demonstração para esse filtro.");
      } else {
        const qNorm = normalize(rawQ);
        const bySede = new Map();
        for (const p of profiles) {
          const sede = p.contexto ? p.contexto.concelho : p.sede;
          if (!sede) continue;
          const k = normalize(sede);
          if (qNorm && !k.includes(qNorm)) continue;
          const cur = bySede.get(k) || { sede, total_entidades: 0, entidades_pme: 0, base_adjudicatario_eur: 0 };
          cur.total_entidades++;
          if (p.pme) cur.entidades_pme++;
          cur.base_adjudicatario_eur += Number(p.portal_base?.resumo_historico?.tot_valor_adjudicatario || 0);
          bySede.set(k, cur);
        }
        const list = [...bySede.values()].sort((a, b) => b.total_entidades - a.total_entidades).slice(0, top);
        $("agg-meta").textContent = "Modo demonstração (liga a `nifrs serve` para análise integral dos 308 concelhos)";
        $("agg-body").innerHTML = list.length
          ? table(
              ["Concelho / Sede", "Entidades", "BASE Adjudicatário"],
              list.map(r => [esc(r.sede), intNum(r.total_entidades), eur(r.base_adjudicatario_eur)]),
              [1, 2], { cardFull: [0] }
            )
          : empty("Nenhum concelho encontrado nos perfis de demonstração para esse filtro.");
      }
      return;
    }
    if (!rawQ) {
      const ep = kind === "sector" ? `sectors?limit=${top}` : `regions?limit=${top}`;
      const list = await get(ep, controller.signal);
      if (controller !== state.aggReq) return;
      $("agg-meta").textContent = kind === "sector"
        ? `Top ${intNum(list.length)} divisões CAE — clica num código para abrir o detalhe do setor`
        : `Top ${intNum(list.length)} concelhos/sedes — clica num nome para abrir o detalhe territorial`;
      const maxBase = Math.max(...list.map(x => x.base_adjudicatario_eur || 0));
      $("agg-body").innerHTML = kind === "sector"
        ? table(
            ["CAE", "Designação", "Entidades", "PME", "BASE Adjudicatário"],
            list.map(s => [
              `<button class="link-btn mono" data-agg-drill="sector:${esc(s.cae_divisao)}">${esc(s.cae_divisao)}</button>`,
              `<button class="link-btn" data-agg-drill="sector:${esc(s.cae_divisao)}">${esc(s.designacao)}</button>`,
              intNum(s.total_entidades),
              intNum(s.entidades_pme),
              barCell(eur(s.base_adjudicatario_eur), s.base_adjudicatario_eur, maxBase)
            ]),
            [2, 3, 4], { nowrap: [0], wrap: [1], cardFull: [1] }
          )
        : table(
            ["Concelho / Sede", "Entidades", "PME", "BASE Adjudicatário"],
            list.map(r => [
              `<button class="link-btn" data-agg-drill="region:${esc(r.sede)}">${esc(r.sede)}</button>`,
              intNum(r.total_entidades),
              intNum(r.entidades_pme),
              barCell(eur(r.base_adjudicatario_eur), r.base_adjudicatario_eur, maxBase)
            ]),
            [1, 2, 3], { cardFull: [0] }
          );
      return;
    }
    const ep = kind === "sector"
      ? `sectors/${encodeURIComponent(rawQ)}?top=${top}`
      : `regions/${encodeURIComponent(rawQ)}?top=${top}`;
    const data = await get(ep, controller.signal);
    if (controller !== state.aggReq) return;
    let out = "";
    if (kind === "sector") {
      $("agg-meta").textContent = `Setor CAE ${data.cae_prefixo} — ${data.designacao_divisao}`;
      if (/^\d{5}$/.test(rawQ)) {
        out += `<div class="viz-card"><p class="note">Consultar no INE a designação de ${esc(rawQ)} e as correspondências com a outra revisão. Seleciona a revisão de origem.</p>
              <button class="link-btn" data-ine-code="${esc(rawQ)}" data-rev="3">Rev. 3 → 4</button> ·
              <button class="link-btn" data-ine-code="${esc(rawQ)}" data-rev="4">Rev. 4 → 3</button>
              <p class="note" role="status" data-ine-conversion></p></div>`;
      }
      if (data.ine_portugal?.length) {
        const serie = data.ine_portugal;
        const latest = serie[0];
        out += `<h3>INE · Portugal · CAE Rev. ${esc(latest.revisao)}</h3>
              <p class="note">${esc(latest.cae)} · ${esc(latest.designacao)}</p>`;
        out += table(["Ano", "Empresas", "Pessoal ao serviço", "Volume de negócios", "Valor acrescentado bruto"],
          serie.map(row => [esc(row.ano), intNum(row.empresas), intNum(row.pessoal_ao_servico),
            eur(row.volume_negocios_eur), eur(row.vab_eur)]), [1, 2, 3, 4], { cardFull: [0] });
        for (const row of serie) {
          if (row.notas?.length) out += `<p class="note">${esc(row.ano)} · ${esc(row.notas.join(" · "))}</p>`;
        }
        out += '<h3>Entidades da base local · cobertura parcial</h3>';
      }
      out += renderCohortTotalsBlock(data.totais);
      if (data.benchmark_setor) {
        out += renderBenchmarkBlock(data.benchmark_setor);
      }
      if (data.top_sedes?.length) {
        const maxCnt = Math.max(...data.top_sedes.map(b => b.contagem || 0));
        out += `<h3>Principais Concelhos no Setor</h3>` + table(
          ["Sede / Concelho", "Entidades"],
          data.top_sedes.map(b => [
            `<button class="link-btn" data-agg-drill="region:${esc(b.designacao)}">${esc(b.designacao)}</button>`,
            barCell(intNum(b.contagem), b.contagem, maxCnt)
          ]),
          [1], { cardFull: [0] }
        );
      }
    } else {
      $("agg-meta").textContent = `Concelho / Sede: ${data.sede_canonica} (correspondência ${data.correspondencia})`;
      out += renderCohortTotalsBlock(data.totais);
      if (data.financas_municipais?.ultimo) {
        const fm = data.financas_municipais;
        const u = fm.ultimo;
        out += `<h3>Finanças Municipais (INE · ${esc(fm.municipio_nome)} · ${esc(fm.ultimo_ano)})</h3>` + kpiGrid([
          { label: "Receitas totais", value: compactEur(u.receitas_total_eur), title: eur(u.receitas_total_eur), sub: [eur(u.receitas_total_eur), u.receitas_proprias_pct != null && `Rec. próprias ${percent(u.receitas_proprias_pct)}`].filter(Boolean).join(" · "), tone: "accent" },
          { label: "Despesas totais", value: compactEur(u.despesas_total_eur), title: eur(u.despesas_total_eur), sub: [eur(u.despesas_total_eur), u.despesas_pessoal_pct != null && `Pessoal ${percent(u.despesas_pessoal_pct)}`].filter(Boolean).join(" · "), tone: "amber" },
          { label: "Rec. / Desp. não fin.", value: percent(u.racio_rec_desp_nf_pct), tone: "blue" },
          { label: "Receita NF / habitante", value: eur(u.receita_nf_por_habitante_eur), sub: `DICO ${fm.dico}` }
        ]) + renderMunicipalCharts(fm);
      }
      if (data.top_caes?.length) {
        const maxCnt = Math.max(...data.top_caes.map(b => b.contagem || 0));
        out += `<h3>Principais Divisões CAE no Concelho</h3>` + table(
          ["CAE", "Setor", "Entidades"],
          data.top_caes.map(b => [
            `<button class="link-btn mono" data-agg-drill="sector:${esc(b.chave)}">${esc(b.chave)}</button>`,
            esc(b.designacao),
            barCell(intNum(b.contagem), b.contagem, maxCnt)
          ]),
          [2], { nowrap: [0], wrap: [1], cardFull: [1] }
        );
      }
    }
    if (data.top_entidades?.length) {
      out += `<h3>Principais Entidades (${intNum(data.top_entidades.length)})</h3>` + table(
        ["NIF", "Entidade", "BASE Adjudicatário", "PRR", "Benefícios Fiscais"],
        data.top_entidades.map(e => [
          `<button class="link-btn mono" data-open-nif="${esc(e.nif)}">${esc(e.nif)}</button>`,
          `<button class="link-btn" data-open-nif="${esc(e.nif)}">${esc(e.nome_principal)}</button>` +
            `<small>${join([e.sede, e.cae && "CAE " + e.cae])}</small>`,
          eur(e.base_hist_adjudicatario_eur),
          eur(e.prr_beneficiario_final_eur),
          eur(e.bf_total_eur)
        ]),
        [2, 3, 4], { nowrap: [0], wrap: [1], cardFull: [1] }
      );
    }
    $("agg-body").innerHTML = out || empty("Sem entidades para os critérios indicados.");
  } catch (e) {
    if (controller !== state.aggReq) return;
    $("agg-body").innerHTML = "";
    $("agg-error").textContent = e.message || "Erro ao carregar análise agregada.";
    $("agg-error").hidden = false;
  } finally {
    clearTimeout(timer);
    if (controller === state.aggReq) state.aggReq = null;
  }
}
$("agg-kind").onchange = () => { $("agg-query").value = ""; loadAggregates(true); };
$("agg-run").onclick = () => loadAggregates(false);
$("agg-list").onclick = () => { $("agg-query").value = ""; loadAggregates(true); };
$("agg-query").addEventListener("keydown", e => { if (e.key === "Enter") { e.preventDefault(); loadAggregates(false); } });
$("agg-body").onclick = async event => {
  const ine = event.target.closest("[data-ine-code]");
  if (ine) {
    const card = ine.closest(".viz-card");
    const box = card.querySelector("[data-ine-conversion]");
    const buttons = card.querySelectorAll("[data-ine-code]");
    buttons.forEach(btn => btn.disabled = true);
    box.textContent = "A consultar o INE…";
    try {
      const info = await get(`sectors/${encodeURIComponent(ine.dataset.ineCode)}/ine/${ine.dataset.rev}`);
      const matches = info.correspondencias.map(c => `${c.codigo} · ${c.designacao}`).join(" / ");
      box.textContent = `INE · ${info.origem.codigo} · ${info.origem.designacao} (Rev. ${info.revisao}) → ${matches} (Rev. ${info.revisao_destino})`;
    } catch (e) {
      box.textContent = e.message || "Consulta do INE indisponível.";
    } finally {
      buttons.forEach(btn => btn.disabled = false);
    }
    return;
  }
  const nifBtn = event.target.closest("[data-open-nif]");
  if (nifBtn) { openEntityFromAnalytics(nifBtn.dataset.openNif); return; }
  const drill = event.target.closest("[data-agg-drill]");
  if (drill) {
    const idx = drill.dataset.aggDrill.indexOf(":");
    $("agg-kind").value = drill.dataset.aggDrill.slice(0, idx);
    $("agg-query").value = drill.dataset.aggDrill.slice(idx + 1);
    loadAggregates(false);
  }
};
