import { csvCell } from './csv.ts'
import { date, count, money } from './model.ts'
import type { Change } from './types'

export const changeSources: Record<string, string> = {
  entidade: 'Identificação',
  base: 'Contratos BASE',
  base_modificacoes: 'Modificações BASE',
  prr: 'PRR',
  pt2030: 'Portugal 2030',
  pt2020: 'Portugal 2020 e MAR',
  eu_fts: 'EU FTS',
  igf: 'Subvenções IGF',
  beneficios_fiscais: 'Benefícios fiscais',
  gleif: 'GLEIF',
  gleif_relacoes: 'Relações GLEIF',
  acss: 'ACSS',
  cordis: 'CORDIS',
  ted: 'TED',
}

export const changeKinds: Record<string, string> = {
  award: 'Nova adjudicação',
  purchase: 'Nova compra',
  contract: 'Novo contrato',
  contract_changed: 'Contrato alterado',
  amendment: 'Modificação',
  indicator_added: 'Novo indicador',
  indicator_changed: 'Indicador alterado',
  changed: 'Registo alterado',
  added: 'Novo registo',
}

export type ChangeFilter = {
  nif: string
  days: number
  source: string
  kind: string
  minimum: number
  offset: number
}
export type ChangeSummary = {
  total: number
  days: number
  groups: { nif: string; name: string; source: string; kind: string; count: number }[]
}
export type ChangePage = {
  changes: Change[]
  amounts: (number | null)[]
  offset: number
  summary: ChangeSummary
  series: Record<string, [number, number, number]>
}
export const pageSize = 50

export function historyArgs(q: ChangeFilter) {
  if (
    !q ||
    typeof q.nif !== 'string' ||
    (q.nif !== '' && !/^\d{9}$/.test(q.nif)) ||
    ![7, 30, 90, 365].includes(q.days) ||
    !Number.isSafeInteger(q.minimum) ||
    q.minimum < 0 ||
    !Number.isSafeInteger(q.offset) ||
    q.offset < 0 ||
    typeof q.source !== 'string' ||
    (q.source !== '' && !Object.hasOwn(changeSources, q.source)) ||
    typeof q.kind !== 'string' ||
    (q.kind !== '' && !Object.hasOwn(changeKinds, q.kind))
  )
    throw new Error('Filtros do histórico inválidos.')
  return [
    'watch',
    'history',
    '--limit',
    String(pageSize),
    '--days',
    String(q.days),
    '--min-cents',
    String(q.minimum),
    '--offset',
    String(q.offset),
    ...(q.nif ? ['--nif', q.nif] : []),
    ...(q.source ? ['--source', q.source] : []),
    ...(q.kind ? ['--kind', q.kind] : []),
  ]
}

export function asCents(input: string) {
  const clean = input.trim()
  if (!clean) return 0
  if (!/^(?:\d+|\d{1,3}(?:[ \u00a0\u202f]\d{3})+)(?:[.,]\d{1,2})?$/.test(clean)) return null
  const [whole, cents = ''] = clean.replaceAll(/\s/g, '').split(/[.,]/)
  const n = Number(whole + cents.padEnd(2, '0'))
  return Number.isSafeInteger(n) ? n : null
}

