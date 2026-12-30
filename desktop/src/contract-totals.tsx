import { useLayoutEffect, useRef, useEffect, useState } from 'react'
import { ChartColumn, Download, X } from 'lucide-react'
import { count, date, money } from './model'
import { Notice, useQuery, useTask } from './shared'
import type { ContractFilter } from './types'

export function ContractTotals({
  filter,
  close,
  narrow,
}: {
  filter: ContractFilter
  close: () => void
  narrow: (from: string, to: string) => void
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  const task = useTask()
  const [progress, setProgress] = useState(0)
  useEffect(() => {
    if (!task.pending) return
    function busy(e: BeforeUnloadEvent) {
      e.preventDefault()
    }
    window.addEventListener('beforeunload', busy)
    const stop = window.nifrs.onContractProgress(setProgress)
    return () => {
      stop()
      window.removeEventListener('beforeunload', busy)
    }
  }, [task.pending])
  const data = useQuery(JSON.stringify(filter), () => window.nifrs.contractTotals(filter))
  const rows = data.value ?? []
  const total = rows.reduce((n, x) => n + x.count, 0)
  const priced = rows.reduce((n, x) => n + x.priced, 0)
  const amount = rows.reduce((n, x) => n + (x.value ?? 0), 0)
  const notices = filter.mode === 'notices'
  const field = notices
    ? 'Prazo para propostas'
    : filter.mode === 'ending'
      ? 'Fim estimado'
      : 'Publicação'
  const description = [
    filter.announcement && 'Anúncio #' + filter.announcement,
    filter.buyer && 'Comprador ' + filter.buyer,
    filter.supplier && 'Fornecedor ' + filter.supplier,
    filter.cpv && 'CPV ' + filter.cpv,
    filter.text && '«' + filter.text + '»',
    filter.from && 'Desde ' + date(filter.from),
    filter.to && 'Até ' + date(filter.to),
  ]
    .filter(Boolean)
    .join(' · ')
  function download() {
    setProgress(0)
    void task.start(async () => {
      const saved = await window.nifrs.exportContracts(filter, total)
      return saved
        ? 'CSV guardado com ' + count(saved) + (saved === 1 ? ' registo.' : ' registos.')
        : 'Exportação cancelada.'
    })
  }
  function choose(year: string) {
    const from = year + '-01-01',
      to = year + '-12-31'
    narrow(filter.from > from ? filter.from : from, filter.to && filter.to < to ? filter.to : to)
    close()
  }
  return (
    <dialog
      className="contract-totals"
      ref={ref}
      aria-label="Totais da pesquisa"
      onCancel={(e) => {
        e.preventDefault()
        if (!task.pending) close()
      }}
    >
      <header className="dialog-title row spread">
        <span className="row">
          <ChartColumn size={15} />
          Portal BASE · Totais da pesquisa
        </span>
        <button className="icon" aria-label="Fechar" disabled={task.pending} onClick={close}>
          <X size={15} />
        </button>
      </header>
      {!data.value ? (
        <Notice error={data.error} />
      ) : (
        <div className="totals-body">
          <h2>
            {count(total)}{' '}
            {notices
              ? total === 1
                ? 'anúncio'
                : 'anúncios'
              : total === 1
                ? 'contrato'
                : 'contratos'}{' '}
            · {priced ? money(amount) : 'Sem preço disponível'}
          </h2>
          <p className="muted">
            {field} · {description || 'Todos os registos desta edição'}
          </p>
          {total > 0 && (
            <>
              <table aria-label="Totais anuais">
                <thead>
                  <tr>
                    <th>Ano</th>
                    <th className="num">Registos</th>
                    <th className="num">Com preço</th>
                    <th className="num">Mínimo</th>
                    <th className="num">Máximo</th>
                    <th className="num">Total</th>
                  </tr>
                </thead>
                <tbody>
                  {rows.map((row) => (
                    <tr key={row.year ?? 'none'}>
                      <td>
                        {row.year ? (
                          <button
                            className="link"
                            disabled={task.pending}
                            title="Restringir a pesquisa a este ano"
                            onClick={() => choose(row.year!)}
                          >
                            {row.year}
                          </button>
                        ) : (
                          'Sem data'
                        )}
                      </td>
                      <td className="num">{count(row.count)}</td>
                      <td className="num">{count(row.priced)}</td>
                      <td className="num">{money(row.lowest)}</td>
                      <td className="num">{money(row.highest)}</td>
                      <td className="num">{money(row.value)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <p className="small">
                {notices
                  ? 'Valores do preço base dos anúncios.'
                  : 'Valores contratuais iniciais. Cada contrato conta uma vez, mesmo com várias partes ou categorias CPV.'}{' '}
                {priced < total && 'A soma inclui apenas registos com preço conhecido. '}A pesquisa
                abrange todas as páginas. Seleciona o ano para filtrar.
              </p>
              <footer className="row spread">
                {task.pending ? (
                  <>
                    <span className="row">
                      <progress value={progress} max={total} aria-label="Exportação de registos" />{' '}
                      {count(progress)} de {count(total)}
                    </span>
                    <button
                      className="control"
                      onClick={() => void window.nifrs.cancelContractsExport()}
                    >
                      Cancelar exportação
                    </button>
                  </>
                ) : (
                  <>
                    {task.feedback || (
                      <p className="small">
                        O CSV inclui os NIFs e nomes das partes identificadas.
                      </p>
                    )}
                    <button className="control" onClick={download}>
                      <Download size={15} />
                      Exportar CSV
                    </button>
                  </>
                )}
              </footer>
            </>
          )}
        </div>
      )}
    </dialog>
  )
}
