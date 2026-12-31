import { useState } from 'react'
import { ArrowRight, ChevronRight, ChevronLeft, ArrowUpRight } from 'lucide-react'
import { compact, count, date, money, months, names, ordered, today } from './model'
import {
  Choice,
  Notice,
  PageTitle,
  SearchBox,
  Toggle,
  entityId,
  has,
  useDesk,
  useQuery,
} from './shared'
import type { Remote } from './shared'
import { sources } from './types'
import type { Plan, Ranking, Month } from './types'
import { Results, useEntityResults } from './entities'
import { coverage, rankingGroup } from './coverage'
import { ReminderStatus } from './private-notices'

function Series({ year, rows, quantity }: { year: string; rows: Month[]; quantity: boolean }) {
  const { visit } = useDesk()
  const [selected, select] = useState<number>()
  const current = selected == null ? rows.at(-1) : rows[selected]
  if (!current) return <Notice>Sem contratos publicados neste ano.</Notice>
  const format = quantity ? count : compact
  const field = quantity ? 'total' : 'value'
  const peak = Math.max(...rows.map((r) => r[field]), 1)
  const unit = Math.pow(10, Math.floor(Math.log10(peak / 3)))
  const max = Math.ceil(peak / (3 * unit)) * 3 * unit
  const ticks = [13, 51, 89, 127]
  const points = rows.map(({ month, ...item }) => ({
    x: (Number(month.slice(5)) - 0.5) * 50,
    y: 127 - (item[field] / max) * 114,
  }))
  const path = points.map(({ x, y }, i) => (i ? 'L' : 'M') + x + ',' + y).join(' ')
  const active = rows.indexOf(current)
  const at = points[active]
  return (
    <>
      <div className="plot-value">
        <strong title={money(current.value)}>
          {quantity
            ? count(current.total)
            : current.value >= 1e6
              ? count(Math.round(current.value / 1e6)) + ' M€'
              : money(current.value)}
        </strong>
        <div>
          <b>
            {months[Number(current.month.slice(5)) - 1]} {year}
          </b>
          <span>{quantity ? money(current.value) : count(current.total) + ' contratos'}</span>
        </div>
      </div>
      <div className="plot" onMouseLeave={() => select(undefined)}>
        <div className="axis" aria-hidden="true">
          {ticks.map((y, i) => {
            const part = (max * (3 - i)) / 3
            return (
              <small key={y} style={{ top: (y / 132) * 100 + '%' }}>
                {!part
                  ? '0'
                  : quantity
                    ? count(Math.round(part))
                    : part >= 1e6
                      ? count(part / 1e6) + ' M€'
                      : compact(part)}
              </small>
            )
          })}
        </div>
        <svg viewBox="0 0 600 132" preserveAspectRatio="none" aria-hidden="true">
          <defs>
            <linearGradient id="wash" x1="0" x2="0" y1="0" y2="1">
              <stop offset="0" stopColor="currentColor" stopOpacity=".23" />
              <stop offset="1" stopColor="currentColor" stopOpacity="0" />
            </linearGradient>
          </defs>
          {ticks.map((y) => (
            <path key={y} d={'M0 ' + y + ' h600'} stroke="var(--stroke)" strokeDasharray="3 4" />
          ))}
          <path d={path + ' V127 H' + points[0].x + 'Z'} fill="url(#wash)" />
          <path
            d={path}
            fill="none"
            stroke="currentColor"
            strokeLinejoin="round"
            strokeWidth="2"
            vectorEffect="non-scaling-stroke"
          />
          <path
            d={'M' + at.x + ' 4 V127'}
            stroke="currentColor"
            opacity=".7"
            strokeDasharray="3 3"
          />
        </svg>
        {months.map((label, j) => {
          const i = rows.findIndex((r) => Number(r.month.slice(5)) === j + 1)
          const m = rows[i]
          return (
            <button
              key={label}
              disabled={!m}
              className={i === active ? 'active' : ''}
              onMouseEnter={() => m && select(i)}
              onFocus={() => select(i)}
              onBlur={() => select(undefined)}
              aria-label={
                m
                  ? label + ' ' + year + ' · ' + format(m[field]) + ' · consultar contratos'
                  : label + ' · sem dados'
              }
              onClick={() => visit('contracts', m.month)}
            >
              {m && <i style={{ top: (points[i].y / 132) * 100 + '%' }} />}
              <span>{label}</span>
            </button>
          )
        })}
      </div>
    </>
  )
}
function Trend({ years }: { years: string[] }) {
  const [year, setYear] = useState(years[0])
  const [metric, choose] = useState<'amount' | 'volume'>('amount')
  const data = useQuery(year, () => window.nifrs.months(year))
  return (
    <section className="trend">
      <div className="row spread">
        <h2>Contratação pública</h2>
        <div className="row">
          <Toggle
            label="Medida"
            options={{ amount: 'Valor', volume: 'Contratos' }}
            value={metric}
            change={choose}
          />
          <Choice
            label="Ano de publicação"
            value={year}
            options={Object.fromEntries(years.map((y) => [y, y]))}
            change={setYear}
          />
        </div>
      </div>
      {data.value ? (
        <Series key={year} rows={data.value} quantity={metric === 'volume'} year={year} />
      ) : (
        <Notice error={data.error} />
      )}
      <p className="caption-note">
        Portal BASE · Por mês de publicação. O último pode ser parcial.
      </p>
    </section>
  )
}

