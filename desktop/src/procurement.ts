import { proposalQuery, type Due, type Trail } from './proposals.ts'
import { procurementCalendar } from './calendar.ts'
import { dateSpan } from './civil-date.ts'
import { publicText, matcher } from './public-text.ts'
import type { ContractBook, BookContracts } from './book-contracts'
import { bookContracts, contractIds, noticeBuyers } from './book-contract-reader.ts'
import { baseRecord, type BaseKey, type BaseRecord } from './base-record.ts'
import { deadlines } from './deadline-query.ts'
import { contractCsv } from './contract-csv.ts'
import { asNif } from './identifiers.ts'
import { DatabaseSync, type SQLInputValue } from 'node:sqlite'
import type { Contract, ContractFilter, ContractTotal, Month, Party } from './types'

export type Request =
  | { record: BaseKey }
  | { year: string }
  | { contractBook: ContractBook; members: string[] }
  | {
      filter: ContractFilter
      members?: string[]
      totals?: boolean
      output?: number
      calendar?: boolean
    }

// Um código CPV tem oito algarismos e um dígito separado por hífen. Há
// coincidências com o dígito de controlo do NIF. Só o código estruturado no
// início de cada categoria é público. Manter a proteção na descrição livre.
function categories(raw: unknown, extra: string[]) {
  const labels = new Map<string, string>()
  if (typeof raw === 'string' && raw) {
    for (const part of raw.split(' ; ')) {
      const code = /^\d{8}-\d(?= - |$)/.exec(part)?.[0]
      if (code) labels.set(code, code + publicText(part.slice(code.length)))
      else labels.set(part, publicText(part))
    }
  }
  // O resumo do BASE só conserva as primeiras três descrições. O índice
  // usado no filtro contém os códigos de todas as categorias do contrato.
  for (const code of extra) if (/^\d{8}-\d$/.test(code) && !labels.has(code)) labels.set(code, code)
  return [...labels.values()].join(' ; ') || null
}

