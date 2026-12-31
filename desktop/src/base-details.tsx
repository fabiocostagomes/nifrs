import { useLayoutEffect, useRef } from 'react'
import { ArrowUpRight, Landmark, X } from 'lucide-react'
import type { BaseKey, BaseRecord } from './base-record'
import { noticeShift } from './proposals'
import { contractEnds } from './deadlines'
import { count, date, money } from './model'
import { Notice, OperationLink, useDesk, useQuery } from './shared'
import type { Contract } from './types'

type History = Extract<BaseRecord, { kind: 'contract' }>
type Procedure = Extract<BaseRecord, { kind: 'notice' }>
type Jump = (to: 'notice' | 'contracts', id: string) => void

function days(n: number | null) {
  return n === null ? '—' : count(n) + (Math.abs(n) === 1 ? ' dia' : ' dias')
}
function difference(before: number | null, after: number | null, format: (n: number) => string) {
  if (before === null || after === null) return '—'
  return (after > before ? '+' : '') + format(after - before)
}

function NoticeTimeline({ item, record, jump }: { item: Contract; record: Procedure; jump: Jump }) {
  const { series } = record
  if (!series)
    return <p className="caption-note">Esta edição não inclui referências a atos anteriores.</p>
  const acts = new Map(series.entries.map((r) => [r.id, r]))
  const uncertain = item.notice?.trail === 'uncertain' || series.entries.some((r) => r.unresolved)
  if (series.entries.length === 1 && !uncertain)
    return <p className="caption-note">Sem outros atos ligados por referência nesta edição.</p>
  return (
    <section className="notice-timeline">
      {series.entries.length > 1 && (
        <>
          <h3>
            Atos do procedimento · {count(series.entries.length)}
            {series.more && '+'}
          </h3>
          <table aria-label="Atos ligados por referência">
            <thead>
              <tr>
                <th>Publicação</th>
                <th>Anúncio</th>
                <th>Anterior</th>
                <th>Prazo indicado</th>
                <th className="num">Preço base</th>
              </tr>
            </thead>
            <tbody>
              {series.entries.map((row) => {
                const selected = row.id === item.id
                const before = row.previous ? acts.get(row.previous) : undefined
                const shift = noticeShift(before, row)
                const price =
                  before?.initial != null && row.initial !== null && before.initial !== row.initial
                    ? difference(before.initial, row.initial, money)
                    : null
                return (
                  <tr key={row.id} aria-current={selected ? 'true' : undefined}>
                    <td>{date(row.published)}</td>
                    <td>
                      {selected || !row.id ? (
                        <strong>#{row.id}</strong>
                      ) : (
                        <button className="link" onClick={() => jump('notice', row.id!)}>
                          #{row.id} <ArrowUpRight size={12} />
                        </button>
                      )}
                      <div className="small">{row.number}</div>
                    </td>
                    <td>
                      {row.previous ? '#' + row.previous : row.unresolved ? 'Por confirmar' : '—'}
                    </td>
                    <td>
                      {date(row.due)}
                      {shift !== null && (
                        <div className="small">
                          {shift === 0 ? 'Sem alteração' : (shift > 0 ? '+' : '') + days(shift)}
                        </div>
                      )}
                      {row.due && row.published && row.due < row.published && (
                        <div className="small">A confirmar</div>
                      )}
                    </td>
                    <td className="num">
                      {money(row.initial)}
                      {price && <div className="small">{price}</div>}
                    </td>
                  </tr>
                )
              })}
            </tbody>
          </table>
          <p className="caption-note">
            As variações comparam cada ato com o anterior indicado, em dias de calendário e euros.
            Confirma a hora e o estado nas peças. {series.more && 'A lista mostra até 100 atos.'}
          </p>
        </>
      )}
      {uncertain && (
        <p className="caution" role="note">
          Ligação a confirmar · Há uma referência sem correspondência segura ou duas publicações sem
          ordem confirmada. Verifica as peças antes de usar este prazo.
        </p>
      )}
    </section>
  )
}

