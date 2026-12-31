import { createContext, useContext } from 'react'
import { Copy } from 'lucide-react'
import { count, date } from './model'
import { sourceWarnings } from './coverage'
import type { Entity, Plan, Watch } from './types'
import type { Portfolio } from './portfolio'
import type { Book } from './books'
import { useEffect, useState } from 'react'
import { AlertCircle, ArrowUpRight, LoaderCircle, Search, X } from 'lucide-react'
import type { OfficialPage, Status } from './types'
import type { Recurrence } from './recurrence'

export type Destination =
  | { type: 'call' | 'profile' | 'forecast'; id: string }
  | { type: 'operation'; id: string; nif?: string }
  | { type: 'pair'; id: string; codes: [string, string] }
  | { type: 'recurring'; id: string; title: string; report: Recurrence }
export type Navigate = (to: Destination) => void
export type Remote<T> = { value?: T; error?: string }
export const message = (e: unknown) =>
  String(e instanceof Error ? e.message : e).replace(
    /^Error invoking remote method '[^']+': (Error: )?/,
    '',
  )
export function useQuery<T>(key: string, load: () => Promise<T>, delay = 0): Remote<T> {
  const [state, setState] = useState<Remote<T> & { key: string }>({ key })
  useEffect(() => {
    let cancelled = false
    const timer = setTimeout(
      () =>
        load().then(
          (value) => {
            if (!cancelled) setState({ key, value })
          },
          (e) => {
            if (!cancelled) setState({ key, error: message(e) })
          },
        ),
      delay,
    )
    return () => {
      cancelled = true
      clearTimeout(timer)
    }
  }, [key])
  return state.key === key ? state : {}
}
export function Notice({ error, children }: { error?: string; children?: React.ReactNode }) {
  return (
    <div className="notice" role="status">
      {error ? (
        <>
          <AlertCircle />
          {error}
        </>
      ) : (
        children || (
          <>
            <LoaderCircle className="spin" />A consultar a base local…
          </>
        )
      )}
    </div>
  )
}
export function SearchBox({
  value,
  change,
  hint,
  small = false,
  navigation,
}: {
  value: string
  change: (s: string) => void
  hint: string
  small?: boolean
  navigation?: {
    grid?: string
    active?: string
    keyDown: React.KeyboardEventHandler<HTMLInputElement>
    blur: () => void
  }
}) {
  return (
    <div className="search">
      <Search size={16} />
      <input
        maxLength={200}
        data-search={!small || undefined}
        role={navigation ? 'combobox' : undefined}
        aria-haspopup={navigation ? 'grid' : undefined}
        aria-expanded={navigation ? !!navigation.grid : undefined}
        aria-controls={navigation?.grid}
        aria-activedescendant={navigation?.active}
        aria-autocomplete={navigation ? 'list' : undefined}
        onBlur={navigation?.blur}
        value={value}
        onChange={(e) => change(e.target.value)}
        placeholder={hint}
        aria-label={hint}
        onKeyDown={(e) => {
          if (e.nativeEvent.isComposing) return
          if (e.key === 'Escape' && value) {
            e.preventDefault()
            change('')
          } else navigation?.keyDown(e)
        }}
      />
      {value ? (
        <button
          type="button"
          className="icon"
          aria-label="Limpar pesquisa"
          onClick={() => change('')}
        >
          <X size={15} />
        </button>
      ) : (
        !small && <kbd>{navigator.platform.startsWith('Mac') ? '⌘' : 'Ctrl'} K</kbd>
      )}
    </div>
  )
}
export function Official({ page, children }: { page: OfficialPage; children: string }) {
  const [error, setError] = useState('')
  return (
    <>
      <button
        className="link"
        onClick={() => window.nifrs.open(page).catch((e) => setError(message(e)))}
      >
        {children}
        <ArrowUpRight size={14} />
      </button>
      {error && <span role="alert">{error}</span>}
    </>
  )
}
export const has = (db: Status, key: string) =>
  db.sources.some((s) => s.fonte === key && s.rows_kept > 0)
export function PageTitle({ title, children }: { title: string; children?: React.ReactNode }) {
  return (
    <header className="top">
      <h1>{title}</h1>
      {children}
    </header>
  )
}

export type Section =
  | 'home'
  | 'entities'
  | 'compare'
  | 'books'
  | 'watch'
  | 'contracts'
  | 'plan'
  | 'approvals'
  | 'operations'
  | 'rank'
  | 'sector'
  | 'region'
  | 'data'
