import type { Entity, Forecast, Fund, IndicatorRow, IndicatorValues, Status } from './types'
import { comparableEditions } from './recurrence.ts'

// Uma edição pode ter apenas parte das famílias ou dos anos.
const family: Record<Exclude<Fund, ''>, string[]> = {
  base: ['base_entidades', 'base_contratos_'],
  'base-mod': ['base_modificacoes_'],
  'base-convites': ['base_contratos_'],
  'base-anuncios': ['base_anuncios_'],
  prr: ['prr_entidades', 'prr_contratualizacao'],
  pt2030: ['pt2030_entidades'],
  pt2020: ['pt2020_beneficiarios', 'mar2020_operacoes'],
  'eu-fts': ['eu_fts_'],
  bf: ['at_beneficios_fiscais_'],
  igf: ['igf_'],
  startup: ['startup'],
  consignacao: ['at_consignacao_'],
  gleif: ['gleif_lei'],
  municipios: ['ine_financas_municipais'],
  freguesias: ['dgal_freguesias'],
}
export function includesSource(db: Status, source: Fund) {
  return (
    !source ||
    db.sources.some(
      (s) => s.rows_kept > 0 && family[source].some((prefix) => s.fonte.startsWith(prefix)),
    )
  )
}

export const months = [
  'jan',
  'fev',
  'mar',
  'abr',
  'mai',
  'jun',
  'jul',
  'ago',
  'set',
  'out',
  'nov',
  'dez',
]
const numbers = new Intl.NumberFormat('pt-PT')
const euros = new Intl.NumberFormat('pt-PT', { style: 'currency', currency: 'EUR' })
const brief = new Intl.NumberFormat('pt-PT', { maximumFractionDigits: 2 })
export const count = (n: number) => numbers.format(n)
// Só sinalizar nomes iguais entre os resultados da consulta. A identidade
// continua a ser o NIF, mesmo que a sede e o nome também coincidam.
export function sharedNames(entities: Pick<Entity, 'nif' | 'nome_principal'>[]) {
  const names = new Map<string, Set<string>>()
  for (const { nif, nome_principal } of entities) {
    const key = nome_principal
      .normalize('NFC')
      .trim()
      .replace(/\s+/g, ' ')
      .toLocaleLowerCase('pt-PT')
    if (!key) continue
    const nifs = names.get(key) ?? new Set<string>()
    nifs.add(nif)
    names.set(key, nifs)
  }
  const repeated = new Map<string, number>()
  for (const nifs of names.values())
    if (nifs.size > 1) for (const nif of nifs) repeated.set(nif, nifs.size)
  return repeated
}
export const money = (n: number | null) => (n == null ? '—' : euros.format(n))
export function budgetTotal(items: Forecast[]) {
  let total = 0
  for (const item of items) {
    if (item.dotacao_fundo == null) return null
    total += item.dotacao_fundo
  }
  return total
}
export function millions(n: number) {
  if (n > 0 && n < 100000) return '<0,1'
  return (n / 1e6).toLocaleString('pt-PT', { maximumFractionDigits: n >= 1e8 ? 0 : 1 })
}
export function compact(n: number | null) {
  if (n == null) return '—'
  for (const [unit, suffix] of [
    [1e9, 'mil M€'],
    [1e6, 'M€'],
    [1e3, 'mil €'],
  ] as const) {
    if (Math.abs(n) >= unit) return brief.format(n / unit) + ' ' + suffix
  }
  return money(n)
}
export function date(text: string | null) {
  if (!text) return '—'
  // Mantém a data civil escrita na fonte, mesmo junto da meia-noite.
  let stamp = /^(\d{4}-\d{2}-\d{2})(?:$|T| )/.exec(text)?.[1]
  if (!stamp) {
    const http = /^[A-Z][a-z]{2}, (\d{1,2}) ([A-Z][a-z]{2}) (\d{4}) /.exec(text)
    if (!http) return '—'
    const month = 'Jan Feb Mar Apr May Jun Jul Aug Sep Oct Nov Dec'.split(' ').indexOf(http[2]) + 1
    stamp = [http[3], String(month).padStart(2, '0'), http[1].padStart(2, '0')].join('-')
  }
  const valid = new Date(stamp + 'T00:00:00Z')
  if (!Number.isFinite(valid.getTime()) || !valid.toISOString().startsWith(stamp)) return '—'
  const [year, month, day] = stamp.split('-')
  return day + ' ' + months[Number(month) - 1] + ' ' + year
}
export function today() {
  const d = new Date()
  return new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 10)
}

