import { useLayoutEffect, useRef, type ReactNode } from 'react'
import { Download, X } from 'lucide-react'
import { count } from './model'
import { useTask } from './shared'
import { useExport } from './use-export'

export function ExportDialog({
  children,
  title,
  total,
  submit,
  close,
}: {
  children: ReactNode
  title: string
  total: number
  submit: () => Promise<number | null>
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
  function save() {
    reset()
    void task.start(async () => {
      const saved = await submit()
      return saved
        ? 'CSV guardado com ' + count(saved) + (saved === 1 ? ' linha.' : ' linhas.')
        : 'Exportação cancelada.'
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
        {task.feedback}
        <footer className="row spread">
          {task.pending ? (
            <>
              <span className="row">
                <progress value={progress} max={total} aria-label={title} />
                {count(progress)} de {count(total)}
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
              <button className="control" onClick={save}>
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
