import { useMemo, useRef, useState } from 'react'
import {
  ArrowDownWideNarrow,
  CalendarDays,
  Check,
  ChevronDown,
  ChevronRight,
  CircleHelp,
  Coins,
  Files,
  History,
  Info,
  MapPin,
  SlidersHorizontal,
  Users,
  X,
} from 'lucide-react'
import {
  budgetTotal,
  compact,
  count,
  date,
  emptyFilters,
  millions,
  money,
  months,
  names,
  ordered,
  select,
  split,
  timeline,
  today,
} from './model'
import type { Filters } from './model'
import { programLabel } from './model'
import { CalendarButton } from './downloads'
import { Notice, Official, PageTitle, SearchBox, PlanDates, useTask } from './shared'
import type { Navigate, Remote } from './shared'
import type { Forecast, Plan, Edition } from './types'
import { comparableEditions } from './recurrence'
import { RecurringLink } from './recurring'
import { FavoritesFilter, Markers, NoticeTools, useNotices } from './private-notices'
import { forecastRef, noticeKey } from './saved'

function Calendar({
  range,
  rows,
  choose,
  active,
}: {
  range: string[]
  rows: Forecast[]
  choose: (month: string) => void
  active: string
}) {
  const [budget, setBudget] = useState(false)
  const data = range.map((key) => {
    const inMonth = rows.filter((p) => p.inicio_previsto?.startsWith(key))
    const sum = budgetTotal(inMonth)
    return {
      key,
      amount: budget ? (sum ?? 0) : inMonth.length,
      label: budget ? (sum == null ? '—' : millions(sum)) : count(inMonth.length),
      empty: inMonth.length === 0,
    }
  })
  const max = Math.max(...data.map((g) => g.amount), 1)
  if (!range.length) return null
  return (
    <section className="calendar" aria-label="Calendário do plano">
      <div className="row spread">
        <h2>Inícios previstos{budget && <span className="subtle"> · M€</span>}</h2>
        <div className="toggle">
          <button aria-pressed={!budget} onClick={() => setBudget(false)}>
            Avisos
          </button>
          <button aria-pressed={budget} onClick={() => setBudget(true)}>
            Dotação
          </button>
        </div>
      </div>
      <div className="chart">
        {data.map(({ key, amount, label, empty }, i) => {
          const [year, m] = key.split('-')
          const caption = months[Number(m) - 1]
          const text =
            caption +
            ' ' +
            year +
            ' · ' +
            (budget ? (label === '—' ? 'Dotação incompleta' : money(amount)) : label + ' avisos')
          const chosen = active === key
          return (
            <button
              key={key}
              className={
                'month' +
                (key < today().slice(0, 7) ? ' elapsed' : '') +
                (i && m === '01' ? ' new-year' : '')
              }
              aria-label={text}
              title={text}
              aria-pressed={chosen}
              disabled={empty && !chosen}
              onClick={() => choose(chosen ? '' : key)}
            >
              <span className="bar-zone">
                <span
                  className="bar"
                  style={{ height: amount ? Math.max(3, (amount / max) * 77) + '%' : '0%' }}
                >
                  <span>{label}</span>
                </span>
              </span>
              <span className="caption">{caption}</span>
              <span className="year">{!i || m === '01' ? year : ' '}</span>
            </button>
          )
        })}
      </div>
    </section>
  )
}

