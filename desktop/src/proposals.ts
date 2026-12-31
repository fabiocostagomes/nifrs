import type { DatabaseSync } from 'node:sqlite'

export const actLabels = {
  all: 'Todos os atos',
  procedure: 'Procedimentos',
  urgent: 'Concursos urgentes',
  change: 'Alterações',
  extension: 'Prorrogações',
  correction: 'Retificações',
} as const
const acts = {
  procedure: 'Anúncio de procedimento',
  urgent: 'Anúncio de concurso urgente',
  change: 'Anúncio de Alteração',
  extension: 'Aviso de prorrogação de prazo',
  correction: 'Declaração de retificação de anúncio',
}
export type Act = keyof typeof actLabels

export const dueLabels = {
  all: 'Todos os prazos',
  dated: 'Com data a partir da publicação',
  review: 'Datas a confirmar',
  missing: 'Sem data limite',
} as const
export type DueFilter = keyof typeof dueLabels
export type Due = Exclude<DueFilter, 'all'>

export const dueNotes: Record<Due, string> = {
  dated: 'Prazo indicado',
  review: 'Data a confirmar',
  missing: 'Sem data limite',
}

// Agrupar depois de classificar cada anúncio. Uma retificação ou prorrogação
// pode ter o mesmo número de anúncio de outro ato, mas mantém o seu próprio ID.
export function proposalQuery(db: DatabaseSync, act: Act = 'all', due: DueFilter = 'all') {
  if (
    typeof act !== 'string' ||
    !Object.hasOwn(actLabels, act) ||
    typeof due !== 'string' ||
    !Object.hasOwn(dueLabels, due)
  )
    throw new Error('Filtro de anúncios inválido.')
  const fields = new Set(
    db
      .prepare("SELECT name FROM pragma_table_info('base_anuncios')")
      .all()
      .map((row) => row.name),
  )
  const published = fields.has('data_publicacao') ? 'data_publicacao' : 'NULL'
  const kind = fields.has('tipo_ato') ? 'tipo_ato' : 'NULL'
  if (act !== 'all' && kind === 'NULL') throw new Error('Esta edição não inclui o tipo de ato.')
  const valid = (field: string) =>
    `(${field} BETWEEN '0001-01-01' AND '9999-12-30' AND date(${field},'+0 days')=${field})`
  const state = `CASE WHEN data_limite_propostas IS NULL THEN 'missing'
 WHEN ${valid('data_limite_propostas')} AND ${valid(published)} AND data_limite_propostas>=${published} THEN 'dated'
 ELSE 'review' END`
  return {
    state,
    columns: `${kind} AS act,${published} AS published,n_anuncio AS number,${state} AS due,`,
    filter: act === 'all' ? null : acts[act],
    due: due === 'all' ? null : due,
  }
}
