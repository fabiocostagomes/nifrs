import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { CalendarPlus, Download, X } from 'lucide-react'
import { count } from './model'
import { useTask } from './shared'
import { useExport } from './use-export'

export function ExportDialog({
  children,
  title,
  total,
  submit,
  calendar,
  close,
}: {
  children: ReactNode
  title: string
  total: number
  submit: () => Promise<number | null>
  calendar?: { count: number; submit: () => Promise<number | null> }
  close: () => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  const task = useTask()
  const { progress, reset } = useExport(task.pending)
  const [size, setSize] = useState(total)
  function save(ics = false) {
    reset()
    const dates = ics ? calendar : undefined
    setSize(dates?.count ?? total)
    void task.start(async () => {
      const saved = await (dates ? dates.submit() : submit())
      if (!saved) return 'Exportação cancelada.'
      return dates
        ? 'Calendário guardado com ' + count(saved) + (saved === 1 ? ' evento.' : ' eventos.')
        : 'CSV guardado com ' + count(saved) + (saved === 1 ? ' linha.' : ' linhas.')
    })
  }
  return (
    <dialog
      ref={ref}
      className="project-export"
      aria-label={title}
      onCancel={(e) => {
        e.preventDefault()
        if (!task.pending) close()
      }}
    >
      <header className="dialog-title row spread">
        <span className="row">
          <Download size={15} />
          {title}
        </span>
        <button className="icon" aria-label="Fechar" disabled={task.pending} onClick={close}>
          <X size={15} />
        </button>
      </header>
      <div className="totals-body">
        {children}
        {calendar && (
          <p className="caption-note">
            O calendário inclui {count(calendar.count)}{' '}
            {calendar.count === 1 ? 'projeto' : 'projetos'} da seleção. Cada previsão ocupa um dia,
            sem alertas. Inclui apenas o programa, a referência e as datas.
            {calendar.count > 1000 &&
              ' Para um calendário mais pequeno, limita o período ou escolhe um NIF.'}
          </p>
        )}
        {task.feedback}
        <footer className="row spread">
          {task.pending ? (
            <>
              <span className="row">
                <progress value={progress} max={size} aria-label={title} />
                {count(progress)} de {count(size)}
              </span>
              <button className="link" onClick={() => void window.nifrs.cancelExport()}>
                Cancelar exportação
              </button>
            </>
          ) : (
            <>
              <button className="link" onClick={close}>
                Voltar
              </button>
              {calendar && (
                <button className="control" onClick={() => save(true)}>
                  <CalendarPlus size={14} />
                  Guardar calendário
                </button>
              )}
              <button className="control" onClick={() => save()}>
                <Download size={14} />
                Guardar CSV
              </button>
            </>
          )}
        </footer>
      </div>
    </dialog>
  )
}
