import type { DatabaseSync } from 'node:sqlite'
import { publicText } from './public-text.ts'
import type { Amounts, BookContracts, ContractBook, ContractMember } from './book-contracts'

const sideRoles = { supplier: 'adjudicatario', buyer: 'adjudicante' }

// A mesma seleção de IDs alimenta o resumo, a lista, os totais por ano e o CSV.
// Os membros são revalidados na edição em uso e nunca escritos na base pública.
function membersOf(book: ContractBook, members?: string[]) {
  if (
    !book ||
    (book.side !== 'buyer' && book.side !== 'supplier') ||
    !['all', 'shared', 'internal'].includes(book.scope) ||
    !Array.isArray(members) ||
    !members.length ||
    members.length > 500 ||
    !members.every((n) => typeof n === 'string' && /^\d{9}$/.test(n) && publicText(n) === n)
  )
    throw new Error('Carteira ou papel inválido.')
  return JSON.stringify(members)
}

const activeMembers = 'SELECT nif FROM entidades WHERE nif IN (SELECT value FROM json_each(?))'

export function noticeBuyers(book: ContractBook, members?: string[]) {
  const encoded = membersOf(book, members)
  if (book.side !== 'buyer' || book.scope !== 'all')
    throw new Error('Os anúncios da carteira requerem todos os membros como compradores.')
  return { sql: activeMembers, members: encoded }
}

export function contractIds(book: ContractBook, members?: string[]) {
  const encoded = membersOf(book, members)
  const side = sideRoles[book.side]
  const other = book.side === 'buyer' ? sideRoles.supplier : sideRoles.buyer
  // Entre membros interessa o mesmo conjunto de contratos nos dois sentidos.
  // Agregar uma vez evita procurar a contraparte para cada presença do grupo.
  // Excluir contratos onde um único NIF aparece em ambos os papéis.
  const internal = book.scope === 'internal'
  const role = internal ? "p.papel IN ('adjudicante','adjudicatario')" : `p.papel='${side}'`
  const group =
    book.scope === 'all'
      ? ''
      : 'GROUP BY p.id_contrato HAVING min(p.nif)<>max(p.nif)' +
        (internal ? ' AND min(p.papel)<>max(p.papel)' : '')
  const sql = `SELECT p.id_contrato FROM base_contrato_partes p
    WHERE ${role} AND p.nif IN (
      ${activeMembers}
    ) ${group}`
  return { sql, members: encoded, side, other }
}

export function bookContracts(
  db: DatabaseSync,
  book: ContractBook,
  members: string[],
): BookContracts {
  const ids = contractIds(book, members)
  // O preço é o do contrato inteiro. Agrupar primeiro pelo ID impede que várias
  // partes (ou uma parte repetida) multipliquem o preço no total da carteira.
  const metrics = `count(*) AS count, count(price) AS priced, sum(price) AS value, max(published) AS latest`
  const stmt = db.prepare(`WITH contratos AS MATERIALIZED (
      SELECT id_contrato AS id, preco_contratual AS price, data_publicacao AS published
        FROM base_contratos WHERE id_contrato IN (${ids.sql})
    ), presencas AS (
      SELECT DISTINCT c.id, p.papel, p.nif, c.price, c.published
      FROM contratos c JOIN base_contrato_partes p ON p.id_contrato=c.id
      WHERE p.papel=? OR (p.papel=? AND p.nif IN (SELECT value FROM json_each(?)))
    ), partes AS (
      SELECT papel, nif, ${metrics} FROM presencas GROUP BY papel,nif
    )
    SELECT NULL AS papel, NULL AS nif, NULL AS name, ${metrics} FROM contratos
    UNION ALL
    SELECT p.papel,p.nif,e.nome_principal,p.count,p.priced,p.value,p.latest
    FROM partes p JOIN entidades e ON e.nif=p.nif
    ORDER BY value DESC, count DESC, nif`)
  const result: BookContracts = {
    totals: { count: 0, priced: 0, value: null, latest: null },
    members: [],
    others: [],
  }
  for (const row of stmt.iterate(ids.members, ids.other, ids.side, ids.members)) {
    const { papel, nif, name, ...summary } = row
    if (papel == null) {
      result.totals = summary as Amounts
    } else if (typeof nif === 'string' && /^\d{9}$/.test(nif) && publicText(nif) === nif) {
      const bucket = papel === ids.side ? result.members : result.others
      bucket.push({ ...summary, nif, name: publicText(String(name || nif)) } as ContractMember)
    }
  }
  return result
}