function NoticeDetails({ item, record, jump }: { item: Contract; record: Procedure; jump: Jump }) {
  const { notice, contracts } = record
  return (
    <>
      <p className="muted">
        {[notice.procedure, notice.act, notice.kind].filter(Boolean).join(' · ')}
      </p>
      <div className="stats">
        <div>
          <span>N.º de anúncio</span>
          <strong>{notice.number || '—'}</strong>
        </div>
        <div>
          <span>Publicação</span>
          <strong>{date(notice.published)}</strong>
        </div>
        <div>
          <span>Prazo para propostas</span>
          <strong>{date(notice.due)}</strong>
        </div>
        <div>
          <span>Preço base</span>
          <strong>{money(notice.initial)}</strong>
        </div>
      </div>
      {item.parties.map((p) => (
        <p key={p.nif}>
          {p.nif} · {p.name}
        </p>
      ))}
      <p className="caption-note">{item.cpv}</p>
      <NoticeTimeline item={item} record={record} jump={jump} />
      <footer>
        {contracts ? (
          <button className="control" onClick={() => jump('contracts', item.id)}>
            {contracts === 1
              ? 'Ver contrato deste anúncio'
              : 'Ver ' + count(contracts) + ' contratos deste anúncio'}{' '}
            <ArrowUpRight size={14} />
          </button>
        ) : (
          <p>
            {contracts === null
              ? 'A edição não permite cruzar anúncios e contratos.'
              : 'Sem contratos associados pelo ID do anúncio nesta edição.'}
          </p>
        )}
        <p className="caption-note">
          Só se consideram os contratos com referência ao anúncio #{item.id} no Portal BASE. O prazo
          pode ter mudado desde a publicação.
        </p>
      </footer>
    </>
  )
}

function Amendments({ record: r }: { record: History }) {
  const { db } = useDesk()
  const years = db.sources
    .map((s) => /^base_modificacoes_(\d{4})$/.exec(s.fonte)?.[1])
    .filter(Boolean)
    .sort()
  return (
    <>
      <h3>
        Modificações{years.length > 0 && <span className="small"> · BASE {years.join(', ')}</span>}
      </h3>
      {!r.changes?.length ? (
        <p className="caption-note">
          {r.changes && years.length
            ? 'Sem alterações registadas nesta edição.'
            : 'Histórico de modificações indisponível nesta edição.'}
        </p>
      ) : (
        <>
          <table aria-label="Modificações do contrato">
            <thead>
              <tr>
                <th>Alteração</th>
                <th>Ato e fundamento</th>
                <th className="num">Novo preço</th>
                <th className="num">Novo prazo</th>
              </tr>
            </thead>
            <tbody>
              {r.changes.map((m, i) => (
                <tr key={i}>
                  <td className="nowrap">
                    {date(m.changed)}
                    {m.published && <small>Publ. {date(m.published)}</small>}
                  </td>
                  <td>
                    {m.kind || '—'}
                    {m.reason && <small>{m.reason}</small>}
                  </td>
                  <td className="num">{money(m.price)}</td>
                  <td className="num">{days(m.days)}</td>
                </tr>
              ))}
            </tbody>
            <tfoot>
              <tr>
                <th colSpan={2}>Diferença face ao contrato inicial</th>
                <th className="num">
                  {difference(r.price, r.lastPrice, money)}
                  {r.priceConflict && ' *'}
                </th>
                <th className="num">
                  {difference(r.days, r.lastDays, days)}
                  {r.daysConflict && ' *'}
                </th>
              </tr>
            </tfoot>
          </table>
          {(r.priceConflict || r.daysConflict) && (
            <p className="caution">
              * Há valores diferentes na mesma data. O cálculo usa o último registo importado para
              essa data. Confirma a sequência dos atos antes de usar a diferença.
            </p>
          )}
          <p className="caption-note">
            A diferença compara o último valor conhecido de cada coluna com o inicial. O preço
            alterado pode diferir do valor pago.
          </p>
        </>
      )}
    </>
  )
}

