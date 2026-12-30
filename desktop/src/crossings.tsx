import { useEffect, useMemo, useRef, useState } from 'react'
import { CalendarDays, ClipboardList, Download, FileText, Folders, X } from 'lucide-react'
import { briefSelection } from './brief'
import { CalendarButton } from './downloads'
import { count, date, names, today } from './model'
import {
  crossings,
  exportRows,
  filterCrossings,
  matchedNifs,
  type Crossing,
  type Party,
  type Portfolio,
  type Scope,
} from './portfolio'
import { listInfo, StoreMembers } from './book-editor'
import type { Origin } from './books'
import { NoticeTools } from './private-notices'
import { forecastRef } from './saved'
import {
  Choice,
  EntityLink,
  has,
  message,
  Nif,
  Notice,
  PlanDates,
  SearchBox,
  useDesk,
  useQuery,
  useTask,
} from './shared'
import type { Entity, Plan, Status } from './types'

export function crossingIssue(db: Status) {
  if (!has(db, 'pt2030_plano')) return 'O plano não consta desta base.'
  if (!has(db, 'pt2030_entidades') || !has(db, 'pt2030_operacoes'))
    return 'O cruzamento precisa do plano, das operações e dos beneficiários do Portugal 2030.'
  return null
}

function Unavailable({ reason }: { reason: string }) {
  const { visit } = useDesk()
  return (
    <Notice>
      <strong>{reason}</strong>
      <button className="link" onClick={() => visit('data', 'pt2030')}>
        Ver fontes e escolher base
      </button>
    </Notice>
  )
}

export function PasteList({
  close,
  apply,
}: {
  close: () => void
  apply: (list: Portfolio) => void
}) {
  const { temporary } = useDesk()
  const dialog = useRef<HTMLDialogElement>(null)
  const [text, setText] = useState('')
  const { pending, start, feedback } = useTask()
  useEffect(() => {
    const el = dialog.current!
    el.showModal()
    el.querySelector('textarea')?.focus()
    return () => el.close()
  }, [])
  return (
    <dialog
      className="paste-list"
      aria-label="Colar NIFs"
      ref={dialog}
      onCancel={(e) => {
        e.preventDefault()
        if (!pending) close()
      }}
    >
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (!pending)
            void start(async () => {
              const list = await window.nifrs.portfolio(text)
              if (!list.parties.length) return 'Nenhuma entidade disponível. ' + listInfo(list)
              apply(list)
            })
        }}
      >
        <header className="dialog-title row spread">
          <span className="row">
            <ClipboardList size={16} /> Lista temporária
          </span>
          <button
            type="button"
            className="icon"
            aria-label="Fechar"
            disabled={pending}
            onClick={close}
          >
            <X size={15} />
          </button>
        </header>
        <div className="editor-body">
          <label htmlFor="portfolio-nifs">Cola até 500 NIFs de entidades</label>
          <p className="muted">
            Usa uma coluna de uma folha de cálculo ou separa os NIFs por vírgulas. Podes incluir o
            prefixo PT.
          </p>
          <textarea
            id="portfolio-nifs"
            value={text}
            onChange={(e) => setText(e.target.value)}
            rows={6}
            disabled={pending}
            spellCheck={false}
            autoComplete="off"
            placeholder={'502286296\n500330212'}
          />
          <p className="small">
            Só nesta sessão. A lista desaparece ao reler a base ou fechar a aplicação. As entidades
            acompanhadas mantêm-se.
          </p>
          {temporary && (
            <p className="small">Se encontrares entidades, a nova lista substitui a anterior.</p>
          )}
          {feedback}
        </div>
        <footer className="row">
          <button type="button" className="control" disabled={pending} onClick={close}>
            Cancelar
          </button>
          <button type="submit" className="primary" disabled={!text.trim() || pending}>
            {pending ? 'A consultar…' : 'Cruzar lista'}
          </button>
        </footer>
      </form>
    </dialog>
  )
}

