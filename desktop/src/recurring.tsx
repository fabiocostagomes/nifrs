import { useState } from 'react'
import { ChevronRight, ArrowUpRight, UsersRound } from 'lucide-react'
import { count, date, matches } from './model'
import { compareBeneficiaries } from './recurrence'
import { SearchBox, useQuery, type Destination, type Navigate } from './shared'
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

export function Recurring({
  entry,
  open,
}: {
  entry: Extract<Destination, { type: 'recurring' }>
  open: Navigate
}) {
  const { rows, codes, published, recurring, unidentified } = entry.report
  const [filter, select] = useState(recurring ? 'recurring' : 'all')
  const [query, search] = useState('')
  const years = codes.map((c) => c.split('-')[1])
  const labels = years[0] === years[1] ? codes : years
  const groups =
    codes.length === 2
      ? [
          { key: 'first', label: 'Só ' + labels[0] },
          { key: 'recurring', label: 'Nas duas edições' },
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
  return (
    <div className="recurrence" data-long-list={rows.length > 8}>
      <p className="eyebrow">
        Portugal 2030 · Previsão {entry.id} · Aprovações de {date(published)}
      </p>
      <h2>{entry.title}</h2>
      <p className="muted">
        {count(codes.length)} edições com a mesma designação e os mesmos programas.{' '}
        {!recurring && rows.length ? 'Não há NIFs em comum.' : 'Cada NIF conta uma vez.'}
      </p>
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
                onClick={() => select(key)}
              >
                <span className={key} />
                {label} <strong>{count(total)}</strong>
              </button>
            ))}
            <button aria-pressed={filter === 'all'} onClick={() => select('all')}>
              Todas <strong>{count(rows.length)}</strong>
            </button>
          </div>
          <div className="row spread">
            <h3 aria-live="polite">
              {count(visible.length)} {visible.length === 1 ? 'entidade' : 'entidades'} · Operações
              por edição
            </h3>
            <SearchBox small hint="Filtrar por NIF ou nome" value={query} change={search} />
          </div>
          {visible.length ? (
            <table aria-label="Operações por entidade e edição">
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
                {visible.map(({ nif, name, operations }) => (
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
                        {n ? count(n) : '—'}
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