// Ler os contratos antes das partes. Um contrato com vários fornecedores só conta uma vez.
export function procurement(
  file: string,
  req: Request,
  progress?: (total: number) => void,
): Month[] | Contract[] | ContractTotal[] | number | BaseRecord | BookContracts {
  const db = new DatabaseSync(file, { readOnly: true, allowExtension: false })
  try {
    db.exec('PRAGMA trusted_schema = OFF; PRAGMA query_only = ON;')
    if ('record' in req) return baseRecord(db, req.record)
    if ('contractBook' in req) return bookContracts(db, req.contractBook, req.members)
    if ('year' in req) {
      if (typeof req.year !== 'string' || !/^\d{4}$/.test(req.year))
        throw new Error('Ano inválido.')
      return db
        .prepare(
          `SELECT substr(data_publicacao,1,7) AS month, count(*) AS total,
        coalesce(sum(preco_contratual),0) AS value FROM base_contratos
        WHERE data_publicacao BETWEEN ? AND ? GROUP BY 1 ORDER BY 1`,
        )
        .all(req.year + '-01-01', req.year + '-12-31') as Month[]
    }
    const f = req.filter
    const page = f.page ?? 0
    if (
      !Number.isSafeInteger(page) ||
      page < 0 ||
      page > 1000000 ||
      !['published', 'ending', 'notices'].includes(f.mode) ||
      typeof f.text !== 'string' ||
      f.text.length > 200 ||
      typeof f.cpv !== 'string' ||
      !/^\d{0,8}$/.test(f.cpv)
    )
      throw new Error('Filtro de contratos inválido.')
    const params: SQLInputValue[] = dateSpan(f)
    const notices = f.mode === 'notices',
      ending = f.mode === 'ending'
    const calendar = ending ? deadlines(db, f.deadline) : null
    const when = notices ? 'data_limite_propostas' : (calendar?.date ?? 'data_publicacao')
    const dated = when + ' BETWEEN ? AND ?'
    const info = notices ? proposalQuery(db, f.act, f.due, f.trail) : null
    if (!notices && (f.act || f.due || f.trail))
      throw new Error('Os filtros de anúncio não se aplicam a contratos.')
    const where: string[] = []
    // Inclui também as datas em falta ou inválidas quando nenhum limite foi pedido.
    if (ending || f.from || f.to) where.push(dated)
    else params.length = 0
    if (calendar) where.unshift(...calendar.filters)
    if (info?.filter) {
      where.push('tipo_ato=?')
      params.push(info.filter)
    }
    if (info?.due) {
      where.push('(' + info.state + ')=?')
      params.push(info.due)
    }
    if (info?.link) {
      where.push(info.link)
      if (info.relation) params.push(info.relation)
    }
    if (f.book !== undefined) {
      const ids = notices ? noticeBuyers(f.book, req.members) : contractIds(f.book, req.members)
      where.push((notices ? 'nif_entidade' : 'id_contrato') + ' IN (' + ids.sql + ')')
      params.push(ids.members)
    }
    if (f.announcement !== undefined && f.announcement !== '') {
      if (notices || typeof f.announcement !== 'string' || !/^\d{1,20}$/.test(f.announcement))
        throw new Error('ID de anúncio inválido.')
      where.push('id_anuncio=?')
      params.push(f.announcement)
    }
    const indexed =
      !notices &&
      db
        .prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='base_contrato_cpv'")
        .get()
    if (f.cpv) {
      if (indexed) {
        where.push('id_contrato IN (SELECT id_contrato FROM base_contrato_cpv WHERE codigo GLOB ?)')
        params.push(f.cpv + '*')
      } else {
        where.push('(cpv GLOB ? OR cpv GLOB ?)')
        params.push(f.cpv + '*', '* ; ' + f.cpv + '*')
      }
    }
    // Dois filtros independentes evitam cruzar papéis ou multiplicar os
    // preços de contratos com vários compradores, fornecedores ou CPV.
    for (const [role, raw] of [
      ['adjudicante', f.buyer],
      ['adjudicatario', f.supplier],
    ] as const) {
      if (raw === undefined || raw === '') continue
      if (typeof raw !== 'string' || raw.length > 40)
        throw new Error('Filtro de entidade inválido.')
      const nif = asNif(raw)
      const label = role === 'adjudicante' ? 'comprador' : 'fornecedor'
      if (!nif) throw new Error('Indica os nove algarismos do NIF do ' + label + '.')
      if (publicText(nif) !== nif) throw new Error('Só é possível consultar NIFs coletivos.')
      if (notices && role === 'adjudicatario')
        throw new Error('Os anúncios permitem filtrar apenas o comprador.')
      if (notices) {
        where.push('nif_entidade=?')
        params.push(nif)
      } else {
        where.push(
          'id_contrato IN (SELECT id_contrato FROM base_contrato_partes WHERE nif=? AND papel=?)',
        )
        params.push(nif, role)
      }
    }
    const q = f.text.trim()
    const identifier = asNif(q)
    if (q) {
      if (/^#\d+$/.test(q)) {
        where.push(notices ? 'id_anuncio=?' : 'id_contrato=?')
        params.push(q.slice(1))
      } else if (identifier) {
        const nif = identifier
        if (publicText(nif) !== nif) throw new Error('Só é possível consultar NIFs coletivos.')
        where.push(
          notices
            ? 'nif_entidade=?'
            : 'id_contrato IN (SELECT id_contrato FROM base_contrato_partes WHERE nif=?)',
        )
        params.push(nif)
      } else {
        // SQLite lower() só cobre ASCII. Aplicar a pesquisa ao texto que se pode apresentar.
        const match = matcher(q)
        db.function('pesquisa', { deterministic: true, directOnly: true }, (text) =>
          Number(match(String(text ?? ''))),
        )
        where.push(
          notices
            ? '(pesquisa(descricao) OR instr(lower(n_anuncio),lower(?)) OR instr(id_anuncio,?))'
            : '(pesquisa(objeto) OR instr(id_contrato,?))',
        )
        if (notices) params.push(q)
        params.push(q)
      }
    }
    const usable = info ? `(${info.state})='dated'` : `${when} < '9999-12-31'`
    if (req.calendar) {
      if (f.mode === 'published' || req.output === undefined || req.totals)
        throw new Error('Seleção sem calendário de prazos.')
      where.push(usable)
      if (info?.current && f.trail !== 'current') where.push(info.current)
    }
    const from = `FROM ${info?.table ?? 'base_contratos'}${calendar?.join ?? ''} WHERE ${where.join(' AND ') || '1'}`
    if (req.calendar && req.output !== undefined) {
      const column = notices ? 'id_anuncio' : 'id_contrato'
      const statement = db.prepare(`SELECT ${column} AS id,${when} AS day ${from} ORDER BY day,id`)
      return procurementCalendar(req.output, statement.iterate(...params), f.mode, progress)
    }
    if (req.totals) {
      const price = notices ? 'preco_base' : 'preco_contratual'
      const excluded = info?.current ? `,sum(${usable} AND NOT (${info.current})) AS excluded` : ''
      const dates = info
        ? `,sum(${usable}) AS dated,sum((${info.state})='review') AS review${excluded}`
        : ending
          ? `,sum(${usable}) AS dated`
          : ''
      return db
        .prepare(
          `SELECT substr(${when},1,4) AS year, count(*) AS count,
        count(${price}) AS priced, sum(${price}) AS value,
        min(${price}) AS lowest,max(${price}) AS highest${dates}
        ${from} GROUP BY 1 ORDER BY 1 DESC`,
        )
        .all(...params) as ContractTotal[]
    }
    const columns = notices
      ? `${info!.columns}id_anuncio AS id, descricao AS description, preco_base AS price,
      modelo_anuncio AS procedure, nif_entidade AS buyer, designacao_entidade AS name, null AS signed,null AS days`
      : `id_contrato AS id,objeto AS description, preco_contratual AS price,
       tipo_procedimento AS procedure,data_celebracao AS signed,prazo_execucao AS days`
    const select = `SELECT ${columns}${calendar?.columns ?? ''}, cpv, ${when} AS date
      ${from} ORDER BY date ${f.mode === 'published' ? 'DESC' : 'ASC'}, price DESC, id`
    const parties = notices
      ? null
      : db.prepare(`SELECT DISTINCT p.nif, e.nome_principal AS name, p.papel AS role
      FROM base_contrato_partes p JOIN entidades e ON e.nif=p.nif
      WHERE p.id_contrato=? ORDER BY role,name`)
    const codes = indexed
      ? db.prepare('SELECT codigo FROM base_contrato_cpv WHERE id_contrato=? ORDER BY codigo')
      : undefined
    function* records(output: boolean): Generator<Contract> {
      const cursor = output
        ? db.prepare(select).iterate(...params)
        : db.prepare(select + ' LIMIT 101 OFFSET ?').iterate(...params, page * 100)
      for (const { buyer, name, ...row } of cursor) {
        const members = parties
          ? (parties.all(row.id) as Party[])
          : [{ nif: String(buyer ?? ''), name: String(name ?? ''), role: 'adjudicante' }]
        const clean = (value: unknown) => (value == null ? null : publicText(String(value)))
        yield {
          id: String(row.id),
          ...(notices
            ? {
                notice: {
                  ...(info?.linked ? { trail: row.trail as Trail } : {}),
                  published: clean(row.published),
                  act: clean(row.act),
                  number: clean(row.number),
                  due: row.due as Due,
                },
              }
            : {}),
          description: publicText(String(row.description || row.id)),
          cpv: categories(row.cpv, codes?.all(row.id).map((r) => String(r.codigo)) ?? []),
          procedure: clean(row.procedure),
          price: row.price === null ? null : Number(row.price),
          days: row.days === null ? null : Number(row.days),
          ...(calendar?.revised
            ? {
                appliedDays: Number(row.appliedDays),
                changeDay: clean(row.changeDay),
                initialEnd: clean(row.initialEnd),
              }
            : {}),
          signed: clean(row.signed),
          date: clean(row.date),
          parties: members
            .filter((p) => /^\d{9}$/.test(p.nif) && publicText(p.nif) === p.nif)
            .map((p) => ({ ...p, name: publicText(p.name || p.nif) })),
        }
      }
    }
    if (req.output !== undefined)
      return contractCsv(
        req.output,
        records(true),
        f.mode,
        progress,
        calendar?.revised,
        !!info?.linked,
      )
    return [...records(false)]
  } finally {
    db.close()
  }
}
