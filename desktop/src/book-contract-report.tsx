import { useState } from 'react'
import { ChevronLeft, ChevronRight, X } from 'lucide-react'
import { asNif } from './identifiers'
import {
  contractSides,
  contractScopes,
  contractSeed,
  noticeSeed,
  buysForBook,
} from './book-contracts'
import type { ContractScope, ContractSide, ContractBook, ContractMember } from './book-contracts'
import { count, date, matches, money } from './model'
import { Choice, EntityLink, Notice, Toggle, useDesk, useQuery } from './shared'
import type { OpenBook } from './books'
import { coverage } from './coverage'

type Props = {
  initial?: ContractBook
  value: OpenBook
  text: string
  change: (text: string) => void
}
const size = 50

export function BookContractReport({ initial, value, text, change }: Props) {
  const { visit, db } = useDesk()
  const [side, role] = useState<ContractSide>(initial?.side ?? 'supplier')
  const [scope, restrict] = useState<ContractScope>(initial?.scope ?? 'all')
  const [view, choose] = useState<'members' | 'others'>('members')
  const { book, list } = value
  const filter = { id: book.id, revision: book.revision, side, scope }
  const { value: data, error } = useQuery(JSON.stringify(filter), () =>
    window.nifrs.bookContracts(filter),
  )
  const other = side === 'supplier' ? 'Compradores' : 'Fornecedores'
  const note =
    scope === 'shared'
      ? 'Pelo menos dois membros figuram como ' +
        (side === 'supplier' ? 'fornecedores.' : 'compradores.')
      : scope === 'internal'
        ? 'Pelo menos um membro compra a outro. Podem participar também entidades de fora da carteira.'
        : ''
  const notices = coverage(db, 'calls').available && (
    <button className="control" onClick={() => visit('contracts', noticeSeed(filter))}>
      Ver anúncios
      <ChevronRight size={14} />
    </button>
  )
  if (!coverage(db, 'contracts').available)
    return (
      <section className="book-funding" aria-label="Contratação da carteira">
        {notices && <div className="row funding-filters">{notices}</div>}
        <Notice>Esta edição não inclui contratos do Portal BASE.</Notice>
      </section>
    )
  return (
    <section className="book-funding" aria-label="Contratação da carteira">
      <div className="row spread funding-filters">
        <div className="row">
          <Toggle label="Papel da carteira" options={contractSides} value={side} change={role} />
          <Choice
            label="Relação na carteira"
            options={contractScopes}
            value={scope}
            change={restrict}
          />
        </div>
        <div className="row">
          {buysForBook(filter) && notices}
          <button
            className="control"
            disabled={!data?.totals.count}
            onClick={() => visit('contracts', contractSeed(filter))}
          >
            Ver contratos <ChevronRight size={14} />
          </button>
        </div>
      </div>
      {!data ? (
        <Notice error={error} />
      ) : (
        <>
          <div className="stats funding-stats" aria-label="Contratos da carteira">
            <div>
              <span>Membros com contratos</span>
              <strong>
                {count(data.members.length)} de {count(list.parties.length)}
              </strong>
            </div>
            <div>
              <span>Contratos distintos</span>
              <strong>{count(data.totals.count)}</strong>
            </div>
            <div>
              <span>Preço contratual</span>
              <strong>{money(data.totals.value)}</strong>
            </div>
            <div>
              <span>{other} identificados</span>
              <strong>{count(data.others.length)}</strong>
            </div>
          </div>
          <p className="caption-note">
            {note && note + ' '}Cada contrato conta uma vez no total. O preço é integral e pode
            repetir-se nas linhas das entidades.
            {data.totals.priced < data.totals.count &&
              ' Preço conhecido em ' +
                count(data.totals.priced) +
                ' de ' +
                count(data.totals.count) +
                ' contratos.'}
          </p>
          {!data.totals.count ? (
            <Notice>Sem contratos para este papel e relação.</Notice>
          ) : (
            <>
              <div className="row spread funding-tools">
                <Toggle
                  label="Partes dos contratos"
                  options={{ members: 'Membros da carteira', others: other }}
                  value={view}
                  change={choose}
                />
                {text && (
                  <button className="link" onClick={() => change('')}>
                    Limpar filtro da tabela <X size={14} />
                  </button>
                )}
              </div>
              <Parties
                key={JSON.stringify([filter, text, view])}
                title={view === 'members' ? 'Membros com contratos' : other + ' identificados'}
                group={filter}
                rows={data[view]}
                text={text}
                opposite={view === 'others'}
              />
            </>
          )}
        </>
      )}
    </section>
  )
}

function Parties({
  group,
  title,
  rows,
  text,
  opposite,
}: {
  group: ContractBook
  title: string
  rows: ContractMember[]
  text: string
  opposite: boolean
}) {
  const { visit } = useDesk()
  const [page, go] = useState(0)
  const term = asNif(text) ?? text
  const shown = term ? rows.filter((item) => matches(item.nif + ' ' + item.name, term)) : rows
  const start = page * size
  const finish = Math.min(shown.length, start + size)
  if (!shown.length)
    return (
      <Notice>
        {text ? 'Sem entidades para esta pesquisa.' : 'Sem entidades identificadas nesta edição.'}
      </Notice>
    )
  return (
    <>
      {(text || shown.length > size) && (
        <div className="row spread funding-pages">
          <span>
            {count(start + 1)}–{count(finish)} de {count(shown.length)}
            {text ? ' · O filtro só altera a tabela.' : ''}
          </span>
          {shown.length > size && (
            <div className="row">
              <button
                className="icon"
                aria-label="Partes anteriores"
                disabled={!start}
                onClick={() => go(page - 1)}
              >
                <ChevronLeft size={15} />
              </button>
              <button
                className="icon"
                aria-label="Mais partes"
                disabled={finish === shown.length}
                onClick={() => go(page + 1)}
              >
                <ChevronRight size={15} />
              </button>
            </div>
          )}
        </div>
      )}
      <table aria-label={title}>
        <thead>
          <tr>
            <th>Entidade</th>
            <th className="num">Contratos</th>
            <th className="num">Preço integral</th>
            <th className="num">Publicação mais recente</th>
          </tr>
        </thead>
        <tbody>
          {shown.slice(start, finish).map((item) => (
            <tr key={item.nif}>
              <td>
                <EntityLink nif={item.nif}>{item.name}</EntityLink>
                <small>{item.nif}</small>
              </td>
              <td className="num">
                <button
                  className="link contract-number"
                  aria-label={'Ver contratos de ' + item.nif + ' nesta carteira'}
                  onClick={() => visit('contracts', contractSeed(group, item.nif, opposite))}
                >
                  {count(item.count)} <ChevronRight size={12} />
                </button>
              </td>
              <td className="num">
                {money(item.value)}
                {item.priced < item.count && <small>{count(item.priced)} com preço</small>}
              </td>
              <td className="num">{date(item.latest)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  )
}
