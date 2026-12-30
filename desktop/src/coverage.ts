import type { Compared, Counts, Figures, Profile, Ranking, Source, Status } from './types'
import { date } from './model.ts'

// Os totais vêm de load_compact_summary. Um resumo histórico do BASE e os
// contratos anuais são séries distintas, mesmo que partilhem o mesmo portal.
const groups = {
  contracts: ['base_contratos_'],
  historical: ['base_entidades'],
  changes: ['base_modificacoes_', 'base_contratos_'],
  calls: ['base_anuncios_'],
  prr: ['prr_entidades'],
  pt2030: ['pt2030_entidades'],
  earlier: ['pt2020_beneficiarios', 'pt2020_operacoes', 'mar2020_operacoes'],
  eu: ['eu_fts_'],
  tax: ['at_beneficios_fiscais_'],
  grants: ['igf_subvencoes_', 'igf_doacoes_'],
} as const
export type Group = keyof typeof groups
export const rankingGroup: Record<Ranking, Group> = {
  base: 'contracts',
  'base-mod': 'changes',
  'base-anuncios': 'calls',
  prr: 'prr',
  pt2030: 'pt2030',
  pt2020: 'earlier',
  'eu-fts': 'eu',
  bf: 'tax',
  igf: 'grants',
}
type Indicator = {
  label: string
  group: Group
  records: keyof Counts
}
export const indicators: Record<keyof Figures, Indicator> = {
  base_hist_adjudicatario_eur: {
    label: 'BASE · fornecedor, histórico',
    group: 'historical',
    records: 'base_hist_adjudicatario_count',
  },
  base_hist_adjudicante_eur: {
    label: 'BASE · comprador, histórico',
    group: 'historical',
    records: 'base_hist_adjudicante_count',
  },
  base_mod_delta_preco_eur: {
    label: 'Alteração de preço · BASE',
    group: 'changes',
    records: 'base_mod_count',
  },
  base_anuncios_preco_base_eur: {
    label: 'Anúncios · preço base',
    group: 'calls',
    records: 'base_anuncios_count',
  },
  prr_beneficiario_final_eur: {
    label: 'PRR · beneficiário final',
    group: 'prr',
    records: 'prr_projetos_count',
  },
  pt2030_fundo_aprovado_eur: {
    label: 'Portugal 2030 · aprovado',
    group: 'pt2030',
    records: 'pt2030_operacoes_count',
  },
  pt2020_quota_estimada_eur: {
    label: 'PT / MAR 2020 · estimativa',
    group: 'earlier',
    records: 'pt2020_operacoes_count',
  },
  eu_fts_contratado_eur: {
    label: 'UE · contratado',
    group: 'eu',
    records: 'eu_fts_registos_count',
  },
  eu_fts_consumido_eur: { label: 'UE · consumido', group: 'eu', records: 'eu_fts_registos_count' },
  bf_total_eur: { label: 'Benefícios fiscais', group: 'tax', records: 'bf_registos_count' },
  igf_recebido_eur: { label: 'IGF · recebido', group: 'grants', records: 'igf_recebido_count' },
}

function year(key: string) {
  return /_(\d{4})$/.exec(key)?.[1]
}
export function sourceWarnings(db: Status, key: string) {
  const family = key.replace(/_\d{4}$/, '')
  return db.warnings.filter((w) => w.startsWith(key + ' ') || w.startsWith(family + ' '))
}

function years(sources: Source[]) {
  const periods: { from: number; to: number }[] = []
  const all = new Set(sources.map((s) => year(s.fonte)).filter(Boolean))
  for (const y of [...all].map(Number).sort((a, b) => a - b)) {
    const last = periods.at(-1)
    if (last && last.to + 1 === y) last.to = y
    else periods.push({ from: y, to: y })
  }
  return periods.map(({ from, to }) => (from === to ? String(from) : from + '–' + to)).join(', ')
}

export function coverage(db: Status, group: Group) {
  const keys = groups[group]
  const sets = keys.map((key) =>
    db.sources.filter((s) =>
      key.endsWith('_')
        ? s.fonte.startsWith(key) && /^\d{4}$/.test(s.fonte.slice(key.length))
        : s.fonte === key,
    ),
  )
  const sources = sets.flat()
  const kept = sets.map((set) => set.filter((s) => s.rows_kept > 0))
  const [first, second, third] = kept.map((set) => set.length > 0)
  // O MAR fornece beneficiários e operações no mesmo ficheiro.
  const available =
    group === 'earlier'
      ? (first && second) || third
      : group === 'changes'
        ? first && second
        : kept.some((s) => s.length)
  const rows = group === 'changes' ? kept[0] : kept.flat()
  const period =
    group === 'earlier'
      ? [first && second && 'PT', third && 'MAR'].filter(Boolean).join(' + ') + ' 2020'
      : years(rows) || date(rows[0]?.last_modified)
  return {
    sources,
    years: [...new Set(rows.flatMap((s) => year(s.fonte) ?? []))].sort().reverse(),
    available,
    period: available ? period : sources.length ? 'Dados insuficientes' : 'Fonte ausente',
  }
}

export function measured(
  value: number | undefined,
  records: number | undefined,
  available: boolean,
) {
  if (!available) return 'Sem fonte'
  if (records == null || value == null || !Number.isFinite(value)) return 'Sem informação'
  return records > 0 ? value : 'Sem registos'
}
export function comparisonValue(entity: Compared, field: keyof Figures, available: boolean) {
  if (!entity.found || !entity.summary) return 'NIF ausente'
  const records = entity.summary[indicators[field].records]
  if (
    available &&
    field === 'pt2020_quota_estimada_eur' &&
    records &&
    records === entity.summary.pt2020_sem_estimativa_count
  )
    return 'Sem estimativa'
  return measured(entity.summary[field], records, available)
}

export function support2020(data: Profile['pt2020']) {
  const total = data.total_operacoes
  const percentages = data.operacoes_sem_percentagem ?? 0
  const approved = total - (data.operacoes_sem_aprovado_estimado ?? percentages)
  const executed = total - (data.operacoes_sem_executado_estimado ?? percentages)
  return {
    approved: approved > 0 ? data.apoio_aprovado_proporcional_estimado : null,
    executed: executed > 0 ? data.apoio_executado_proporcional_estimado : null,
    partial: approved < total,
    coverage:
      approved < total || executed < total
        ? 'Estimativas em ' +
          approved +
          '/' +
          total +
          ' operações para o aprovado e ' +
          executed +
          '/' +
          total +
          ' para o executado.' +
          (percentages ? ' Sem percentagem em ' + percentages + ' de ' + total + ' operações.' : '')
        : null,
  }
}

export function estimatedShare(approved: number | null, percentage: number | null) {
  return approved == null || percentage == null ? null : (approved * percentage) / 100
}
