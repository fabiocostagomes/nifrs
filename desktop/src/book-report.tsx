import { CompletionButton, CompletionControls, completionCaption } from './completion-controls'
import { completionDay, review } from './completion'
import type { CompletionFilter } from './completion'
import { useState, useMemo, useRef } from 'react'
import { ChevronLeft, ChevronRight, Download, X } from 'lucide-react'
import { Choice, EntityLink, Notice, OperationLink, Toggle, useQuery } from './shared'
import { count, date, money } from './model'
import type { OpenBook } from './books'
import { bookFunds, fundLabels, fundingReport } from './book-funding'
import type { BookFund, FundingReport, FundingView } from './book-funding'
import { ExportDialog } from './export-dialog'

const pageSize = 50
type Props = { value: OpenBook; text: string; change: (text: string) => void }

export function BookReport({ value, text, change }: Props) {
  const [fund, setFund] = useState<BookFund>('pt2030')
  const [view, setView] = useState<FundingView>('members')
  const [shared, only] = useState(false)
  const [saving, save] = useState(false)
  const [completion, setCompletion] = useState<CompletionFilter>()
  const { book, list } = value
  const query = { id: book.id, revision: book.revision, fund }
  const { value: data, error } = useQuery(JSON.stringify(query), () =>
    window.nifrs.bookFunding(query),
  )
  const { report, problem } = useMemo(() => {
    if (!data) return {}
    try {
      return { report: fundingReport(list.parties, data.lines, { text, shared, completion }) }
    } catch (e) {
      return { problem: e instanceof Error ? e.message : 'Não foi possível aplicar estes filtros.' }
    }
  }, [data, list, text, shared, completion])
  const labels = fundLabels(fund)
  const byProject = view === 'projects'
  const total = report && (byProject ? report.totals.entries : report.members.length)
  function inspect(nif: string) {
    change(nif)
    only(false)
    setView('projects')
  }
  function choose(next: BookFund) {
    setFund(next)
    only(false)
  }
  return (
    <section className="book-funding" aria-label="Financiamento da carteira">
      <div className="row spread funding-filters">
        <div className="row">
          <Toggle
            label="Fonte da carteira"
            options={{
              pt2030: 'Portugal 2030',
              final: 'PRR',
              pt2020: 'Portugal 2020',
              mar2020: 'MAR 2020',
            }}
            value={fund === 'direct' ? 'final' : fund}
            change={choose}
          />
          {(fund === 'final' || fund === 'direct') && (
            <Choice<'final' | 'direct'>
              label="Papel do beneficiário"
              value={fund}
              options={{ final: 'Beneficiário Final', direct: 'Beneficiário Direto' }}
              change={choose}
            />
          )}
        </div>
        <div className="row">
          <CompletionButton
            value={completion}
            change={(f) => {
              setCompletion(f)
              if (f) setView('projects')
            }}
          />
          <button className="control" disabled={!total} onClick={() => save(true)}>
            <Download size={14} />
            {completion?.state === 'forecast' ? 'Exportar' : 'Exportar CSV'}
          </button>
        </div>
      </div>
      <CompletionControls value={completion} change={setCompletion} />
      {!data || !report ? (
        <Notice error={problem ?? error} />
      ) : (
        <>
          <div className="row funding-tools">
            <Toggle
              label="Agrupar financiamento"
              options={{ members: 'Por entidade', projects: 'Por projeto' }}
              value={view}
              change={setView}
            />
            <label className="row">
              <input type="checkbox" checked={shared} onChange={(e) => only(e.target.checked)} />
              Só projetos partilhados ({count(report.common)})
            </label>
            {text && (
              <button className="link" onClick={() => change('')}>
                Todas as entidades <X size={14} />
              </button>
            )}
          </div>
          <div className="stats funding-stats" aria-label="Totais do grupo">
            <div>
              <span>Com projetos</span>
              <strong>
                {count(report.participating)} de {count(report.visible)}
              </strong>
            </div>
            <div>
              <span>Projetos distintos</span>
              <strong>{count(report.projects.length)}</strong>
            </div>
            <div>
              <span>{labels.value}</span>
              <strong>{money(report.totals.value)}</strong>
            </div>
            <div>
              <span>{labels.progress}</span>
              <strong>{money(report.totals.progress)}</strong>
            </div>
          </div>
          {report.visible === 0 ? (
            <Notice>Sem entidades identificadas para esta pesquisa.</Notice>
          ) : completion && !report.participating && !shared ? (
            <Notice>Sem projetos para este critério de conclusão.</Notice>
          ) : shared && !report.common ? (
            <Notice>
              Não há projetos em comum entre as entidades visíveis.
              <button className="link" onClick={() => only(false)}>
                Ver todos os projetos
              </button>
            </Notice>
          ) : (
            <>
              <p className="caption-note">
                {count(report.totals.entries)}{' '}
                {report.totals.entries === 1 ? 'participação' : 'participações'} ·{' '}
                {fund === 'mar2020'
                  ? 'Estimativa de 100 % para o beneficiário principal identificado.'
                  : labels.estimated
                    ? 'Estimativas pelas percentagens publicadas.'
                    : 'Só as parcelas das entidades visíveis.'}
                {labels.role && ' Apenas no papel de ' + labels.role + '.'}
                {data.edition.operations && ' Operações de ' + date(data.edition.operations) + '.'}
                {data.edition.participants &&
                  data.edition.participants !== data.edition.operations &&
                  ' Participações de ' + date(data.edition.participants) + '.'}
                {report.totals.known !== report.totals.entries &&
                  ' Com valor em ' + count(report.totals.known) + ' participações.'}
                {report.totals.reported !== report.totals.entries &&
                  ' Com ' +
                    labels.progress.toLowerCase() +
                    ' em ' +
                    count(report.totals.reported) +
                    ' participações.'}
              </p>
              <FundingTable
                key={JSON.stringify([fund, text, shared, view, completion])}
                report={report}
                fund={fund}
                view={view}
                inspect={shared ? undefined : inspect}
              />
            </>
          )}
          {saving && !!total && (
            <ExportDialog
              title="Exportar financiamento"
              total={total}
              close={() => save(false)}
              calendar={
                completion?.state === 'forecast'
                  ? {
                      count: report.projects.length,
                      submit: () =>
                        window.nifrs.exportBookFunding(
                          query,
                          { text, shared, completion },
                          view,
                          report.projects.length,
                          'ics',
                        ),
                    }
                  : undefined
              }
              submit={() =>
                window.nifrs.exportBookFunding(query, { text, shared, completion }, view, total)
              }
            >
              <h2>
                {bookFunds[fund]} · {count(total)} {total === 1 ? 'linha' : 'linhas'}
              </h2>
              {completion && (
                <p className="caption-note">
                  {completionCaption(completion)} · Apenas entidades com projetos na seleção.
                </p>
              )}
              <p>
                {shared
                  ? 'Só os projetos partilhados por duas ou mais entidades visíveis.'
                  : 'Todos os projetos da seleção.'}{' '}
                {byProject
                  ? 'Uma linha por NIF e projeto, com os montantes individuais.'
                  : 'Uma linha por entidade, incluindo o número de projetos em comum.'}
              </p>
              <p className="caption-note">
                O CSV inclui os nomes, NIFs e montantes de todas as páginas desta seleção. O nome da
                carteira e as notas ficam de fora.
              </p>
            </ExportDialog>
          )}
        </>
      )}
    </section>
  )
}

