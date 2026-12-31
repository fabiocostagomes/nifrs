import { asNif } from './identifiers'
import { useState } from 'react'
import {
  ArrowLeft,
  CalendarDays,
  ChevronRight,
  Folder,
  FolderPlus,
  Folders,
  Pencil,
  RefreshCw,
  Trash2,
} from 'lucide-react'
import { contractOrigin } from './book-contracts'
import { BookContractReport } from './book-contract-report'
import { BookReport } from './book-report'
import { BookEditor } from './book-editor'
import { Pick } from './entities'
import { count, matches } from './model'
import {
  EntityLink,
  Nif,
  Notice,
  PageTitle,
  SearchBox,
  Toggle,
  useDesk,
  useQuery,
  useTask,
} from './shared'
import type { Book } from './books'

export function Library({ initial = '' }: { initial?: string }) {
  const { books, reloadBooks, visit, selection } = useDesk()
  const group = contractOrigin(initial)?.book
  const [id, choose] = useState(group?.id ?? initial)
  const [text, change] = useState('')
  const [query, filter] = useState('')
  const [section, view] = useState<'members' | 'funding' | 'contracts'>(
    group ? 'contracts' : 'members',
  )
  const [editing, edit] = useState(false)
  const { start, feedback, pending, clear } = useTask()
  const book = books.value?.find((b) => b.id === id)
  const current = useQuery(id + ':' + book?.revision, () =>
    book ? window.nifrs.openBook(id) : Promise.resolve(null),
  )
  function show(next: string) {
    clear()
    view('members')
    choose(next)
    filter('')
  }
  function commit(value: Book) {
    edit(false)
    show(value.id)
  }
  const value = current.value
  const term = asNif(query) ?? query
  const rows = value?.list.parties.filter((p) => matches(p.name + ' ' + p.nif, term))
  const missing = value?.list.missing.filter((n) => matches(n, term))
  const visible = books.value?.filter((b) => matches(b.name, text))
  const cross = (b: Book) => visit('watch', 'book:' + b.id)
  return (
    <>
      <PageTitle title="Carteiras">
        {id ? (
          <>
            <button className="link" onClick={() => show('')}>
              <ArrowLeft size={14} />
              Todas
            </button>
            <SearchBox hint="Filtrar por NIF ou nome" value={query} change={filter} />
            {book && (
              <button className="primary" onClick={() => cross(book)}>
                <CalendarDays size={15} />
                Cruzar avisos
              </button>
            )}
          </>
        ) : (
          <>
            <SearchBox hint="Filtrar carteiras" value={text} change={change} />
            <button className="primary" onClick={() => edit(true)}>
              <FolderPlus size={15} />
              Nova carteira
            </button>
          </>
        )}
      </PageTitle>
      <div className="page-scroll books">
        <div className="row spread book-title">
          <h2>{id ? book?.name : 'Carteiras privadas'}</h2>
          <div className="row">
            {book && (
              <>
                <button className="control" disabled={!value || pending} onClick={() => edit(true)}>
                  <Pencil size={14} />
                  Editar carteira
                </button>
                <button
                  className="icon"
                  title="Apagar carteira"
                  aria-label="Apagar carteira"
                  disabled={pending}
                  onClick={() =>
                    start(async () => {
                      if (await window.nifrs.removeBook(id, book.revision)) {
                        reloadBooks()
                        show('')
                        return 'Carteira apagada.'
                      }
                    })
                  }
                >
                  <Trash2 size={16} />
                </button>
              </>
            )}
            <button
              className="icon"
              title="Atualizar carteiras"
              aria-label="Atualizar carteiras"
              onClick={reloadBooks}
            >
              <RefreshCw size={15} />
            </button>
          </div>
        </div>
        {feedback}
        {!books.value ? (
          <Notice error={books.error} />
        ) : !id ? (
          <>
            <p className="muted">
              Listas de NIFs deste perfil. Só as entidades que escolhes acompanhar geram histórico
              de alterações.
            </p>
            {!visible?.length ? (
              <Notice>
                <Folders />
                <strong>
                  {text
                    ? 'Nenhuma carteira corresponde à pesquisa.'
                    : 'Agrupa as entidades que consultas em conjunto.'}
                </strong>
                {text ? (
                  <button className="link" onClick={() => change('')}>
                    Limpar pesquisa
                  </button>
                ) : (
                  <>
                    <span>
                      Cria uma carteira ou guarda uma seleção a partir de uma ficha ou de
                      Cruzamentos.
                    </span>
                    <button className="control" onClick={() => edit(true)}>
                      <FolderPlus size={15} />
                      Criar carteira
                    </button>
                  </>
                )}
              </Notice>
            ) : (
              <table aria-label="Carteiras privadas">
                <thead>
                  <tr>
                    <th>Nome</th>
                    <th className="num">Entidades</th>
                    <th>Alterada em</th>
                    <th />
                  </tr>
                </thead>
                <tbody>
                  {visible.map((b) => (
                    <tr className="action-row" key={b.id} onClick={() => show(b.id)}>
                      <td>
                        <button className="record-link book-link">
                          <Folder size={14} />
                          {b.name}
                        </button>
                      </td>
                      <td className="num">{count(b.size)}</td>
                      <td className="nowrap">{new Date(b.updated).toLocaleDateString('pt-PT')}</td>
                      <td>
                        <button
                          className="link"
                          onClick={(e) => {
                            e.stopPropagation()
                            cross(b)
                          }}
                        >
                          Cruzar avisos
                          <ChevronRight size={14} />
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </>
        ) : !book ? (
          <Notice>A carteira foi removida. Volta à lista para escolher outra.</Notice>
        ) : !value ? (
          <Notice error={current.error} />
        ) : (
          <>
            <div className="row spread book-switch">
              <Toggle
                label="Vista da carteira"
                options={{
                  members: 'Entidades',
                  funding: 'Financiamento',
                  contracts: 'Contratação',
                }}
                value={section}
                change={view}
              />
              <p className="muted">
                {count(value.list.parties.length)} de {count(book.size)}{' '}
                {book.size === 1 ? 'entidade identificada' : 'entidades identificadas'} nesta edição
              </p>
              {!!selection.length && (
                <button className="link" onClick={() => visit('compare')}>
                  Comparar seleção ({selection.length})<ChevronRight size={14} />
                </button>
              )}
            </div>
            {value.list.missing.length > 0 && (
              <p className="caption-note">
                Os NIFs sem registo nesta edição permanecem na carteira. Podes consultá-los
                novamente quando mudares de base.
              </p>
            )}
            {section === 'contracts' ? (
              <BookContractReport
                initial={group?.revision === book.revision ? group : undefined}
                key={book.revision}
                value={value}
                text={query}
                change={filter}
              />
            ) : section === 'funding' ? (
              <BookReport key={book.revision} value={value} text={query} change={filter} />
            ) : !rows?.length && !missing?.length ? (
              <Notice>Sem entidades para esta pesquisa.</Notice>
            ) : (
              <table aria-label="Entidades da carteira">
                <thead>
                  <tr>
                    <th aria-label="Comparar" />
                    <th>Entidade</th>
                    <th>NIF</th>
                  </tr>
                </thead>
                <tbody>
                  {rows?.map((p) => (
                    <tr key={p.nif}>
                      <td className="action-cell">
                        <Pick
                          entity={{ nif: p.nif, nome_principal: p.name, sede: null, cae: null }}
                        />
                      </td>
                      <td>
                        <EntityLink nif={p.nif}>{p.name}</EntityLink>
                      </td>
                      <td>
                        <Nif value={p.nif} />
                      </td>
                    </tr>
                  ))}
                  {missing?.map((nif) => (
                    <tr key={nif}>
                      <td />
                      <td>Sem registo nesta edição</td>
                      <td>
                        <Nif value={nif} />
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </>
        )}
      </div>
      {editing && <BookEditor book={value ?? undefined} close={() => edit(false)} saved={commit} />}
    </>
  )
}
