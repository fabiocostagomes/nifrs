import { CompletionButton, CompletionControls, completionCaption } from './completion-controls'
import { review } from './completion'
import { useState } from 'react'
import { ChevronLeft, ChevronRight, Download, X } from 'lucide-react'
import { count, date, money } from './model'
import { Choice, Notice, PageTitle, SearchBox, Toggle, useDesk, useQuery } from './shared'
import { ExportDialog } from './export-dialog'
import { fundingNames } from './participations'
import type { Call, ProjectSource, ProjectsFilter, ProjectResults } from './types'

const names: Record<ProjectSource, string> = {
  pt2030: 'Portugal 2030',
  prr: 'PRR',
  earlier: 'PT e MAR 2020',
}
export const entityOperations = (source: ProjectSource, nif: string, role = '') =>
  JSON.stringify({ source, nif, role })
export const callOperations = (
  call: Pick<Call, 'fonte' | 'codigos_origem' | 'codigo'>,
  nif = '',
  activity?: string,
) =>
  JSON.stringify({
    source: call.fonte,
    calls: call.codigos_origem ?? [call.codigo],
    activity,
    nif,
    role: call.fonte === 'prr' && nif ? 'Beneficiário Final' : '',
  })

const activityName = (code?: string) =>
  code === 'missing' ? 'Sem atividade identificada' : code ? 'CAE ' + code : ''

function initialFilter(source: ProjectSource): ProjectsFilter {
  return { source, program: '', role: '', nif: '', status: '', calls: [], text: '', page: 0 }
}
function amountTitle(f: ProjectsFilter) {
  if (!f.nif.trim()) return 'Aprovado na operação'
  return f.source === 'prr'
    ? 'Contratado pela entidade'
    : f.source === 'earlier'
      ? 'Quota aprovada estimada'
      : 'Aprovado para a entidade'
}

function SaveProjects({
  filter,
  result,
  close,
}: {
  filter: ProjectsFilter
  result: ProjectResults
  close: () => void
}) {
  return (
    <ExportDialog
      title="Exportar operações"
      total={result.count}
      close={close}
      calendar={
        filter.completion?.state === 'forecast'
          ? {
              count: result.count,
              submit: () => window.nifrs.exportOperations(filter, result.count, 'ics'),
            }
          : undefined
      }
      submit={() => window.nifrs.exportOperations(filter, result.count)}
    >
      <h2>
        {names[filter.source]} · {count(result.count)}{' '}
        {result.count === 1 ? 'operação' : 'operações'}
      </h2>
      <p className="caption-note">
        {[
          result.nif,
          result.role,
          filter.calls[0],
          activityName(filter.activity),
          filter.program,
          filter.status,
          filter.completion && completionCaption(filter.completion),
          filter.text,
        ]
          .filter(Boolean)
          .join(' · ')}
      </p>
      <p className="caption-note">
        {amountTitle(filter)} · {money(result.total)}
      </p>
      <p className="caption-note">
        O CSV inclui todas as páginas desta seleção, com uma linha por operação.{' '}
        {result.nif
          ? 'Inclui o NIF e apenas os montantes da entidade.'
          : 'Usa os montantes globais, sem linhas individuais dos participantes.'}
      </p>
    </ExportDialog>
  )
}

function options(empty: string, active: string, list?: string[]) {
  return {
    '': empty,
    ...Object.fromEntries([active, ...(list ?? [])].filter(Boolean).map((value) => [value, value])),
  }
}