function Spotlight({ start }: { start: Ranking }) {
  const { db, visit, open } = useDesk()
  const [source, pick] = useState<Ranking>(start)
  const { value, error } = useQuery(source, () => window.nifrs.leaders(source))
  const max = Math.max(1, ...(value?.entries.map((x) => Math.abs(x.valor_principal)) || []))
  return (
    <section className="spotlight">
      <div className="row spread">
        <h2>
          <button className="heading-link" onClick={() => visit('rank', source)}>
            Ranking por fonte <ArrowUpRight size={15} />
          </button>
        </h2>
        <Choice label="Fonte da classificação" options={sources} value={source} change={pick} />
      </div>
      {!coverage(db, rankingGroup[source]).available ? (
        <Notice>Esta edição não inclui a fonte selecionada.</Notice>
      ) : !value ? (
        <Notice error={error} />
      ) : (
        <>
          <p className="caption-note">
            {source === 'base'
              ? 'Fornecedores · '
              : source === 'prr'
                ? 'Beneficiários finais · '
                : ''}
            {value.metrica} · Todos os anos
          </p>
          {!value.entries.length ? (
            <Notice>Sem registos para esta fonte.</Notice>
          ) : (
            value.entries.slice(0, 5).map((e) => (
              <button
                key={e.nif}
                className="leader"
                title={e.nome_principal + ' · ' + money(e.valor_principal)}
                onClick={() => open(entityId(e.nif))}
              >
                <span>{String(e.rank).padStart(2, '0')}</span>
                <b>{e.nome_principal}</b>
                <meter
                  min={0}
                  max={max}
                  value={Math.abs(e.valor_principal)}
                  aria-label="Valor absoluto"
                />
                <strong>{compact(e.valor_principal)}</strong>
              </button>
            ))
          )}
        </>
      )}
    </section>
  )
}
function Agenda({ plan }: { plan: Remote<Plan> }) {
  const { db, visit } = useDesk()
  const available = has(db, 'pt2030_plano')
  const [mode, pick] = useState<'plan' | 'notices'>(available ? 'plan' : 'notices')
  const now = today()
  const next =
    plan.value &&
    ordered(
      plan.value.avisos.filter((p) => p.inicio_previsto && p.inicio_previsto >= now),
      false,
      now,
    )
  const hasNotices = coverage(db, 'calls').available
  const notices = useQuery(now, () =>
    hasNotices
      ? window.nifrs.contracts(
          { mode: 'notices', due: 'dated', trail: 'current', text: '', cpv: '', from: now, to: '' },
          'agenda',
        )
      : Promise.resolve([]),
  )
  const dates =
    mode === 'plan'
      ? next?.map((p) => ({
          id: p.id,
          start: p.inicio_previsto!,
          name: p.designacao,
          source: names(p.programa),
          amount: p.dotacao_fundo,
        }))
      : notices.value
          ?.slice(0, 100)
          .filter((c) => c.date)
          .map((c) => ({
            id: c.id,
            start: c.date!,
            name: c.description,
            source: [c.notice?.act, c.parties[0]?.name || 'Portal BASE']
              .filter(Boolean)
              .join(' · '),
            amount: c.price,
          }))
  const isPlan = mode === 'plan'
  const [offset, setOffset] = useState(0)
  const days = [...new Set(dates?.map((d) => d.start))]
  const start = days[offset] ?? days[0]
  const onDay = dates?.filter((d) => d.start === start)
  const offsetInDays = days.indexOf(start)
  const cursor = Math.min(Math.max(0, offsetInDays - 1), Math.max(days.length - 4, 0))
  return (
    <aside className="agenda">
      <div className="row spread">
        <h2>Próximas datas</h2>
        {start && <strong className="agenda-year">{start.slice(0, 4)}</strong>}
      </div>
      <ReminderStatus overview />
      <Toggle
        label="Datas"
        value={mode}
        options={{ plan: 'Avisos', notices: 'Propostas' }}
        change={(m) => {
          pick(m)
          setOffset(0)
        }}
      />
      {start && (
        <div className="day-strip">
          <button
            className="icon"
            aria-label="Dia anterior"
            disabled={offsetInDays < 1}
            onClick={() => setOffset(offsetInDays - 1)}
          >
            <ChevronLeft size={16} />
          </button>
          {days.slice(cursor, cursor + 4).map((d, i) => (
            <button
              key={d}
              title={date(d)}
              aria-pressed={start === d}
              onClick={() => setOffset(cursor + i)}
            >
              <strong>{d.slice(8, 10)}</strong>
              {months[Number(d.slice(5, 7)) - 1]}
            </button>
          ))}
          <button
            className="icon"
            aria-label="Dia seguinte"
            disabled={offsetInDays >= days.length - 1}
            onClick={() => setOffset(offsetInDays + 1)}
          >
            <ChevronRight size={16} />
          </button>
        </div>
      )}
      <p className="caption-note">
        {isPlan ? 'Início previsto · Portugal 2030' : 'Prazo para propostas · Portal BASE'}
        {onDay?.length ? ' (' + count(onDay.length) + ')' : ''}
      </p>
      <div className="day-list" key={mode + start}>
        {(!available && isPlan) || (!hasNotices && !isPlan) ? (
          <Notice>Fonte ausente desta base.</Notice>
        ) : !dates ? (
          <Notice error={isPlan ? plan.error : notices.error} />
        ) : !dates.length ? (
          <Notice>Sem datas futuras nesta edição.</Notice>
        ) : (
          onDay?.map((d) => (
            <button
              key={d.id}
              className="appointment"
              onClick={() => (isPlan ? visit('plan', d.id) : visit('contracts', 'notices:' + d.id))}
              title={date(d.start) + ' · ' + d.name + ' · ' + d.source}
            >
              <div>
                <strong>{d.name}</strong>
                <small>
                  <span>{d.source}</span>
                  <b>{compact(d.amount)}</b>
                </small>
              </div>
            </button>
          ))
        )}
      </div>
      <button
        className="link"
        onClick={() => visit(isPlan ? 'plan' : 'contracts', isPlan ? '' : 'notices')}
      >
        {isPlan ? 'Todos os avisos' : 'Consultar anúncios'} <ArrowRight size={14} />
      </button>
      <p className="caption-note">
        {isPlan
          ? 'Plano de ' +
            date(plan.value?.edicao ?? null) +
            '. Confirma a abertura no portal oficial.'
          : 'Primeiros 100 anúncios por prazo. Confirma as datas no anúncio oficial.'}
      </p>
    </aside>
  )
}
export function Home({ plan }: { plan: Remote<Plan> }) {
  const { db, visit } = useDesk()
  const [text, change] = useState('')
  const result = useEntityResults(text)
  const { years } = coverage(db, 'contracts')
  return (
    <>
      <PageTitle title="Visão geral">
        <SearchBox
          hint="Pesquisar por nome ou NIF"
          navigation={result.navigation}
          value={text}
          change={change}
        />
        <button className="control" onClick={() => visit('entities', text)}>
          Pesquisa avançada <ChevronRight size={14} />
        </button>
      </PageTitle>
      {text.trim() && <Results result={result} />}
      <div className="overview" hidden={!!text.trim()}>
        <div className="overview-left">
          {!!years.length && <Trend years={years} />}
          <Spotlight
            start={
              (Object.keys(sources) as Ranking[]).find(
                (key) => coverage(db, rankingGroup[key]).available,
              ) ?? 'base'
            }
          />
        </div>
        <Agenda plan={plan} />
      </div>
    </>
  )
}
