import { type DatabaseSync, type SQLInputValue } from 'node:sqlite'
import { civilDate } from './civil-date.ts'
import { completionRange, hasDate } from './completion.ts'
import type { CompletionFilter } from './completion'

export function completionQuery(
  db: DatabaseSync,
  filter: CompletionFilter,
  fields: { origin: string; planned: string; closed: string; source: string },
  where: string[],
  params: SQLInputValue[],
) {
  const range = completionRange(filter)
  const { origin, planned, closed, source } = fields
  const dates = new Map<string, string>()
  if (db.prepare("SELECT 1 FROM sqlite_schema WHERE name='fontes_sync' AND type='table'").get()) {
    for (const row of db
      .prepare(
        `SELECT fonte,substr(last_modified,1,10) AS edition FROM fontes_sync
       WHERE fonte IN ('pt2030_operacoes','pt2020_operacoes','mar2020_operacoes','prr_projetos')`,
      )
      .all()) {
      if (civilDate(row.edition)) dates.set(String(row.fonte), String(row.edition))
    }
  }
  const edition = (kind: unknown) =>
    dates.get(kind === 'prr' ? 'prr_projetos' : String(kind) + '_operacoes') ?? null
  // Aplicar os mesmos critérios de phase antes de ordenar e paginar.
  // Evitar invocar o motor JS para cada linha da tabela de projetos.
  const invalid = (field: string) =>
    `(${field}<'0001-01-01' OR ${field}>='9999-12-31' OR date(${field},'+0 days') IS NOT ${field})`
  if (filter.state === 'forecast') where.push(closed + ' IS NULL')
  if (filter.state === 'missing') where.push(closed + ' IS NULL', planned + ' IS NULL')
  const day = filter.state === 'registered' ? closed : planned
  if (hasDate(filter.state)) {
    where.push(day + ' BETWEEN ? AND ?')
    params.push(range.from, range.to)
  }
  const checks = [
    invalid(origin),
    invalid(planned),
    invalid(closed),
    `coalesce(${closed},${planned})<${origin}`,
  ]
  if (filter.state === 'registered' || filter.state === 'review') {
    checks.push(`${closed} > CASE ${source}
      WHEN 'pt2030' THEN ? WHEN 'prr' THEN ? WHEN 'pt2020' THEN ? WHEN 'mar2020' THEN ? END`)
    params.push(edition('pt2030'), edition('prr'), edition('pt2020'), edition('mar2020'))
  }
  where.push(`(${checks.join(' OR ')}) IS ${filter.state === 'review' ? '' : 'NOT '}TRUE`)
  return { edition, sort: hasDate(filter.state) ? day + ' ASC,' : '' }
}
