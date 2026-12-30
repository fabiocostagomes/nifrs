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

function text(value: string | null) {
  if (value === null || value === '') return '—'
  if (typeof value !== 'string' || value.length > 10000)
    throw new Error('Texto do relatório inválido.')
  return value
    .replace(/[\x00-\x1f]/g, ' ')
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;')
    .replaceAll("'", '&#39;')
}
function euros(value: number | null) {
  if (value !== null && !Number.isFinite(value)) throw new Error('Montante inválido.')
  return text(money(value))
}
function number(n: number) {
  if (!Number.isSafeInteger(n) || n < 1) throw new Error('Contagem inválida.')
  return count(n)
}
const css = `
  @page{size:A4;margin:16mm 15mm}
  *{box-sizing:border-box}
  body{max-width:980px;margin:0 auto;padding:36px 44px 56px;font:15px/1.5 system-ui,sans-serif;color:#142832;background:white}
  a{color:inherit;text-underline-offset:.2em}
  h1,h2,h3,p{margin:0}
  header{display:flex;align-items:baseline;justify-content:space-between;border-bottom:2px solid #142832;padding-bottom:8px}
  header b{font:bold 23px monospace}
  h1{font-size:28px;line-height:1.2;letter-spacing:-.7px;margin:22px 0 6px}
  h2{font-size:20px;line-height:1.3;margin:6px 0 10px}
  h3{margin:18px 0 4px;font-size:14px}
  .mono,h3,small,code{font-family:ui-monospace,monospace;font-variant-ligatures:none}
  .mono,h3{font-size:.92em;color:#075d53}
  .sub,small{font-size:.88em;color:#48616b}
  aside{margin:16px 0;border-left:3px solid #0b7264;padding-left:14px}
  section{border-top:1px solid #8da49e;margin-top:24px;padding-top:16px}
  dl{display:grid;grid-template-columns:1fr 1fr;gap:6px 18px;font-size:.95em;margin:8px 0}
  dl div{display:flex;gap:8px}
  dt{color:#48616b}
  dd{margin:0;font-weight:550}
  table{width:100%;border-collapse:collapse;font-variant-numeric:tabular-nums;font-size:.92em}
  th,td{padding:7px 8px;text-align:left;border-bottom:1px solid #c6d3d5;vertical-align:top}
  th{font-weight:550;color:#36505b;border-bottom:1px solid #889b9f}
  th:first-child,td:first-child{padding-left:0}
  .num{text-align:right;white-space:nowrap}
  .entity{width:52%}
  footer{margin-top:24px;padding-top:12px;border-top:1px solid #8da49e;font-size:.88em}
  h1,h2,h3,td,dd,p{overflow-wrap:anywhere}
  @media(max-width:680px){body{padding:16px;font-size:13px}dl{display:block}.grid{overflow:auto}header{flex-wrap:wrap}}
  @media print{
    body{padding:0;font-size:10pt} h1{font-size:17pt} h2{font-size:14pt}
    .lead, tr, footer, .intro{break-inside:avoid}
    header, .lead, h3, thead, h3+p{break-after:avoid}
    tr{page-break-inside:avoid} thead{display:table-header-group}
    th,td{padding:5px 4px}
    section{margin-top:16px;padding-top:12px}
    a{text-decoration:none}
  }
`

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
  return `<!doctype html>
<html lang="pt-PT"><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<meta name="referrer" content="no-referrer">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Portugal 2030 · Avisos previstos e participações</title>
<style>${css}</style></head>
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
