import { actLabels, dueLabels, trailLabels } from './proposals'
import { deadlineLabels } from './deadlines'
import { bookCaption } from './book-contracts'
import { useExport } from './use-export'
import { useLayoutEffect, useRef, useState } from 'react'
import { CalendarDays, ChartColumn, Download, X } from 'lucide-react'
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
  const { progress, reset } = useExport(task.pending)
  const data = useQuery(JSON.stringify(filter), () => window.nifrs.contractTotals(filter))
  const rows = data.value ?? []
  const total = rows.reduce((n, x) => n + x.count, 0)
  const priced = rows.reduce((n, x) => n + x.priced, 0)
  const amount = rows.reduce((n, x) => n + (x.value ?? 0), 0)
  const notices = filter.mode === 'notices'
  const dated = rows.reduce((n, x) => n + (x.dated ?? 0), 0)
  const review = rows.reduce((n, x) => n + (x.review ?? 0), 0)
  const linked = notices && rows.some((r) => r.excluded !== undefined)
  const excluded = rows.reduce((n, x) => n + (x.excluded ?? 0), 0)
  const eligible = dated - excluded
  const [calendar, setCalendar] = useState(false)
  const length = calendar ? eligible : total
  const field = notices
    ? 'Prazo para propostas'
    : filter.mode === 'ending'
      ? 'Fim estimado'
      : 'Publicação'
  const description = [
    filter.mode === 'ending' && deadlineLabels[filter.deadline ?? 'initial'],
    filter.book && (notices ? 'Carteira · compradores' : 'Carteira · ' + bookCaption(filter.book)),
    notices && filter.act && filter.act !== 'all' && actLabels[filter.act],
    notices && filter.due && filter.due !== 'all' && dueLabels[filter.due],
    notices && filter.trail && filter.trail !== 'all' && trailLabels[filter.trail],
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
  function download(ics = false) {
    setCalendar(ics)
    reset()
    void task.start(async () => {
      const saved = await window.nifrs.exportContracts(
        filter,
        ics ? eligible : total,
        ics ? 'ics' : undefined,
      )
      if (!saved) return 'Exportação cancelada.'
      if (ics) return 'Calendário guardado · ' + count(saved) + (saved === 1 ? ' data.' : ' datas.')
      return 'CSV guardado com ' + count(saved) + (saved === 1 ? ' registo.' : ' registos.')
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
            {filter.mode === 'ending' && ' · Preços contratuais iniciais'}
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
              {notices && (
                <p className="muted">
                  Cada ato conta uma vez. Há {count(dated)} com datas coerentes, {count(review)} a
                  confirmar e {count(total - dated - review)} sem prazo. Um prazo publicado não
                  garante que o procedimento esteja aberto.{' '}
                  {linked
                    ? excluded > 0 && (
                        <>
                          O calendário exclui {count(excluded)} com ato posterior ou ligação por
                          confirmar.
                        </>
                      )
                    : 'Esta edição não permite verificar atos posteriores.'}
                </p>
              )}
              {eligible > 0 && (
                <p className="small">
                  Calendário · {count(eligible)}{' '}
                  {eligible === 1 ? 'evento provisório' : 'eventos provisórios'} de dia inteiro, sem
                  alertas
                  {notices
                    ? '. Exclui datas a confirmar e anúncios sem prazo. Confirma a hora nas peças.'
                    : '. Datas estimadas, sem confirmação de fecho.'}
                </p>
              )}
              <footer className="row spread">
                {task.pending ? (
                  <>
                    <span className="row">
                      <progress value={progress} max={length} aria-label="Exportação de registos" />{' '}
                      {count(progress)} de {count(length)}
                    </span>
                    <button className="control" onClick={() => void window.nifrs.cancelExport()}>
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
                    <div className="row">
                      {eligible > 0 && (
                        <button className="control" onClick={() => download(true)}>
                          <CalendarDays size={15} />
                          Guardar calendário
                        </button>
                      )}
                      <button className="control" onClick={() => download()}>
                        <Download size={15} />
                        Exportar CSV
                      </button>
                    </div>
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
