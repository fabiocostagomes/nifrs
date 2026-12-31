import type { DatabaseSync, SQLOutputValue } from 'node:sqlite'
import { hasNoticeLinks } from './proposals.ts'
import { publicText } from './public-text.ts'

export type BaseKey = { kind: 'contract' | 'notice'; id: string }
type Row = Record<string, SQLOutputValue>
const field = (value: unknown) =>
  typeof value === 'string' && value.trim() ? publicText(value.trim()) : null
const amount = (value: unknown) =>
  typeof value === 'number' && Number.isFinite(value) ? value : null
function id(value: unknown) {
  return typeof value === 'string' && /^\d{1,20}$/.test(value) ? value : null
}

function notice(row: Row) {
  return {
    id: id(row.id_anuncio),
    number: field(row.n_anuncio),
    published: field(row.data_publicacao),
    due: field(row.data_limite_propostas),
    initial: amount(row.preco_base),
    kind: field(row.tipos_contrato),
    procedure: field(row.modelo_anuncio),
    act: field(row.tipo_ato),
  }
}

function noticeSeries(db: DatabaseSync, selected: string) {
  if (!hasNoticeLinks(db)) return null
  const rows = db
    .prepare(
      `WITH RECURSIVE linked(id) AS (
    SELECT ? UNION
    SELECT r.anterior_id FROM base_anuncios_relacoes r JOIN linked l ON l.id=r.id_anuncio
    UNION
    SELECT r.id_anuncio FROM base_anuncios_relacoes r JOIN linked l ON l.id=r.anterior_id
    LIMIT 101
  )
  SELECT a.*, (SELECT r.anterior_id FROM base_anuncios_relacoes r WHERE r.id_anuncio=a.id_anuncio) AS previous,
  ref.anterior_id AS reference
  FROM linked l JOIN base_anuncios a ON l.id=a.id_anuncio
  LEFT JOIN base_anuncios_anteriores ref ON ref.id_anuncio=a.id_anuncio
  ORDER BY a.data_publicacao,a.id_anuncio`,
    )
    .all(selected)
  // A consulta devolve no máximo 101 atos. Conservar o selecionado e o anterior
  // direto, sem os quais a variação de prazo e preço não aparece.
  const previous = rows.find((row) => row.id_anuncio === selected)?.previous
  const extra =
    rows.length > 100
      ? rows.findIndex((row) => row.id_anuncio !== selected && row.id_anuncio !== previous)
      : -1
  return {
    entries: rows
      .filter((_, i) => i !== extra)
      .map((row) => ({
        ...notice(row),
        previous: id(row.previous),
        unresolved: row.reference != null && !row.previous,
      })),
    more: rows.length > 100,
  }
}

function modification(row: Row) {
  return {
    changed: field(row.data_modificacao),
    published: field(row.data_publicacao),
    kind: field(row.tipo_ato),
    reason: field(row.fundamento),
    price: amount(row.preco_alterado),
    days: amount(row.prazo_alterado),
  }
}

function funding(row: Row) {
  return {
    code: field(row.cd_contrato),
    signed: field(row.dt_assinatura),
    project: field(row.cd_projeto),
    description: field(row.ds_projeto),
    value: amount(row.montante_contratualizado),
  }
}

export function baseRecord(db: DatabaseSync, key: BaseKey) {
  if (!key || !id(key.id) || !['contract', 'notice'].includes(key.kind))
    throw new Error('Identificador do Portal BASE inválido.')
  const has = (table: string) =>
    !!db.prepare("SELECT 1 FROM sqlite_schema WHERE name=? AND type='table'").get(table)
  const findNotice = (value: string) =>
    db.prepare('SELECT * FROM base_anuncios WHERE id_anuncio=?').get(value)
  const missing = new Error('Registo ausente nesta edição da base.')
  if (key.kind === 'notice') {
    const row = findNotice(key.id)
    if (!row) throw missing
    const available =
      has('base_contratos') &&
      db.prepare("SELECT 1 FROM pragma_table_info('base_contratos') WHERE name='id_anuncio'").get()
    return {
      kind: 'notice' as const,
      notice: notice(row),
      series: noticeSeries(db, key.id),
      contracts: available
        ? Number(
            db.prepare('SELECT count(*) AS n FROM base_contratos WHERE id_anuncio=?').get(key.id)
              ?.n,
          )
        : null,
    }
  }
  const row = db.prepare('SELECT * FROM base_contratos WHERE id_contrato=?').get(key.id)
  if (!row) throw missing
  const source = id(row.id_anuncio)
  const original = source && has('base_anuncios') ? findNotice(source) : undefined
  // Tal como no motor Rust, o último preço e o último prazo conhecidos
  // são independentes. Um aditamento pode modificar só um deles.
  const changes = has('base_modificacoes')
    ? db
        .prepare(
          "SELECT * FROM base_modificacoes WHERE id_contrato=? ORDER BY coalesce(data_modificacao,'') DESC,id DESC",
        )
        .all(key.id)
        .map(modification)
    : null
  function last(key: 'price' | 'days') {
    const first = changes?.find((change) => change[key] !== null)
    if (!first) return { value: null, conflict: false }
    const conflict = changes!.some(
      (change) =>
        change.changed === first.changed && change[key] !== null && change[key] !== first[key],
    )
    return { value: first[key], conflict }
  }
  const price = last('price')
  const days = last('days')
  // A relação é exclusivamente pelo identificador explícito na fonte PRR.
  // Vários códigos podem apontar para o mesmo contrato, sem valores aditivos.
  const prr = has('prr_contratos_publicos')
    ? db
        .prepare(
          'SELECT * FROM prr_contratos_publicos WHERE cd_base_gov=? ORDER BY cd_contrato,cd_projeto',
        )
        .all(key.id)
        .map(funding)
    : null
  return {
    kind: 'contract' as const,
    type: field(row.tipo_contrato),
    status: field(row.estado),
    location: field(row.local_execucao),
    procedure: field(row.tipo_procedimento),
    candidates: amount(row.num_concorrentes),
    invited: amount(row.num_convidados),
    decided: field(row.data_decisao_adjudicacao),
    published: field(row.data_publicacao),
    signed: field(row.data_celebracao),
    closed: field(row.data_fecho),
    closingReason: field(row.tipo_fim_contrato),
    base: amount(row.preco_base),
    price: amount(row.preco_contratual),
    days: amount(row.prazo_execucao),
    effective: amount(row.preco_total_efetivo),
    number: field(row.n_anuncio),
    source,
    notice: original ? notice(original) : null,
    changes,
    lastPrice: price.value,
    lastDays: days.value,
    priceConflict: price.conflict,
    daysConflict: days.conflict,
    prr,
  }
}
export type BaseRecord = ReturnType<typeof baseRecord>
