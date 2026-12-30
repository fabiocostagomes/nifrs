import { asNif } from './identifiers.ts'
import { matches } from './model.ts'
import { csvCell } from './csv.ts'
import { coverage } from './coverage.ts'
import type { Entity, Status } from './types'

export const measures = {
  pt2030: { label: 'Portugal 2030 · aprovado', group: 'pt2030', unit: 'operações' },
  prr_final: { label: 'PRR · beneficiário final', group: 'prr', unit: 'projetos' },
  pt2020: { label: 'PT/MAR 2020 · quota estimada', group: 'earlier', unit: 'operações' },
  base_fornecedor: { label: 'BASE · fornecedor', group: 'historical', unit: 'contratos' },
  base_comprador: { label: 'BASE · comprador', group: 'historical', unit: 'contratos' },
  eu_fts: { label: 'EU FTS · contratado ou estimado', group: 'eu', unit: 'registos' },
  beneficios_fiscais: { label: 'Benefícios fiscais', group: 'tax', unit: 'registos' },
  igf_recebido: { label: 'IGF · recebido', group: 'grants', unit: 'registos' },
} as const
export type MetricKey = keyof typeof measures
export const metricKeys = Object.keys(measures) as MetricKey[]
export type Measure = { registos: number; valor_eur: number | null; parcial: boolean }
export type Member = Entity & { pme: boolean | null; is_startup: boolean } & Record<
    MetricKey,
    Measure | null
  >
export type Cohort = {
  built_at: string | null
  concelhos_normalizados: boolean
  total_na_base: number
  com_sede: number
  com_cae: number
  com_sede_e_cae: number
  entidades: Member[]
}
export type GroupQuery = { cae: string; region: string }
export type MemberFilter = {
  source: MetricKey | ''
  text: string
  cae: string
  region: string
  pme: '' | 'yes' | 'no' | 'unknown'
  startup: boolean
}
export const emptyFilter: MemberFilter = {
  source: '',
  text: '',
  cae: '',
  region: '',
  pme: '',
  startup: false,
}

export function groupArgs(q: GroupQuery) {
  if (
    !q ||
    typeof q.cae !== 'string' ||
    typeof q.region !== 'string' ||
    (!q.cae && !q.region.trim()) ||
    (q.cae !== '' && !/^\d{2,5}$/.test(q.cae)) ||
    q.region.length > 200 ||
    q.region.includes('\0')
  )
    throw new Error('Indica a CAE ou o concelho do grupo.')
  return [
    'grupo',
    ...(q.cae ? ['--cae=' + q.cae] : []),
    ...(q.region.trim() ? ['--concelho=' + q.region.trim()] : []),
  ]
}

export function availableMetrics(db: Status) {
  return metricKeys.filter((k) => coverage(db, measures[k].group).available)
}

function byName(a: Member, b: Member) {
  return a.nome_principal.localeCompare(b.nome_principal, 'pt-PT') || a.nif.localeCompare(b.nif)
}
function byValue(a: Member, b: Member, key: MetricKey) {
  const first = a[key]?.valor_eur,
    second = b[key]?.valor_eur
  if (first == null || second == null) return Number(first == null) - Number(second == null)
  return second - first
}

export function municipalityKey(raw: string | null) {
  return raw?.trim().toLowerCase().normalize('NFD').replace(/\p{M}/gu, '') ?? ''
}

export function selectMembers(group: Cohort, filter: MemberFilter) {
  const { source, pme, region, cae, text, startup } = filter
  if (
    (source !== '' && !Object.hasOwn(measures, source)) ||
    !['', 'yes', 'no', 'unknown'].includes(pme) ||
    typeof startup !== 'boolean' ||
    typeof text !== 'string' ||
    text.length > 200 ||
    typeof region !== 'string' ||
    typeof cae !== 'string' ||
    (cae !== '' && cae !== '?' && !/^\d{1,5}$/.test(cae))
  )
    throw new Error('Filtro de entidades inválido.')
  const needle = asNif(text) ?? text.trim()
  const key = municipalityKey(region)
  const rows = group.entidades.filter((r) => {
    if (source && !r[source]) return false
    if (startup && !r.is_startup) return false
    if (pme && (pme === 'unknown' ? r.pme != null : r.pme !== (pme === 'yes'))) return false
    if (cae && (cae === '?' ? !!r.cae : !r.cae?.startsWith(cae))) return false
    if (region && (region === '?' ? !!r.sede : municipalityKey(r.sede) !== key)) return false
    return !needle || matches(r.nif + ' ' + r.nome_principal, needle)
  })
  rows.sort((a, b) => (source && byValue(a, b, source)) || byName(a, b))
  let total = 0,
    known = 0,
    partial = 0
  if (source)
    for (const row of rows) {
      const m = row[source]!
      if (m.valor_eur != null) {
        total += m.valor_eur
        known++
      }
      if (m.parcial) partial++
    }
  return { rows, value: known ? total : null, known, partial }
}

export function membersCsv(
  data: Cohort,
  filter: MemberFilter,
  keys: MetricKey[],
  expected: string[],
) {
  const { rows } = selectMembers(data, filter)
  if (!rows.length || rows.length !== expected.length || rows.some((r, i) => r.nif !== expected[i]))
    throw new Error('A seleção mudou. Volta a abrir o grupo antes de exportar.')
  if (filter.source) {
    if (!keys.includes(filter.source)) throw new Error('A fonte não está disponível nesta edição.')
    keys = [filter.source]
  }
  const header = [
    'NIF',
    'Entidade',
    data.concelhos_normalizados ? 'Concelho' : 'Sede',
    'CAE',
    'PME',
    'Startup',
    'Edição da base',
  ]
  for (const key of keys) {
    const { label, unit } = measures[key]
    header.push(label + ' · ' + unit, label + ' · EUR', label + ' · cobertura')
  }
  const lines = [header.map(csvCell).join(';')]
  for (const row of rows) {
    const fields = [
      row.nif,
      row.nome_principal,
      row.sede,
      row.cae,
      row.pme == null ? null : row.pme ? 'Sim' : 'Não',
      row.is_startup ? 'Sim' : 'Não',
      data.built_at,
    ].map(csvCell)
    for (const key of keys) {
      const metric = row[key]
      const status = !metric
        ? 'Sem registos'
        : metric.valor_eur == null
          ? 'Sem valor'
          : metric.parcial
            ? 'Parcial'
            : 'Com valor'
      fields.push(
        String(metric?.registos ?? 0),
        metric?.valor_eur == null ? '' : String(metric.valor_eur).replace('.', ','),
        csvCell(status),
      )
    }
    lines.push(fields.join(';'))
  }
  return '\uFEFF' + lines.join('\r\n') + '\r\n'
}
