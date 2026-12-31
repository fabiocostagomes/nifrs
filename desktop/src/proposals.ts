import type { DatabaseSync } from 'node:sqlite'

import { civilDate } from './civil-date.ts'

type NoticeDates = { due: string | null; published: string | null }
export function noticeShift(before: NoticeDates | undefined, after: NoticeDates) {
  function day(row: NoticeDates | undefined) {
    const due = civilDate(row?.due),
      published = civilDate(row?.published)
    return due && published && due >= published ? due.getTime() : null
  }
  const first = day(before),
    last = day(after)
  return first === null || last === null ? null : (last - first) / 86400000
}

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

export const trailLabels = {
  all: 'Todas as relações',
  current: 'Sem ato posterior identificado',
  earlier: 'Com ato posterior',
  last: 'Último ato de uma série',
  uncertain: 'Ligações a confirmar',
} as const
export type TrailFilter = keyof typeof trailLabels
export const trailNotes = {
  earlier: 'Há um ato posterior',
  last: 'Último ato da série nesta edição',
  uncertain: 'Ligação a confirmar',
  alone: 'Sem ligação identificada',
} as const
export type Trail = keyof typeof trailNotes

export function hasNoticeLinks(db: DatabaseSync) {
  return (
    db
      .prepare(
        `SELECT count(*) AS n FROM sqlite_schema WHERE
    (type='table' AND name='base_anuncios_anteriores')
    OR (type='view' AND name='base_anuncios_relacoes')`,
      )
      .get()?.n === 2
  )
}

// Mantém o histórico completo mesmo quando o ato seguinte não satisfaz
// o CPV, o período ou o tipo de ato da pesquisa. Para publicações no mesmo
// dia não é possível determinar qual dos prazos incluir no calendário. Se dois
// atos referirem o mesmo anterior, só o de publicação mais recente fecha a série.
const trailSql = `CASE
 WHEN EXISTS(SELECT 1 FROM base_anuncios_relacoes r WHERE r.anterior_id=act.id_anuncio) THEN 'earlier'
 WHEN EXISTS(
   SELECT 1 FROM base_anuncios_anteriores ref
   JOIN base_anuncios a ON a.id_anuncio=ref.id_anuncio
   WHERE ref.anterior_id=act.id_anuncio AND act.n_anuncio=ref.anterior_numero
     AND act.nif_entidade=a.nif_entidade
 ) THEN 'uncertain'
 WHEN EXISTS(SELECT 1 FROM base_anuncios_relacoes r WHERE r.id_anuncio=act.id_anuncio) THEN
   CASE WHEN EXISTS(
     SELECT 1 FROM base_anuncios_anteriores r
     JOIN base_anuncios_relacoes s ON s.anterior_id=r.anterior_id AND s.id_anuncio<>r.id_anuncio
     JOIN base_anuncios b ON b.id_anuncio=s.id_anuncio
     WHERE r.id_anuncio=act.id_anuncio AND b.data_publicacao>=act.data_publicacao
   ) THEN 'uncertain' ELSE 'last' END
 WHEN EXISTS(SELECT 1 FROM base_anuncios_anteriores ref WHERE ref.id_anuncio=act.id_anuncio) THEN 'uncertain'
 ELSE 'alone' END`

// Agrupar depois de classificar cada anúncio. Uma retificação ou prorrogação
// pode ter o mesmo número de anúncio de outro ato, mas mantém o seu próprio ID.
export function proposalQuery(
  db: DatabaseSync,
  act: Act = 'all',
  due: DueFilter = 'all',
  relation: TrailFilter = 'all',
) {
  if (
    typeof act !== 'string' ||
    !Object.hasOwn(actLabels, act) ||
    typeof due !== 'string' ||
    !Object.hasOwn(dueLabels, due) ||
    typeof relation !== 'string' ||
    !Object.hasOwn(trailLabels, relation)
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
  const linked = hasNoticeLinks(db)
  // Na agenda, preservar a consulta por data em edições sem referências.
  if (!linked && relation !== 'all' && relation !== 'current')
    throw new Error('Esta edição não inclui ligações entre anúncios.')
  const current = linked ? "trail IN ('last','alone')" : null
  const link = relation === 'all' ? null : relation === 'current' ? current : 'trail=?'
  return {
    state,
    linked,
    current,
    link,
    table: linked
      ? `(SELECT *,${trailSql} AS trail FROM base_anuncios act) AS acts`
      : 'base_anuncios',
    relation: relation === 'all' || relation === 'current' ? null : relation,
    columns: `${kind} AS act,${published} AS published,n_anuncio AS number,${state} AS due,${linked ? 'trail,' : ''}`,
    filter: act === 'all' ? null : acts[act],
    due: due === 'all' ? null : due,
  }
}
