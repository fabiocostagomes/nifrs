import { useEffect, useState } from 'react'
import { createRoot } from 'react-dom/client'
import {
  Building2,
  CalendarDays,
  ChevronRight,
  ChevronsLeft,
  ChevronsRight,
  Database,
  FolderOpen,
  Folders,
  RotateCw,
  MapPinned,
  ChartNoAxesColumn,
  Scale,
  FileCheck2,
  Files,
  Landmark,
  PanelsTopLeft,
  Factory,
  Bell,
  HardDrive,
  Search,
  ShieldCheck,
} from 'lucide-react'
import { Planner } from './plan'
import { Operations } from './operations'
import { QuickDialog } from './quick-dialog'
import type { BaseHit } from './quick-find'
import { BaseDetails } from './base-details'
import { Approvals, Records } from './records'
import { Entities, Comparison, Watching } from './entities'
import { Home } from './overview'
import { Contracts } from './contracts'
import { Library } from './library'
import { Rankings, Directory } from './analysis'
import { count, date, matches } from './model'
import { coverage, indicators, sourceWarnings } from './coverage'
import { ThemeMenu, useAppearance } from './theme'
import { PrivateNotices, ReminderStatus } from './private-notices'
import {
  Choice,
  DeskProvider,
  has,
  message,
  Notice,
  Official,
  PageTitle,
  SearchBox,
  useQuery,
  useTask,
} from './shared'
import type { Destination, Section, Visit } from './shared'
import type { Entity, Figures, Ranking, Source, Status } from './types'
import type { Portfolio } from './portfolio'

const pages = [
  { id: 'home', title: 'Visão geral', icon: PanelsTopLeft },
  { id: 'entities', title: 'Entidades', icon: Building2 },
  { id: 'compare', title: 'Comparar', icon: Scale },
  { id: 'books', title: 'Carteiras', icon: Folders },
  { id: 'watch', title: 'Acompanhar', icon: Bell },
  { id: 'contracts', title: 'Contratos', icon: Landmark, group: 'Contratação e fundos' },
  { id: 'plan', title: 'Avisos previstos', icon: CalendarDays },
  { id: 'approvals', title: 'Aprovações', icon: FileCheck2 },
  { id: 'operations', title: 'Operações', icon: Files },
  { id: 'rank', title: 'Rankings', icon: ChartNoAxesColumn, group: 'Análise' },
  { id: 'sector', title: 'Setores', icon: Factory },
  { id: 'region', title: 'Concelhos', icon: MapPinned },
] as const

type Controls = { refresh: () => void; choose: () => void }
function DataControls({ refresh, choose }: { refresh: () => void; choose: () => void }) {
  return (
    <div className="row">
      <button className="control" onClick={refresh}>
        <RotateCw size={15} />
        Reler base
      </button>
      <button className="primary" onClick={choose}>
        <FolderOpen size={16} />
        Escolher base
      </button>
    </div>
  )
}
function SourceRow({ source: s, db }: { source: Source; db: Status }) {
  const [expanded, setExpanded] = useState(false)
  const age = db.source_age_days?.[s.fonte]
  const warnings = sourceWarnings(db, s.fonte)
  return (
    <>
      <tr>
        <td>
          <button
            className="source-origin"
            aria-expanded={expanded}
            onClick={() => setExpanded(!expanded)}
          >
            <ChevronRight size={14} />
            {s.fonte}
          </button>
          <small>{s.resource_title}</small>
        </td>
        <td>
          {s.entidade_oficial}
          <small>{s.license === 'notspecified' ? 'Licença não indicada' : s.license}</small>
        </td>
        <td className="nowrap">
          {date(s.last_modified)}
          {warnings.length > 0 && <small>Rever edição</small>}
        </td>
        <td className="num">{count(s.rows_total)}</td>
        <td className="num">{count(s.rows_kept)}</td>
      </tr>
      {expanded && (
        <tr>
          <td className="source-details" colSpan={5}>
            <div className="row">
              <span>Incorporada em {date(s.synced_at)}</span>
              {age != null && age >= 0 && (
                <span>
                  Edição de há {count(age)} {age === 1 ? 'dia' : 'dias'}
                </span>
              )}
              <span>Excluídas por privacidade · {count(s.rows_filtered_rgpd)}</span>
              <span>Sem correspondência · {count(s.orphans)}</span>
            </div>
            {warnings.map((w) => (
              <small key={w}>{w}</small>
            ))}
          </td>
        </tr>
      )}
    </>
  )
}

