import { useEffect, useId, useRef, useState } from 'react'
import {
  Bell,
  CalendarDays,
  Check,
  ChevronRight,
  ClipboardList,
  FileSpreadsheet,
  Plus,
  Scale,
  X,
} from 'lucide-react'
import { count, date, money, includesSource, sharedNames } from './model'
import { comparisonValue, coverage, indicators } from './coverage'
import { filters } from './types'
import { SavedList } from './saved-list'
import type { Origin } from './books'
import { PortfolioView, PasteList, crossingIssue } from './crossings'
import type { Change, Criteria, Entity, Figures, Fund, Notifications } from './types'
import {
  Choice,
  Toggle,
  EntityLink,
  Nif,
  Notice,
  PageTitle,
  SearchBox,
  entityId,
  useDesk,
  useQuery,
  useTask,
} from './shared'

export function Pick({ entity, full = false }: { entity: Entity; full?: boolean }) {
  const { selection, toggle } = useDesk()
  const selected = selection.some((e) => e.nif === entity.nif)
  const max = selection.length >= 10 && !selected
  const label = max
    ? 'Máximo de dez entidades'
    : selected
      ? 'Retirar da comparação'
      : 'Adicionar à comparação'
  return (
    <button
      aria-pressed={selected}
      title={label}
      aria-label={label + ' · ' + entity.nif}
      disabled={max}
      className={full ? 'control' : 'icon'}
      onClick={(e) => {
        e.stopPropagation()
        toggle(entity)
      }}
    >
      {selected ? <Check size={15} /> : full ? <Scale size={15} /> : <Plus size={16} />}
      {full && (selected ? 'Selecionada' : 'Comparar')}
    </button>
  )
}
export function Follow({ nif }: { nif: string }) {
  const { watched, updateWatch, visit } = useDesk()
  const { pending, start, feedback } = useTask()
  const following = watched.value?.some((w) => w.nif === nif)
  return (
    <>
      <button
        className="control"
        disabled={pending}
        onClick={() =>
          following
            ? visit('watch')
            : start(async () => {
                await window.nifrs.follow(nif)
                updateWatch()
              })
        }
      >
        <Bell size={15} />
        {following ? 'A acompanhar' : 'Acompanhar'}
      </button>
      {feedback}
    </>
  )
}
export function Options({
  value,
  change,
  cpv = false,
}: {
  value: Criteria
  change: (v: Criteria) => void
  cpv?: boolean
}) {
  return (
    <>
      <input
        className="control"
        placeholder="Sede"
        aria-label="Sede"
        value={value.sede || ''}
        maxLength={100}
        onChange={(e) => change({ ...value, sede: e.target.value })}
      />
      <input
        className="control short"
        placeholder="CAE"
        aria-label="CAE"
        value={value.cae || ''}
        maxLength={5}
        onChange={(e) => change({ ...value, cae: e.target.value.replace(/\D/g, '') })}
      />
      {cpv && (
        <input
          className="control"
          placeholder="CPV ou descrição"
          aria-label="CPV ou descrição"
          maxLength={100}
          value={value.cpv || ''}
          onChange={(e) => change({ ...value, cpv: e.target.value })}
        />
      )}
      <Choice
        label="Estatuto PME"
        options={{ '': 'PME e outras', true: 'Apenas PME', false: 'Não PME' }}
        value={value.pme || ''}
        change={(pme) => change({ ...value, pme })}
      />
      <label>
        <input
          type="checkbox"
          checked={!!value.startup}
          onChange={(e) => change({ ...value, startup: e.target.checked })}
        />
        Startup
      </label>
    </>
  )
}
// A pesquisa, o cursor e o Enter pendente pertencem à mesma consulta.
// Cada vista conserva a sua própria seleção quando a barra lateral muda.
export function useEntityResults(
  text: string,
  fund: Fund = '',
  options: Criteria = {},
  afterAdd?: () => void,
) {
  const { db, open, selection, toggle } = useDesk()
  const key = JSON.stringify([text, fund, options])
  const grid = useId()
  const [cursor, move] = useState({ key, index: 0 })
  const pending = useRef<string | null>(null)
  const enabled =
    includesSource(db, fund) &&
    (!options.startup || includesSource(db, 'startup')) &&
    (!options.cpv || coverage(db, 'contracts').available)
  const blank = !fund && !text.trim() && !Object.values(options).some(Boolean)
  const { value: list, error } = useQuery(
    key,
    () => (enabled && !blank ? window.nifrs.search(text, fund, options) : Promise.resolve([])),
    220,
  )
  const length = Math.min(100, list?.length ?? 0)
  const index = cursor.key === key && cursor.index < length ? cursor.index : 0
  const activate = (item: Entity) => {
    if (!afterAdd) return open(entityId(item.nif))
    if (!selection.some((e) => e.nif === item.nif)) {
      if (selection.length >= 10) return
      toggle(item)
    }
    afterAdd()
  }
  useEffect(() => {
    if (pending.current !== key || error || !enabled || blank) pending.current = null
    if (pending.current && list) {
      pending.current = null
      if (list.length) activate(list[0])
    }
  }, [key, list, error])
  const keyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey || !enabled || blank) return
    if (e.key === 'Enter') {
      e.preventDefault()
      if (e.repeat) return
      if (list?.[index]) activate(list[index])
      else if (!list && !error) pending.current = key
    } else if (length && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
      e.preventDefault()
      const next = Math.max(0, Math.min(length - 1, index + (e.key === 'ArrowDown' ? 1 : -1)))
      move({ key, index: next })
      document.getElementById(grid + '-' + next)?.scrollIntoView({ block: 'nearest' })
    }
  }
  const navigation = {
    grid: length ? grid : undefined,
    active: length ? grid + '-' + index : undefined,
    keyDown,
    blur: () => {
      pending.current = null
    },
  }
  return { key, blank, enabled, navigation, index, list, error, adding: !!afterAdd }
}

