export function civilDate(value: unknown) {
  if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(value) || value < '0001-01-01')
    return null
  const d = new Date(value + 'T00:00:00Z')
  return Number.isFinite(d.getTime()) && d.toISOString().startsWith(value) ? d : null
}
export function dateSpan(f: { from: string; to: string }) {
  for (const date of [f.from, f.to])
    if (date !== '' && !civilDate(date)) throw new Error('Data inválida.')
  if (f.from && f.to && f.from > f.to) throw new Error('A data final é anterior à inicial.')
  return [f.from || '0001-01-01', f.to || '9999-12-31']
}
