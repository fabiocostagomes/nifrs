import { useState } from 'react'
import { ChevronRight, ChevronLeft, ArrowUpRight, UsersRound, FileSpreadsheet } from 'lucide-react'
import { count, date, matches, money } from './model'
import { compareBeneficiaries, readBeneficiaries, type Recurrence } from './recurrence'
import { StoreMembers } from './book-editor'
import { callOperations } from './operations'
import {
  SearchBox,
  useQuery,
  Toggle,
  useTask,
  useDesk,
  Notice,
  type Destination,
  type Navigate,
} from './shared'
import type { Forecast } from './types'

export function RecurringLink({
  item,
  published,
  open,
}: {
  item: Forecast
  published: string | null
  open: Navigate
}) {
  const [attempt, retry] = useState(0)
  const { value, error } = useQuery(
    JSON.stringify([item.id, published, attempt]),
    () => compareBeneficiaries(item.historico, published, window.nifrs.call),
    140,
  )
  if (error)
    return (
      <p className="feedback" role="status">
        {error}{' '}
        <button className="link" onClick={() => retry(attempt + 1)}>
          Tentar novamente
        </button>
      </p>
    )
  return (
    <button
      className="recurring-link"
      aria-haspopup="dialog"
      disabled={!value}
      onClick={() =>
        value && open({ type: 'recurring', id: item.id, title: item.designacao, report: value })
      }
    >
      <UsersRound size={16} />
      Beneficiários recorrentes
      <strong>{value ? count(value.recurring) + ' de ' + count(value.rows.length) : '…'}</strong>
      <ChevronRight size={15} />
    </button>
  )
}

export function useBeneficiaryPage<T>(items: T[], key: string) {
  const [page, set] = useState({ key, index: 0 })
  const size = 50
  const pages = Math.ceil(items.length / size)
  const index = page.key === key ? Math.max(0, Math.min(pages - 1, page.index)) : 0
  const move = (index: number) => set({ key, index })
  const controls = pages > 1 && (
    <div className="row beneficiary-page">
      <span className="muted">
        {count(1 + index * size)}–{count(Math.min((index + 1) * size, items.length))} de{' '}
        {count(items.length)}
      </span>
      <button
        className="icon"
        aria-label="Página anterior de beneficiários"
        disabled={index === 0}
        onClick={() => move(index - 1)}
      >
        <ChevronLeft size={15} />
      </button>
      <select
        className="control"
        aria-label="Página de beneficiários"
        value={index}
        onChange={(e) => move(Number(e.target.value))}
      >
        {Array.from({ length: pages }, (_, i) => (
          <option key={i} value={i}>
            {i + 1} / {pages}
          </option>
        ))}
      </select>
      <button
        className="icon"
        aria-label="Página seguinte de beneficiários"
        disabled={index + 1 === pages}
        onClick={() => move(index + 1)}
      >
        <ChevronRight size={15} />
      </button>
    </div>
  )
  return { pageRows: items.slice(index * size, (index + 1) * size), controls }
}

export function paired(left: string, right: string): Extract<Destination, { type: 'pair' }> {
  return { type: 'pair', id: left + '|' + right, codes: [left, right] }
}

export function Pair({
  entry,
  open,
}: {
  entry: Extract<Destination, { type: 'pair' }>
  open: Navigate
}) {
  const { value, error } = useQuery(entry.id, () =>
    readBeneficiaries(entry.codes, window.nifrs.call),
  )
  if (!value) return <Notice error={error} />
  return <Recurring report={value} open={open} />
}

