import { useState } from 'react'
import { ChevronLeft, ChevronRight, FileSpreadsheet, RefreshCw } from 'lucide-react'
import { Choice, EntityLink, Notice, OperationLink, useDesk, useQuery, useTask } from './shared'
import { count, money } from './model'
import {
  asCents,
  changeSources,
  changeKinds,
  changeTarget,
  fieldDelta,
  fieldName,
  formatField,
  pageSize,
} from './change-history'
import type { ChangeFilter } from './change-history'
import type { Change } from './types'

const local = new Intl.DateTimeFormat('pt-PT', { dateStyle: 'medium', timeStyle: 'short' })
function moment(input: string | null) {
  const instant = input ? Date.parse(input) : NaN
  return Number.isFinite(instant) ? local.format(instant) : '—'
}

function ChangeFields({ item }: { item: Change }) {
  const before = item.previous ?? []
  const after = item.current
  const keys = Array.from(new Set([...before, ...after].flatMap((row) => Object.keys(row)))).filter(
    (key) => [...before, ...after].some((row) => row[key] != null),
  )
  if (!keys.length) return <p className="muted">Sem valores publicados.</p>
  // Uma chave pode agrupar parcelas sem identificador estável. Não ordenar
  // colunas em separado nem emparelhar linhas de duas edições pela posição.
  if (before.length > 1 || after.length > 1)
    return (
      <>
        <p className="muted">
          Parcelas da mesma referência. A fonte não identifica cada parcela entre edições.
        </p>
        <div className="change-lines">
          <table>
            <thead>
              <tr>
                <th>Leitura</th>
                {keys.map((k) => (
                  <th key={k}>{fieldName(k)}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              {[before, after].map((rows, index) =>
                rows.map((row, i) => (
                  <tr key={index + '-' + i}>
                    <td>
                      {index === 0 ? 'Antes' : 'Agora'} · {i + 1}
                    </td>
                    {keys.map((k) => (
                      <td key={k}>{formatField(k, row[k])}</td>
                    ))}
                  </tr>
                )),
              )}
            </tbody>
          </table>
        </div>
      </>
    )
  return (
    <table>
      <thead>
        <tr>
          <th>Campo</th>
          {before.length > 0 && <th>Antes</th>}
          <th>Agora</th>
        </tr>
      </thead>
      <tbody>
        {keys.map((k) => {
          const a = before[0]?.[k],
            b = after[0]?.[k]
          const delta = fieldDelta(k, a, b)
          return (
            <tr key={k}>
              <td>{fieldName(k)}</td>
              {before.length > 0 && <td>{formatField(k, a)}</td>}
              <td>
                {a !== b ? <strong>{formatField(k, b)}</strong> : formatField(k, b)}
                {delta && <span className="muted"> · {delta}</span>}
              </td>
            </tr>
          )
        })}
      </tbody>
    </table>
  )
}

function ChangeRow({ item, name, amount }: { item: Change; name: string; amount: number | null }) {
  const { visit } = useDesk()
  const [expanded, show] = useState(false)
  const target = changeTarget(item)
  return (
    <details className="change" onToggle={(e) => show(e.currentTarget.open)}>
      <summary>
        <ChevronRight size={15} />
        <span className="change-key">
          <span className="muted">{moment(item.detected_at)}</span> · {name}
          <span className="change-ref">
            <strong>{changeKinds[item.kind] ?? item.kind}</strong> ·{' '}
            {changeSources[item.source] ?? item.source}
            {item.key !== item.nif && ' · ' + target.label}
          </span>
        </span>
        {amount != null && <span className="change-amount">Ref. {money(amount / 100)}</span>}
      </summary>
      {expanded && (
        <>
          <div className="row change-info">
            <EntityLink nif={item.nif}>Ficha · {item.nif}</EntityLink>
            {target.project && <OperationLink code={target.project} nif={item.nif} />}
            {target.contract && (
              <button
                className="link"
                onClick={() => visit('contracts', 'contract:' + target.contract)}
              >
                Contrato #{target.contract}
              </button>
            )}
            <span className="muted">Base local · {moment(item.snapshot)}</span>
          </div>
          <ChangeFields item={item} />
        </>
      )}
    </details>
  )
}

export function Changes({ initial }: { initial: string }) {
  const { watched, updateWatch } = useDesk()
  const [filter, set] = useState({ nif: initial, days: 30, source: '', kind: '', offset: 0 })
  const [input, edit] = useState('')
  const minimum = asCents(input)
  const [revision, reload] = useState(0)
  const task = useTask()
  const sync = useQuery(String(revision), async () => {
    const result = await window.nifrs.syncWatch()
    updateWatch()
    return result
  })
  const q: ChangeFilter = { ...filter, minimum: minimum ?? 0 }
  const key = JSON.stringify([q, minimum, revision, !!sync.value])
  const { value, error } = useQuery(
    key,
    async () => (sync.value && minimum != null ? window.nifrs.changes(q) : null),
    input ? 200 : 0,
  )
  function apply(patch: Partial<typeof filter>) {
    task.clear()
    set((prev) => ({ ...prev, offset: 0, ...patch }))
  }
  const total = value?.summary.total ?? 0
  const last = q.offset + (value?.changes.length ?? 0)
  const names = new Map(value?.summary.groups.map((g) => [g.nif, g.name]))
  const filtered = !!(q.source || q.kind || q.nif || input)
  return (
    <>
      <div className="toolbar history-tools">
        <Choice
          label="Entidade acompanhada"
          value={filter.nif}
          options={{
            '': 'Todas as entidades',
            ...Object.fromEntries(watched.value?.map((e) => [e.nif, e.name + ' · ' + e.nif]) ?? []),
          }}
          change={(nif) => apply({ nif })}
        />
        <Choice
          label="Período"
          value={String(filter.days)}
          options={{ 7: '7 dias', 30: '30 dias', 90: '90 dias', 365: '1 ano' }}
          change={(v) => apply({ days: +v })}
        />
        <button
          className="control"
          disabled={!sync.value && !sync.error}
          onClick={() => {
            apply({})
            reload((v) => v + 1)
          }}
        >
          <RefreshCw size={14} />
          Sincronizar
        </button>
        <button
          className="control"
          disabled={!value || !total || task.pending}
          title="Uma linha por NIF, fonte e tipo em todo o período selecionado"
          onClick={() =>
            task.start(async () => {
              if (value && (await window.nifrs.exportChanges(q, value.summary)))
                return 'Resumo guardado · ' + count(total) + ' alterações.'
            })
          }
        >
          <FileSpreadsheet size={15} />
          Resumo CSV
        </button>
        <div className="history-filters row">
          <Choice
            label="Fonte da alteração"
            value={q.source}
            options={{ '': 'Todas as fontes', ...changeSources }}
            change={(source) => apply({ source })}
          />
          <Choice
            label="Tipo de alteração"
            value={q.kind}
            options={{ '': 'Todos os tipos', ...changeKinds }}
            change={(kind) => apply({ kind })}
          />
          <label>
            Mínimo €
            <input
              className="control"
              inputMode="decimal"
              aria-label="Montante de referência mínimo"
              placeholder="0,00"
              maxLength={24}
              aria-invalid={minimum === null}
              value={input}
              onChange={(e) => {
                edit(e.target.value)
                apply({})
              }}
            />
          </label>
          {filtered && (
            <button
              className="link"
              onClick={() => {
                edit('')
                apply({ source: '', kind: '', nif: '' })
              }}
            >
              Limpar filtros
            </button>
          )}
        </div>
      </div>
      {task.feedback}
      {minimum === null ? (
        <Notice>Indica um montante positivo ou zero, com até duas casas decimais.</Notice>
      ) : !value ? (
        <Notice error={sync.error || error} />
      ) : !total ? (
        <Notice>Sem novidades detetadas neste período.</Notice>
      ) : (
        <>
          <div className="row spread history-count">
            <span role="status">
              {count(total)} {total === 1 ? 'alteração' : 'alterações'} · {count(names.size)}{' '}
              {names.size === 1 ? 'entidade' : 'entidades'}
            </span>
            {(total > pageSize || q.offset > 0) && (
              <div className="row">
                <button
                  className="icon"
                  aria-label="Alterações anteriores"
                  disabled={!q.offset}
                  onClick={() => apply({ offset: Math.max(0, q.offset - pageSize) })}
                >
                  <ChevronLeft size={17} />
                </button>
                {value.changes.length
                  ? count(q.offset + 1) + '–' + count(last) + ' de ' + count(total)
                  : 'Sem resultados nesta página'}
                <button
                  className="icon"
                  aria-label="Mais alterações"
                  disabled={last >= total}
                  onClick={() => apply({ offset: last })}
                >
                  <ChevronRight size={17} />
                </button>
              </div>
            )}
          </div>
          <div className="page-scroll change-list" key={key}>
            <p className="muted">
              Por data de deteção local. A referência usa o maior montante atual escolhido por
              registo. No PT2020 e MAR, aplica-se à operação inteira.
            </p>
            {value.changes.map((item, i) => (
              <ChangeRow
                key={i}
                item={item}
                name={names.get(item.nif) || item.nif}
                amount={value.amounts[i]}
              />
            ))}
          </div>
        </>
      )}
    </>
  )
}