function ContractHistory({
  record: r,
  jump,
  close,
}: {
  record: History
  jump: Jump
  close: () => void
}) {
  const estimate = contractEnds(r.signed, r.days, r.changes)
  const procurement = [r.procedure, r.type, r.location, r.status].filter(Boolean).join(' · ')
  const label = r.notice?.number || r.number || '#' + r.source
  const source = r.notice?.id
  return (
    <>
      {procurement && <p className="muted">{procurement}</p>}
      <div className="stats">
        <div>
          <span>Preço base</span>
          <strong>{money(r.base)}</strong>
        </div>
        <div>
          <span>Preço contratual</span>
          <strong>{money(r.price)}</strong>
        </div>
        <div>
          <span>Prazo inicial</span>
          <strong>{days(r.days)}</strong>
        </div>
        <div>
          <span>Concorrentes</span>
          <strong>{r.candidates ?? '—'}</strong>
        </div>
        <div>
          <span>Convidados</span>
          <strong>{r.invited ?? '—'}</strong>
        </div>
      </div>
      <dl className="record-dates">
        {(r.source || r.number) && (
          <>
            <dt>Procedimento</dt>
            <dd>
              {r.notice && source ? (
                <>
                  <button className="link" onClick={() => jump('notice', source)}>
                    Anúncio {label} <ArrowUpRight size={13} />
                  </button>
                  <span className="subtle">
                    {' '}
                    · Publicado a {date(r.notice.published)} · Propostas até {date(r.notice.due)}
                  </span>
                </>
              ) : (
                'Anúncio ' + label + ' · Sem ficha nesta edição'
              )}
            </dd>
          </>
        )}
        <dt>Adjudicação</dt>
        <dd>{date(r.decided)}</dd>
        <dt>Assinatura</dt>
        <dd>
          {date(r.signed)}{' '}
          <span className="subtle"> · Publicação do contrato a {date(r.published)}</span>
        </dd>
        {!r.closed && (
          <>
            <dt>Fim estimado</dt>
            <dd>
              {estimate.initial
                ? 'Inicial · ' + date(estimate.initial)
                : 'Sem data inicial calculável'}
              {estimate.state === 'published' && (
                <div>
                  Prazo de {date(estimate.changed)} · {date(estimate.latest)}
                </div>
              )}
              {estimate.state === 'unavailable' && (
                <div>Sem fonte de modificações nesta edição.</div>
              )}
              {estimate.state === 'conflict' && (
                <div>Há prazos diferentes na mesma data. Confirma a sequência dos atos.</div>
              )}
              {estimate.state === 'undated' && (
                <div>Há uma alteração sem data válida. Confirma a sequência dos atos.</div>
              )}
              {estimate.state === 'invalid' && (
                <div>Não foi possível calcular a data com o novo prazo.</div>
              )}
              <div className="subtle">
                Estimativa a partir da assinatura. Confirma o início da execução.
              </div>
            </dd>
          </>
        )}
        <dt>Fecho</dt>
        <dd>
          {r.closed ? (
            <>
              {date(r.closed)} · Total efetivo {money(r.effective)}
              {r.closingReason && <div className="subtle">{r.closingReason}</div>}
            </>
          ) : (
            'Sem data de fecho registada'
          )}
        </dd>
      </dl>
      <Amendments record={r} />
      {r.prr && r.prr.length > 0 && (
        <>
          <h3>PRR · Contratos públicos</h3>
          <table aria-label="Ligações ao PRR">
            <thead>
              <tr>
                <th>Contrato PRR</th>
                <th>Projeto</th>
                <th className="num">Montante contratualizado</th>
              </tr>
            </thead>
            <tbody>
              {r.prr.map((p, i) => (
                <tr key={i}>
                  <td>
                    {p.code || '—'}
                    <small>{date(p.signed)}</small>
                  </td>
                  <td>
                    {p.project ? <OperationLink code={p.project} close={close} /> : '—'}
                    {p.description && <small>{p.description}</small>}
                  </td>
                  <td className="num">{money(p.value)}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p className="caption-note">
            Cada registo do PRR refere este ID do BASE. Os montantes podem abranger partes do mesmo
            contrato e não são somados.
          </p>
        </>
      )}
    </>
  )
}

export function BaseDetails({
  item,
  kind,
  close,
  jump,
}: {
  item: Contract
  kind: BaseKey['kind']
  close: () => void
  jump: Jump
}) {
  const ref = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  const { value, error } = useQuery(kind + item.id, () =>
    window.nifrs.baseRecord({ kind, id: item.id }),
  )
  const title = kind === 'contract' ? 'Histórico do contrato' : 'Procedimento do anúncio'
  return (
    <dialog
      ref={ref}
      className="record-dialog base-detail"
      aria-label={title}
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
    >
      <header className="dialog-title row spread">
        <span className="row">
          <Landmark size={15} />
          Portal BASE · {title} #{item.id}
        </span>
        <button className="icon" aria-label="Fechar" onClick={close}>
          <X size={15} />
        </button>
      </header>
      <article>
        <h2>{item.description}</h2>
        {!value ? (
          <Notice error={error} />
        ) : value.kind === 'notice' ? (
          <NoticeDetails item={item} record={value} jump={jump} />
        ) : (
          <ContractHistory record={value} jump={jump} close={close} />
        )}
      </article>
    </dialog>
  )
}