export const split = (text: string | null) =>
  text
    ?.split('|')
    .map((v) => v.trim())
    .filter(Boolean) || []
export const programLabel = (name: string) =>
  name.replace('SUSTENTAVEL', 'Sustentável').replace('ACORES', 'Açores').replace(/2030$/, ' 2030')
export const names = (text: string) => split(text).map(programLabel).join(' · ')
export const fold = (s: string) =>
  s
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, ' ')
    .trim()
export function matches(text: string, query: string) {
  const normal = fold(text)
  return fold(query)
    .split(' ')
    .every((term) => normal.includes(term))
}
export type Filters = {
  program: string
  region: string
  beneficiary: string
  history: string
  since: string
}
export const emptyFilters: Filters = {
  program: '',
  region: '',
  beneficiary: '',
  history: '',
  since: '',
}
export function indicatorRows(values: IndicatorValues): IndicatorRow[] {
  if (Array.isArray(values)) return values
  if (Array.isArray(values.registos)) return values.registos.map((registo) => ({ registo }))
  return [values as IndicatorRow]
}
// O Portugal 2030 publica alguns códigos com travessões em vez de hífenes.
export function plainCode(code: string) {
  return code.replace(/[\u2010\u2011\u2013\u2014]/g, '-')
}
export function callYear(code: string) {
  return code.includes('/') ? code.slice(-4) : (plainCode(code).split('-')[1] ?? '')
}
export function select(items: Forecast[], query: string, f: Filters) {
  return items.filter((p) => {
    if (f.program && !split(p.programa).includes(f.program)) return false
    if (f.region && !split(p.regioes).includes(f.region)) return false
    if (f.beneficiary && !split(p.tipo_beneficiario).includes(f.beneficiary)) return false
    if (f.since && (!p.inicio_previsto || p.inicio_previsto < f.since)) return false
    const exact = p.historico.some((h) => h.correspondencia === 'mesma_designacao')
    if (f.history === 'exact' && !exact) return false
    if (f.history === 'comparable' && comparableEditions(p.historico).length < 2) return false
    if (f.history === 'similar' && (exact || !p.historico.length)) return false
    if (f.history === 'none' && p.historico.length) return false
    return matches(
      [
        p.id,
        p.designacao,
        p.programa,
        p.regioes,
        p.inicio_previsto,
        p.fundo,
        p.natureza,
        p.modalidade,
        p.objetivo_especifico,
        p.tipo_beneficiario,
      ].join(' '),
      query,
    )
  })
}

// À mesma data, mostrar a maior dotação primeiro. Não inferir o estado das candidaturas.
export function ordered(items: Forecast[], byAmount: boolean, now: string) {
  const rank = (v: Forecast) => (!v.inicio_previsto ? 2 : v.inicio_previsto < now ? 1 : 0)
  return [...items].sort((a, b) => {
    const amount = (b.dotacao_fundo ?? -1) - (a.dotacao_fundo ?? -1)
    if (byAmount && amount) return amount
    return (
      rank(a) - rank(b) ||
      (a.inicio_previsto || '').localeCompare(b.inicio_previsto || '') ||
      amount ||
      a.id.localeCompare(b.id)
    )
  })
}

export function timeline(items: Forecast[]) {
  const keys = items
    .flatMap((p) => (p.inicio_previsto ? [p.inicio_previsto.slice(0, 7)] : []))
    .sort()
  if (!keys.length) return []
  const start = new Date(keys[0] + '-01T00:00:00Z')
  const result: string[] = []
  // Incluir os meses intermédios sem previsões.
  while (Number.isFinite(start.valueOf()) && start.toISOString().slice(0, 7) <= keys.at(-1)!) {
    if (result.length >= 24) return [...new Set(keys)]
    result.push(start.toISOString().slice(0, 7))
    start.setUTCMonth(start.getUTCMonth() + 1)
  }
  return result
}
