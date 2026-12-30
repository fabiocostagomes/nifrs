import { calendarReference, projectCalendar } from './calendar.ts'
import { completionQuery } from './completion-query.ts'
import { completions, review } from './completion.ts'
import { DatabaseSync, type SQLInputValue } from 'node:sqlite'
import { asNif } from './identifiers.ts'
import { csvCell } from './csv.ts'
import { streamCsv } from './stream-csv.ts'
import { publicText, matcher } from './public-text.ts'
import { fundingNames } from './participations.ts'
import type { ProjectsFilter, ProjectResults, ProjectRow } from './types'

const sources = {
  pt2030: {
    main: 'pt2030_operacoes',
    participants: 'pt2030_entidades',
    key: 'codigo_operacao',
    name: 'nome',
    program: 'programa',
  },
  prr: {
    main: 'prr_projetos',
    participants: 'prr_entidades',
    key: 'cd_projeto',
    name: 'ds_projeto',
    program: 'cd_investimento',
  },
  earlier: {
    main: 'pt2020_operacoes',
    participants: 'pt2020_beneficiarios',
    key: 'codigo_operacao',
    name: 'designacao',
    program: 'programa_operacional',
  },
}
function validate(f: ProjectsFilter) {
  if (
    !f ||
    typeof f.source !== 'string' ||
    !Object.hasOwn(sources, f.source) ||
    !Number.isSafeInteger(f.page) ||
    f.page < 0 ||
    f.page > 1000000 ||
    !Array.isArray(f.calls) ||
    f.calls.length > 100 ||
    f.calls.some((s) => typeof s !== 'string' || !s.trim() || s.length > 160) ||
    (f.calls.length && f.source === 'earlier') ||
    (f.activity !== undefined &&
      (!f.calls.length ||
        typeof f.activity !== 'string' ||
        !/^(?:missing|0[1-9]|[1-9][0-9])$/.test(f.activity))) ||
    [f.nif, f.role, f.text, f.program, f.status].some(
      (s) => typeof s !== 'string' || s.length > 300 || s.includes('\0'),
    )
  ) {
    throw new Error('Filtro de operações inválido.')
  }
  if (!f.nif.trim()) return null
  const nif = asNif(f.nif)
  if (!nif) throw new Error('Indica os nove algarismos do NIF.')
  if (!/^(?:[56]|7[12789]|9[0189])/.test(nif))
    throw new Error('Só é possível consultar NIFs coletivos.')
  return nif
}
const clean = (x: unknown) => (typeof x === 'string' && x.trim() ? publicText(x) : null)
const amount = (x: unknown) => (typeof x === 'number' && Number.isFinite(x) ? x : null)

// O identificador do aviso pode conter nove algarismos que passam o
// dígito de controlo de um NIF. Só preservar texto com a forma de código.
function pt2030Call(value: unknown) {
  return typeof value === 'string' &&
    /^[a-z0-9]+\s*[-‐‑–—]\s*\d{4}\s*[-‐‑–—]\s*\d+[a-z]?$/i.test(value.trim())
    ? value
    : null
}

function csv(
  output: number,
  rows: Iterable<ProjectRow>,
  nif: string | null,
  role: string | null,
  f: ProjectsFilter,
  progress?: (count: number) => void,
) {
  const scope = nif
    ? f.source === 'earlier'
      ? 'Quota estimada'
      : 'Participação individual'
    : 'Operação completa'
  const value = nif && f.source === 'prr' ? 'Contratado' : 'Aprovado'
  const headers = [
    'Fonte',
    'Âmbito',
    'Código da operação',
    'Designação',
    'Aviso',
    'Programa ou investimento',
    'Estado',
    'NIF',
    'Papel',
    'Início',
    'Conclusão prevista',
    'Conclusão efetiva',
    value + ' (EUR)',
    'Executado (EUR)',
    'Pago (EUR)',
    ...(f.completion?.state === 'forecast' ? ['Referência no calendário'] : []),
    ...(f.completion ? ['Conclusão', 'Observação', 'Edição das operações'] : []),
  ]
  const number = (n: number | null) => (n === null ? '' : String(n).replace('.', ','))
  return streamCsv(
    output,
    headers,
    rows,
    (r) => [
      ...[
        fundingNames[r.source],
        scope,
        r.code,
        r.title,
        r.call,
        r.program,
        r.status,
        nif,
        role,
        r.origin,
        r.planned,
        r.closed,
      ].map(csvCell),
      number(r.value),
      number(r.executed),
      number(r.paid),
      ...(f.completion?.state === 'forecast' ? [csvCell(calendarReference(r))] : []),
      ...(f.completion
        ? [
            completions[f.completion.state],
            review({ ...r, edition: r.edition ?? null }),
            r.edition ?? null,
          ].map(csvCell)
        : []),
    ],
    progress,
  )
}

