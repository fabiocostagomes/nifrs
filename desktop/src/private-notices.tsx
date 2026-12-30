import { createContext, useContext, useEffect, useRef, useState } from 'react'
import { Bell, BellRing, FilePenLine, Star } from 'lucide-react'
import { count, date } from './model'
import { noticeKey, localMinute, type NoticeEdit, type NoticeRef, type SavedNotice } from './saved'
import { message, useDesk } from './shared'
import { NoticeEditor } from './notice-editor'

type Field = 'note' | 'reminders'
type Context = {
  items: Map<string, SavedNotice>
  error?: string
  busy: boolean
  now: number
  edit: (item: SavedNotice, field: Field) => void
  save: (item: NoticeEdit) => Promise<void>
  reload: () => void
}
const context = createContext<Context | null>(null)
export const useNotices = () => useContext(context)!

export function PrivateNotices({ children }: { children: React.ReactNode }) {
  const { visit } = useDesk()
  const [items, setItems] = useState(new Map<string, SavedNotice>())
  const [error, setError] = useState<string>()
  const [loading, setLoading] = useState(true)
  const [saving, setSaving] = useState(false)
  const [editor, show] = useState<{ item: SavedNotice; field: Field }>()
  const sequence = useRef(0)
  function apply(rows: SavedNotice[]) {
    setItems(new Map(rows.map((row) => [noticeKey(row.ref), row])))
    setError(undefined)
    setLoading(false)
  }
  async function reload() {
    const request = ++sequence.current
    try {
      const rows = await window.nifrs.savedNotices()
      if (sequence.current === request) apply(rows)
    } catch (e) {
      if (sequence.current === request) setError(message(e))
    }
  }
  async function save(item: NoticeEdit) {
    setSaving(true)
    try {
      const rows = await window.nifrs.saveNotice(item)
      ++sequence.current
      apply(rows)
    } catch (e) {
      void reload()
      throw e
    } finally {
      setSaving(false)
    }
  }
  useEffect(() => {
    void reload()
    window.addEventListener('focus', reload)
    const off = window.nifrs.onReminders((open) => {
      void reload()
      if (open && !document.querySelector('dialog[open]')) visit('watch', 'reminders')
    })
    return () => {
      window.removeEventListener('focus', reload)
      off()
      ++sequence.current
    }
  }, [])
  return (
    <context.Provider
      value={{
        items,
        error,
        now: Date.now(),
        busy: loading || saving,
        save,
        reload,
        edit: (item, field) => show({ item, field }),
      }}
    >
      {children}
      {editor && <NoticeEditor {...editor} save={save} close={() => show(undefined)} />}
    </context.Provider>
  )
}

export function reminderLabel(time: number) {
  const stamp = localMinute(new Date(time))
  return date(stamp) + ' · ' + stamp.slice(11)
}

export function ReminderStatus({ overview = false }: { overview?: boolean }) {
  const { items, now } = useNotices()
  const { visit } = useDesk()
  const times = [...items.values()].flatMap((n) => n.reminders)
  const due = times.filter((t) => t <= now).length
  if (!times.length || (!overview && !due)) return null
  const next = times.reduce((a, b) => Math.min(a, b))
  return (
    <button className="reminder-status" onClick={() => visit('watch', 'reminders')}>
      {due ? <BellRing size={14} /> : <Bell size={14} />}
      {due
        ? count(due) + (due === 1 ? ' lembrete por tratar' : ' lembretes por tratar')
        : 'Lembrete · ' + reminderLabel(next)}
    </button>
  )
}

export function Favorite({ item, compact = false }: { item: SavedNotice; compact?: boolean }) {
  const { busy, save } = useNotices()
  const [error, setError] = useState('')
  const label = item.favorite ? 'Retirar dos favoritos' : 'Adicionar aos favoritos'
  return (
    <>
      <button
        className={compact ? 'icon star' : 'star'}
        type="button"
        aria-label={label}
        title={label}
        aria-pressed={item.favorite}
        disabled={busy}
        onClick={async () => {
          setError('')
          try {
            await save({ ...item, favorite: !item.favorite })
          } catch (e) {
            setError(message(e))
          }
        }}
      >
        <Star size={15} fill={item.favorite ? 'currentColor' : 'none'} />
        {!compact && 'Favorito'}
      </button>
      {error && (
        <span role="alert" className="feedback">
          {error}
        </span>
      )}
    </>
  )
}

export function NoticeTools({ notice, compact = false }: { notice: NoticeRef; compact?: boolean }) {
  const { items, busy, error, reload, edit, now } = useNotices()
  const item = items.get(noticeKey(notice)) ?? {
    ref: notice,
    favorite: false,
    hasNote: false,
    reminders: [],
    revision: null,
  }
  if (error)
    return (
      <button className="link" title={error} onClick={reload}>
        Reler dados privados
      </button>
    )
  const when = item.reminders[0]
  return (
    <div
      className={compact ? 'notice-tools compact-tools' : 'notice-tools'}
      role="group"
      aria-label="Organizar aviso"
    >
      <Favorite item={item} compact={compact} />
      <button
        disabled={busy}
        className={item.hasNote ? 'populated' : ''}
        aria-label={item.hasNote ? 'Editar nota privada' : 'Adicionar nota privada'}
        title={item.hasNote ? 'Editar nota privada' : 'Adicionar nota privada'}
        aria-haspopup="dialog"
        onClick={() => edit(item, 'note')}
      >
        <FilePenLine size={15} />
        {!compact && 'Nota'}
      </button>
      <button
        disabled={busy}
        className={when ? 'populated' : ''}
        aria-label={when ? 'Editar lembretes' : 'Adicionar lembrete'}
        aria-haspopup="dialog"
        title={when ? reminderLabel(when) : 'Adicionar lembrete'}
        onClick={() => edit(item, 'reminders')}
      >
        {when <= now ? <BellRing size={15} /> : <Bell size={15} />}
        {!compact &&
          (item.reminders.length > 1 ? count(item.reminders.length) + ' lembretes' : 'Lembrete')}
      </button>
    </div>
  )
}

export function Markers({ notice }: { notice: NoticeRef }) {
  const { items, now } = useNotices()
  const item = items.get(noticeKey(notice))
  if (!item) return null
  return (
    <span className="saved-marks">
      {item.favorite && <Star aria-label="Favorito" size={13} fill="currentColor" />}
      {item.hasNote && <FilePenLine aria-label="Com nota" size={13} />}
      {item.reminders.length > 0 &&
        (item.reminders[0] <= now ? (
          <BellRing aria-label="Lembrete por tratar" size={13} />
        ) : (
          <Bell aria-label="Com lembrete" size={13} />
        ))}
    </span>
  )
}

export function FavoritesFilter({
  active,
  change,
}: {
  active: boolean
  change: (active: boolean) => void
}) {
  return (
    <button
      className="icon star"
      title="Só favoritos"
      aria-label="Só favoritos"
      aria-pressed={active}
      onClick={() => change(!active)}
    >
      <Star size={16} fill={active ? 'currentColor' : 'none'} />
    </button>
  )
}
