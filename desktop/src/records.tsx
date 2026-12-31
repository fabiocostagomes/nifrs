import { useLayoutEffect, useRef, useState } from 'react'
import { ArrowLeft, ChevronRight, CircleAlert, Columns2, X } from 'lucide-react'
import { callYear, count, date, matches, money } from './model'
import { Profile, Metric } from './profile'
import { callOperations } from './operations'
import { OperationDetail } from './operation-detail'
import { paired, Pair, Recurring, useBeneficiaryPage } from './recurring'
import { Inspector } from './plan'
import { FavoritesFilter, Markers, NoticeTools, useNotices } from './private-notices'
import { callRef, noticeKey } from './saved'
import {
  useDesk,
  DeskProvider,
  Choice,
  has,
  Notice,
  PageTitle,
  SearchBox,
  useQuery,
} from './shared'
import type { Destination, Navigate } from './shared'
import type { Call, Status, Summary } from './types'

export function Approvals({
  open,
  history,
}: {
  open: Navigate
  history: typeof window.nifrs.history
}) {
  const { value: list, error } = useQuery('history', history)
  const [query, search] = useState('')
  const [year, setYear] = useState('')
  const [source, pick] = useState('')
  const [favorites, onlyFavorites] = useState(false)
  const [comparing, choose] = useState(false)
  const [first, select] = useState<Summary>()
  function view(call: Summary) {
    if (!comparing) open({ type: 'call', id: call.codigo })
    else if (!first) {
      select(call)
      search('')
      setYear('')
    } else if (first.codigo === call.codigo) select(undefined)
    else open(paired(first.codigo, call.codigo))
  }
  const { items } = useNotices()
  const years = Array.from(new Set(list?.map((c) => callYear(c.codigo))))
    .sort()
    .reverse()
  const rows = list?.filter(
    (c) =>
      (!source || c.fonte === source) &&
      (!first || first.fonte === c.fonte) &&
      (!favorites || items.get(noticeKey(callRef(c)))?.favorite) &&
      (!year || callYear(c.codigo) === year) &&
      matches(c.codigo + ' ' + c.designacao, query),
  )
  return (
    <>
      <PageTitle title="Aprovações">
        <FavoritesFilter active={favorites} change={onlyFavorites} />
        <SearchBox hint="Código ou designação" value={query} change={search} />
        <Choice
          label="Fundo"
          value={first?.fonte ?? source}
          options={{ '': 'Todos os fundos', pt2030: 'Portugal 2030', prr: 'PRR' }}
          change={(s) => {
            pick(s)
            select(undefined)
          }}
        />
        <select
          className="control"
          aria-label="Ano do aviso"
          value={year}
          onChange={(e) => setYear(e.target.value)}
        >
          <option value="">Todos os anos</option>
          {years.map((year) => (
            <option key={year}>{year}</option>
          ))}
        </select>
      </PageTitle>
      {comparing && (
        <div className="toolbar comparisons-bar">
          {first && (
            <button
              className="control"
              onClick={() => select(undefined)}
              aria-label={'Retirar ' + first.codigo}
            >
              {first.codigo}
              <X size={14} />
            </button>
          )}
          <span className="muted">
            {first ? 'Seleciona outro aviso do mesmo fundo.' : 'Seleciona o primeiro aviso.'}
          </span>
          <button
            className="link"
            onClick={() => {
              choose(false)
              select(undefined)
            }}
          >
            Terminar comparação
          </button>
        </div>
      )}
      {!rows ? (
        <Notice error={error} />
      ) : (
        <div className="page-scroll" key={query + year + source + favorites}>
          <div className="row spread approval-head">
            <p className="muted">
              {count(rows.length)} avisos com aprovações · No PRR, o nome é o do investimento.
            </p>
            {!comparing && (
              <button className="control" onClick={() => choose(true)}>
                <Columns2 size={15} />
                Comparar avisos
              </button>
            )}
          </div>
          {rows.length ? (
            <table>
              <thead>
                <tr>
                  <th>Aviso</th>
                  <th className="num">Operações</th>
                  <th className="num">Fundo aprovado</th>
                  <th className="num">Mediana por operação</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {rows.map((c) => (
                  <tr key={c.codigo} className="action-row" onClick={() => view(c)}>
                    <td>
                      <button
                        className="record-link"
                        aria-pressed={comparing ? first?.codigo === c.codigo : undefined}
                      >
                        {c.codigo}
                      </button>
                      <Markers notice={callRef(c)} />
                      <small>
                        {c.fonte === 'prr' ? 'PRR' : 'Portugal 2030'} · {c.designacao}
                      </small>
                    </td>
                    <td className="num">{count(c.total_operacoes)}</td>
                    <td className="num">{money(c.fundo_aprovado)}</td>
                    <td className="num">{money(c.fundo_mediano)}</td>
                    <td>
                      <ChevronRight size={16} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : (
            <Notice>Sem avisos para esta pesquisa.</Notice>
          )}
        </div>
      )}
    </>
  )
}

function Beneficiaries({ call: c, open, db }: { call: Call; open: Navigate; db: Status }) {
  const { visit } = useDesk()
  const [q, setQ] = useState('')
  const none =
    c.fundo_aprovado > 0 &&
    c.total_entidades > 0 &&
    c.total_entidades === c.entidades.length &&
    c.entidades.every((e) => e.fundo_aprovado === 0)
  const rows = c.entidades.filter((e) => matches(e.nif + ' ' + e.nome, q))
  const { pageRows, controls } = useBeneficiaryPage(rows, q)
  return (
    <>
      <div className="row spread">
        <h3>Entidades beneficiárias · {count(c.total_entidades)}</h3>
        {c.entidades.length > 0 && (
          <SearchBox small hint="Filtrar por NIF ou nome" value={q} change={setQ} />
        )}
      </div>
      {has(db, 'pt2020_beneficiarios') && c.total_entidades > 0 && (
        <p className="subtle">
          {count(c.entidades_pt2020)} de {count(c.total_entidades)} também no Portugal 2020 ou MAR
          2020.
        </p>
      )}
      {none && (
        <div className="caution">
          <CircleAlert size={16} />A fonte regista 0 € por entidade. A mediana usa o fundo das
          operações e a ordem dos nomes não indica quem recebeu mais.
        </div>
      )}
      {c.operacoes_sem_entidade > 0 && (
        <p className="subtle">
          Operações sem entidade identificada · {count(c.operacoes_sem_entidade)}
        </p>
      )}
      {c.total_entidades > c.entidades.length && (
        <p>Apresentam-se as primeiras {count(c.entidades.length)} entidades.</p>
      )}
      {controls}
      {rows.length ? (
        <table aria-label="Entidades beneficiárias do aviso">
          <thead>
            <tr>
              <th>Entidade</th>
              <th>NIF</th>
              <th className="num">Operações</th>
              <th className="num">{c.fonte === 'prr' ? 'Contratado' : 'Fundo individual'}</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {pageRows.map((e) => (
              <tr
                key={e.nif}
                className="action-row"
                onClick={() => open({ type: 'profile', id: e.nif })}
              >
                <td>
                  <button className="record-link">{e.nome || e.nif}</button>
                </td>
                <td>{e.nif}</td>
                <td className="num">
                  <button
                    className="link"
                    aria-label={'Ver operações de ' + e.nif + ' neste aviso'}
                    onClick={(event) => {
                      event.stopPropagation()
                      visit('operations', callOperations(c, e.nif))
                    }}
                  >
                    {count(e.operacoes)}
                  </button>
                </td>
                <td className="num">{money(e.fundo_aprovado)}</td>
                <td>
                  <ChevronRight size={15} />
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : (
        <p className="muted">
          {q ? 'Nenhuma entidade para este filtro.' : 'Sem beneficiários identificados nesta base.'}
        </p>
      )}
    </>
  )
}

function CallActivities({ call: c }: { call: Call }) {
  const { visit } = useDesk()
  const missing = c.operacoes_sem_atividade
  const prr = c.fonte === 'prr'
  if (!c.atividades.length && missing === undefined) return null
  function link(activity: string, name: string, n: number) {
    return (
      <button
        className="link"
        aria-label={'Ver operações ' + name}
        onClick={() => visit('operations', callOperations(c, '', activity))}
      >
        {count(n)} <ChevronRight size={13} />
      </button>
    )
  }
  return (
    <>
      <h3>{prr ? 'Atividade dos beneficiários finais' : 'Atividade das operações'}</h3>
      {missing !== undefined && (
        <p className="subtle">
          Com atividade identificada em {count(c.total_operacoes - missing)} de{' '}
          {count(c.total_operacoes)} operações.
          {prr &&
            c.atividades.length > 1 &&
            ' Um projeto pode ter beneficiários finais de várias atividades.'}
        </p>
      )}
      <table className="activity-counts" aria-label="Operações por atividade">
        <thead>
          <tr>
            <th>CAE</th>
            <th>Atividade</th>
            <th className="num">Operações</th>
            <th className="num">% do total</th>
          </tr>
        </thead>
        <tbody>
          {c.atividades.map((a) => (
            <tr key={a.cae_divisao}>
              <td>{a.cae_divisao}</td>
              <td>{a.designacao}</td>
              <td className="num">{link(a.cae_divisao, 'da CAE ' + a.cae_divisao, a.operacoes)}</td>
              <td className="num">{count(a.operacoes_pct)} %</td>
            </tr>
          ))}
          {!!missing && (
            <tr>
              <td>—</td>
              <td>Sem atividade identificada</td>
              <td className="num">{link('missing', 'sem atividade identificada', missing)}</td>
              <td className="num">
                {count(Math.round((1000 * missing) / c.total_operacoes) / 10)} %
              </td>
            </tr>
          )}
        </tbody>
      </table>
    </>
  )
}

function Portrait({ id, open, db }: { id: string; open: Navigate; db: Status }) {
  const { visit } = useDesk()
  const { value: c, error } = useQuery(id, () => window.nifrs.call(id))
  if (!c) return <Notice error={error} />
  const amounts = c.fundo_por_operacao
  return (
    <>
      <p className="eyebrow">
        {c.fonte === 'prr' ? 'PRR' : 'Portugal 2030'} · {c.codigo} · Aprovações de {date(c.edicao)}
      </p>
      <h2>{c.designacao}</h2>
      <p className="muted">{c.programas.join(' · ')}</p>
      <NoticeTools notice={callRef(c)} />
      <div className="stats">
        <Metric label="Operações">
          <button
            className="link project-count"
            onClick={() => visit('operations', callOperations(c))}
            aria-label="Ver operações deste aviso"
          >
            {count(c.total_operacoes)} <ChevronRight size={14} />
          </button>
        </Metric>
        <Metric label="Fundo aprovado">{money(c.fundo_aprovado)}</Metric>
        <Metric label="Mediana por operação">{money(amounts?.mediana ?? null)}</Metric>
        <Metric label="Pago">{money(c.fundo_pago)}</Metric>
      </div>
      <details className="breakdown">
        <summary>
          <ChevronRight size={16} />
          Distribuição, execução e atividades
        </summary>
        {amounts && (
          <p>
            Metade central dos apoios entre {money(amounts.q1)} e {money(amounts.q3)}.
            {amounts.operacoes < c.total_operacoes &&
              ' Com valor em ' +
                count(amounts.operacoes) +
                ' de ' +
                count(c.total_operacoes) +
                ' operações.'}
          </p>
        )}
        {c.fonte === 'pt2030' && (
          <p>
            Custo elegível de {money(c.custo_elegivel_aprovado)} · Fundo executado de{' '}
            {money(c.fundo_executado)}
          </p>
        )}
        {c.nota && (
          <p>
            Nota mediana das aprovadas · {count(c.nota.mediana)}
            {c.nota.operacoes < c.total_operacoes &&
              ' · ' + count(c.nota.operacoes) + ' de ' + count(c.total_operacoes) + ' com nota'}
          </p>
        )}
        {!!c.estados.length && (
          <p>{c.estados.map((s) => s.estado + ' (' + count(s.operacoes) + ')').join(' · ')}</p>
        )}
        <CallActivities call={c} />
      </details>
      {c.avisos_relacionados.length > 0 && (
        <details className="related-calls">
          <summary>Avisos relacionados · {count(c.avisos_relacionados.length)}</summary>
          <p className="muted">
            {c.fonte === 'prr'
              ? 'Mesmo investimento do PRR. O cruzamento usa apenas beneficiários finais.'
              : 'Mesmo programa e designação semelhante. Os programas abrangidos e as condições podem variar.'}
          </p>
          <table aria-label="Avisos relacionados">
            <thead>
              <tr>
                <th>Aviso</th>
                <th className="num">NIFs em comum</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {c.avisos_relacionados.map(({ aviso, entidades_comuns }) => (
                <tr key={aviso.codigo}>
                  <td>
                    <button
                      className="record-link"
                      onClick={() => open({ type: 'call', id: aviso.codigo })}
                    >
                      {aviso.codigo}
                    </button>
                    <small>{aviso.designacao}</small>
                  </td>
                  <td className="num">{count(entidades_comuns)}</td>
                  <td className="num">
                    <button
                      className="link"
                      aria-label={'Comparar com ' + aviso.codigo}
                      onClick={() => open(paired(c.codigo, aviso.codigo))}
                    >
                      Comparar
                      <ChevronRight size={14} />
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </details>
      )}
      <Beneficiaries call={c} db={db} open={open} />
    </>
  )
}

const recordTitles = {
  profile: 'Ficha da entidade',
  call: 'Retrato do aviso',
  operation: 'Ficha da operação',
  forecast: 'Aviso previsto',
  pair: 'Beneficiários por aviso',
  recurring: 'Beneficiários recorrentes',
}

function ForecastSheet({ id }: { id: string }) {
  const { plan, open } = useDesk()
  const item = plan.value?.avisos.find((p) => p.id === id)
  if (!plan.value || !item) return <Notice>Previsão indisponível nesta edição.</Notice>
  return (
    <Inspector
      item={item}
      edition={plan.value.edicao}
      published={plan.value.edicao_operacoes}
      open={open}
    />
  )
}

export function Records({
  db,
  onClose,
  start,
}: {
  db: Status
  onClose: () => void
  start: Destination
}) {
  const desk = useDesk()
  const ref = useRef<HTMLDialogElement>(null)
  const [stack, setStack] = useState([start])
  const open: Navigate = (to) =>
    setStack((s) => {
      const previous = s.findIndex((entry) => entry.type === to.type && entry.id === to.id)
      if (previous < 0) return [...s, to]
      const next = s.slice(0, previous + 1)
      // A mesma operação aberta a partir de outra ficha passa a destacar essa entidade.
      if (to.type === 'operation' && to.nif) next[previous] = to
      return next
    })
  const back = () => (stack.length === 1 ? onClose() : setStack((s) => s.slice(0, -1)))
  useLayoutEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  return (
    <DeskProvider value={{ ...desk, open }}>
      <dialog
        ref={ref}
        className="record-dialog"
        aria-label="Detalhes"
        onCancel={(e) => {
          if (e.target !== e.currentTarget) return
          e.preventDefault()
          back()
        }}
        onClick={(e) => {
          if (e.target === ref.current) onClose()
        }}
      >
        <div className="row spread dialog-title">
          <button className="link" onClick={back}>
            <ArrowLeft size={16} />
            Voltar
          </button>
          {recordTitles[stack.at(-1)!.type]}
          <button className="icon" aria-label="Fechar" onClick={onClose}>
            <X size={18} />
          </button>
        </div>
        {stack.map((entry, i) => (
          <article key={entry.id + entry.type} hidden={i !== stack.length - 1}>
            {entry.type === 'operation' ? (
              <OperationDetail code={entry.id} origin={entry.nif} />
            ) : entry.type === 'pair' ? (
              <Pair entry={entry} open={open} />
            ) : entry.type === 'recurring' ? (
              <Recurring forecast={entry} report={entry.report} open={open} />
            ) : entry.type === 'forecast' ? (
              <ForecastSheet id={entry.id} />
            ) : entry.type === 'call' ? (
              <Portrait id={entry.id} open={open} db={db} />
            ) : (
              <Profile id={entry.id} />
            )}
          </article>
        ))}
      </dialog>
    </DeskProvider>
  )
}