function Data({ db, refresh, choose, initial = '' }: Controls & { db: Status; initial?: string }) {
  const [query, search] = useState(initial === 'pt2030' ? initial : '')
  const [indicator, select] = useState(
    Object.hasOwn(indicators, initial) ? indicators[initial as keyof Figures] : null,
  )
  const [scope, setScope] = useState<'all' | 'warnings' | 'empty'>('all')
  const task = useTask()
  const sources = indicator ? coverage(db, indicator.group).sources : db.sources
  const rows = sources.filter(
    (s) =>
      (scope === 'all' ||
        (scope === 'empty' ? s.rows_kept === 0 : sourceWarnings(db, s.fonte).length > 0)) &&
      matches([s.fonte, s.resource_title, s.entidade_oficial, s.license].join(' '), query),
  )
  return (
    <>
      <PageTitle title="Fontes e dados">
        <DataControls choose={choose} refresh={refresh} />
      </PageTitle>
      <div className="page-scroll">
        <div className="row spread">
          <h2>{count(db.total_entities)} entidades</h2>
          <button
            className="control"
            disabled={task.pending}
            onClick={() =>
              task.start(async () => {
                const result = await window.nifrs.doctor()
                return (
                  (result.ok ? 'Verificação local concluída.' : 'Foram detetados problemas.') +
                  ' Motor Rust v' +
                  result.version
                )
              })
            }
          >
            <ShieldCheck size={15} />
            Verificar base
          </button>
        </div>
        {task.feedback}
        <p className="muted">
          {db.variant} · Esquema {db.schema_version} · {count(Math.round(db.db_size_bytes / 1e6))}{' '}
          MB · {date(db.built_at)}
        </p>
        <p className="db-path">{db.db_path}</p>
        {db.warnings.map((w, i) => (
          <p key={i} className="caution">
            {w.replace(/^pt2030_plano /, 'Plano Anual de Avisos ')}
          </p>
        ))}
        <div className="row source-tools">
          <Official page="plan">Plano Anual de Avisos</Official>
          <Official page="calls">Avisos publicados</Official>
        </div>
        <div className="row source-filter">
          <h3>
            {rows.length} de {db.sources.length} fontes
          </h3>
          <Choice
            label="Estado das fontes"
            options={{ all: 'Todas', warnings: 'Com aviso', empty: 'Sem registos' }}
            value={scope}
            change={setScope}
          />
          <SearchBox value={query} change={search} hint="Fonte ou organismo" />
          {(indicator || scope !== 'all' || query) && (
            <button
              className="link"
              onClick={() => {
                select(null)
                setScope('all')
                search('')
              }}
            >
              Repor
            </button>
          )}
        </div>
        {indicator && <p className="muted">Fontes do indicador · {indicator.label}</p>}
        <table>
          <thead>
            <tr>
              <th>Fonte e ficheiro</th>
              <th>Organismo</th>
              <th>Edição</th>
              <th className="num">Lidos</th>
              <th className="num">Na base</th>
            </tr>
          </thead>
          <tbody>
            {rows.map((s) => (
              <SourceRow key={s.fonte} source={s} db={db} />
            ))}
          </tbody>
        </table>
        {!rows.length && (
          <Notice>
            {indicator && !sources.length
              ? 'Esta base não inclui as fontes deste indicador.'
              : 'Sem fontes para esta pesquisa.'}
          </Notice>
        )}
      </div>
    </>
  )
}