// O código da operação é a chave da pesquisa. O modo por NIF agrega primeiro
// as parcelas do papel selecionado e mantém os montantes globais fora da soma.
export function operationSearch(
  file: string,
  f: ProjectsFilter,
  output?: number,
  progress?: (count: number) => void,
  calendar = false,
): ProjectResults | number {
  const nif = validate(f)
  const db = new DatabaseSync(file, { readOnly: true, allowExtension: false })
  try {
    db.exec('PRAGMA trusted_schema = OFF; PRAGMA query_only = ON; BEGIN')
    const { main, participants, key, name, program } = sources[f.source]
    const prr = f.source === 'prr',
      previous = f.source === 'earlier'
    const has = (table: string) =>
      !!db.prepare("SELECT 1 FROM sqlite_schema WHERE name=? AND type='table'").get(table)
    if (!has(main)) throw new Error('Esta edição não contém as operações selecionadas.')
    const people = has(participants)
    if (!people && nif) throw new Error('Esta edição não identifica os participantes.')
    const cols = new Set(
      db
        .prepare('SELECT name FROM pragma_table_info(?)')
        .all(main)
        .map((c) => String(c.name)),
    )
    const field = (key: string) => (cols.has(key) ? 'o.' + key : 'NULL')
    // Os identificadores SQL provêm do mapa fixo de fontes e das colunas
    // declaradas acima. Todos os valores dos filtros são parâmetros.
    const distinct = (column: string) =>
      db
        .prepare(
          `SELECT DISTINCT ${column} AS label FROM ${main}
       WHERE ${column} IS NOT NULL AND ${column}<>'' ORDER BY 1`,
        )
        .all()
        .map((row) => String(row.label))
    const roles =
      nif && prr
        ? db
            .prepare(
              'SELECT DISTINCT papel_entidade AS name FROM prr_entidades WHERE nif=? AND papel_entidade IS NOT NULL ORDER BY 1',
            )
            .all(nif)
            .map((p) => String(p.name))
        : []
    const role =
      nif && prr
        ? f.role ||
          (f.calls.length || roles.includes('Beneficiário Final')
            ? 'Beneficiário Final'
            : roles[0] || 'Beneficiário Final')
        : null
    const params: SQLInputValue[] = []
    const where: string[] = []
    let join = ''
    let value = field(prr ? 'valor_aprovado' : previous ? 'apoio_aprovado' : 'fundo_aprovado')
    let executed = field(previous ? 'apoio_executado' : 'fundo_executado')
    let paid = field(prr ? 'valor_pago' : 'fundo_pago')
    if (nif) {
      params.push(nif)
      const amounts = prr
        ? 'sum(valor_contratado) val,sum(valor_pago) paid'
        : previous
          ? 'CASE WHEN count(*)=count(percentagem) THEN sum(percentagem)/100.0 END share'
          : 'sum(fundo_aprovado) val,sum(fundo_executado) executed,sum(fundo_pago) paid'
      if (prr) params.push(role)
      join = ` JOIN (SELECT ${key},${amounts} FROM ${participants}
                    WHERE nif=? ${prr ? 'AND papel_entidade=?' : ''}
                    GROUP BY ${key}) e ON e.${key}=o.${key}`
      value = previous ? value + '*e.share' : 'e.val'
      executed = previous ? executed + '*e.share' : prr ? 'NULL' : 'e.executed'
      paid = previous ? 'NULL' : 'e.paid'
    }
    const op = 'o.' + key
    if (f.calls.length) {
      if (prr) {
        // Mesmo intervalo indexado que operacoes_prr no motor Rust. O ponto
        // separa o identificador do aviso do sufixo do projeto.
        where.push('(' + f.calls.map(() => '(' + op + '>=? AND ' + op + '<?)').join(' OR ') + ')')
        for (const code of f.calls) params.push(code + '.', code + '/')
      } else {
        if (f.calls.some((c) => !pt2030Call(c))) throw new Error('Código de aviso inválido.')
        where.push(field('aviso_codigo') + ' IN (' + f.calls.map(() => '?').join(',') + ')')
        params.push(...f.calls)
      }
    }
    if (f.program) {
      where.push(field(program) + '=?')
      params.push(f.program)
    }
    if (f.status) {
      where.push(field('estado') + '=?')
      params.push(f.status)
    }
    if (f.activity) {
      // Reproduzir a contagem do retrato. Um projeto do PRR com vários
      // beneficiários pode pertencer a mais de uma divisão, mas só uma vez a cada.
      const missing = f.activity === 'missing'
      const compare = missing ? ' IS NOT NULL' : '=?'
      if (prr && !people) throw new Error('Esta edição não identifica os participantes.')
      db.function('divisao', { deterministic: true, directOnly: true }, (raw) => {
        let value = String(raw ?? '').trim()
        if (prr) {
          const digits = value.replace(/[^0-9]/g, '')
          if (digits.length !== 4 && digits.length !== 5) return null
          value = digits.padStart(5, '0')
        }
        return /^(?:0[1-9]|[1-9][0-9])/.test(value) ? value.slice(0, 2) : null
      })
      if (prr) {
        where.push(`${missing ? 'NOT ' : ''}EXISTS (SELECT 1 FROM prr_entidades c
           WHERE c.cd_projeto=o.cd_projeto AND +c.papel_entidade='Beneficiário Final'
           AND divisao(c.cae)${compare})`)
      } else {
        where.push(`divisao(${field('cae_codigo')})${missing ? ' IS NULL' : compare}`)
      }
      if (!missing) params.push(f.activity)
    }
    // A tabela de participantes contém os NIFs coletivos aceites na importação.
    // Um mero intermediário no PRR nunca autoriza pesquisar ou mostrar o título.
    const recognised = (keyExpr: string) =>
      people
        ? `EXISTS (SELECT 1 FROM ${participants} p WHERE p.${key}=${keyExpr}
                 ${prr ? " AND p.papel_entidade IN ('Beneficiário Final','Beneficiário Direto')" : ''})`
        : '0'
    const query = f.text.trim()
    if (query) {
      if (query.startsWith('#')) {
        where.push(op + '=?')
        params.push(query.slice(1).trim())
      } else {
        const match = matcher(query)
        db.function('titulo', { deterministic: true, directOnly: true }, (raw) =>
          Number(match(String(raw ?? ''))),
        )
        const byCall = f.source === 'pt2030'
        if (byCall) db.function('aviso', { deterministic: true, directOnly: true }, pt2030Call)
        where.push(`(instr(lower(${op}),lower(?))
                        ${byCall ? `OR instr(lower(aviso(${field('aviso_codigo')})),lower(?))` : ''}
                        OR (titulo(${field(name)}) AND ${recognised(op)}))`)
        params.push(query)
        if (byCall) params.push(query)
      }
    }
    const source = previous
      ? "CASE WHEN o.programa_fonte='MAR2020' THEN 'mar2020' ELSE 'pt2020' END"
      : prr
        ? "'prr'"
        : "'pt2030'"
    const origin = field(prr ? 'dt_inicio' : 'data_inicio')
    const planned = field(prr ? 'dt_prevista_conclusao' : 'data_conclusao_prevista')
    const closed = field(prr ? 'dt_efetiva_conclusao' : 'data_conclusao_efetiva')
    const period =
      f.completion === undefined
        ? null
        : completionQuery(db, f.completion, { origin, planned, closed, source }, where, params)
    const from =
      'FROM ' + main + ' o' + join + (where.length ? ' WHERE ' + where.join(' AND ') : '')
    const sql = `SELECT ${op} AS code,${field(name)} AS title,${source} AS source,
        ${field('aviso_codigo')} AS call,${field(program)} AS program,${field('estado')} AS status,
        ${origin} AS origin,
        ${planned} AS planned,
        ${closed} AS closed,
        ${value} AS value,${executed} AS executed,${paid} AS paid
        ${from} ORDER BY ${period?.sort ?? ''} value DESC,code`
    const canShow = db.prepare('SELECT ' + recognised('?') + ' AS ok')
    function* records(all: boolean): Generator<ProjectRow> {
      const cursor = all
        ? db.prepare(sql).iterate(...params)
        : db.prepare(sql + ' LIMIT 100 OFFSET ?').iterate(...params, f.page * 100)
      for (const row of cursor) {
        const code = String(row.code)
        const identified = people && !!canShow.get(code)?.ok
        const call = prr ? code.match(/^([^/]+\/[^/]+\/\d{4})\./)?.[1] : pt2030Call(row.call)
        yield {
          code,
          title: identified ? clean(row.title) : null,
          source: row.source as ProjectRow['source'],
          call: typeof call === 'string' ? call : null,
          program: clean(row.program),
          status: clean(row.status),
          origin: clean(row.origin),
          planned: clean(row.planned),
          closed: clean(row.closed),
          ...(period
            ? { completion: f.completion!.state, edition: period.edition(row.source) }
            : {}),
          value: amount(row.value),
          executed: amount(row.executed),
          paid: amount(row.paid),
        }
      }
    }
    if (output !== undefined && calendar) {
      if (f.completion?.state !== 'forecast')
        throw new Error('Seleciona apenas previsões de conclusão.')
      // Para o calendário bastam os códigos, as datas e a edição. Evitar
      // carregar descrições e pesquisar beneficiários linha a linha.
      const schedule = db.prepare(`SELECT ${op} AS code,${source} AS source,
        ${origin} AS origin,${planned} AS planned,${closed} AS closed
        ${from} ORDER BY planned ASC,code`)
      function* milestones() {
        for (const row of schedule.iterate(...params))
          yield {
            code: String(row.code),
            source: row.source as ProjectRow['source'],
            origin: clean(row.origin),
            planned: clean(row.planned),
            closed: clean(row.closed),
            edition: period!.edition(row.source),
          }
      }
      return projectCalendar(output, milestones(), progress)
    }
    if (output !== undefined) return csv(output, records(true), nif, role, f, progress)
    const totals = db
      .prepare(`SELECT count(*) AS n,count(${value}) AS covered,sum(${value}) AS total ${from}`)
      .get(...params)!
    return {
      rows: [...records(false)],
      count: Number(totals.n),
      covered: Number(totals.covered),
      total: amount(totals.total),
      nif,
      role,
      roles,
      programs: cols.has(program) ? distinct(program) : [],
      statuses: cols.has('estado') ? distinct('estado') : [],
    }
  } finally {
    db.close()
  }
}