export function Operations({ initial }: { initial?: string }) {
  const { open, db } = useDesk()
  const [filter, set] = useState<ProjectsFilter>(() => {
    const source = db.sources.some((s) => s.fonte === 'pt2030_operacoes')
      ? 'pt2030'
      : db.sources.some((s) => s.fonte === 'prr_projetos')
        ? 'prr'
        : 'earlier'
    return { ...initialFilter(source), ...(initial ? JSON.parse(initial) : {}) }
  })
  const [saving, save] = useState(false)
  const key = JSON.stringify(filter)
  const { value: result, error } = useQuery(key, () => window.nifrs.operations(filter), 280)
  const edit = (patch: Partial<ProjectsFilter>) => set({ ...filter, page: 0, ...patch })
  const prr = filter.source === 'prr'
  const first = filter.page * 100 + 1
  const title = amountTitle(filter)
  const individual = !!filter.nif.trim()
  const visibleRole = filter.role || result?.role || ''
  const calls = filter.calls
  return (
    <>
      <PageTitle title="Operações">
        <SearchBox
          hint="Código, aviso ou título"
          value={filter.text}
          change={(text) => edit({ text })}
        />
        <button className="control" disabled={!result?.count} onClick={() => save(true)}>
          <Download size={14} />
          {filter.completion?.state === 'forecast' ? 'Exportar' : 'Exportar CSV'}
        </button>
      </PageTitle>
      {saving && result && (
        <SaveProjects filter={filter} result={result} close={() => save(false)} />
      )}
      <div className="toolbar projects-toolbar">
        <Toggle
          label="Fonte das operações"
          options={names}
          value={filter.source}
          change={(source) =>
            set({
              ...initialFilter(source),
              nif: filter.nif,
              text: filter.text,
              completion: filter.completion,
            })
          }
        />
        <input
          className="control"
          aria-label="NIF da entidade"
          autoComplete="off"
          maxLength={40}
          spellCheck={false}
          placeholder="NIF da entidade"
          value={filter.nif}
          onChange={(e) => edit({ nif: e.target.value, role: '' })}
        />
        {prr && individual && (
          <Choice
            label="Papel no PRR"
            options={options('Papel automático', visibleRole, result?.roles)}
            value={visibleRole}
            change={(role) => edit({ role })}
          />
        )}
        <CompletionButton value={filter.completion} change={(completion) => edit({ completion })} />
        <button className="link" onClick={() => set(initialFilter(filter.source))}>
          Repor
        </button>
      </div>
      <div className="toolbar projects-toolbar project-scope">
        <Choice
          label={prr ? 'Investimento' : 'Programa'}
          options={options(
            prr ? 'Todos os investimentos' : 'Todos os programas',
            filter.program,
            result?.programs,
          )}
          value={filter.program}
          change={(program) => edit({ program })}
        />
        {!prr && (
          <Choice
            label="Estado da operação"
            options={options('Todos os estados', filter.status, result?.statuses)}
            value={filter.status}
            change={(status) => edit({ status })}
          />
        )}
        {calls.length > 0 && (
          <div className="row call-scope">
            <button
              className="link"
              title={calls.join(' · ')}
              onClick={() => open({ type: 'call', id: calls[0] })}
            >
              Aviso {calls[0]}
            </button>
            <button
              className="icon"
              aria-label="Retirar filtro de aviso"
              onClick={() => edit({ calls: [], activity: undefined })}
            >
              <X size={14} />
            </button>
          </div>
        )}
        {filter.activity && (
          <button
            className="link"
            aria-label="Retirar filtro de atividade"
            onClick={() => edit({ activity: undefined })}
          >
            {activityName(filter.activity)} <X size={14} />
          </button>
        )}
      </div>
      <CompletionControls value={filter.completion} change={(completion) => edit({ completion })} />
      {!result ? (
        <Notice error={error} />
      ) : result.count === 0 ? (
        <Notice>Sem operações para estes filtros.</Notice>
      ) : (
        <>
          <div className="row spread project-summary">
            <strong>
              {count(result.count)} {result.count === 1 ? 'operação' : 'operações'}
            </strong>
            <div className="row">
              <span className="subtle">
                {title}
                {result.covered !== result.count
                  ? ' · ' + count(result.covered) + ' com valor'
                  : ''}
              </span>
              <strong>{money(result.total)}</strong>
            </div>
          </div>
          <div key={key} className="project-results">
            <table aria-label="Operações de financiamento">
              <thead>
                <tr>
                  <th>Operação</th>
                  <th>{prr ? 'Investimento' : 'Programa'}</th>
                  <th>{filter.completion ? 'Conclusão' : prr ? 'Início' : 'Estado'}</th>
                  <th className="num">
                    {prr && individual
                      ? 'Contratado'
                      : filter.source === 'earlier' && individual
                        ? 'Quota estimada'
                        : 'Aprovado'}
                  </th>
                  <th className="num">{filter.source === 'earlier' ? 'Executado' : 'Pago'}</th>
                </tr>
              </thead>
              <tbody>
                {result.rows.map((r) => {
                  function detail() {
                    open({ type: 'operation', id: r.code, nif: result?.nif ?? undefined })
                  }
                  return (
                    <tr className="action-row" key={r.code} onClick={detail}>
                      <td>
                        <button className="record-link" aria-label={'Abrir operação ' + r.code}>
                          {r.title || r.code}
                        </button>
                        {r.title && <small>{r.code}</small>}
                      </td>
                      <td>
                        {r.program || '—'}
                        <small>
                          {r.call ?? (filter.source === 'earlier' ? fundingNames[r.source] : null)}
                        </small>
                      </td>
                      <td>
                        {filter.completion ? (
                          <>
                            {date(r.closed ?? r.planned)}
                            <small>
                              {r.completion === 'review'
                                ? review({ ...r, edition: r.edition ?? null })
                                : r.closed
                                  ? 'Efetiva'
                                  : r.planned
                                    ? 'Prevista'
                                    : 'Sem data'}
                            </small>
                          </>
                        ) : prr ? (
                          date(r.origin)
                        ) : (
                          r.status || '—'
                        )}
                      </td>
                      <td className="num">{money(r.value)}</td>
                      <td className="num">
                        {money(filter.source === 'earlier' ? r.executed : r.paid)}
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </div>
          <div className="row spread project-footer">
            <span className="subtle">
              Registos {count(first)}–{count(first + result.rows.length - 1)} de{' '}
              {count(result.count)}
            </span>
            {result.count > 100 && (
              <div className="row">
                <button
                  className="link"
                  disabled={!filter.page}
                  onClick={() => edit({ page: filter.page - 1 })}
                >
                  <ChevronLeft size={14} />
                  Anterior
                </button>
                <button
                  className="link"
                  disabled={first + result.rows.length > result.count}
                  onClick={() => edit({ page: filter.page + 1 })}
                >
                  Seguinte
                  <ChevronRight size={14} />
                </button>
              </div>
            )}
          </div>
        </>
      )}
    </>
  )
}