export function Results({ result }: { result: ReturnType<typeof useEntityResults> }) {
  const { selection, visit, open } = useDesk()
  const { key, list, error, enabled, adding, index, navigation } = result
  if (!enabled)
    return <Notice>Esta edição não inclui todas as fontes necessárias para a pesquisa.</Notice>
  if (!list) return <Notice error={error} />
  if (!list.length) return <Notice>Não foram encontradas entidades com estes critérios.</Notice>
  const rows = list.slice(0, 100)
  const repeated = sharedNames(rows)
  return (
    <div className="page-scroll" key={key}>
      <div className="row spread results-tools">
        <span className="muted">
          {list.length > 100
            ? 'Primeiras 100 entidades. Refina a pesquisa para ver outras.'
            : count(list.length) + (list.length === 1 ? ' entidade' : ' entidades')}
        </span>
        <span className="key-help small">
          {adding && selection.length >= 10 ? (
            'Máximo de dez entidades'
          ) : (
            <>
              {list.length > 1 && (
                <>
                  <kbd>↑↓</kbd> navegar ·{' '}
                </>
              )}
              <kbd>Enter</kbd> {adding ? 'adicionar' : 'abrir'}
            </>
          )}
        </span>
        {!adding && selection.length > 0 && (
          <button className="link" onClick={() => visit('compare')}>
            Comparar seleção ({selection.length}) <ChevronRight size={14} />
          </button>
        )}
      </div>
      <table
        className="entity-results"
        id={navigation.grid}
        role="grid"
        aria-label="Resultados da pesquisa"
      >
        <thead>
          <tr>
            <th aria-label="Selecionar">
              <Scale size={15} />
            </th>
            <th>Nome</th>
            <th>NIF</th>
            <th>Sede</th>
            <th>CAE</th>
            <th />
          </tr>
        </thead>
        <tbody>
          {rows.map((e, i) => (
            <tr
              key={e.nif}
              id={navigation.grid + '-' + i}
              aria-selected={i === index}
              className="action-row"
              onClick={() => open(entityId(e.nif))}
            >
              <td className="action-cell">
                <Pick entity={e} />
              </td>
              <td>
                <button className="record-link">{e.nome_principal}</button>
                {(repeated.has(e.nif) || e.is_startup || e.is_consignacao_irs) && (
                  <small
                    title={
                      repeated.has(e.nif)
                        ? 'Há NIFs distintos com este nome nos resultados. Confirma o NIF antes de escolher.'
                        : undefined
                    }
                  >
                    {[
                      repeated.has(e.nif) && 'Mesmo nome em ' + repeated.get(e.nif) + ' NIFs',
                      e.is_startup && 'Startup',
                      e.is_consignacao_irs && 'Consignação IRS',
                    ]
                      .filter(Boolean)
                      .join(' · ')}
                  </small>
                )}
              </td>
              <td>
                <Nif value={e.nif} />
              </td>
              <td>{e.sede || '—'}</td>
              <td>{e.cae || '—'}</td>
              <td>
                <ChevronRight size={15} />
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  )
}
export function Entities({ initial = '' }: { initial?: string }) {
  const { db } = useDesk()
  const [fund, setFund] = useState<Fund>('')
  const [query, search] = useState(initial)
  const [options, set] = useState<Criteria>({})
  const task = useTask()
  const result = useEntityResults(query, fund, options)
  const { blank } = result
  const all = { '': 'Todas as fontes', ...filters }
  return (
    <>
      <PageTitle title="Entidades">
        <SearchBox
          value={query}
          change={search}
          hint="Pesquisar nome ou NIF"
          navigation={result.navigation}
        />
        <Choice label="Fonte da entidade" options={all} value={fund} change={setFund} />
      </PageTitle>
      <div className="toolbar">
        <Options value={options} change={set} cpv />
        <button
          className="link"
          disabled={blank}
          onClick={() => {
            search('')
            setFund('')
            set({})
          }}
        >
          Limpar
        </button>
      </div>
      {blank ? (
        <div className="page-scroll entity-index">
          <div className="row spread">
            <h2>{count(db.total_entities)} entidades</h2>
            <button
              className="control"
              disabled={task.pending}
              onClick={() =>
                task.start(async () =>
                  (await window.nifrs.batch()) ? 'Lista enriquecida guardada em CSV.' : '',
                )
              }
            >
              <FileSpreadsheet size={16} />
              Enriquecer lista
            </button>
          </div>
          {task.feedback}
          <p className="muted">Pesquisa por nome ou NIF, combina filtros ou escolhe uma fonte.</p>
          <div className="source-menu">
            {Object.entries(filters).map(([v, title]) => (
              <button key={v} onClick={() => setFund(v as Fund)}>
                {title}
                <ChevronRight size={15} />
              </button>
            ))}
          </div>
          <p className="caption-note">
            A sede e a CAE têm cobertura parcial. Os dados das freguesias são da Direção-Geral das
            Autarquias Locais.
          </p>
          <p className="caption-note">
            «Enriquecer lista» lê NIFs de um ficheiro TXT ou CSV e guarda os resultados num novo
            CSV.
          </p>
        </div>
      ) : (
        <Results result={result} />
      )}
    </>
  )
}

function ComparisonGrid({ ids }: { ids: string[] }) {
  const { db, visit } = useDesk()
  const { value, error } = useQuery(ids.join(','), () => window.nifrs.compare(ids))
  if (!value) return <Notice error={error} />
  return (
    <div className="page-scroll">
      <table className="compare-grid" style={{ minWidth: 222 + value.length * 202 }}>
        <colgroup>
          <col style={{ width: 222 }} />
          {value.map((e) => (
            <col key={e.nif} />
          ))}
        </colgroup>
        <thead>
          <tr>
            <th>Indicador</th>
            {value.map((e) => (
              <th key={e.nif}>
                <EntityLink nif={e.nif}>{e.summary?.nome_principal || e.nif}</EntityLink>
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {(['nif', 'sede', 'cae', 'lei'] as const).map((f) => (
            <tr key={f}>
              <td>{f === 'sede' ? 'Sede' : f.toUpperCase()}</td>
              {value.map((e) => (
                <td key={e.nif}>{f === 'nif' ? <Nif value={e.nif} /> : (e.summary?.[f] ?? '—')}</td>
              ))}
            </tr>
          ))}
          {(Object.keys(indicators) as (keyof Figures)[]).map((field) => {
            const { label, group, records } = indicators[field]
            const { available, period } = coverage(db, group)
            const amounts = value.map((e) => comparisonValue(e, field, available))
            const max = Math.max(
              ...amounts.map((n) => (typeof n === 'number' ? Math.abs(n) : 0)),
              1,
            )
            return (
              <tr key={field}>
                <td>
                  {label}
                  <small>
                    <button
                      className="source-origin"
                      aria-label={'Ver fontes de ' + label + ' · ' + period}
                      onClick={() => visit('data', field)}
                    >
                      {period}
                      <ChevronRight size={12} />
                    </button>
                  </small>
                </td>
                {amounts.map((n, i) => (
                  <td key={value[i].nif} className="num">
                    {typeof n !== 'number' ? (
                      <span className="muted small">{n}</span>
                    ) : (
                      <>
                        <span title={'Registos · ' + count(value[i].summary![records])}>
                          {money(n)}
                        </span>
                        {field === 'pt2020_quota_estimada_eur' &&
                          !!value[i].summary?.pt2020_sem_estimativa_count && (
                            <small>
                              Sem estimativa em {value[i].summary?.pt2020_sem_estimativa_count} de{' '}
                              {value[i].summary?.pt2020_operacoes_count}
                            </small>
                          )}
                        <meter
                          min={0}
                          max={max}
                          value={Math.abs(n)}
                          aria-label={'Valor absoluto · ' + label}
                        />
                      </>
                    )}
                  </td>
                ))}
              </tr>
            )
          })}
        </tbody>
      </table>
      <p className="caption-note">
        Cada linha tem a sua escala de valores absolutos. Seleciona o período para consultar as
        fontes. Um total de zero pode incluir registos sem montante individual discriminado.
      </p>
    </div>
  )
}
export function Comparison() {
  const { selection, toggle, visit, plan } = useDesk()
  const [text, change] = useState('')
  const result = useEntityResults(text, '', {}, () => change(''))
  return (
    <>
      <PageTitle title="Comparar">
        {selection.length > 0 && plan.value && (
          <button className="control" onClick={() => visit('watch', 'comparison')}>
            <CalendarDays size={15} />
            Cruzar avisos
          </button>
        )}
        <SearchBox
          value={text}
          change={change}
          hint="Adicionar por nome ou NIF"
          navigation={result.navigation}
        />
      </PageTitle>
      <div className="toolbar selections">
        {selection.length > 0 &&
          selection.map((e) => (
            <button
              className="control"
              key={e.nif}
              title={'Retirar ' + e.nome_principal}
              onClick={() => toggle(e)}
            >
              <span>{e.nome_principal}</span>
              <X size={12} />
            </button>
          ))}
        {text && (
          <button className="link" onClick={() => change('')}>
            Ver seleção ({selection.length})
          </button>
        )}
      </div>
      {text.trim() ? (
        <Results result={result} />
      ) : selection.length < 2 ? (
        <Notice>
          <Scale />
          <strong>Compara de duas a dez entidades</strong>Pesquisa acima e usa o botão + para juntar
          cada entidade à seleção.
        </Notice>
      ) : (
        <ComparisonGrid ids={selection.map((e) => e.nif)} />
      )}
    </>
  )
}

const labels: Record<string, string> = {
  award: 'Nova adjudicação',
  purchase: 'Nova compra',
  contract: 'Novo contrato',
  contract_changed: 'Contrato alterado',
  amendment: 'Modificação',
  indicator_added: 'Novo indicador',
  indicator_changed: 'Indicador alterado',
  changed: 'Registo alterado',
  added: 'Novo registo',
}
const propertyNames: Record<string, string> = {
  preco: 'Preço',
  preco_final: 'Preço final',
  publicacao: 'Publicação',
  inicio: 'Início',
  adjudicatario: 'Fornecedor',
  adjudicante: 'Comprador',
  cae: 'CAE',
  pme: 'PME',
  retgs: 'RETGS',
  aprovado_operacao: 'Aprovado na operação',
  executado_operacao: 'Executado na operação',
  pais_comprador: 'País do comprador',
  requisicoes: 'Requisições',
  bic: 'BIC',
}
function formatField(key: string, value: unknown) {
  if (value == null) return '—'
  if (typeof value === 'number') {
    if (
      [
        'preco',
        'preco_final',
        'contratado',
        'pago',
        'aprovado',
        'executado',
        'aprovado_operacao',
        'executado_operacao',
        'consumido',
        'valor',
      ].includes(key)
    )
      return money(value)
    if (['adjudicante', 'adjudicatario', 'pme'].includes(key)) return value ? 'Sim' : 'Não'
    if (key !== 'ano') return count(value)
  }
  if (typeof value === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(value)) return date(value)
  return String(value)
}
function recordKey(raw: string) {
  if (raw.startsWith('[')) {
    try {
      const values = JSON.parse(raw)
      if (Array.isArray(values)) return values.filter((x) => x != null).join(' · ')
    } catch {
      /* Identificador literal. */
    }
  }
  return raw
}
function ChangeFields({ item }: { item: Change }) {
  // Pode haver vários registos para a mesma chave. Não presumir que a ordem se mantém.
  const before = item.previous ?? []
  const after = item.current
  const keys = Array.from(new Set([...before, ...after].flatMap((row) => Object.keys(row))))
  const values = (rows: Change['current'], key: string) =>
    rows
      .map((row) => formatField(key, row[key]))
      .sort()
      .join(' · ') || '—'
  return (
    <table>
      <thead>
        <tr>
          <th>Campo</th>
          <th>Antes</th>
          <th>Agora</th>
        </tr>
      </thead>
      <tbody>
        {keys.map((key) => {
          const previous = values(before, key)
          const current = values(after, key)
          if (current === '—' && previous === '—') return null
          return (
            <tr key={key}>
              <td>
                {propertyNames[key] || key[0].toUpperCase() + key.slice(1).replaceAll('_', ' ')}
              </td>
              <td>{previous}</td>
              <td>{current !== previous ? <strong>{current}</strong> : current}</td>
            </tr>
          )
        })}
      </tbody>
    </table>
  )
}
function Changes() {
  const { watched } = useDesk()
  const [days, range] = useState('30')
  const [nif, setNif] = useState('')
  const [revision, reload] = useState(0)
  const { value, error } = useQuery([nif, days, revision].join(), () =>
    window.nifrs.changes(+days, nif),
  )
  return (
    <>
      <div className="toolbar">
        <Choice
          label="Entidade acompanhada"
          value={nif}
          options={{
            '': 'Todas as entidades',
            ...Object.fromEntries(watched.value?.map((e) => [e.nif, e.name]) ?? []),
          }}
          change={setNif}
        />
        <Choice
          label="Período"
          value={days}
          options={{ 7: '7 dias', 30: '30 dias', 90: '90 dias', 365: '1 ano' }}
          change={range}
        />
        <button className="control" onClick={() => reload((v) => v + 1)}>
          Sincronizar
        </button>
      </div>
      {!value ? (
        <Notice error={error} />
      ) : !value.length ? (
        <Notice>Sem novidades detetadas neste período.</Notice>
      ) : (
        <div className="page-scroll">
          <p className="muted">Até 200 alterações por data de deteção.</p>
          {value.map((c, i) => (
            <details key={i} className="change">
              <summary>
                <ChevronRight size={15} />
                {date(c.detected_at)} · {watched.value?.find((w) => w.nif === c.nif)?.name || c.nif}{' '}
                · {labels[c.kind] || c.kind} · {c.source.toUpperCase().replaceAll('_', ' ')}
                {c.key !== c.nif && ' · ' + recordKey(c.key)}
              </summary>
              <ChangeFields item={c} />
            </details>
          ))}
        </div>
      )}
    </>
  )
}
export function Watching({ initial }: { initial?: string }) {
  const { db, watched, updateWatch, visit, plan, temporary, setTemporary } = useDesk()
  const [mode, pick] = useState<'list' | 'changes' | 'notices' | 'crossings'>(
    initial === 'reminders'
      ? 'notices'
      : initial === 'comparison' || initial?.startsWith('book:')
        ? 'crossings'
        : 'list',
  )
  const [source, choose] = useState<Origin>(
    initial === 'comparison' || initial?.startsWith('book:')
      ? (initial as Origin)
      : temporary
        ? 'temporary'
        : 'watched',
  )
  const [paste, showPaste] = useState(false)
  const [listVersion, replaceList] = useState(0)
  const [revision, reload] = useState(0)
  const notify = useQuery(String(revision), () => window.nifrs.notifications('status'))
  const task = useTask()
  return (
    <>
      <PageTitle title="Acompanhar">
        <Toggle
          label="Acompanhamento"
          value={mode}
          change={pick}
          options={{
            list: 'Entidades',
            notices: 'Avisos',
            crossings: 'Cruzamentos',
            changes: 'Alterações',
          }}
        />
        {mode === 'crossings' ? (
          <button
            className="control"
            disabled={!plan.value || !!crossingIssue(db)}
            onClick={() => showPaste(true)}
          >
            <ClipboardList size={15} />
            Colar NIFs
          </button>
        ) : mode === 'notices' ? (
          <button className="control" onClick={() => visit('plan', '')}>
            <Plus size={15} />
            Procurar aviso
          </button>
        ) : (
          <button className="control" onClick={() => visit('entities')}>
            <Plus size={15} />
            Procurar entidade
          </button>
        )}
      </PageTitle>
      {paste && (
        <PasteList
          close={() => showPaste(false)}
          apply={(list) => {
            setTemporary(list)
            replaceList((n) => n + 1)
            choose('temporary')
            showPaste(false)
          }}
        />
      )}
      {mode === 'crossings' ? (
        <PortfolioView key={source + listVersion} source={source} choose={choose} />
      ) : mode === 'notices' ? (
        <SavedList plan={plan} reminders={initial === 'reminders'} />
      ) : mode === 'changes' ? (
        <Changes />
      ) : (
        <div className="page-scroll">
          <div className="row spread">
            <h2>Lista local</h2>
            {notify.value && (
              <label className="row">
                Notificações{' '}
                <Choice<Notifications>
                  label="Notificações"
                  options={{ off: 'Desligadas', weekly: 'Resumo semanal', on: 'Ao sincronizar' }}
                  value={notify.value.mode}
                  change={(v) =>
                    task.start(async () => {
                      await window.nifrs.notifications(v)
                      reload((i) => i + 1)
                    })
                  }
                />
              </label>
            )}
          </div>
          {task.feedback}
          {notify.error && <p role="alert">{notify.error}</p>}
          <p className="muted">
            A primeira leitura serve de referência. «Alterações» compara as edições locais. Os
            avisos são entregues ao sincronizar ou pelo temporizador do nifrs, se configurado.
          </p>
          {!watched.value ? (
            <Notice error={watched.error} />
          ) : !watched.value.length ? (
            <Notice>
              <Bell />
              <strong>Ainda não acompanhas entidades</strong>Na ficha de uma entidade, escolhe
              «Acompanhar» para a adicionar.
            </Notice>
          ) : (
            <table>
              <thead>
                <tr>
                  <th>Entidade</th>
                  <th>NIF</th>
                  <th>Desde</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {watched.value.map((w) => (
                  <tr key={w.nif}>
                    <td>
                      <EntityLink nif={w.nif}>{w.name}</EntityLink>
                    </td>
                    <td>
                      <Nif value={w.nif} />
                    </td>
                    <td>{date(w.since)}</td>
                    <td>
                      <button
                        className="link"
                        disabled={task.pending}
                        onClick={() =>
                          task.start(async () => {
                            if (await window.nifrs.remove(w.nif)) updateWatch()
                          })
                        }
                      >
                        Remover
                      </button>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}
    </>
  )
}
