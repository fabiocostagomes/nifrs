import { matches, ordered } from './model.ts'
import { comparableEditions } from './recurrence.ts'
import type { Forecast, Plan } from './types'

export type Party = { nif: string; name: string }
type Participation = Party & { editions: { code: string; operations: number }[] }
export type Crossing = { forecast: Forecast; parties: Participation[] }
export type Portfolio = {
  parties: Party[]
  missing: string[]
  invalid: number
  excluded: number
  duplicates: number
}

// Aceitar colunas copiadas de uma folha de cálculo. A validação do dígito
// de controlo, a política de NIFs e a deduplicação pertencem ao Rust (batch).
export function listInput(raw: string) {
  if (typeof raw !== 'string' || raw.length > 32000) throw new Error('Lista demasiado longa.')
  const cells = raw
    .split(/[\r\n\t,;]+/)
    .map((v) => v.trim())
    .filter(Boolean)
  if (/^(nif|nipc)$/i.test(cells[0])) cells.shift()
  if (cells.length < 1 || cells.length > 500) throw new Error('Indica entre 1 e 500 NIFs.')
  return cells.map((v) => {
    const digits = v.replace(/^pt/i, '').replace(/[\s.\-‐‑–—]/g, '')
    return /^\d{9}$/.test(digits) ? digits : 'invalido'
  })
}

type BatchRow = { status: string; nif: string; summary?: { nome_principal: string } }
export function portfolioFromBatch(rows: BatchRow[], total: number): Portfolio {
  const parties: Party[] = []
  const missing: string[] = []
  let invalid = 0
  let excluded = 0
  for (const row of rows) {
    if (row.status === 'filtered_rgpd') excluded++
    else if (row.status === 'invalid') invalid++
    else if (row.status === 'not_found') missing.push(row.nif)
    else if (row.status === 'ok' && row.summary) {
      parties.push({ nif: row.nif, name: row.summary.nome_principal })
    } else throw new Error('Resposta incompleta na leitura da lista.')
  }
  return { parties, missing, excluded, invalid, duplicates: total - rows.length }
}

// O cruzamento usa o mesmo instantâneo do plano e das aprovações. As listas
// de exemplos e a ficha resumida de uma entidade não têm cobertura suficiente.
export function crossings(plan: Plan, parties: Party[], today: string): Crossing[] {
  if (plan.total !== plan.avisos.length) throw new Error('O plano está incompleto. Relê a base.')
  const names = new Map(parties.map(({ nif, name }) => [nif, name]))
  const result: Crossing[] = []
  for (const forecast of ordered(plan.avisos, false, today)) {
    const group = new Map<string, Participation>()
    for (const edition of comparableEditions(forecast.historico)) {
      const code = edition.aviso.codigo
      const seen = new Set<string>()
      if (edition.entidades.length !== edition.total_entidades)
        throw new Error('Lista de beneficiários incompleta em ' + code + '. Relê a base.')
      for (const { nif, nome, operacoes } of edition.entidades) {
        if (seen.has(nif) || !/^\d{9}$/.test(nif) || !Number.isInteger(operacoes) || operacoes < 1)
          throw new Error('Participações inconsistentes em ' + code + '.')
        seen.add(nif)
        if (!names.has(nif)) continue
        const row = group.get(nif) ?? { nif, name: names.get(nif) || nome, editions: [] }
        row.editions.push({ code, operations: operacoes })
        group.set(nif, row)
      }
    }
    if (group.size)
      result.push({
        forecast,
        parties: [...group.values()].sort(
          (a, b) => a.name.localeCompare(b.name, 'pt-PT') || a.nif.localeCompare(b.nif),
        ),
      })
  }
  return result
}

export type Scope = 'all' | 'upcoming' | 'recurring'
export function filterCrossings(groups: Crossing[], query: string, scope: Scope, today: string) {
  const terms = query.trim().replace(/^(?:pt\s*)?(\d{3})[\s.-]*(\d{3})[\s.-]*(\d{3})$/i, '$1$2$3')
  return groups.flatMap(({ forecast, parties }) => {
    if (scope === 'upcoming' && (!forecast.inicio_previsto || forecast.inicio_previsto < today))
      return []
    const text = [forecast.id, forecast.designacao, forecast.programa].join(' ')
    const visible = parties.filter(
      ({ name, nif, editions }) =>
        (scope !== 'recurring' || editions.length > 1) &&
        (!terms || matches([text, name, nif, ...editions.map((e) => e.code)].join(' '), terms)),
    )
    return visible.length ? [{ forecast, parties: visible }] : []
  })
}

export function matchedNifs(groups: Crossing[]) {
  return new Set(groups.flatMap((g) => g.parties.map((p) => p.nif)))
}

// Uma linha por NIF, previsão e edição. Não incluir dados de acompanhamento,
// montantes globais repetidos por beneficiário, nem o texto das notas.
export function exportRows(plan: Plan, groups: Crossing[]) {
  return groups.flatMap(({ forecast: f, parties }) =>
    parties.flatMap(({ nif, name, editions }) =>
      editions.map(({ code, operations }) => [
        nif,
        name,
        f.id,
        f.designacao,
        f.programa,
        f.inicio_previsto,
        f.fim_previsto,
        code,
        String(operations),
        plan.edicao,
        plan.edicao_operacoes,
      ]),
    ),
  )
}

export function portfolioCsv(rows: (string | null)[][]) {
  const header = [
    'NIF',
    'Entidade',
    'ID do plano',
    'Aviso previsto',
    'Programas',
    'Início previsto',
    'Fim previsto',
    'Edição comparável',
    'Operações da entidade na edição',
    'Data do plano',
    'Data das aprovações',
  ]
  if (!Array.isArray(rows) || !rows.length || rows.length > 100000)
    throw new Error('Lista de participações inválida.')
  function cell(raw: string | null) {
    if (raw === null) return '""'
    if (typeof raw !== 'string' || raw.length > 10000) throw new Error('Campo inválido.')
    // Impedir a interpretação de texto da fonte como fórmula numa folha de cálculo.
    const text = raw.replace(/[\x00-\x1f]/g, ' ').replaceAll('"', '""')
    return '"' + (/^\s*[=+@-]/.test(text) ? "'" : '') + text + '"'
  }
  const lines = [header, ...rows].map((row) => {
    if (!Array.isArray(row) || row.length !== header.length) throw new Error('Colunas inválidas.')
    return row.map(cell).join(';')
  })
  return '\uFEFF' + lines.join('\r\n') + '\r\n'
}
