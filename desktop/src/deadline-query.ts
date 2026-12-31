import type { DatabaseSync } from 'node:sqlite'
import type { Deadline } from './deadlines'

const initial = 'prazo_execucao'
function end(days: string) {
  return `date(data_celebracao, '+'||${days}||' days')`
}

// As alterações de preço sem duração não anulam o último prazo conhecido.
// O tratamento de dados incertos acompanha contractEnds na ficha individual.
export function deadlines(db: DatabaseSync, mode: Deadline = 'initial') {
  if (!['initial', 'latest', 'changed'].includes(mode))
    throw new Error('Critério de prazo inválido.')
  const revised = mode !== 'initial'
  if (
    revised &&
    !db.prepare("SELECT 1 FROM sqlite_schema WHERE type='table' AND name='base_modificacoes'").get()
  )
    throw new Error('Esta edição não inclui modificações. Seleciona o prazo inicial.')
  const join = !revised
    ? ''
    : ` LEFT JOIN (
    SELECT id_contrato AS ref, max(data_modificacao) AS changeDay,
      CASE WHEN min(dated)=1 AND min(prazo_alterado)=max(prazo_alterado)
        AND min(prazo_alterado)>0 THEN min(prazo_alterado) END AS updatedDays
    FROM (
      SELECT id_contrato,data_modificacao,prazo_alterado,
        min(CASE WHEN date(data_modificacao,'+0 days')=data_modificacao THEN 1 ELSE 0 END)
          OVER (PARTITION BY id_contrato) AS dated,
        rank() OVER (PARTITION BY id_contrato ORDER BY data_modificacao DESC) AS position
      FROM base_modificacoes WHERE prazo_alterado IS NOT NULL
    ) WHERE position=1 GROUP BY id_contrato
  ) t ON t.ref=base_contratos.id_contrato`
  const days = !revised
    ? initial
    : '(CASE WHEN t.ref IS NULL THEN prazo_execucao ELSE t.updatedDays END)'
  const filters = [
    'data_fecho IS NULL',
    'data_celebracao IS NOT NULL',
    "date(data_celebracao,'+0 days')=data_celebracao",
    days + '>=180',
    `typeof(${days})='integer'`,
  ]
  if (mode === 'changed')
    filters.push('t.updatedDays IS NOT NULL AND t.updatedDays IS NOT prazo_execucao')
  const columns = !revised
    ? ''
    : `, ${days} AS appliedDays, t.changeDay AS changeDay,
    CASE WHEN typeof(prazo_execucao)='integer' AND prazo_execucao>0 THEN ${end(initial)} END AS initialEnd`
  return { date: end(days), join, filters, columns, revised }
}