function FiltersPanel({
  all,
  value,
  apply,
  close,
}: {
  all: Forecast[]
  value: Filters
  apply: (v: Filters) => void
  close: () => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  const regions = [...new Set(all.flatMap((p) => split(p.regioes)))].sort()
  return (
    <dialog
      className="filter-dialog"
      ref={(el) => {
        ref.current = el
        if (el && !el.open) el.showModal()
      }}
      onCancel={close}
      onClick={(e) => {
        if (e.target === ref.current) close()
      }}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault()
          const f = new FormData(e.currentTarget)
          apply({
            ...value,
            region: String(f.get('region')),
            beneficiary: String(f.get('beneficiary')),
            history: String(f.get('history')),
            since: String(f.get('since')),
          })
        }}
      >
        <div className="row spread">
          <h2>Filtrar previsões</h2>
          <button className="icon" aria-label="Fechar" type="button" onClick={close}>
            <X size={18} />
          </button>
        </div>
        <label>
          Início previsto a partir de
          <input type="date" name="since" defaultValue={value.since} />
        </label>
        <label>
          Região
          <select name="region" defaultValue={value.region}>
            <option value="">Todas as regiões</option>
            {regions.map((v) => (
              <option key={v}>{v}</option>
            ))}
          </select>
        </label>
        <label>
          Tipo de beneficiário
          <select name="beneficiary" defaultValue={value.beneficiary}>
            <option value="">Todos os tipos</option>
            <option value="Privada">Entidade privada</option>
            <option value="Pública">Entidade pública</option>
          </select>
        </label>
        <label>
          Histórico
          <select name="history" defaultValue={value.history}>
            <option value="">Todas as previsões</option>
            <option value="exact">Mesma designação e programas</option>
            <option value="comparable">Duas ou mais edições comparáveis</option>
            <option value="similar">Apenas sugestões</option>
            <option value="none">Sem histórico comparável</option>
          </select>
        </label>
        <div className="row spread">
          <button
            type="button"
            className="link"
            onClick={() => apply({ ...emptyFilters, program: value.program })}
          >
            Limpar filtros
          </button>
          <button className="primary" type="submit">
            Aplicar filtros
          </button>
        </div>
      </form>
    </dialog>
  )
}

function Comparison({ entry, open }: { entry: Edition; open: Navigate }) {
  const c = entry.aviso
  const exact = entry.correspondencia === 'mesma_designacao'
  return (
    <button className="comparison" onClick={() => open({ type: 'call', id: c.codigo })}>
      <span className="row spread">
        <strong>{c.codigo}</strong>
        <ChevronRight size={16} />
      </span>
      <span className={'match' + (exact ? ' exact' : '')}>
        {exact ? <Check size={13} /> : <CircleHelp size={13} />}
        {exact
          ? 'Mesma designação e programas'
          : entry.correspondencia === 'sugestao_programas'
            ? 'Sugestão · parte dos programas'
            : 'Sugestão a confirmar'}
      </span>
      {!exact && <span className="subtle">{c.designacao}</span>}
      <span className="metrics">
        <span>
          Operações<b>{count(c.total_operacoes)}</b>
        </span>
        <span>
          Mediana<b>{money(c.fundo_mediano)}</b>
        </span>
        <span>
          Entidades<b>{count(entry.total_entidades)}</b>
        </span>
      </span>
    </button>
  )
}
export function Inspector({
  item,
  edition,
  published,
  open,
}: {
  item: Forecast
  edition: string | null
  published: string | null
  open: Navigate
}) {
  return (
    <aside className="inspector" aria-label="Detalhe da previsão">
      <div className="row spread">
        <span className="program-tag">{names(item.programa)}</span>
        <span className="small numeric">ID {item.id}</span>
      </div>
      <h2>{item.designacao}</h2>
      <p className="subtitle">{[item.natureza, item.modalidade].filter(Boolean).join(' · ')}</p>
      <NoticeTools notice={forecastRef(item, edition)} />
      <dl className="facts">
        <div>
          <dt>
            <CalendarDays />
            Período previsto
          </dt>
          <dd>
            <span className="nowrap">{date(item.inicio_previsto)}</span> —{' '}
            <span className="nowrap">{date(item.fim_previsto)}</span>
          </dd>
        </div>
        <div>
          <dt>
            <Coins />
            Dotação prevista
          </dt>
          <dd>
            {money(item.dotacao_fundo)}
            {item.fundo ? ' · ' + item.fundo : ''}
          </dd>
        </div>
        <div>
          <dt>
            <MapPin />
            Regiões
          </dt>
          <dd>{split(item.regioes).join(', ') || '—'}</dd>
        </div>
        <div>
          <dt>
            <Users />
            Beneficiários
          </dt>
          <dd>{split(item.tipo_beneficiario).join(' · ') || '—'}</dd>
        </div>
      </dl>
      {item.objetivo_especifico && (
        <details>
          <summary>
            <ChevronRight size={15} />
            Objetivo específico
          </summary>
          <p>{item.objetivo_especifico}</p>
        </details>
      )}
      <div className="caution">
        <Info size={15} />
        <span>
          Datas indicativas. <Official page="calls">Confirmar abertura</Official>
        </span>
      </div>
      <div className="history-title row">
        <History size={17} />
        <h3>Histórico de aprovações</h3>
        <span className="pill">{item.historico.length}</span>
      </div>
      {comparableEditions(item.historico).length >= 2 && (
        <RecurringLink item={item} published={published} open={open} />
      )}
      {item.historico.length ? (
        item.historico.map((entry) => (
          <Comparison key={entry.aviso.codigo} entry={entry} open={open} />
        ))
      ) : (
        <p className="muted">
          Sem edições comparáveis na base. Consulta as aprovações por tema para procurar outras
          designações.
        </p>
      )}
      <Official page="plan">Plano Anual de Avisos</Official>
    </aside>
  )
}

