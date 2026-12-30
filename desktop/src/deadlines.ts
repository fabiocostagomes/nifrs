export const deadlineLabels = {
  initial: 'Prazo inicial',
  latest: 'Último prazo conhecido',
  changed: 'Só prazos alterados',
}
export type Deadline = keyof typeof deadlineLabels

function civilDate(value: string | null) {
  if (!value || !/^\d{4}-\d{2}-\d{2}$/.test(value)) return null
  const d = new Date(value + 'T00:00:00Z')
  return Number.isFinite(d.getTime()) && d.toISOString().startsWith(value) ? d : null
}

export function estimateEnd(signed: string | null, days: number | null) {
  const start = civilDate(signed)
  if (!start || days == null || !Number.isSafeInteger(days) || days < 1) return null
  const end = new Date(start.getTime() + days * 86_400_000)
  if (!Number.isFinite(end.getTime()) || end.getUTCFullYear() > 9999) return null
  return end.toISOString().slice(0, 10)
}

type Change = { changed: string | null; days: number | null }
export function contractEnds(signed: string | null, days: number | null, changes: Change[] | null) {
  const initial = estimateEnd(signed, days)
  if (!changes) return { initial, latest: null, state: 'unavailable' as const }
  // Uma alteração só de preço não substitui a duração. Não escolher pela
  // ordem física quando duas durações divergem na mesma data.
  const terms = changes.filter((c) => c.days != null)
  if (!terms.length) return { initial, latest: initial, state: 'initial' as const }
  if (terms.some((c) => !civilDate(c.changed)))
    return { initial, latest: null, state: 'undated' as const }
  const last = terms.reduce((a, b) => (a.changed! >= b.changed! ? a : b))
  if (terms.some((c) => c.changed === last.changed && c.days !== last.days))
    return { initial, latest: null, state: 'conflict' as const }
  const latest = estimateEnd(signed, last.days)
  return {
    initial,
    latest,
    changed: last.changed,
    state: latest ? ('published' as const) : ('invalid' as const),
  }
}
