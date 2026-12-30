import { writeFileSync } from 'node:fs'
import { csvCell } from './csv.ts'
import type { Contract, ContractFilter } from './types'

export function contractCsv(
  output: number,
  rows: Iterable<Contract>,
  mode: ContractFilter['mode'],
  progress?: (count: number) => void,
) {
  const notices = mode === 'notices'
  const columns = [
    notices ? 'ID do anúncio' : 'ID do contrato',
    notices ? 'Descrição' : 'Objeto',
    notices
      ? 'Prazo para propostas'
      : mode === 'ending'
        ? 'Fim estimado pelo prazo inicial'
        : 'Publicação',
    notices ? 'Preço base (EUR)' : 'Preço contratual (EUR)',
    'Procedimento',
    'CPV',
    'NIFs dos compradores',
    'Compradores',
    ...(notices
      ? []
      : ['NIFs dos fornecedores', 'Fornecedores', 'Assinatura', 'Prazo inicial (dias)']),
  ]
  let block = '\uFEFF' + columns.map(csvCell).join(';') + '\r\n'
  let total = 0
  for (const item of rows) {
    const parties = (role: string) => {
      const list = item.parties.filter((p) => p.role === role)
      return [list.map((p) => p.nif).join(' | '), list.map((p) => p.name).join(' | ')].map(csvCell)
    }
    const price = item.price === null ? '' : item.price.toFixed(2).replace('.', ',')
    const fields = [
      ...[item.id, item.description, item.date].map(csvCell),
      price,
      csvCell(item.procedure),
      csvCell(item.cpv),
      ...parties('adjudicante'),
    ]
    if (!notices)
      fields.push(...parties('adjudicatario'), csvCell(item.signed), String(item.days ?? ''))
    block += fields.join(';') + '\r\n'
    ++total
    if (total % 1000 === 0 || block.length >= 512 * 1024) {
      writeFileSync(output, block)
      progress?.(total)
      block = ''
    }
  }
  if (block) writeFileSync(output, block)
  return total
}