function PlanRow({
  item,
  edition,
  selected,
  choose,
}: {
  item: Forecast
  edition: string | null
  selected: boolean
  choose: () => void
}) {
  const [year, month, day] = (item.inicio_previsto || '').split('-')
  const programs = split(item.programa)
  return (
    <button className="plan-row" aria-pressed={selected} onClick={choose}>
      <span className="day" title={date(item.inicio_previsto)}>
        <strong>{day || '—'}</strong>
        {month && (
          <span>
            {months[Number(month) - 1]} {year.slice(-2)}
          </span>
        )}
      </span>
      <span className="row-title">
        <strong title={item.designacao}>{item.designacao}</strong>
        <span className="row-meta">
          <Markers notice={forecastRef(item, edition)} />
          {programs.length > 1 ? programs.length + ' programas' : names(item.programa)}
          {item.fundo && <> · {item.fundo}</>}
          {item.historico.length > 0 && (
            <span title="Edições anteriores e sugestões">
              <History size={13} />
              {item.historico.length}
            </span>
          )}
        </span>
      </span>
      <span className="amount" title={money(item.dotacao_fundo)}>
        {compact(item.dotacao_fundo)}
      </span>
      <ChevronRight className="chevron" size={16} />
    </button>
  )
}

export function Planner({
  data,
  initial = '',
  open,
}: {
  data: Remote<Plan>
  initial?: string
  open: Navigate
}) {
  const [query, setQuery] = useState(initial)
  const [program, setProgram] = useState('')
  const [filters, setFilters] = useState(emptyFilters)
  const [month, setMonth] = useState('')
  const task = useTask()
  const [amount, byAmount] = useState(false)
  const [id, choose] = useState(initial)
  const [filtering, setFiltering] = useState(false)
  const [favorites, onlyFavorites] = useState(false)
  const { items } = useNotices()
  const edition = data.value?.edicao ?? null
  const all = data.value?.avisos || []
  const range = useMemo(() => timeline(all), [all])
  const base = useMemo(
    () =>
      select(
        favorites
          ? all.filter((p) => items.get(noticeKey(forecastRef(p, edition)))?.favorite)
          : all,
        query,
        { ...filters, program },
      ),
    [all, query, filters, program, favorites, items, edition],
  )
  const rows = useMemo(
    () =>
      ordered(
        month ? base.filter((p) => p.inicio_previsto?.startsWith(month)) : base,
        amount,
        today(),
      ),
    [base, month, amount],
  )
  const current = rows.find((p) => p.id === id) || rows[0]
  const filterCount = Object.values(filters).filter(Boolean).length
  const reset = () => {
    onlyFavorites(false)
    setFilters(emptyFilters)
    setMonth('')
    setQuery('')
    setProgram('')
    choose('')
  }
  const sum = budgetTotal(rows)
  return (
    <>
      <PageTitle title="Avisos previstos">
        {data.value && (
          <>
            <SearchBox
              hint="Tema, ID ou região"
              value={query}
              change={(s) => {
                setQuery(s)
                choose('')
              }}
            />
            <select
              className="control"
              aria-label="Programa"
              value={program}
              onChange={(e) => {
                setProgram(e.target.value)
                choose('')
              }}
            >
              <option value="">Todos os programas</option>
              {[...new Set(all.flatMap((p) => split(p.programa)))].sort().map((p) => (
                <option key={p} value={p}>
                  {programLabel(p)}
                </option>
              ))}
            </select>
            <button className="control" onClick={() => setFiltering(true)}>
              <SlidersHorizontal size={15} />
              Filtros{filterCount > 0 && <b>{filterCount}</b>}
            </button>
          </>
        )}
      </PageTitle>
      {!data.value ? (
        <Notice error={data.error} />
      ) : (
        <div className="workspace">
          <div className="explorer">
            <Calendar
              range={range}
              rows={base}
              choose={(s) => {
                setMonth(s)
                choose('')
              }}
              active={month}
            />
            <div className="list-tools row spread">
              <div className="row">
                <strong>
                  {count(rows.length)} {rows.length === 1 ? 'aviso' : 'avisos'}
                </strong>
                <span className="subtle" title={sum == null ? 'Dotação incompleta' : money(sum)}>
                  · {compact(sum)}
                </span>
                {(query || filterCount > 0 || month || program || favorites) && (
                  <button className="link" onClick={reset}>
                    Limpar
                  </button>
                )}
              </div>
              <div className="row">
                <CalendarButton rows={rows} edition={edition} task={task} compact />
                <FavoritesFilter active={favorites} change={onlyFavorites} />
                <label className="sort">
                  <ArrowDownWideNarrow size={15} />
                  <select
                    aria-label="Ordenar avisos"
                    value={amount ? 'amount' : 'date'}
                    onChange={(e) => {
                      byAmount(e.target.value === 'amount')
                      choose('')
                    }}
                  >
                    <option value="date">Data prevista</option>
                    <option value="amount">Maior dotação</option>
                  </select>
                  <ChevronDown size={13} />
                </label>
              </div>
            </div>
            {task.feedback}
            <div
              className="plan-list"
              key={JSON.stringify([program, filters, query, amount, month, favorites])}
            >
              {rows.map((item) => (
                <PlanRow
                  key={item.id}
                  item={item}
                  edition={edition}
                  selected={current === item}
                  choose={() => choose(item.id)}
                />
              ))}
              {!rows.length && (
                <Notice>
                  <Files />
                  {favorites
                    ? 'Nenhum favorito corresponde aos filtros nesta edição.'
                    : 'Nenhum aviso corresponde aos filtros.'}
                  <button className="link" onClick={reset}>
                    Ver todos os avisos
                  </button>
                </Notice>
              )}
            </div>
            <div className="source-line">
              <PlanDates plan={data.value} />
            </div>
          </div>
          {current ? (
            <Inspector
              key={current.id}
              item={current}
              edition={edition}
              published={data.value.edicao_operacoes}
              open={open}
            />
          ) : (
            <Notice>Seleciona uma previsão para ver o histórico.</Notice>
          )}
        </div>
      )}
      {filtering && (
        <FiltersPanel
          all={all}
          value={filters}
          apply={(v) => {
            setFilters(v)
            setFiltering(false)
            choose('')
          }}
          close={() => setFiltering(false)}
        />
      )}
    </>
  )
}
