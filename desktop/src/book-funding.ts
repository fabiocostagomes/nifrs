import { belongs, completionDay, completionRange, hasDate } from './completion.ts'
import type { CompletionDates, CompletionFilter } from './completion'
import { asNif } from './identifiers.ts'
import { matches } from './model.ts'
import type { Party } from './portfolio'

export const bookFunds = {
  pt2030: 'Portugal 2030',
  final: 'PRR · Beneficiário Final',
  direct: 'PRR · Beneficiário Direto',
  pt2020: 'Portugal 2020',
  mar2020: 'MAR 2020',
}
export type BookFund = keyof typeof bookFunds
export type BookQuery = { id: string; revision: string; fund: BookFund }
export type FundingFilter = { text: string; shared: boolean; completion?: CompletionFilter }
export type FundingView = 'members' | 'projects'
export type FundingRow = {
  dates: CompletionDates
  code: string
  nif: string
  value: number | null
  progress: number | null
}
export type FundingEdition = { operations: string | null; participants: string | null }
export type BookFunding = { lines: FundingRow[]; edition: FundingEdition }
type Totals = {
  entries: number
  known: number
  value: number | null
  progress: number | null
  reported: number
}
export type FundedMember = Party & Totals & { shared: number }
export type SharedProject = Totals & { code: string; holders: FundingRow[] }
export type FundingReport = {
  completion?: CompletionFilter
  members: FundedMember[]
  projects: SharedProject[]
  participating: number
  visible: number
  common: number
  totals: Totals
}

export function fundLabels(fund: BookFund) {
  const estimated = fund === 'pt2020' || fund === 'mar2020'
  const role =
    fund === 'final' ? 'Beneficiário Final' : fund === 'direct' ? 'Beneficiário Direto' : undefined
  return {
    estimated,
    role,
    value: role ? 'Contratado' : estimated ? 'Quota estimada' : 'Aprovado',
    progress: estimated ? 'Execução estimada' : 'Pago',
  }
}

function zero(): Totals {
  return { entries: 0, known: 0, reported: 0, value: null, progress: null }
}
function include(total: Totals, row: FundingRow) {
  total.entries++
  if (row.value !== null) {
    total.value = (total.value ?? 0) + row.value
    total.known++
  }
  if (row.progress !== null) {
    total.progress = (total.progress ?? 0) + row.progress
    total.reported++
  }
}
function byValue(a: Totals, b: Totals) {
  return (
    Number(a.value === null) - Number(b.value === null) ||
    (b.value ?? 0) - (a.value ?? 0) ||
    b.entries - a.entries
  )
}

// A consulta já reuniu as parcelas de cada par (projeto, NIF) num único papel.
// Um filtro redefine o grupo inteiro, incluindo o significado de "partilhado".
export function fundingReport(
  parties: Party[],
  lines: FundingRow[],
  filter: FundingFilter,
): FundingReport {
  if (
    typeof filter?.text !== 'string' ||
    filter.text.length > 300 ||
    typeof filter.shared !== 'boolean'
  )
    throw new Error('Filtro de financiamento inválido.')
  const completion = filter.completion
  const range = completion !== undefined ? completionRange(completion) : null
  const query = asNif(filter.text) ?? filter.text
  const members = new Map<string, FundedMember>()
  for (const p of parties) {
    if (matches(p.name + ' ' + p.nif, query)) members.set(p.nif, { ...p, ...zero(), shared: 0 })
  }
  const projects = new Map<string, SharedProject>()
  for (const line of lines) {
    if (!members.has(line.nif)) continue
    if (completion && range && !belongs(line.dates, completion, range)) continue
    let project = projects.get(line.code)
    if (!project) {
      project = { code: line.code, holders: [], ...zero() }
      projects.set(line.code, project)
    }
    project.holders.push(line)
    include(project, line)
  }
  const totals = zero()
  const selected: SharedProject[] = []
  let common = 0
  for (const p of projects.values()) {
    const shared = p.entries > 1
    if (shared) common++
    if (!shared && filter.shared) continue
    selected.push(p)
    for (const row of p.holders) {
      include(totals, row)
      const member = members.get(row.nif)!
      include(member, row)
      if (shared) member.shared++
    }
  }
  const all = [...members.values()]
  const participating = all.filter((p) => p.entries > 0)
  const dated = completion && hasDate(completion.state)
  const day = (p: SharedProject) => completionDay(p.holders[0].dates) ?? ''
  return {
    completion,
    members: (filter.shared || completion ? participating : all).sort(
      (a, b) => byValue(a, b) || a.nif.localeCompare(b.nif),
    ),
    projects: selected.sort(
      (a, b) =>
        (dated ? day(a).localeCompare(day(b)) : 0) || byValue(a, b) || a.code.localeCompare(b.code),
    ),
    visible: members.size,
    participating: participating.length,
    common,
    totals,
  }
}