// Uma linha de resumo por NIF, fonte e tipo. Nunca incluir os valores
// anteriores/atuais, as preferências ou as restantes entidades acompanhadas.
export function changesCsv(q: ChangeFilter, summary: ChangeSummary) {
  historyArgs(q)
  if (
    summary.days !== q.days ||
    !summary.total ||
    summary.groups.reduce((n, g) => n + g.count, 0) !== summary.total
  )
    throw new Error('O resumo das alterações ficou incompleto.')
  // Em cêntimos inteiros: a divisão em vírgula flutuante pode alterar o filtro indicado.
  const cents = q.minimum % 100
  const minimum = (q.minimum - cents) / 100 + ',' + String(cents).padStart(2, '0')
  const rows = [
    ['NIF', 'Entidade', 'Fonte', 'Tipo', 'Alterações', 'Período (dias)', 'Referência mínima (EUR)'],
  ]
  for (const g of summary.groups) {
    if (
      (q.nif && q.nif !== g.nif) ||
      (q.source && q.source !== g.source) ||
      (q.kind && q.kind !== g.kind) ||
      !/^\d{9}$/.test(g.nif) ||
      !Number.isSafeInteger(g.count) ||
      g.count < 1
    )
      throw new Error('O resumo não corresponde aos filtros.')
    rows.push([
      g.nif,
      g.name,
      changeSources[g.source] ?? g.source,
      changeKinds[g.kind] ?? g.kind,
      String(g.count),
      String(q.days),
      minimum,
    ])
  }
  return '\uFEFF' + rows.map((row) => row.map(csvCell).join(';')).join('\r\n') + '\r\n'
}

const fields: Record<string, string> = {
  preco: 'Preço',
  preco_final: 'Preço final',
  publicacao: 'Publicação',
  inicio: 'Início',
  adjudicatario: 'Fornecedor',
  adjudicante: 'Comprador',
  cae: 'CAE',
  pme: 'PME',
  retgs: 'RETGS',
  aprovado_operacao: 'Aprovado na operação',
  executado_operacao: 'Executado na operação',
  pais_comprador: 'País do comprador',
  requisicoes: 'Requisições',
  bic: 'BIC',
  prazo: 'Prazo (dias)',
  percentagem: 'Percentagem',
  assinatura: 'Assinatura',
}
const monetary = new Set([
  'preco',
  'preco_final',
  'contratado',
  'pago',
  'aprovado',
  'executado',
  'aprovado_operacao',
  'executado_operacao',
  'consumido',
  'valor',
])

export function fieldName(key: string) {
  return fields[key] || key.charAt(0).toUpperCase() + key.slice(1).replaceAll('_', ' ')
}
export function formatField(key: string, value: unknown) {
  if (value == null) return '—'
  if (typeof value === 'number') {
    if (monetary.has(key)) return money(value)
    if (['adjudicante', 'adjudicatario', 'pme'].includes(key)) return value ? 'Sim' : 'Não'
    if (key === 'percentagem')
      return value.toLocaleString('pt-PT', { maximumFractionDigits: 10 }) + ' %'
    if (key !== 'ano') return count(value)
  }
  if (typeof value === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(value)) return date(value)
  return String(value)
}
export function fieldDelta(key: string, before: unknown, now: unknown) {
  if (typeof before !== 'number' || typeof now !== 'number' || before === now) return null
  if (monetary.has(key)) {
    const cents = Math.round(now * 100) - Math.round(before * 100)
    return cents ? (cents > 0 ? '+' : '') + money(cents / 100) : null
  }
  if (key === 'prazo')
    return (
      (now > before ? '+' : '') +
      count(now - before) +
      (Math.abs(now - before) === 1 ? ' dia' : ' dias')
    )
  if (key === 'percentagem')
    return (
      (now > before ? '+' : '') +
      (now - before).toLocaleString('pt-PT', { maximumFractionDigits: 10 }) +
      ' p.p.'
    )
  return null
}

export function changeTarget(item: Pick<Change, 'key' | 'source'>) {
  const { key, source } = item
  let parts: unknown[] = [key]
  if (key.startsWith('[')) {
    try {
      const parsed = JSON.parse(key)
      if (Array.isArray(parsed)) parts = parsed
    } catch {
      /* Identificador literal. */
    }
  }
  const label = parts.filter((x) => x != null).join(' · ')
  const id = typeof parts[0] === 'string' || typeof parts[0] === 'number' ? String(parts[0]) : ''
  const contract = ['base', 'base_modificacoes'].includes(source) && /^\d+$/.test(id) ? id : ''
  const project = ['prr', 'pt2030', 'pt2020'].includes(source) ? id : ''
  return { label, contract, project }
}
