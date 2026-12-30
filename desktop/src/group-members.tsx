import { useMemo, useState } from 'react'
import { ArrowLeft, ChevronLeft, ChevronRight, FileSpreadsheet } from 'lucide-react'
import {
  availableMetrics,
  emptyFilter,
  measures,
  municipalityKey,
  selectMembers,
  type GroupQuery,
  type MemberFilter,
  type Cohort,
  type MetricKey,
} from './cohort'
import { count, money, includesSource, sharedNames } from './model'
import { Choice, EntityLink, Nif, Notice, SearchBox, useDesk, useQuery, useTask } from './shared'
import { Pick } from './entities'
import { StoreMembers } from './book-editor'
import { coverage } from './coverage'

type Props = {
  query: GroupQuery
  title: string
  initial: Partial<MemberFilter>
  countInSummary: number
  back: () => void
}
const size = 50

export function GroupMembers(props: Props) {
  const { query, title, back, countInSummary } = props
  const { value, error } = useQuery(JSON.stringify(query), () => window.nifrs.group(query))
  return (
    <>
      <div className="row group-heading">
        <button className="link" onClick={back}>
          <ArrowLeft size={14} />
          Retrato
        </button>
        <h2>{title}</h2>
      </div>
      {!value ? (
        <Notice error={error} />
      ) : value.entidades.length !== countInSummary ? (
        <Notice>
          A lista exata já não coincide com o retrato. Volta a pesquisar pelo código ou nome
          completo.
        </Notice>
      ) : (
        <Members {...props} data={value} />
      )}
    </>
  )
}

