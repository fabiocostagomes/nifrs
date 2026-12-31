import { csvCell } from './csv.ts'
import { asNif } from './identifiers.ts'
import { matches } from './model.ts'
import type { Operation, Participation } from './types'

export const fundingNames = {
  pt2030: 'Portugal 2030',
  pt2020: 'Portugal 2020',
  mar2020: 'MAR 2020',
  prr: 'PRR',
}
export function selectedPeople(item: Operation, q: string) {
  if (typeof q !== 'string' || q.length > 200) throw new Error('Filtro de participantes inválido.')
  const nif = asNif(q)
  return item.participacoes.filter((p) =>
    nif ? p.nif === nif : matches([p.nome, p.nif, p.papel].join(' '), q),
  )
}
export function fundingColumns(
  item: Operation,
): [keyof Pick<Participation, 'aprovado' | 'contratado' | 'executado' | 'pago'>, string][] {
  if (item.fonte === 'prr')
    return [
      ['contratado', 'Contratado'],
      ['pago', 'Pago'],
    ]
  if (item.quotas_estimadas)
    return [
      ['aprovado', 'Aprovado estimado'],
      ['executado', 'Executado estimado'],
    ]
  return [
    ['aprovado', 'Aprovado'],
    ['executado', 'Executado'],
    ['pago', 'Pago'],
  ]
}
export function participationsCsv(item: Operation, q: string, expected: number) {
  const people = selectedPeople(item, q)
  if (!people.length || people.length !== expected)
    throw new Error('A seleção mudou. Volta a abrir a operação.')
  const prr = item.fonte === 'prr'
  const columns = fundingColumns(item)
  const header = [
    'Fonte',
    'Edição dos participantes',
    'Operação',
    'Aviso',
    'NIF',
    'Participante',
    'Papel',
    prr ? 'Parcelas' : 'Percentagem (%)',
    ...columns.map(([, label]) => label + ' individual (EUR)'),
  ]
  const number = (n: number | null) => (n === null ? '' : String(n).replace('.', ','))
  const rows = people.map((p) =>
    [
      ...[
        fundingNames[item.fonte],
        item.edicao_entidades,
        item.codigo,
        item.aviso_codigo,
        p.nif,
        p.nome,
        p.papel,
      ].map(csvCell),
      number(prr ? p.parcelas : p.percentagem),
      ...columns.map(([key]) => number(p[key])),
    ].join(';'),
  )
  return '\uFEFF' + [header.map(csvCell).join(';'), ...rows].join('\r\n') + '\r\n'
}
