import { useState, useRef, useEffect } from 'react'
import { ArrowRight, ChevronRight, ChevronLeft, ArrowUpRight } from 'lucide-react'
import { compact, count, date, money, months, names, ordered, today } from './model'
import {
  Choice,
  EntityLink,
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
import type { ContractFilter, Plan, Ranking, Month } from './types'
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
      ? window.nifrs.contracts({ mode: 'notices', text: '', cpv: '', from: now, to: '' })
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
            source: c.parties[0]?.name || 'Portal BASE',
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

function period(seed: string): ContractFilter {
  const month = /^\d{4}-\d{2}$/.test(seed)
  const mode = seed.startsWith('notices') ? 'notices' : seed === 'ending' ? 'ending' : 'published'
  return {
    mode,
    cpv: '',
    text: seed.startsWith('contract:') ? '#' + seed.slice('contract:'.length) : '',
    from: month ? seed + '-01' : mode === 'published' ? '' : today(),
    to: month
      ? new Date(Date.UTC(+seed.slice(0, 4), +seed.slice(5), 0)).toISOString().slice(0, 10)
      : '',
  }
}
export function Contracts({ initial = '' }: { initial?: string }) {
  const { db } = useDesk()
  const [filter, change] = useState(() => period(initial))
  const [selected, pick] = useState(initial.split(':')[1] || '')
  const key = JSON.stringify(filter)
  const { value, error } = useQuery(key, () => window.nifrs.contracts(filter), 300)
  const notices = filter.mode === 'notices',
    ending = filter.mode === 'ending'
  const enabled = coverage(db, notices ? 'calls' : 'contracts').available
  const rows = value?.slice(0, 100)
  const item = rows?.find((r) => r.id === selected) || rows?.[0]
  const list = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (selected && item?.id === selected)
      list.current?.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: 'nearest' })
  }, [selected, item])
  const label = notices ? 'Prazo para propostas' : ending ? 'Fim estimado' : 'Publicação'
  const page = filter.page ?? 0
  const edit = (patch: Partial<ContractFilter>) => {
    change({ ...filter, page: 0, ...patch })
    pick('')
  }
  return (
    <>
      <PageTitle title="Contratos">
        <SearchBox
          hint="Objeto, número ou NIF"
          value={filter.text}
          change={(text) => edit({ text })}
        />
      </PageTitle>
      <div className="toolbar">
        <Toggle
          label="Portal BASE"
          options={{ published: 'Publicados', notices: 'Anúncios', ending: 'A terminar' }}
          value={filter.mode}
          change={(mode) => edit({ ...period(mode), text: filter.text, cpv: filter.cpv })}
        />
        <input
          className="control short"
          placeholder="CPV"
          aria-label="Prefixo CPV"
          value={filter.cpv}
          onChange={(e) => edit({ cpv: e.target.value.replace(/\D/g, '').slice(0, 8) })}
        />
        <label>
          De{' '}
          <input
            className="control"
            type="date"
            value={filter.from}
            onChange={(e) => edit({ from: e.target.value })}
          />
        </label>
        <label>
          até{' '}
          <input
            className="control"
            type="date"
            value={filter.to}
            onChange={(e) => edit({ to: e.target.value })}
          />
        </label>
        <button className="link" onClick={() => edit(period(filter.mode))}>
          Repor
        </button>
      </div>
      {!enabled ? (
        <Notice>Esta edição não inclui a fonte do Portal BASE selecionada.</Notice>
      ) : !rows ? (
        <Notice error={error} />
      ) : !item ? (
        <Notice>Sem registos para estes filtros.</Notice>
      ) : (
        <div className="workspace">
          <div className="explorer">
            <div className="list-tools row spread">
              <span className="subtle">{label}</span>
              <strong>{notices ? 'Preço base' : 'Preço contratual'}</strong>
            </div>
            <div key={key} ref={list} className="plan-list">
              {rows.map((c) => (
                <button
                  key={c.id}
                  className="plan-row"
                  aria-pressed={c === item}
                  onClick={() => pick(c.id)}
                >
                  <span className="row-title">
                    <strong>{c.description}</strong>
                    <span className="row-meta">
                      {c.date ? date(c.date) : 'Sem prazo indicado'} · {c.procedure || c.id}
                    </span>
                  </span>
                  <span className="amount" title={money(c.price)}>
                    {compact(c.price)}
                  </span>
                </button>
              ))}
            </div>
            <div className="source-line row spread">
              <span>
                {page > 0 || value!.length > 100
                  ? 'Registos ' + count(page * 100 + 1) + '–' + count(page * 100 + rows.length)
                  : count(rows.length) + (rows.length === 1 ? ' registo' : ' registos')}
              </span>
              {(page > 0 || value!.length > 100) && (
                <div className="row">
                  <button
                    className="link"
                    disabled={!page}
                    onClick={() => edit({ page: page - 1 })}
                  >
                    <ChevronLeft size={14} />
                    Anterior
                  </button>
                  <button
                    className="link"
                    disabled={value!.length <= 100}
                    onClick={() => edit({ page: page + 1 })}
                  >
                    Seguinte
                    <ChevronRight size={14} />
                  </button>
                </div>
              )}
            </div>
          </div>
          <aside className="inspector contract-info" key={item.id}>
            <div className="eyebrow">
              BASE · {notices ? 'Anúncio' : 'Contrato'} {item.id}
            </div>
            <h2>{item.description}</h2>
            <p className="muted">{item.procedure}</p>
            <dl className="facts">
              <div>
                <dt>{label}</dt>
                <dd>{item.date ? date(item.date) : 'Sem prazo indicado'}</dd>
              </div>
              <div>
                <dt>{notices ? 'Preço base' : 'Preço contratual'}</dt>
                <dd>{money(item.price)}</dd>
              </div>
              {!notices && (
                <>
                  <div>
                    <dt>Assinatura</dt>
                    <dd>{date(item.signed)}</dd>
                  </div>
                  <div>
                    <dt>Prazo inicial</dt>
                    <dd>{item.days ? item.days + ' dias' : '—'}</dd>
                  </div>
                </>
              )}
              <div>
                <dt>CPV</dt>
                <dd>{item.cpv || '—'}</dd>
              </div>
            </dl>
            {item.parties.map((p, i) => (
              <div className="party" key={i}>
                <small>
                  {p.role === 'adjudicante' ? 'Comprador' : 'Fornecedor'} · {p.nif}
                </small>
                <EntityLink nif={p.nif}>{p.name}</EntityLink>
              </div>
            ))}
            {ending && (
              <p className="caution">
                Estimativa pela assinatura mais o prazo inicial, sem prorrogações. Apenas contratos
                de pelo menos 180 dias sem data de fecho registada.
              </p>
            )}
            {notices && (
              <p className="caution">
                Verifica o prazo no anúncio publicado. Limpa as duas datas para incluir anúncios sem
                prazo indicado.
              </p>
            )}
          </aside>
        </div>
      )}
    </>
  )
}