function ResultsTable({ plan, rows, single }: { plan: Plan; rows: Crossing[]; single: boolean }) {
  const { open } = useDesk()
  return (
    <table className="crossings" aria-label="Participações em edições comparáveis">
      <thead>
        <tr>
          <th>Início previsto</th>
          <th>Aviso previsto</th>
          {!single && <th>Entidade</th>}
          <th>Operações por edição</th>
        </tr>
      </thead>
      {rows.map(({ forecast: f, parties }) => (
        <tbody key={f.id}>
          {parties.map(({ nif, name, editions }, i) => (
            <tr key={nif}>
              {i === 0 && (
                <>
                  <td className="cross-date" rowSpan={parties.length}>
                    {date(f.inicio_previsto)}
                    <NoticeTools compact notice={forecastRef(f, plan.edicao)} />
                  </td>
                  <td className="cross-title" rowSpan={parties.length}>
                    <button
                      className="record-link"
                      onClick={() => open({ type: 'forecast', id: f.id })}
                    >
                      {f.designacao}
                    </button>
                    <small>
                      ID {f.id} · {names(f.programa)}
                    </small>
                  </td>
                </>
              )}
              {!single && (
                <td className="cross-party">
                  <EntityLink nif={nif}>{name}</EntityLink>
                  <div>
                    <Nif value={nif} />
                  </div>
                </td>
              )}
              <td className="cross-history">
                {editions.map((e) => (
                  <button
                    key={e.code}
                    className="link"
                    onClick={() => open({ type: 'call', id: e.code })}
                    aria-label={
                      e.code +
                      ' · ' +
                      count(e.operations) +
                      (e.operations === 1 ? ' operação' : ' operações')
                    }
                  >
                    {e.code} <b>{count(e.operations)}</b>
                  </button>
                ))}
              </td>
            </tr>
          ))}
        </tbody>
      ))}
    </table>
  )
}

function Coverage({ parties, groups }: { parties: Party[]; groups: Crossing[] }) {
  const present = matchedNifs(groups)
  const missing = parties.filter((p) => !present.has(p.nif))
  if (!missing.length) return null
  return (
    <details className="portfolio-missing">
      <summary>Sem participação identificada no plano completo ({count(missing.length)})</summary>
      {missing.map(({ nif, name }) => (
        <div key={nif} className="row">
          <Nif value={nif} />
          <EntityLink nif={nif}>{name}</EntityLink>
        </div>
      ))}
    </details>
  )
}

type Filters = { query: string; scope: Scope; reset: () => void; info?: string }
function Matches({ parties, filters }: { parties: Party[]; filters?: Filters }) {
  const { plan, visit } = useDesk()
  const single = !filters
  const task = useTask()
  const day = today()
  const { groups, error } = useMemo(() => {
    if (!plan.value) return {}
    try {
      return { groups: crossings(plan.value, parties, day) }
    } catch (e) {
      return { error: message(e) }
    }
  }, [plan.value, parties, day])
  const data = plan.value
  if (!groups || !data) return <Notice error={plan.error || error} />
  const rows = filters ? filterCrossings(groups, filters.query, filters.scope, day) : groups
  const matched = matchedNifs(rows).size
  const exportCsv = () =>
    task.start(async () => {
      const lines = exportRows(data, rows)
      if (await window.nifrs.exportPortfolio(lines))
        return (
          'CSV guardado com ' +
          count(lines.length) +
          (lines.length === 1 ? ' participação.' : ' participações.')
        )
    })
  return (
    <div className={single ? 'match-content' : 'match-content page-scroll'}>
      <div className="row spread match-heading">
        <h3 aria-live="polite">
          {count(rows.length)} {rows.length === 1 ? 'previsão' : 'previsões'}
          {!single && (
            <>
              {' '}
              · {count(matched)} de {count(parties.length)}{' '}
              {parties.length === 1 ? 'entidade' : 'entidades'}
            </>
          )}
        </h3>
        <PlanDates plan={data} />
        {!!rows.length && (
          <div className="row match-downloads">
            <button
              className="control"
              disabled={task.pending}
              onClick={() =>
                task.start(async () => {
                  if (await window.nifrs.exportBrief(briefSelection(data, rows)))
                    return 'Relatório HTML guardado. Usa a impressão do navegador para gerar um PDF.'
                })
              }
              title="HTML para impressão com os avisos, nomes e NIFs visíveis. Sem notas privadas."
            >
              <FileText size={14} /> Relatório
            </button>
            <CalendarButton rows={rows.map((r) => r.forecast)} edition={data.edicao} task={task} />
            <button
              className="control"
              disabled={task.pending}
              onClick={exportCsv}
              title="Uma linha por NIF, previsão e edição. Inclui apenas os resultados visíveis."
            >
              <Download size={14} /> Exportar CSV
            </button>
          </div>
        )}
      </div>
      {task.feedback}
      {filters?.info && <p className="small list-info">{filters.info}</p>}
      {rows.length ? (
        <>
          <p className="muted">
            Mesma designação e mesmos programas. O histórico não confirma elegibilidade nem
            abertura.
          </p>
          <ResultsTable plan={data} rows={rows} single={single} />
        </>
      ) : groups.length ? (
        <Notice>
          <strong>Sem resultados para estes filtros.</strong>
          <button className="link" onClick={filters?.reset}>
            Limpar filtros
          </button>
        </Notice>
      ) : (
        <Notice>
          <CalendarDays size={20} />
          <strong>Sem participação identificada em edições comparáveis.</strong>
          <span>
            O cruzamento exige a mesma designação e os mesmos programas. Podes consultar outras
            previsões, incluindo as que ainda não têm histórico.
          </span>
          <button className="link" onClick={() => visit('plan', '')}>
            Consultar avisos previstos
          </button>
        </Notice>
      )}
      {!single && <Coverage parties={parties} groups={groups} />}
    </div>
  )
}