export type Visit = (page: Section, seed?: string) => void
type Desk = {
  db: Status
  plan: Remote<Plan>
  temporary?: Portfolio
  setTemporary: (list?: Portfolio) => void
  visit: Visit
  open: Navigate
  selection: Entity[]
  toggle: (entity: Entity) => void
  watched: Remote<Watch[]>
  books: Remote<Book[]>
  reloadBooks: () => void
  updateWatch: () => void
}
const context = createContext<Desk | null>(null)
export const DeskProvider = context.Provider
export const useDesk = () => useContext(context)!
export function PlanDates({ plan }: { plan: Plan }) {
  const { db, visit } = useDesk()
  const warnings = ['pt2030_plano', 'pt2030_operacoes', 'pt2030_entidades']
    .flatMap((key) => sourceWarnings(db, key))
    .map((w) => w.replace(/^pt2030_plano /, 'Plano Anual de Avisos '))
  const title = ['Consultar fontes do Portugal 2030', ...warnings].join(' · ')
  return (
    <button
      className="source-origin small"
      title={title}
      aria-label={title}
      onClick={() => visit('data', 'pt2030')}
    >
      {warnings.length > 0 && <AlertCircle size={14} />}
      Plano de {date(plan.edicao)} · Aprovações de {date(plan.edicao_operacoes)}{' '}
      <ArrowUpRight size={12} />
    </button>
  )
}
export const entityId = (id: string): Destination => ({ type: 'profile', id })
export function EntityLink({ nif, children }: { nif?: string; children: React.ReactNode }) {
  const { open } = useDesk()
  return nif && /^\d{9}$/.test(nif) ? (
    <button className="record-link" onClick={() => open(entityId(nif))}>
      {children || nif}
    </button>
  ) : (
    <>{children || '—'}</>
  )
}
export function OperationLink({
  code,
  nif,
  close,
}: {
  code: string
  nif?: string
  close?: () => void
}) {
  const { open } = useDesk()
  return (
    <button
      className="link contract-number"
      onClick={() => {
        close?.()
        open({ type: 'operation', id: code, nif })
      }}
    >
      {code}
      <ArrowUpRight size={12} />
    </button>
  )
}
export function Nif({ value }: { value: string }) {
  const [copied, set] = useState(false)
  const [failed, fail] = useState(false)
  return (
    <button
      className="nif"
      title="Copiar NIF"
      onClick={async (e) => {
        e.stopPropagation()
        try {
          await navigator.clipboard.writeText(value)
          set(true)
          setTimeout(() => set(false), 1400)
        } catch {
          fail(true)
        }
      }}
    >
      {copied ? 'Copiado' : value}
      {failed ? ' · seleciona o NIF' : <Copy size={12} />}
    </button>
  )
}

export function Choice<T extends string>({
  label,
  value,
  options,
  change,
}: {
  label: string
  value: T
  options: Record<T, string>
  change: (key: T) => void
}) {
  return (
    <select
      className="control"
      aria-label={label}
      value={value}
      onChange={(e) => change(e.target.value as T)}
    >
      {Object.entries<string>(options).map(([v, name]) => (
        <option key={v} value={v}>
          {name}
        </option>
      ))}
    </select>
  )
}
export function Toggle<T extends string>({
  label,
  value,
  options,
  change,
}: {
  label: string
  value: T
  options: Record<T, string>
  change: (key: T) => void
}) {
  return (
    <div className="toggle" role="group" aria-label={label}>
      {Object.entries<string>(options).map(([v, name]) => (
        <button key={v} aria-pressed={value === v} onClick={() => change(v as T)}>
          {name}
        </button>
      ))}
    </div>
  )
}
export function useTask() {
  const [pending, setPending] = useState(false)
  const [feedback, setFeedback] = useState('')
  async function start(action: () => Promise<string | void>) {
    setPending(true)
    setFeedback('')
    try {
      setFeedback((await action()) || '')
    } catch (e) {
      setFeedback(message(e))
    } finally {
      setPending(false)
    }
  }
  return {
    pending,
    start,
    clear: () => setFeedback(''),
    feedback: feedback ? (
      <p role="status" className="feedback">
        {feedback}
      </p>
    ) : null,
  }
}
export function Limit({ total, shown }: { total: number; shown: number }) {
  return total > shown ? (
    <p className="muted">
      Mostram-se {count(shown)} de {count(total)} registos.
    </p>
  ) : null
}
