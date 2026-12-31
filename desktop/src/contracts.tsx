import { actLabels, dueLabels, trailLabels, trailNotes } from './proposals'
import { useEffect, useRef, useState } from 'react'
import { Users, ArrowLeftRight, ChevronLeft, ChevronRight, ChartColumn, X } from 'lucide-react'
import { bookCaption, contractOrigin, contractSeed, buysForBook } from './book-contracts'
import { deadlineLabels } from './deadlines'
import { ContractTotals } from './contract-totals'
import { BaseDetails } from './base-details'
import { asNif } from './identifiers'
import { compact, count, date, money, today } from './model'
import { coverage } from './coverage'
import {
  Choice,
  EntityLink,
  Notice,
  PageTitle,
  SearchBox,
  Toggle,
  useDesk,
  useQuery,
} from './shared'
import type { ContractFilter } from './types'

function period(seed: string): ContractFilter {
  const month = /^\d{4}-\d{2}$/.test(seed)
  const group = contractOrigin(seed)
  const [origin, first, second] = seed.split(':')
  const buyer = origin === 'parties' || origin === 'notices-by' ? first : ''
  const supplier = origin === 'parties' ? second : ''
  const direct = ['contract', 'notices'].includes(origin) && first && /^\d+$/.test(first)
  const mode = seed.startsWith('notices') ? 'notices' : seed === 'ending' ? 'ending' : 'published'
  return {
    mode,
    deadline: 'initial',
    due: undefined,
    trail: undefined,
    act: undefined,
    announcement: origin === 'announcement' && /^\d+$/.test(first) ? first : '',
    cpv: '',
    text: direct ? '#' + first : '',
    book: group?.book,
    buyer: group?.buyer || buyer || '',
    supplier: group?.supplier || supplier || '',
    from: month ? seed + '-01' : mode === 'published' || direct || buyer ? '' : today(),
    to: month
      ? new Date(Date.UTC(+seed.slice(0, 4), +seed.slice(5), 0)).toISOString().slice(0, 10)
      : '',
  }
}
export function Contracts({ initial = '' }: { initial?: string }) {
  const { db, books, visit } = useDesk()
  const [filter, change] = useState(() => period(initial))
  const group = filter.book
  const bookName =
    group && books.value?.find((b) => b.id === group.id && b.revision === group.revision)?.name
  const [selected, pick] = useState('')
  const [summary, totals] = useState(false)
  const [detail, inspect] = useState(false)
  const [parties, showParties] = useState(Boolean(filter.buyer || filter.supplier))
  const key = JSON.stringify(filter)
  const { value, error } = useQuery(key, () => window.nifrs.contracts(filter), 300)
  const notices = filter.mode === 'notices',
    ending = filter.mode === 'ending'
  const enabled = coverage(db, notices ? 'calls' : 'contracts').available
  const rows = value?.slice(0, 100)
  const item = rows?.find((r) => r.id === selected) || rows?.[0]
  const [links, setLinks] = useState(false)
  const hasLinks = !!item?.notice?.trail
  useEffect(() => {
    if (notices && item) setLinks(hasLinks)
  }, [notices, item, hasLinks])
  const list = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (selected && item?.id === selected)
      list.current?.querySelector('[aria-pressed="true"]')?.scrollIntoView({ block: 'nearest' })
  }, [selected, item])
  const deadline = filter.deadline ?? 'initial'
  const changes = coverage(db, 'changes')
  const label = notices ? 'Prazo para propostas' : ending ? 'Fim estimado' : 'Publicação'
  const exact = /^#\d+$/.test(filter.text.trim())
  const constrained = Boolean(
    ending ||
    group ||
    filter.buyer ||
    filter.supplier ||
    (filter.trail && filter.trail !== 'all') ||
    (filter.due && filter.due !== 'all') ||
    (filter.act && filter.act !== 'all') ||
    filter.announcement ||
    filter.from ||
    filter.to ||
    filter.cpv,
  )
  const page = filter.page ?? 0
  const edit = (patch: Partial<ContractFilter>) => {
    change({ ...filter, page: 0, ...patch })
    pick('')
  }
  function chooseMode(mode: ContractFilter['mode']) {
    edit({
      ...period(mode),
      book: group,
      buyer: filter.buyer,
      supplier: mode === 'notices' ? '' : filter.supplier,
      text: filter.text.startsWith('#') && (mode === 'notices') !== notices ? '' : filter.text,
      cpv: filter.cpv,
    })
  }
  if (group && !bookName && (books.value || books.error))
    return (
      <Notice>
        <p>A carteira foi alterada ou removida. Volta a escolher a seleção.</p>
        <button className="link" onClick={() => visit('books', '')}>
          Voltar às carteiras
        </button>
        <button className="control" onClick={() => visit('contracts', '')}>
          Limpar a pesquisa
        </button>
      </Notice>
    )
  return (
    <>
      <PageTitle title="Contratos">
        <SearchBox
          hint="Objeto, número ou NIF"
          value={filter.text}
          change={(text) => edit({ text })}
        />
        <button
          className="control"
          aria-pressed={parties}
          title={
            parties
              ? 'Limpar filtros de comprador e fornecedor'
              : 'Filtrar por comprador ou fornecedor'
          }
          onClick={() => {
            if (parties) edit({ buyer: '', supplier: '' })
            showParties(!parties)
          }}
        >
          <Users size={15} />
          Partes
        </button>
        <button className="control" disabled={!rows?.length} onClick={() => totals(true)}>
          <ChartColumn size={15} />
          Totais
        </button>
      </PageTitle>
      {summary && (
        <ContractTotals
          filter={filter}
          close={() => totals(false)}
          narrow={(from, to) => edit({ from, to })}
        />
      )}
      {detail && item && (
        <BaseDetails
          item={item}
          kind={notices ? 'notice' : 'contract'}
          close={() => inspect(false)}
          jump={(target, id) => {
            inspect(false)
            showParties(false)
            edit(
              target === 'notice'
                ? period('notices:' + id)
                : { ...period('published'), announcement: id },
            )
          }}
        />
      )}
      {group && (
        <div className="toolbar related-notice contract-group">
          <button
            className="link"
            onClick={() => visit('books', contractSeed(group))}
            title={bookName || 'Voltar à carteira'}
          >
            {bookName || 'Carteira'}
          </button>
          <span>{notices ? 'Anúncios dos membros como compradores' : bookCaption(group)}</span>
          <button
            className="icon"
            aria-label="Retirar filtro de carteira"
            onClick={() => edit({ book: undefined })}
          >
            <X size={14} />
          </button>
        </div>
      )}
      {filter.announcement && (
        <div className="toolbar related-notice">
          <span>
            Contratos do anúncio{' '}
            <button
              className="link"
              onClick={() => {
                edit(period('notices:' + filter.announcement))
                showParties(false)
              }}
            >
              #{filter.announcement}
            </button>
          </span>
          <button
            className="icon"
            aria-label="Retirar filtro de anúncio"
            onClick={() => edit({ announcement: '' })}
          >
            <X size={14} />
          </button>
        </div>
      )}
      {parties && (
        <div className="toolbar party-filters">
          <label>
            Comprador{' '}
            <input
              aria-label="NIF do comprador"
              className="control"
              placeholder="NIF"
              maxLength={40}
              spellCheck={false}
              autoComplete="off"
              value={filter.buyer}
              onChange={(e) => edit({ buyer: e.target.value })}
            />
          </label>
          {!notices && (
            <>
              <button
                className="icon"
                title="Inverter papéis"
                aria-label="Inverter papéis"
                onClick={() => edit({ buyer: filter.supplier, supplier: filter.buyer })}
              >
                <ArrowLeftRight size={15} />
              </button>
              <label>
                Fornecedor{' '}
                <input
                  aria-label="NIF do fornecedor"
                  className="control"
                  placeholder="NIF"
                  maxLength={40}
                  spellCheck={false}
                  autoComplete="off"
                  value={filter.supplier}
                  onChange={(e) => edit({ supplier: e.target.value })}
                />
              </label>
            </>
          )}
          <button
            className="icon"
            title="Limpar partes"
            aria-label="Limpar partes"
            onClick={() => {
              edit({ buyer: '', supplier: '' })
              showParties(false)
            }}
          >
            <X size={15} />
          </button>
        </div>
      )}
      <div className="toolbar">
        {group && !buysForBook(group) && filter.mode !== 'notices' ? (
          <Toggle<'published' | 'ending'>
            label="Portal BASE"
            options={{ published: 'Publicados', ending: 'A terminar' }}
            value={filter.mode}
            change={chooseMode}
          />
        ) : (
          <Toggle
            label="Portal BASE"
            options={{ published: 'Publicados', notices: 'Anúncios', ending: 'A terminar' }}
            value={filter.mode}
            change={chooseMode}
          />
        )}
        <input
          className="control short"
          placeholder="CPV"
          aria-label="Prefixo CPV"
          value={filter.cpv}
          onChange={(e) => edit({ cpv: e.target.value.replace(/\D/g, '').slice(0, 8) })}
        />
        <label>
          De{' '}
          <input
            className="control"
            type="date"
            disabled={notices && filter.due === 'missing'}
            value={filter.from}
            onChange={(e) => edit({ from: e.target.value })}
          />
        </label>
        <label>
          até{' '}
          <input
            className="control"
            type="date"
            disabled={notices && filter.due === 'missing'}
            value={filter.to}
            onChange={(e) => edit({ to: e.target.value })}
          />
        </label>
        <button
          className="link"
          onClick={() => {
            edit({ ...period(filter.mode), book: group })
            showParties(false)
          }}
        >
          Repor
        </button>
      </div>
      {notices && (
        <div className="toolbar deadline-tools">
          <Choice
            label="Tipo de ato"
            options={actLabels}
            value={filter.act ?? 'all'}
            change={(act) => edit({ act })}
          />
          <Choice
            label="Estado do prazo para propostas"
            options={dueLabels}
            value={filter.due ?? 'all'}
            change={(due) =>
              edit({ due, ...(due === 'missing' || due === 'review' ? { from: '', to: '' } : {}) })
            }
          />
          {links || filter.trail ? (
            <Choice
              label="Relação entre atos"
              options={trailLabels}
              value={filter.trail ?? 'all'}
              change={(trail) => edit({ trail })}
            />
          ) : (
            <span className="muted">
              {filter.due === 'review'
                ? 'Prazo anterior à publicação ou data inválida.'
                : 'Confirma o prazo e a hora nas peças.'}
            </span>
          )}
        </div>
      )}
      {ending && (
        <div className="toolbar deadline-tools">
          {changes.available ? (
            <Choice
              label="Prazo para estimar o fim"
              options={deadlineLabels}
              value={deadline}
              change={(deadline) => edit({ deadline })}
            />
          ) : (
            <span>Prazo inicial · Sem fonte de modificações</span>
          )}
          <span className="muted">
            {deadline === 'initial'
              ? 'Assinatura + prazo inicial · Sem prorrogações'
              : deadline === 'latest'
                ? 'Usa o inicial se não houver outro prazo publicado.'
                : 'O prazo mudou ou foi indicado pela primeira vez.'}
          </span>
          {changes.available && deadline !== 'initial' && (
            <span className="subtle">BASE · {changes.period}</span>
          )}
        </div>
      )}
      {!enabled ? (
        <Notice>Esta edição não inclui a fonte do Portal BASE selecionada.</Notice>
      ) : !rows ? (
        <Notice error={error} />
      ) : !item ? (
        <Notice>
          <div>
            <p>Sem registos para estes filtros.</p>
            {exact && constrained && (
              <button
                className="link"
                onClick={() => {
                  showParties(false)
                  edit(period((notices ? 'notices:' : 'contract:') + filter.text.trim().slice(1)))
                }}
              >
                Procurar {filter.text.trim()} sem os outros filtros
              </button>
            )}
          </div>
        </Notice>
      ) : (
        <div className="workspace">
          <div className="explorer">
            <div className="list-tools row spread">
              <span className="subtle">{label}</span>
              <strong>{notices ? 'Preço base' : 'Preço contratual'}</strong>
            </div>
            <div key={key} ref={list} className="plan-list">
              {rows.map((c) => (
                <button
                  key={c.id}
                  className="plan-row"
                  aria-pressed={c === item}
                  onClick={() => pick(c.id)}
                >
                  <span className="row-title">
                    <strong>{c.description}</strong>
                    <span className="row-meta">
                      #{c.id} · {c.date ? date(c.date) : 'Sem data'}
                      {c.notice?.trail === 'earlier'
                        ? ' · Ato posterior'
                        : c.notice?.trail === 'uncertain'
                          ? ' · Ligação a confirmar'
                          : c.procedure && ' · ' + c.procedure}
                    </span>
                  </span>
                  <span className="amount" title={money(c.price)}>
                    {compact(c.price)}
                  </span>
                </button>
              ))}
            </div>
            <div className="source-line row spread">
              <span>
                {page > 0 || value!.length > 100
                  ? 'Registos ' + count(page * 100 + 1) + '–' + count(page * 100 + rows.length)
                  : count(rows.length) + (rows.length === 1 ? ' registo' : ' registos')}
              </span>
              {(page > 0 || value!.length > 100) && (
                <div className="row">
                  <button
                    className="link"
                    disabled={!page}
                    onClick={() => edit({ page: page - 1 })}
                  >
                    <ChevronLeft size={14} />
                    Anterior
                  </button>
                  <button
                    className="link"
                    disabled={value!.length <= 100}
                    onClick={() => edit({ page: page + 1 })}
                  >
                    Seguinte
                    <ChevronRight size={14} />
                  </button>
                </div>
              )}
            </div>
          </div>
          <aside className="inspector contract-info" key={item.id}>
            <div className="row spread">
              <div className="eyebrow">
                BASE · {notices ? 'Anúncio' : 'Contrato'} {item.id}
              </div>
              <button className="link" onClick={() => inspect(true)}>
                {notices ? 'Ver procedimento' : 'Ver histórico'}
              </button>
            </div>
            <h2>{item.description}</h2>
            <p className="muted">
              {[item.procedure, item.notice?.act].filter(Boolean).join(' · ')}
            </p>
            {item.notice?.trail && item.notice.trail !== 'alone' && (
              <p className={item.notice.trail === 'last' ? 'muted' : 'caution'} role="note">
                {trailNotes[item.notice.trail]} ·{' '}
                <button className="link" onClick={() => inspect(true)}>
                  Consultar atos
                </button>
              </p>
            )}
            {item.notice?.due === 'review' && (
              <p className="caution" role="note">
                Data a confirmar ·{' '}
                {item.date && item.notice.published && item.date < item.notice.published
                  ? 'O prazo antecede a publicação deste ato.'
                  : 'A publicação ou o prazo não tem uma data válida.'}
              </p>
            )}
            <dl className="facts">
              <div>
                <dt>{label}</dt>
                <dd>{item.date ? date(item.date) : 'Sem prazo indicado'}</dd>
              </div>
              <div>
                <dt>{notices ? 'Preço base' : 'Preço contratual'}</dt>
                <dd>{money(item.price)}</dd>
              </div>
              {item.notice && (
                <>
                  <div>
                    <dt>N.º do anúncio</dt>
                    <dd>{item.notice.number ?? '—'}</dd>
                  </div>
                  <div>
                    <dt>Publicação do ato</dt>
                    <dd>{date(item.notice.published)}</dd>
                  </div>
                </>
              )}
              {!notices && (
                <>
                  <div>
                    <dt>Assinatura</dt>
                    <dd>{date(item.signed)}</dd>
                  </div>
                  <div>
                    <dt>Prazo inicial</dt>
                    <dd>{item.days ? item.days + ' dias' : '—'}</dd>
                  </div>
                  {item.appliedDays != null && (
                    <>
                      <div>
                        <dt>Fim inicial estimado</dt>
                        <dd>{date(item.initialEnd ?? null)}</dd>
                      </div>
                      <div>
                        <dt>Prazo aplicado</dt>
                        <dd>{count(item.appliedDays)} dias</dd>
                      </div>
                      <div>
                        <dt>Modificação</dt>
                        <dd>{item.changeDay ? date(item.changeDay) : 'Sem novo prazo'}</dd>
                      </div>
                    </>
                  )}
                </>
              )}
              <div>
                <dt>CPV</dt>
                <dd>{item.cpv || '—'}</dd>
              </div>
            </dl>
            {item.parties.map((p, i) => (
              <div className="party" key={i}>
                <div className="row spread">
                  <small>
                    {p.role === 'adjudicante' ? 'Comprador' : 'Fornecedor'} · {p.nif}
                  </small>
                  <button
                    className="link party-filter"
                    disabled={
                      p.nif ===
                      asNif((p.role === 'adjudicante' ? filter.buyer : filter.supplier) || '')
                    }
                    aria-label={
                      'Filtrar por ' +
                      (p.role === 'adjudicante' ? 'comprador ' : 'fornecedor ') +
                      p.nif
                    }
                    onClick={() => {
                      showParties(true)
                      edit({
                        [p.role === 'adjudicante' ? 'buyer' : 'supplier']: p.nif,
                        text:
                          filter.text.startsWith('#') || asNif(filter.text) === p.nif
                            ? ''
                            : filter.text,
                      })
                    }}
                  >
                    Filtrar
                  </button>
                </div>
                <EntityLink nif={p.nif}>{p.name}</EntityLink>
              </div>
            ))}
            {ending && (
              <p className="caution">
                Assinatura mais o prazo escolhido, com pelo menos 180 dias e sem fecho registado.
                {deadline !== 'initial' &&
                  ' Não se estimam prazos sem data, contraditórios ou inválidos.'}{' '}
                Confirma as datas no contrato. O preço é o inicial.
              </p>
            )}
            {notices && (
              <p className="caution">
                Verifica o prazo no anúncio publicado. Limpa as duas datas para incluir anúncios sem
                prazo indicado.
              </p>
            )}
          </aside>
        </div>
      )}
    </>
  )
}
