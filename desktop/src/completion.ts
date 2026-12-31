import { civilDate, dateSpan } from './civil-date.ts'
export const completions = {
  forecast: 'Só data prevista',
  registered: 'Com data efetiva',
  review: 'Datas a confirmar',
  missing: 'Sem data de conclusão',
}
export type CompletionState = keyof typeof completions
export type CompletionFilter = { state: CompletionState; from: string; to: string }
export type CompletionDates = {
  origin: string | null
  planned: string | null
  closed: string | null
  edition: string | null
}

export const hasDate = (state: CompletionState) => state === 'forecast' || state === 'registered'
export const completionDay = (r: CompletionDates) => r.closed ?? r.planned
export function completionRange(f: CompletionFilter) {
  if (!f || typeof f.state !== 'string' || !Object.hasOwn(completions, f.state))
    throw new Error('Critério de conclusão inválido.')
  const [from, to] = dateSpan(f)
  if (!hasDate(f.state) && (f.from || f.to))
    throw new Error('Retira o intervalo para ver as datas em falta ou a confirmar.')
  return { from, to }
}

// 9999-12-31 é o marcador habitual de «sem data» e não tem dia seguinte no calendário.
const usable = (value: string) => !!civilDate(value) && value < '9999-12-31'

// A data de publicação limita aquilo que a edição pode confirmar. Uma
// previsão ultrapassada não basta para concluir que existe atraso.
export function review(d: CompletionDates) {
  if ([d.origin, d.planned, d.closed].some((v) => v != null && !usable(v)))
    return 'Há uma data inválida na fonte.'
  if (d.closed && d.edition && d.closed > d.edition)
    return 'A conclusão efetiva é posterior à edição da fonte.'
  const day = completionDay(d)
  if (day && d.origin && day < d.origin)
    return d.closed
      ? 'A conclusão efetiva antecede o início registado.'
      : 'A previsão de conclusão antecede o início registado.'
  return null
}
export function phase(d: CompletionDates): CompletionState {
  if (review(d)) return 'review'
  if (d.closed) return 'registered'
  return d.planned ? 'forecast' : 'missing'
}
export function belongs(
  d: CompletionDates,
  f: CompletionFilter,
  range: ReturnType<typeof completionRange>,
) {
  if (phase(d) !== f.state) return false
  if (!hasDate(f.state)) return true
  const day = completionDay(d)
  return !!day && day >= range.from && day <= range.to
}