export function ProfileForecasts({ entity }: { entity: Entity }) {
  const { db, plan } = useDesk()
  const parties = useMemo(() => [{ nif: entity.nif, name: entity.nome_principal }], [entity])
  const reason = crossingIssue(db) || plan.error
  return reason ? <Unavailable reason={reason} /> : <Matches parties={parties} />
}

export function PortfolioView({ source, choose }: { source: Origin; choose: (s: Origin) => void }) {
  const { selection, watched, temporary, setTemporary, visit, plan, db } = useDesk()
  const [query, search] = useState('')
  const [scope, pick] = useState<Scope>('all')
  function reset() {
    search('')
    pick('all')
  }
  const compared = useMemo(
    () => selection.map((e) => ({ nif: e.nif, name: e.nome_principal })),
    [selection],
  )
  const { books } = useDesk()
  const id = source.startsWith('book:') ? source.slice(5) : ''
  const book = books.value?.find((b) => b.id === id)
  const result = useQuery(id + ':' + book?.revision, () =>
    book ? window.nifrs.openBook(id) : Promise.resolve(null),
  )
  const list = id ? result.value?.list : source === 'temporary' ? temporary : undefined
  const parties =
    source === 'watched' ? watched.value : source === 'comparison' ? compared : list?.parties
  const reason = crossingIssue(db) || plan.error
  if (reason) return <Unavailable reason={reason} />
  return (
    <>
      <div className="toolbar portfolio-source">
        <select
          className="control"
          aria-label="Origem dos NIFs"
          value={source}
          onChange={(e) => choose(e.target.value as Origin)}
        >
          <option value="watched">Acompanhadas · {count(watched.value?.length ?? 0)}</option>
          <option value="comparison">Comparação · {count(selection.length)}</option>
          {temporary && (
            <option value="temporary">Lista temporária · {count(temporary.parties.length)}</option>
          )}
          {!!books.value?.length && (
            <optgroup label="Carteiras">
              {books.value.map((b) => (
                <option key={b.id} value={'book:' + b.id}>
                  {b.name} · {count(b.size)}
                </option>
              ))}
            </optgroup>
          )}
          {id && !book && (
            <option value={source} disabled>
              Carteira indisponível
            </option>
          )}
        </select>
        {id ? (
          <button
            className="icon"
            aria-label="Ver carteira"
            title="Ver carteira"
            onClick={() => visit('books', book?.id ?? '')}
          >
            <Folders size={15} />
          </button>
        ) : (
          !!parties?.length && (
            <StoreMembers key={parties.map((p) => p.nif).join(',')} parties={parties} compact />
          )
        )}
        {source === 'temporary' && (
          <button
            className="icon"
            aria-label="Limpar lista"
            title="Limpar lista temporária"
            onClick={() => {
              choose('watched')
              setTemporary(undefined)
            }}
          >
            <X size={14} />
          </button>
        )}
        {!!parties?.length && (
          <>
            <Choice
              label="Filtrar cruzamentos"
              value={scope}
              change={pick}
              options={{
                all: 'Todas as previsões',
                upcoming: 'Início a partir de hoje',
                recurring: 'Em duas ou mais edições',
              }}
            />
            <SearchBox hint="NIF, nome ou aviso" value={query} change={search} />
          </>
        )}
      </div>
      {id && books.value && !book ? (
        <Notice>A carteira foi removida. Escolhe outra origem.</Notice>
      ) : id && list && !list.parties.length ? (
        <Notice>Nenhuma entidade desta carteira consta da base atual.</Notice>
      ) : !parties ? (
        <Notice error={id ? books.error || result.error : watched.error} />
      ) : parties.length ? (
        <Matches
          parties={parties}
          filters={{
            query,
            scope,
            reset,
            info: list ? listInfo(list) : undefined,
          }}
        />
      ) : (
        <Notice>
          <CalendarDays size={21} />
          <strong>Cruza entidades com o Plano Anual de Avisos</strong>
          <span>
            {source === 'comparison'
              ? 'Adiciona entidades em Comparar'
              : 'Abre a ficha de uma entidade e escolhe Acompanhar'}{' '}
            ou usa «Colar NIFs» para consultar uma lista temporária.
          </span>
          <button
            className="link"
            onClick={() => visit(source === 'comparison' ? 'compare' : 'entities')}
          >
            {source === 'comparison' ? 'Abrir comparação' : 'Procurar entidade'}
          </button>
        </Notice>
      )}
    </>
  )
}
