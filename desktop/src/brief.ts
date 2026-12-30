import { text, printHead } from './print.ts'
import { count, date, money, names, today } from './model.ts'
import type { Crossing } from './portfolio.ts'
import { comparableEditions } from './recurrence.ts'
import type { Plan, Summary } from './types'

type History = Pick<Summary, 'codigo' | 'total_operacoes' | 'fundo_mediano' | 'fundo_aprovado'>
type Brief = {
  plan: string | null
  approvals: string | null
  forecasts: {
    id: string
    title: string
    program: string
    start: string | null
    end: string | null
    fund: string | null
    budget: number | null
    regions: string | null
    modality: string | null
    recipients: string | null
    history: History[]
    parties: Crossing['parties']
  }[]
}

// Projetar explicitamente os resultados visíveis. O histórico integral contém
// também outros beneficiários e sugestões, que não devem seguir no relatório.
export function briefSelection(plan: Plan, rows: Crossing[]): Brief {
  return {
    plan: plan.edicao,
    approvals: plan.edicao_operacoes,
    forecasts: rows.map(({ forecast: f, parties }) => {
      const codes = new Set(parties.flatMap((p) => p.editions.map((e) => e.code)))
      const history = comparableEditions(f.historico)
        .filter((e) => codes.has(e.aviso.codigo))
        .map(({ aviso: { codigo, total_operacoes, fundo_mediano, fundo_aprovado } }) => ({
          codigo,
          total_operacoes,
          fundo_mediano,
          fundo_aprovado,
        }))
      if (history.length !== codes.size)
        throw new Error('Uma das edições selecionadas já não consta do histórico.')
      return {
        id: f.id,
        title: f.designacao,
        program: f.programa,
        start: f.inicio_previsto,
        end: f.fim_previsto,
        fund: f.fundo,
        budget: f.dotacao_fundo,
        regions: f.regioes,
        modality: f.modalidade,
        recipients: f.tipo_beneficiario,
        history,
        parties: parties.map(({ nif, name, editions }) => ({
          nif,
          name,
          editions: editions.map(({ code, operations }) => ({ code, operations })),
        })),
      }
    }),
  }
}
export type { Brief }

function euros(value: number | null) {
  if (value !== null && !Number.isFinite(value)) throw new Error('Montante inválido.')
  return text(money(value))
}
function number(n: number) {
  if (!Number.isSafeInteger(n) || n < 1) throw new Error('Contagem inválida.')
  return count(n)
}
function chapter(f: Brief['forecasts'][number]) {
  const overview = [
    ['Início previsto', date(f.start)],
    ['Fim previsto', date(f.end)],
    ['Dotação do fundo', money(f.budget)],
    ['Fundo', f.fund],
    ['Regiões', f.regions],
    ['Destinatários', f.recipients],
    ['Modalidade', f.modality],
  ]
  const detail = overview
    .map(
      ([k, v]) =>
        '<div><dt>' +
        text(k) +
        '</dt><dd>' +
        text(v?.replaceAll(' | ', ' · ') ?? null) +
        '</dd></div>',
    )
    .join('')
  const editions = f.history
    .map(
      (e) => `<tr><td><code>${text(e.codigo)}</code></td>
    <td class="num">${number(e.total_operacoes)}</td>
    <td class="num">${euros(e.fundo_aprovado)}</td>
    <td class="num">${euros(e.fundo_mediano)}</td></tr>`,
    )
    .join('')
  const members = f.parties
    .flatMap((p) => {
      if (!/^\d{9}$/.test(p.nif) || !p.editions.length) throw new Error('Participação inválida.')
      return p.editions.map(
        (e) => `<tr><td class="entity">${text(p.name)}<br><small>NIF ${text(p.nif)}</small></td>
      <td><code>${text(e.code)}</code></td><td class="num">${number(e.operations)}</td></tr>`,
      )
    })
    .join('')
  return `<section>
    <div class="lead">
      <div class="mono">Previsão ${text(f.id)} · ${text(names(f.program))}</div>
      <h2>${text(f.title)}</h2>
      <dl>${detail}</dl>
    </div>
    <h3>Aprovações por edição comparável</h3>
    <p class="sub">Toda a edição. A mediana é o fundo aprovado por operação.</p>
    <div class="grid"><table><thead><tr><th>Edição</th><th class="num">Operações</th>
      <th class="num">Fundo aprovado</th><th class="num">Mediana</th></tr></thead>
      <tbody>${editions}</tbody></table></div>
    <h3>Participações das entidades selecionadas</h3>
    <div class="grid"><table><thead><tr><th>Entidade</th><th>Edição</th><th class="num">Operações</th></tr></thead>
      <tbody>${members}</tbody></table></div>
  </section>`
}

export function printBrief(doc: Brief, day = today()) {
  const { forecasts } = doc
  if (!Array.isArray(forecasts) || !forecasts.length || forecasts.length > 10000)
    throw new Error('Seleção inválida.')
  const ids = new Set<string>()
  let rows = 0
  for (const f of forecasts) {
    if (!f.history.length || !f.parties.length) throw new Error('Faltam participações na previsão.')
    for (const p of f.parties) {
      ids.add(p.nif)
      rows += p.editions.length
      if (rows > 100000) throw new Error('Restringe a seleção para guardar o relatório.')
    }
  }
  return `${printHead('Portugal 2030 · Avisos previstos e participações')}
<body><div class="intro">
<header><b>nifrs</b><span class="mono">Portugal 2030 · Consulta de ${text(date(day))}</span></header>
<h1>Avisos previstos e participações anteriores</h1>
<p>${number(forecasts.length)} ${forecasts.length === 1 ? 'previsão' : 'previsões'} · ${number(ids.size)} ${ids.size === 1 ? 'entidade' : 'entidades'} · Plano de ${text(date(doc.plan))} · Aprovações de ${text(date(doc.approvals))}</p>
<aside>As datas e as dotações são indicativas. A participação anterior não garante elegibilidade, abertura ou aprovação. Confirma as condições no aviso publicado.</aside></div>
${forecasts.map(chapter).join('\n')}
<footer><p>O cruzamento usa o mesmo conjunto de programas e a mesma designação normalizada. Inclui apenas os resultados visíveis ao guardar. Uma operação conjunta pode constar de várias entidades. O traço indica um dado indisponível.</p>
<p>Fontes locais do Portugal 2030 · <a href="https://portugal2030.pt/plano-anual-de-avisos/">Plano Anual de Avisos</a> · Operações e beneficiários aprovados · <a href="https://portugal2030.pt/avisos/">Consultar avisos publicados</a></p></footer>
</body></html>\n`
}
