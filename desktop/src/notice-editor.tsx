import { useEffect, useRef, useState } from 'react'
import { Bell, Check, LockKeyhole, Plus, Trash2, X } from 'lucide-react'
import { date } from './model'
import {
  localMinute,
  maxNote,
  maxReminders,
  morning,
  reminderTime,
  validateReminders,
  type NoticeEdit,
  type SavedNotice,
} from './saved'
import { message, Notice, useQuery } from './shared'

// O instante só acompanha a linha enquanto a hora não for editada. O texto
// sozinho é ambíguo na hora repetida do fim do verão.
type Row = { text: string; at?: number }
type Props = {
  item: SavedNotice
  field: 'note' | 'reminders'
  close: () => void
  save: (edit: NoticeEdit) => Promise<void>
}

export function NoticeEditor({ item, close, save, field }: Props) {
  const dialog = useRef<HTMLDialogElement>(null)
  const { value: original, error: readError } = useQuery(item.revision ?? '', () =>
    item.hasNote ? window.nifrs.noticeNote(item.ref, item.revision) : Promise.resolve(''),
  )
  useEffect(() => {
    const el = dialog.current!
    el.showModal()
    return () => el.close()
  }, [])
  const { ref } = item
  const [draft, updateNote] = useState<string>()
  const note = draft ?? original ?? ''
  const [confirm, ask] = useState(false)
  const [initialTimes] = useState((): Row[] => {
    if (field === 'reminders' && !item.reminders.length) return [{ text: morning(new Date(), 1) }]
    return item.reminders.map((at) => ({ text: localMinute(new Date(at)), at }))
  })
  const [times, setTimes] = useState(initialTimes)
  const [error, setError] = useState('')
  const [pending, setPending] = useState(false)
  const form = useRef<HTMLFormElement>(null)
  const dirty =
    note !== (original ?? '') ||
    initialTimes.length !== times.length ||
    initialTimes.some((t, i) => t.text !== times[i].text || t.at !== times[i].at)
  function dismiss() {
    if (pending) return
    if (dirty && original !== undefined) ask(true)
    else close()
  }
  useEffect(() => {
    if (!dirty && !pending) return
    function preventClose(event: BeforeUnloadEvent) {
      event.preventDefault()
      ask(true)
    }
    window.addEventListener('beforeunload', preventClose)
    return () => window.removeEventListener('beforeunload', preventClose)
  }, [dirty, pending])
  useEffect(() => {
    form.current?.querySelector<HTMLElement>(field === 'note' ? 'textarea' : 'input')?.focus()
  }, [field, original])
  const now = new Date()
  const shortcuts = [{ label: 'Amanhã às 09:00', value: morning(now, 1) }]
  if (ref.kind === 'plan') {
    if (ref.start)
      shortcuts.push({
        label: 'Véspera do início previsto',
        value: morning(new Date(ref.start + 'T12:00'), -1),
      })
    if (ref.end)
      shortcuts.push({
        label: '7 dias antes do fim previsto',
        value: morning(new Date(ref.end + 'T12:00'), -7),
      })
  }
  function add() {
    let offset = 1
    while (times.some((t) => t.text === morning(now, offset))) offset++
    setTimes([...times, { text: morning(now, offset) }])
    requestAnimationFrame(() => form.current?.querySelectorAll('input')[times.length]?.focus())
  }
  async function submit() {
    if (pending) return
    setError('')
    setPending(true)
    try {
      const reminders = validateReminders(
        times.map(({ text, at }) => at ?? reminderTime(text)),
        item.reminders,
        Date.now(),
      )
      await save({ ...item, note, reminders })
      close()
    } catch (e) {
      setError(message(e))
      setPending(false)
    }
  }
  return (
    <dialog
      className="notice-editor"
      ref={dialog}
      aria-label="Notas e lembretes"
      onCancel={(e) => {
        e.preventDefault()
        dismiss()
      }}
    >
      {original === undefined ? (
        <>
          <Notice error={readError} />
          <button className="link" onClick={close}>
            Fechar
          </button>
        </>
      ) : (
        <form
          ref={form}
          onSubmit={(e) => {
            e.preventDefault()
            void submit()
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
              e.preventDefault()
              form.current?.requestSubmit()
            }
          }}
          aria-busy={pending}
        >
          <header className="dialog-title row spread">
            <span className="row">
              <LockKeyhole size={15} />
              Notas e lembretes
            </span>
            <button
              className="icon"
              aria-label="Fechar"
              type="button"
              disabled={pending}
              onClick={dismiss}
            >
              <X size={16} />
            </button>
          </header>
          <fieldset className="editor-body" disabled={pending}>
            <p className="eyebrow">
              {ref.kind === 'plan'
                ? 'Previsão ' + ref.id + ' · Plano de ' + date(ref.edition)
                : (ref.kind === 'prr' ? 'PRR' : 'Portugal 2030') + ' · ' + ref.id}
            </p>
            <h2>{ref.title || ref.id}</h2>
            <div className="row spread">
              <label htmlFor="private-note">Nota privada</label>
              <span className="row small">
                {note && (
                  <button className="link" type="button" onClick={() => updateNote('')}>
                    Limpar nota
                  </button>
                )}
                {note.length} / {maxNote}
              </span>
            </div>
            <textarea
              id="private-note"
              maxLength={maxNote}
              value={note}
              rows={5}
              spellCheck={false}
              autoComplete="off"
              placeholder="Contactos, documentos a pedir, próximos passos…"
              onChange={(e) => updateNote(e.target.value)}
            />
            <div className="row spread">
              <span className="row">
                <Bell size={15} /> Lembretes
              </span>
              <button
                className="link"
                type="button"
                disabled={times.length >= maxReminders}
                onClick={add}
              >
                <Plus size={15} />
                Adicionar lembrete
              </button>
            </div>
            {times.map(({ text: time }, i) => {
              const due = time && new Date(time) <= now
              const change = (value: string) =>
                setTimes(times.map((old, j) => (j === i ? { text: value } : old)))
              return (
                <div key={i} className="row reminder-row">
                  <input
                    type="datetime-local"
                    value={time}
                    aria-label={'Data e hora do lembrete ' + (i + 1)}
                    required
                    onChange={(e) => change(e.target.value)}
                  />
                  <select
                    className="control"
                    aria-label={'Atalho do lembrete ' + (i + 1)}
                    value=""
                    onChange={(e) => change(e.target.value)}
                  >
                    <option value="" disabled>
                      {due ? 'Adiar para…' : 'Atalhos'}
                    </option>
                    {shortcuts
                      .filter((s) => s.value > localMinute(now))
                      .map((s) => (
                        <option key={s.label} value={s.value}>
                          {s.label}
                        </option>
                      ))}
                  </select>
                  <button
                    type="button"
                    className="icon"
                    title={due ? 'Concluir' : 'Remover'}
                    aria-label={(due ? 'Concluir' : 'Remover') + ' lembrete ' + (i + 1)}
                    onClick={() => setTimes(times.filter((_, j) => i !== j))}
                  >
                    {due ? <Check size={16} /> : <Trash2 size={15} />}
                  </button>
                </div>
              )
            })}
            <p className="small">
              Hora local. Com o nifrs fechado, os lembretes aparecem ao voltar a abrir.
            </p>
          </fieldset>
          {error && (
            <p className="feedback" role="alert">
              {error}
            </p>
          )}
          <footer className="row">
            {confirm && dirty ? (
              <>
                <span className="small" role="alert">
                  Alterações por guardar
                </span>
                <button className="link" disabled={pending} type="button" onClick={close}>
                  Descartar
                </button>
                <button
                  className="control"
                  disabled={pending}
                  type="button"
                  onClick={() => ask(false)}
                >
                  Continuar a editar
                </button>
              </>
            ) : (
              <>
                <span className="small">Só neste computador</span>
                <button className="control" disabled={pending} type="button" onClick={close}>
                  Cancelar
                </button>
              </>
            )}
            <button className="primary" disabled={pending} type="submit">
              Guardar
            </button>
          </footer>
        </form>
      )}
    </dialog>
  )
}