function FundingTable({
  report,
  fund,
  view,
  inspect,
}: {
  report: FundingReport
  fund: BookFund
  view: FundingView
  inspect?: (nif: string) => void
}) {
  const [page, go] = useState(0)
  const ref = useRef<HTMLDivElement>(null)
  const project = view === 'projects'
  const length = project ? report.projects.length : report.members.length
  const first = page * pageSize,
    end = Math.min(first + pageSize, length)
  const labels = fundLabels(fund)
  const names = new Map(report.members.map((p) => [p.nif, p.name]))
  function move(next: number) {
    go(next)
    ref.current?.scrollIntoView({ block: 'start' })
  }
  return (
    <div ref={ref}>
      {length > pageSize && (
        <div className="row spread funding-pages">
          <span className="subtle">
            {count(first + 1)}–{count(end)} de {count(length)}
          </span>
          <div className="row">
            <button className="link" disabled={!page} onClick={() => move(page - 1)}>
              <ChevronLeft size={14} />
              Anterior
            </button>
            <button className="link" disabled={end === length} onClick={() => move(page + 1)}>
              Seguinte
              <ChevronRight size={14} />
            </button>
          </div>
        </div>
      )}
      <table aria-label={project ? 'Financiamento por projeto' : 'Financiamento por entidade'}>
        <thead>
          <tr>
            <th>{project ? 'Projeto e participantes' : 'Entidade'}</th>
            {project && report.completion && <th>Conclusão</th>}
            <th className="num">{project ? 'Entidades' : 'Projetos'}</th>
            {!project && <th className="num">Em comum</th>}
            <th className="num">{labels.value}</th>
            <th className="num">{labels.progress}</th>
          </tr>
        </thead>
        <tbody>
          {project
            ? report.projects.slice(first, end).map((p) => (
                <tr key={p.code}>
                  <td>
                    <OperationLink
                      code={p.code}
                      nif={p.entries === 1 ? p.holders[0].nif : undefined}
                    />
                    {p.entries === 1 ? (
                      <small>{names.get(p.holders[0].nif)}</small>
                    ) : (
                      <details className="holder-list">
                        <summary>Participações do grupo</summary>
                        {p.holders.map((h) => (
                          <div key={h.nif}>
                            <EntityLink nif={h.nif}>{names.get(h.nif)}</EntityLink>
                            <small>
                              {h.nif} · {money(h.value)}
                            </small>
                          </div>
                        ))}
                      </details>
                    )}
                  </td>
                  {report.completion && (
                    <td>
                      {date(completionDay(p.holders[0].dates))}
                      {report.completion.state === 'review' && (
                        <small>{review(p.holders[0].dates)}</small>
                      )}
                    </td>
                  )}
                  <td className="num">{count(p.entries)}</td>
                  <td className="num">{money(p.value)}</td>
                  <td className="num">{money(p.progress)}</td>
                </tr>
              ))
            : report.members.slice(first, end).map((m) => (
                <tr key={m.nif}>
                  <td>
                    <EntityLink nif={m.nif}>{m.name}</EntityLink>
                    <small>{m.nif}</small>
                  </td>
                  <td className="num">
                    {m.entries && inspect ? (
                      <button
                        className="link"
                        aria-label={'Ver projetos de ' + m.nif}
                        onClick={() => inspect(m.nif)}
                      >
                        {count(m.entries)} <ChevronRight size={13} />
                      </button>
                    ) : (
                      count(m.entries)
                    )}
                  </td>
                  <td className="num">{count(m.shared)}</td>
                  <td className="num">{money(m.value)}</td>
                  <td className="num">{money(m.progress)}</td>
                </tr>
              ))}
        </tbody>
      </table>
    </div>
  )
}
