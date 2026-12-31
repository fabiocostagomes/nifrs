import { dueNotes, trailNotes } from './proposals.ts'
import { streamCsv } from './stream-csv.ts'
import { csvCell } from './csv.ts'
import type { Contract, ContractFilter } from './types'

export function contractCsv(
  output: number,
  rows: Iterable<Contract>,
  mode: ContractFilter['mode'],
  progress?: (count: number) => void,
  revised = false,
  linked = false,
) {
  const notices = mode === 'notices'
  const columns = [
    notices ? 'ID do anúncio' : 'ID do contrato',
    notices ? 'Descrição' : 'Objeto',
    notices
      ? 'Prazo para propostas'
      : mode === 'ending'
        ? revised
          ? 'Fim estimado pelo último prazo conhecido'
          : 'Fim estimado pelo prazo inicial'
        : 'Publicação',
    notices
      ? 'Preço base (EUR)'
      : revised
        ? 'Preço contratual inicial (EUR)'
        : 'Preço contratual (EUR)',
    'Procedimento',
    'CPV',
    'NIFs dos compradores',
    'Compradores',
    ...(notices
      ? ['N.º do anúncio', 'Ato', 'Publicação', 'Prazo']
      : ['NIFs dos fornecedores', 'Fornecedores', 'Assinatura', 'Prazo inicial (dias)']),
    ...(linked ? ['Ligação entre atos'] : []),
    ...(revised
      ? ['Fim estimado inicial', 'Prazo aplicado (dias)', 'Data da modificação do prazo']
      : []),
  ]
  return streamCsv(
    output,
    columns,
    rows,
    (item) => {
      const parties = (role: string) => {
        const list = item.parties.filter((p) => p.role === role)
        return [list.map((p) => p.nif).join(' | '), list.map((p) => p.name).join(' | ')].map(
          csvCell,
        )
      }
      const price = item.price === null ? '' : item.price.toFixed(2).replace('.', ',')
      const fields = [
        ...[item.id, item.description, item.date].map(csvCell),
        price,
        csvCell(item.procedure),
        csvCell(item.cpv),
        ...parties('adjudicante'),
      ]
      if (notices)
        fields.push(
          csvCell(item.notice?.number ?? null),
          csvCell(item.notice?.act ?? null),
          csvCell(item.notice?.published ?? null),
          csvCell(item.notice ? dueNotes[item.notice.due] : null),
        )
      else fields.push(...parties('adjudicatario'), csvCell(item.signed), String(item.days ?? ''))
      if (linked) fields.push(csvCell(item.notice?.trail ? trailNotes[item.notice.trail] : null))
      if (revised)
        fields.push(
          csvCell(item.initialEnd ?? null),
          String(item.appliedDays ?? ''),
          csvCell(item.changeDay ?? null),
        )
      return fields
    },
    progress,
  )
}