function Window({ db, refresh, choose, theme }: Controls & { db: Status; theme: React.ReactNode }) {
  const [page, setPage] = useState<Section>('home')
  const [visited, setVisited] = useState<Partial<Record<Section, { seed?: string; key: number }>>>({
    home: { key: 0 },
  })
  const [detail, open] = useState<Destination>()
  const [quick, showQuick] = useState(false)
  const [directBase, showBase] = useState<BaseHit>()
  const [history] = useState(() => {
    let pending: ReturnType<typeof window.nifrs.history> | undefined
    return () =>
      (pending ??= window.nifrs.history().catch((e) => {
        pending = undefined
        throw e
      }))
  })
  const [selection, setSelection] = useState<Entity[]>([])
  const [temporary, setTemporary] = useState<Portfolio>()
  const [revision, update] = useState(0)
  const watched = useQuery(String(revision), window.nifrs.watchList)
  const [bookVersion, reload] = useState(0)
  const reloadBooks = () => reload((v) => v + 1)
  const books = useQuery(String(bookVersion), window.nifrs.books)
  const [mini, collapse] = useState(localStorage.getItem('mini') === 'true')
  const plan = useQuery('plan', window.nifrs.plan)
  const visit: Visit = (section, seed) => {
    open(undefined)
    showBase(undefined)
    setPage(section)
    setVisited((s) =>
      s[section] && seed === undefined
        ? s
        : { ...s, [section]: { seed, key: (s[section]?.key ?? 0) + 1 } },
    )
  }
  const toggle = (e: Entity) =>
    setSelection((items) =>
      items.some((i) => i.nif === e.nif)
        ? items.filter((i) => i.nif !== e.nif)
        : items.length >= 10
          ? items
          : [...items, e],
    )
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (document.querySelector('dialog[open]') || !(e.ctrlKey || e.metaKey)) return
      if (e.key === ',') {
        e.preventDefault()
        if (!e.repeat) document.querySelector<HTMLButtonElement>('.settings-button')?.click()
      } else if (e.key.toLowerCase() === 'k') {
        e.preventDefault()
        document.querySelector<HTMLElement>('#theme-menu:popover-open')?.hidePopover()
        if (e.shiftKey) {
          if (!e.repeat) showQuick(true)
          return
        }
        const find = () =>
          document.querySelector<HTMLInputElement>('main:not([hidden]) input[data-search]')
        if (!find()) visit('entities', '')
        requestAnimationFrame(() => find()?.select())
      }
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [])
  function content(id: Section, seed?: string) {
    const missing = (title: string) => (
      <Notice>
        <strong>{title}</strong>
        <DataControls choose={choose} refresh={refresh} />
      </Notice>
    )
    switch (id) {
      case 'home':
        return <Home plan={plan} />
      case 'entities':
        return <Entities initial={seed} />
      case 'compare':
        return <Comparison />
      case 'books':
        return <Library initial={seed} />
      case 'watch':
        return <Watching initial={seed} />
      case 'contracts':
        return <Contracts initial={seed} />
      case 'operations':
        return <Operations initial={seed} />
      case 'rank':
        return <Rankings initial={seed as Ranking | undefined} />
      case 'sector':
      case 'region':
        return <Directory kind={id} initial={seed} />
      case 'plan':
        return has(db, 'pt2030_plano') ? (
          <Planner data={plan} initial={seed} open={open} />
        ) : (
          <>
            <PageTitle title="Avisos previstos" />
            <Notice>
              <strong>O plano não consta desta base.</strong>
              <span>
                Escolhe uma base com o Plano Anual de Avisos ou consulta o histórico de aprovações.
              </span>
              <DataControls choose={choose} refresh={refresh} />
              <button className="link" onClick={() => visit('approvals')}>
                Consultar aprovações
              </button>
            </Notice>
          </>
        )
      case 'approvals':
        return has(db, 'pt2030_operacoes') || has(db, 'prr_projetos') ? (
          <Approvals open={open} history={history} />
        ) : (
          missing('Sem aprovações do Portugal 2030 ou do PRR nesta base.')
        )
      case 'data':
        return <Data db={db} refresh={refresh} choose={choose} initial={seed} />
    }
  }
  return (
    <DeskProvider
      value={{
        db,
        plan,
        temporary,
        setTemporary,
        visit,
        open,
        selection,
        toggle,
        watched,
        books,
        reloadBooks,
        updateWatch: () => update((v) => v + 1),
      }}
    >
      <PrivateNotices>
        <div className={'shell' + (mini ? ' mini' : '')}>
          <nav aria-label="Navegação">
            <div className="brand">
              <svg
                width="26"
                height="26"
                viewBox="0 0 32 32"
                fill="currentColor"
                aria-hidden="true"
              >
                <path d="M2 9 10 5v20l-8 4zM13 14l8-4v12l-8 4zM24 7l6-3v20l-6 3z" />
                <path opacity=".6" d="M10 5 21 10l-8 4L2 9z" />
              </svg>
              <span>nifrs</span>
              <button
                className="icon"
                aria-label={mini ? 'Mostrar barra lateral' : 'Recolher barra lateral'}
                onClick={() => {
                  localStorage.setItem('mini', String(!mini))
                  collapse(!mini)
                }}
              >
                {mini ? <ChevronsRight size={16} /> : <ChevronsLeft size={16} />}
              </button>
            </div>
            <div className="nav-scroll">
              {pages.map((item) => {
                const { id, title, icon: Icon } = item
                const n =
                  id === 'compare'
                    ? selection.length
                    : id === 'watch'
                      ? watched.value?.length
                      : undefined
                return (
                  <div key={id}>
                    {'group' in item && <h4>{item.group}</h4>}
                    <button
                      className="nav-item"
                      title={title}
                      aria-label={title}
                      aria-current={page === id ? 'page' : undefined}
                      onClick={() => visit(id)}
                    >
                      <Icon size={16} />
                      <span>{title}</span>
                      {!!n && <small>{n}</small>}
                    </button>
                  </div>
                )
              })}
            </div>
            <button
              className="nav-item data-link"
              aria-label="Fontes e dados"
              title="Fontes e dados"
              aria-current={page === 'data' ? 'page' : undefined}
              onClick={() => visit('data')}
            >
              <Database size={16} />
              <span>Fontes e dados</span>
            </button>
          </nav>
          {Object.entries(visited).map(([id, state]) => (
            <main key={id + state.key} hidden={page !== id}>
              {content(id as Section, state.seed)}
            </main>
          ))}
          <footer className="status-bar">
            <HardDrive size={13} />
            Base local <span>{count(db.total_entities)} entidades</span>
            <button onClick={() => visit('data')}>{db.sources.length} fontes</button>
            <button
              type="button"
              className="quick-trigger"
              title="Pesquisa rápida · Ctrl+Shift+K"
              aria-keyshortcuts="Control+Shift+K Meta+Shift+K"
              aria-label="Pesquisa rápida"
              onClick={() => showQuick(true)}
            >
              <Search size={13} />
              <span>{/Mac/.test(navigator.platform) ? '⌘⇧K' : 'Ctrl+Shift+K'}</span>
            </button>
            <ReminderStatus />
            <time>Base de {date(db.built_at)}</time>
            {theme}
          </footer>
          {quick && (
            <QuickDialog history={history} close={() => showQuick(false)} showBase={showBase} />
          )}
          {directBase && (
            <BaseDetails
              {...directBase}
              close={() => showBase(undefined)}
              jump={(target, id) =>
                visit('contracts', (target === 'notice' ? 'notices:' : 'announcement:') + id)
              }
            />
          )}
          {detail && <Records db={db} start={detail} onClose={() => open(undefined)} />}
        </div>
      </PrivateNotices>
    </DeskProvider>
  )
}
function App() {
  const appearance = useAppearance()
  const [generation, setGeneration] = useState(0)
  const [error, setError] = useState('')
  const state = useQuery(String(generation), window.nifrs.status)
  function refresh() {
    setError('')
    setGeneration((g) => g + 1)
  }
  async function choose() {
    try {
      if (await window.nifrs.choose()) refresh()
    } catch (e) {
      setError(message(e))
    }
  }
  return (
    <>
      {state.value ? (
        <Window
          theme={<ThemeMenu {...appearance} />}
          db={state.value}
          refresh={refresh}
          choose={choose}
        />
      ) : state.error ? (
        <Notice>
          <Database />
          <strong>É necessária uma base do nifrs.</strong>
          <span>{state.error}</span>
          <DataControls refresh={refresh} choose={choose} />
        </Notice>
      ) : (
        <Notice />
      )}
      {error && (
        <div role="alert" className="toast">
          {error}
          <button onClick={() => setError('')}>Fechar</button>
        </div>
      )}
    </>
  )
}
createRoot(document.getElementById('root')!).render(<App />)