function Members({ data, initial, query }: Props & { data: Cohort }) {
  const { db } = useDesk()
  const [filter, set] = useState({ ...emptyFilter, ...initial })
  const [offset, page] = useState(0)
  const task = useTask()
  function apply(patch: Partial<MemberFilter>) {
    task.clear()
    page(0)
    set((f) => ({ ...f, ...patch }))
  }
  const keys = useMemo(() => availableMetrics(db), [db])
  const options = useMemo(() => {
    const values = new Map<string, string>()
    for (const e of data.entidades) if (e.sede) values.set(municipalityKey(e.sede), e.sede)
    const all = Array.from(values.values()).sort((a, b) => a.localeCompare(b, 'pt-PT'))
    return Object.fromEntries(all.map((s) => [s, s]))
  }, [data])
  const result = useMemo(() => selectMembers(data, filter), [data, filter])
  const { rows } = result
  const shown = rows.slice(offset, offset + size)
  const duplicates = useMemo(() => sharedNames(rows), [rows])
  const source = filter.source,
    sourceInfo = source ? coverage(db, measures[source].group) : null
  const location = data.concelhos_normalizados ? 'Concelho' : 'Sede'
  const isBase = source === 'base_fornecedor' || source === 'base_comprador'
  const places = data.concelhos_normalizados ? 'concelho' : 'sede'
  return (
    <>
      <div className="toolbar group-filters">
        <SearchBox
          small
          hint="Filtrar nome ou NIF"
          value={filter.text}
          change={(text) => apply({ text })}
        />
        <Choice<string>
          label="Fonte dos valores"
          value={source}
          options={{
            '': 'Todas as entidades',
            ...Object.fromEntries(keys.map((k) => [k, measures[k].label])),
          }}
          change={(v) => apply({ source: v as MetricKey | '' })}
        />
        <Choice
          label="Estatuto PME do grupo"
          value={filter.pme}
          change={(pme) => apply({ pme })}
          options={{ '': 'Estatuto PME', yes: 'PME', no: 'Não PME', unknown: 'PME por apurar' }}
        />
        {includesSource(db, 'startup') && (
          <label>
            <input
              type="checkbox"
              checked={filter.startup}
              onChange={(e) => apply({ startup: e.target.checked })}
            />
            Startup
          </label>
        )}
        {!query.region && (
          <Choice
            label={location + ' da entidade'}
            options={{
              '': 'Todos os ' + (data.concelhos_normalizados ? 'concelhos' : 'locais'),
              ...options,
              '?': 'Sem ' + places,
            }}
            value={filter.region}
            change={(region) => apply({ region })}
          />
        )}
        <label>
          CAE{' '}
          <input
            type="text"
            className="control short"
            inputMode="numeric"
            aria-label="Prefixo CAE do grupo"
            maxLength={5}
            value={filter.cae === '?' ? '' : filter.cae}
            disabled={filter.cae === '?'}
            placeholder={query.cae || 'Prefixo'}
            onChange={(e) => {
              if (/^\d{0,5}$/.test(e.target.value)) apply({ cae: e.target.value })
            }}
          />
        </label>
        {!query.cae && (
          <label>
            <input
              type="checkbox"
              checked={filter.cae === '?'}
              onChange={(e) => apply({ cae: e.target.checked ? '?' : '' })}
            />
            Sem CAE
          </label>
        )}
        <button className="link" onClick={() => apply(emptyFilter)}>
          Repor
        </button>
      </div>
      <div className="group-summary">
        <div className="row spread">
          <span role="status">
            {count(rows.length)} de {count(data.entidades.length)} entidades
            {source && ' · ' + money(result.value) + (result.partial ? ' (parcial)' : '')}
          </span>
          <div className="row">
            {!!rows.length && (
              <StoreMembers
                key={JSON.stringify(filter)}
                parties={rows.map((e) => ({ nif: e.nif, name: e.nome_principal }))}
              />
            )}
            <button
              className="control"
              disabled={!rows.length || task.pending}
              onClick={() =>
                task.start(async () => {
                  if (
                    await window.nifrs.exportGroup(
                      query,
                      filter,
                      rows.map((r) => r.nif),
                      data.built_at,
                    )
                  )
                    return 'CSV guardado · ' + count(rows.length) + ' entidades.'
                })
              }
            >
              <FileSpreadsheet size={14} />
              CSV
            </button>
          </div>
        </div>
        <p className="muted">
          {source && sourceInfo ? (
            <>
              {sourceInfo.period} · {count(result.known)} com valor
              {result.partial > 0 ? ' · ' + count(result.partial) + ' com lacunas' : ''}.
              {isBase
                ? ' Histórico por NIF. Contratos conjuntos podem repetir-se entre entidades.'
                : ' Soma por NIF. Uma operação pode envolver vários participantes.'}
            </>
          ) : (
            <>
              Na base, {count(data.com_sede)} com {places}, {count(data.com_cae)} com CAE e{' '}
              {count(data.com_sede_e_cae)} com ambos, em {count(data.total_na_base)} entidades.
            </>
          )}
        </p>
        {task.feedback}
      </div>
      {!rows.length ? (
        <Notice>Sem entidades para estes filtros.</Notice>
      ) : (
        <>
          <div className="page-scroll group-grid" key={JSON.stringify([filter, offset])}>
            <table aria-label="Entidades do grupo">
              <thead>
                <tr>
                  <th>Entidade</th>
                  <th>NIF</th>
                  <th>{location}</th>
                  <th>CAE</th>
                  {source ? (
                    <>
                      <th className="num">{measures[source].unit}</th>
                      <th className="num">Valor</th>
                    </>
                  ) : (
                    <>
                      <th>PME</th>
                      <th>Indicadores</th>
                    </>
                  )}
                  <th />
                </tr>
              </thead>
              <tbody>
                {shown.map((e) => {
                  const item = source ? e[source] : null
                  const has = keys.filter((k) => e[k])
                  return (
                    <tr key={e.nif}>
                      <td>
                        <EntityLink nif={e.nif}>{e.nome_principal}</EntityLink>
                        {duplicates.has(e.nif) && <small>Nome partilhado · confirmar NIF</small>}
                      </td>
                      <td>
                        <Nif value={e.nif} />
                      </td>
                      <td>{e.sede || '—'}</td>
                      <td>{e.cae || '—'}</td>
                      {source && item ? (
                        <>
                          <td className="num">{count(item.registos)}</td>
                          <td className="num">
                            {money(item.valor_eur)}
                            {item.parcial && (
                              <small>{item.valor_eur == null ? 'Sem valor' : 'Parcial'}</small>
                            )}
                          </td>
                        </>
                      ) : (
                        <>
                          <td>{e.pme == null ? '—' : e.pme ? 'Sim' : 'Não'}</td>
                          <td title={has.map((k) => measures[k].label).join(' · ')}>
                            {has.length}
                          </td>
                        </>
                      )}
                      <td>
                        <Pick entity={e} />
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </div>
          {rows.length > size && (
            <div className="row spread group-pages">
              <span>
                {count(offset + 1)}–{count(offset + shown.length)} de {count(rows.length)}
              </span>
              <div className="row">
                <button
                  className="control"
                  aria-label="Entidades anteriores"
                  disabled={!offset}
                  onClick={() => page(offset - size)}
                >
                  <ChevronLeft size={15} />
                  Anterior
                </button>
                <button
                  className="control"
                  aria-label="Mais entidades do grupo"
                  disabled={offset + size >= rows.length}
                  onClick={() => page(offset + size)}
                >
                  Seguinte
                  <ChevronRight size={15} />
                </button>
              </div>
            </div>
          )}
        </>
      )}
    </>
  )
}