export function Recurring({
  forecast,
  report,
  open,
}: {
  forecast?: { id: string; title: string }
  report: Recurrence
  open: Navigate
}) {
  const { rows, codes, published, recurring, unidentified, source, calls, zeroes } = report
  const { visit } = useDesk()
  const task = useTask()
  const [metric, show] = useState<'operations' | 'amounts'>('operations')
  const amounts = metric === 'amounts'
  const prr = source === 'prr'
  const [filter, select] = useState(recurring ? 'recurring' : 'all')
  const [query, search] = useState('')
  const years = codes.map((c) => (prr ? c.split('/').at(-1) : c.split('-')[1]))
  const labels = years[0] === years[1] ? codes : years
  const groups =
    codes.length === 2
      ? [
          { key: 'first', label: 'Só ' + labels[0] },
          { key: 'recurring', label: forecast ? 'Nas duas edições' : 'Nos dois avisos' },
          { key: 'last', label: 'Só ' + labels[1] },
        ]
      : [
          { key: 'single', label: 'Só uma edição' },
          { key: 'recurring', label: 'Em duas ou mais edições' },
        ]
  const segments = groups.map((group) => ({
    ...group,
    total: rows.filter((row) => row.group === group.key).length,
  }))
  const visible = rows.filter(
    (row) =>
      (filter === 'all' || row.group === filter) &&
      (!query || matches(row.nif + ' ' + row.name, query)),
  )
  const key = JSON.stringify([filter, query])
  const { pageRows, controls } = useBeneficiaryPage(visible, key)
  const exportRows = () =>
    task.start(async () => {
      if (
        await window.nifrs.exportBeneficiaries(
          report,
          visible.map((row) => row.nif),
        )
      )
        return (
          'CSV guardado · ' +
          count(visible.length) +
          ' ' +
          (visible.length === 1 ? 'entidade.' : 'entidades.')
        )
    })
  const totalLabel = amounts
    ? prr
      ? 'Contratado por beneficiário final'
      : 'Aprovado por entidade'
    : forecast
      ? 'Operações por edição'
      : 'Operações por aviso'
  return (
    <div className="recurrence" data-long-list={rows.length > 8}>
      <p className="eyebrow">
        {prr ? 'PRR' : 'Portugal 2030'} ·{' '}
        {forecast ? 'Previsão ' + forecast.id : 'Comparação de avisos'} · Aprovações de{' '}
        {date(published)}
      </p>
      {forecast ? (
        <>
          <h2>{forecast.title}</h2>
          <p className="muted">
            {count(codes.length)} edições com a mesma designação e os mesmos programas.{' '}
            {!recurring && rows.length ? 'Não há NIFs em comum.' : 'Cada NIF conta uma vez.'}
          </p>
        </>
      ) : (
        <>
          <div className="pair-heading">
            {calls.map((c) => (
              <div key={c.codigo}>
                <button className="link" onClick={() => open({ type: 'call', id: c.codigo })}>
                  {c.codigo}
                  <ArrowUpRight size={14} />
                </button>
                <strong>{c.designacao}</strong>
                <span>
                  {count(c.total_entidades)} entidades · {count(c.total_operacoes)} operações
                </span>
                <span>Mediana por operação · {money(c.median)}</span>
              </div>
            ))}
          </div>
          <p className="muted">
            {prr ? 'Só beneficiários finais. ' : ''}O cruzamento usa o NIF. As condições dos avisos
            podem ser diferentes.
          </p>
        </>
      )}
      {unidentified.length > 0 && (
        <p className="subtle">
          Há operações sem beneficiário identificado em {unidentified.join(', ')}.
        </p>
      )}
      {!rows.length ? (
        <p className="muted">Sem beneficiários identificados nestas edições.</p>
      ) : (
        <>
          <div className="participation-bar" aria-hidden="true">
            {segments.map(
              ({ key, total }) =>
                total > 0 && <span key={key} className={key} style={{ flex: total }} />,
            )}
          </div>
          <div className="participation-groups" role="group" aria-label="Participação por edição">
            {segments.map(({ key, total, label }) => (
              <button
                key={key}
                aria-pressed={filter === key}
                disabled={!total}
                onClick={() => {
                  select(key)
                  task.clear()
                }}
              >
                <span className={key} />
                {label} <strong>{count(total)}</strong>
              </button>
            ))}
            <button
              aria-pressed={filter === 'all'}
              onClick={() => {
                select('all')
                task.clear()
              }}
            >
              Todas <strong>{count(rows.length)}</strong>
            </button>
          </div>
          <div className="row compare-call-actions">
            <Toggle
              label="Valores por aviso"
              value={metric}
              change={show}
              options={{ operations: 'Operações', amounts: 'Montantes' }}
            />
            <SearchBox
              small
              hint="Filtrar por NIF ou nome"
              value={query}
              change={(q) => {
                search(q)
                task.clear()
              }}
            />
            {visible.length > 0 && <StoreMembers key={key} parties={visible} compact />}
            <button
              className="control"
              disabled={task.pending || !visible.length}
              onClick={exportRows}
              title="Guardar todas as páginas desta seleção"
              aria-label="Exportar beneficiários em CSV"
            >
              <FileSpreadsheet size={15} />
              CSV
            </button>
          </div>
          {task.feedback}
          {amounts && zeroes.length > 0 && (
            <p className="caution">
              <span>
                {zeroes.join(', ')} · A fonte regista 0 € para todas as entidades. O valor da
                operação não foi repartido pelos NIFs.
              </span>
            </p>
          )}
          <div className="row spread beneficiary-count">
            <h3 aria-live="polite">
              {count(visible.length)} {visible.length === 1 ? 'entidade' : 'entidades'} ·{' '}
              {totalLabel}
            </h3>
            {controls}
          </div>
          {visible.length ? (
            <table aria-label={amounts ? totalLabel : 'Operações por entidade e edição'}>
              <thead>
                <tr>
                  <th>Entidade</th>
                  <th>NIF</th>
                  {codes.map((code) => (
                    <th key={code} className="num">
                      <button className="link" onClick={() => open({ type: 'call', id: code })}>
                        {code} <ArrowUpRight size={13} />
                      </button>
                    </th>
                  ))}
                  <th />
                </tr>
              </thead>
              <tbody>
                {pageRows.map(({ nif, name, operations, amounts: values }) => (
                  <tr
                    className="action-row"
                    key={nif}
                    onClick={() => open({ type: 'profile', id: nif })}
                  >
                    <td>
                      <button className="record-link">{name || nif}</button>
                    </td>
                    <td className="nowrap">{nif}</td>
                    {operations.map((n, i) => (
                      <td key={codes[i]} className={n ? 'num' : 'num muted'}>
                        {n ? (
                          <button
                            className="link"
                            aria-label={'Ver operações de ' + nif + ' em ' + codes[i]}
                            onClick={(event) => {
                              event.stopPropagation()
                              visit('operations', callOperations(calls[i], nif))
                            }}
                          >
                            {amounts ? money(values[i]) : count(n)}
                          </button>
                        ) : (
                          '—'
                        )}
                      </td>
                    ))}
                    <td className="action-cell">
                      <ChevronRight size={15} />
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          ) : (
            <p className="muted">Nenhuma entidade para este filtro.</p>
          )}
        </>
      )}
    </div>
  )
}
