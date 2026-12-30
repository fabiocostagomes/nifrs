import { publicText } from './public-text.ts'
import { calendarReference, projectCalendar } from './calendar.ts'
import { completions, review } from './completion.ts'
import { civilDate } from './civil-date.ts'
import { DatabaseSync } from 'node:sqlite'
import { bookFunds, fundLabels, fundingReport } from './book-funding.ts'
import type {
  BookFund,
  FundingFilter,
  FundingEdition,
  FundingReport,
  FundingRow,
  FundingView,
} from './book-funding'
import { csvCell } from './csv.ts'
import { streamCsv } from './stream-csv.ts'
import type { Party } from './portfolio'

export type BookRequest = {
  funding: { parties: Party[]; fund: BookFund }
  export?: { filter: FundingFilter; view: FundingView }
  output?: number
  calendar?: boolean
}

// O MAR publica o beneficiário na operação. A tabela de participantes é
// partilhada com o PT2020, mas as datas das fontes são diferentes.
function editions(db: DatabaseSync, fund: BookFund): FundingEdition {
  const source = fund === 'direct' || fund === 'final' ? 'prr' : fund
  const operations = source === 'prr' ? 'prr_projetos' : source + '_operacoes'
  const participants =
    source === 'mar2020'
      ? operations
      : source === 'pt2020'
        ? 'pt2020_beneficiarios'
        : source + '_entidades'
  if (!db.prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='fontes_sync'").get())
    return { operations: null, participants: null }
  const lookup = db.prepare(
    'SELECT substr(last_modified,1,10) AS edition,rows_kept AS n FROM fontes_sync WHERE fonte=?',
  )
  function get(name: string) {
    const row = lookup.get(name)
    if (!row || !row.n) throw new Error('Faltam dados da fonte ' + name + ' nesta edição.')
    return typeof row.edition === 'string' && civilDate(row.edition) ? row.edition : null
  }
  return { operations: get(operations), participants: get(participants) }
}

// Apenas os NIFs que a base pública identificou na revisão atual da carteira
// entram no leitor. O nome da carteira e os dados de acompanhamento ficam fora.
export function readFunding(file: string, req: BookRequest, progress?: (count: number) => void) {
  const { fund, parties } = req.funding
  if (typeof fund !== 'string' || !Object.hasOwn(bookFunds, fund))
    throw new Error('Fonte de financiamento inválida.')
  const { role, estimated } = fundLabels(fund)
  const db = new DatabaseSync(file, { readOnly: true })
  const lines: FundingRow[] = []
  let edition: FundingEdition
  try {
    db.exec('PRAGMA trusted_schema = OFF; PRAGMA query_only = ON; BEGIN')
    edition = editions(db, fund)
    const bind = [JSON.stringify(parties.map((p) => p.nif))]
    if (role) bind.push(role)
    if (estimated) bind.push(fund.toUpperCase())
    // Não atribuir o montante global a um participante quando falta a quota.
    // O valor nulo indica ausência de informação e o zero publicado é preservado.
    const table = role ? 'prr_projetos' : estimated ? 'pt2020_operacoes' : 'pt2030_operacoes'
    const columns = new Set(
      db
        .prepare('SELECT name FROM pragma_table_info(?)')
        .all(table)
        .map((r) => r.name),
    )
    const col = (key: string) => (columns.has(key) ? 'p.' + key : 'NULL')
    const schedule = `${col(role ? 'dt_inicio' : 'data_inicio')} AS origin,
      ${col(role ? 'dt_prevista_conclusao' : 'data_conclusao_prevista')} AS planned,
      ${col(role ? 'dt_efetiva_conclusao' : 'data_conclusao_efetiva')} AS closed`
    const stamp = (val: unknown) => (typeof val === 'string' ? publicText(val) : null)
    const fields = role
      ? `SELECT ${schedule},e.nif,e.cd_projeto AS code,sum(e.valor_contratado) AS value,sum(e.valor_pago) AS progress
       FROM prr_entidades e JOIN prr_projetos p USING(cd_projeto)`
      : estimated
        ? `SELECT ${schedule},e.nif,e.codigo_operacao AS code,
         CASE WHEN count(*)=count(e.percentagem) THEN sum(p.apoio_aprovado * e.percentagem/100.0) END AS value,
         CASE WHEN count(*)=count(e.percentagem) THEN sum(p.apoio_executado * e.percentagem/100.0) END AS progress
       FROM pt2020_beneficiarios e JOIN pt2020_operacoes p USING(codigo_operacao)`
        : `SELECT ${schedule},e.nif,e.codigo_operacao AS code,sum(e.fundo_aprovado) AS value,sum(e.fundo_pago) AS progress
       FROM pt2030_entidades e JOIN pt2030_operacoes p USING(codigo_operacao)`
    const sql = `${fields} WHERE e.nif IN (SELECT value FROM json_each(?))
      ${role ? 'AND e.papel_entidade=?' : estimated ? 'AND p.programa_fonte=?' : ''}
      GROUP BY e.nif, code ORDER BY code,e.nif`
    for (const row of db.prepare(sql).iterate(...bind)) {
      lines.push({
        dates: {
          origin: stamp(row.origin),
          planned: stamp(row.planned),
          closed: stamp(row.closed),
          edition: edition.operations,
        },
        code: String(row.code),
        nif: String(row.nif),
        value: amount(row.value),
        progress: amount(row.progress),
      })
    }
  } catch (error) {
    if (error instanceof Error && /no such (table|column)/.test(error.message))
      throw new Error('Esta edição não contém os dados necessários para ' + bookFunds[fund] + '.')
    throw error
  } finally {
    db.close()
  }
  if (req.output === undefined) return { lines, edition }
  if (!req.export) throw new Error('Escolhe o conteúdo da exportação.')
  const report = fundingReport(parties, lines, req.export.filter)
  if (req.calendar) {
    if (report.completion?.state !== 'forecast')
      throw new Error('Seleciona apenas previsões de conclusão.')
    const source = fund === 'direct' || fund === 'final' ? 'prr' : fund
    return projectCalendar(
      req.output,
      report.projects.map((p) => ({ code: p.code, source, ...p.holders[0].dates })),
      progress,
    )
  }
  return writeFunding(req.output, fund, edition, report, req.export.view, progress)
}
function amount(value: unknown) {
  if (value === null) return null
  if (typeof value === 'number' && Number.isFinite(value)) return value
  throw new Error('A fonte contém um montante inválido.')
}
function writeFunding(
  fd: number,
  fund: BookFund,
  edition: FundingEdition,
  report: FundingReport,
  view: FundingView,
  progress?: (count: number) => void,
) {
  const { value, progress: paid } = fundLabels(fund)
  const headers = ['Fonte e papel', 'NIF', 'Entidade']
  const amounts = [
    value + ' (EUR)',
    paid + ' (EUR)',
    'Edição das operações',
    'Edição dos participantes',
  ]
  const dates = [csvCell(edition.operations), csvCell(edition.participants)]
  const number = (v: number | null) => (v === null ? '' : String(v).replace('.', ','))
  const prefix = csvCell(bookFunds[fund])
  const scope = report.completion
  if (scope) {
    amounts.push('Conclusão', 'Desde', 'Até')
    dates.push(csvCell(completions[scope.state]), csvCell(scope.from), csvCell(scope.to))
  }
  if (view === 'members') {
    return streamCsv(
      fd,
      [...headers, 'Projetos', 'Partilhados', 'Com valor', 'Com ' + paid.toLowerCase(), ...amounts],
      report.members,
      (m) => [
        prefix,
        csvCell(m.nif),
        csvCell(m.name),
        String(m.entries),
        String(m.shared),
        String(m.known),
        String(m.reported),
        number(m.value),
        number(m.progress),
        ...dates,
      ],
      progress,
    )
  }
  const source = fund === 'direct' || fund === 'final' ? 'prr' : fund
  if (scope?.state === 'forecast') amounts.push('Referência no calendário')
  if (scope) amounts.push('Início', 'Conclusão prevista', 'Conclusão efetiva', 'Observação')
  if (view !== 'projects') throw new Error('Escolhe o conteúdo da exportação.')
  const labels = new Map(report.members.map((p) => [p.nif, p.name]))
  function* entries() {
    for (const project of report.projects)
      for (const holder of project.holders) yield { project, holder }
  }
  return streamCsv(
    fd,
    [...headers, 'Código da operação', 'Entidades do grupo na operação', ...amounts],
    entries(),
    ({ project, holder: h }) => [
      prefix,
      csvCell(h.nif),
      csvCell(labels.get(h.nif)!),
      csvCell(project.code),
      String(project.entries),
      number(h.value),
      number(h.progress),
      ...dates,
      ...(scope?.state === 'forecast'
        ? [csvCell(calendarReference({ source, code: project.code }))]
        : []),
      ...(scope
        ? [h.dates.origin, h.dates.planned, h.dates.closed, review(h.dates)].map(csvCell)
        : []),
    ],
    progress,
  )
}
