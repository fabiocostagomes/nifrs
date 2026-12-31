import { useEffect, useImperativeHandle, useLayoutEffect, useRef, useState } from 'react'
import { Check, FolderPlus, Folders, Plus, X } from 'lucide-react'
import { count } from './model'
import { useDesk, useQuery, useTask, Notice } from './shared'
import type { Book, OpenBook } from './books'
import type { Party, Portfolio } from './portfolio'

type Draft = { nif: string; name?: string }
function merged(items: Draft[], extra: Draft[]) {
  return [...new Map([...items, ...extra].map((p) => [p.nif, p])).values()]
}
export function listInfo(list: Portfolio) {
  return [
    list.duplicates && 'Repetidos ' + count(list.duplicates),
    list.excluded && 'Excluídos por privacidade ' + count(list.excluded),
    list.invalid && 'Inválidos ' + count(list.invalid),
    list.missing.length && 'Sem registo na base ' + count(list.missing.length),
  ]
    .filter(Boolean)
    .join(' · ')
}
type NewBook = { name: string; items: Draft[] }
type Actions = { close: () => void; saved: (book: Book) => void }

function Members({
  initial,
  extra,
  close,
  saved,
  choose,
  request,
  draft,
}: Actions & {
  draft: React.RefObject<NewBook | null>
  request: React.Ref<() => void>
  initial?: OpenBook
  extra: Party[]
  choose?: React.ReactNode
}) {
  const { reloadBooks } = useDesk()
  const original = initial?.book
  const [name, rename] = useState(original?.name ?? draft.current?.name ?? '')
  const [baseline] = useState<Draft[]>(() =>
    merged(
      [...(initial?.list.parties ?? []), ...(initial?.list.missing ?? []).map((nif) => ({ nif }))],
      extra,
    ),
  )
  const [items, setItems] = useState((!original && draft.current?.items) || baseline)
  // Ao escolher outro destino, o rascunho da carteira nova fica à espera.
  useEffect(() => {
    if (!original) draft.current = { name, items }
  }, [original, draft, name, items])
  const [input, change] = useState('')
  const [info, notify] = useState('')
  const { start, pending, feedback } = useTask()
  const locked = !!choose && !!original
  const tooMany = items.length > 500
  const [confirm, ask] = useState(false)
  const dirty =
    name !== (original?.name ?? '') ||
    !!input.trim() ||
    items.length !== baseline.length ||
    items.some((p, i) => p.nif !== baseline[i].nif)
  const dismiss = () => {
    if (!pending) dirty ? ask(true) : close()
  }
  useImperativeHandle(request, () => dismiss)
  useEffect(() => {
    if (!dirty && !pending) return
    function prevent(e: BeforeUnloadEvent) {
      e.preventDefault()
      if (!pending) ask(true)
    }
    window.addEventListener('beforeunload', prevent)
    return () => window.removeEventListener('beforeunload', prevent)
  }, [dirty, pending])
  const add = () =>
    start(async () => {
      const list = await window.nifrs.portfolio(input)
      const next = merged(items, list.parties)
      if (next.length > 500) throw new Error('Uma carteira pode ter até 500 entidades.')
      const n = next.length - items.length
      setItems(next)
      change('')
      notify(
        [
          'Adicionadas ' + count(n),
          listInfo({ ...list, duplicates: list.duplicates + list.parties.length - n }),
        ]
          .filter(Boolean)
          .join(' · '),
      )
    })
  const save = () =>
    start(async () => {
      const result = await window.nifrs.saveBook({
        id: original?.id,
        revision: original?.revision,
        name,
        nifs: items.map((x) => x.nif),
      })
      reloadBooks()
      saved(result)
    })
  const unchanged = locked && items.length === original.size
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        if (
          !pending &&
          !confirm &&
          !unchanged &&
          !tooMany &&
          items.length &&
          name.trim() &&
          !input.trim()
        )
          void save()
      }}
    >
      <header className="dialog-title row spread">
        <span className="row">
          <Folders size={15} />
          {choose ? 'Guardar em carteira' : original ? 'Editar carteira' : 'Nova carteira'}
        </span>
        <button
          type="button"
          className="icon"
          aria-label="Fechar"
          disabled={pending}
          onClick={dismiss}
        >
          <X size={15} />
        </button>
      </header>
      <div className="editor-body">
        <fieldset disabled={pending || confirm}>
          {choose}
          {!locked && (
            <label>
              Nome da carteira
              <input
                aria-label="Nome da carteira"
                maxLength={80}
                required
                placeholder="Ex. Indústria do Centro"
                value={name}
                onChange={(e) => rename(e.target.value)}
                autoComplete="off"
                spellCheck={false}
              />
            </label>
          )}
          {!choose && (
            <>
              <label>
                NIFs a acrescentar
                <textarea
                  aria-label="NIFs a acrescentar"
                  rows={3}
                  value={input}
                  onChange={(e) => change(e.target.value)}
                  spellCheck={false}
                  autoComplete="off"
                  placeholder="Um por linha ou separados por vírgula"
                />
              </label>
              <div className="row">
                <button type="button" className="control" disabled={!input.trim()} onClick={add}>
                  <Plus size={14} />
                  Adicionar NIFs
                </button>
                <span className="small" role="status">
                  {info}
                </span>
              </div>
            </>
          )}
          <div className="row spread book-count">
            <b>{count(items.length)} de 500 entidades</b>
            {locked && (
              <span className="small">
                {unchanged
                  ? 'Já pertencem à carteira'
                  : 'A acrescentar · ' + count(items.length - original.size)}
              </span>
            )}
          </div>
          {tooMany && <p role="alert">A seleção excede o limite de 500 entidades.</p>}
          {!!items.length && (
            <ul className="book-members">
              {items.map((p) => (
                <li key={p.nif}>
                  <code>{p.nif}</code>
                  <span>{p.name || 'Sem registo nesta edição'}</span>
                  {!locked && (
                    <button
                      type="button"
                      className="icon"
                      title="Retirar da carteira"
                      aria-label={'Retirar ' + p.nif}
                      onClick={() => {
                        setItems((current) => current.filter((item) => item.nif !== p.nif))
                        notify('')
                      }}
                    >
                      <X size={14} />
                    </button>
                  )}
                </li>
              ))}
            </ul>
          )}
        </fieldset>
        <p className="small">
          O nome da carteira e os NIFs ficam guardados neste perfil, sem cifra. Os nomes das
          entidades são consultados em cada edição. O acompanhamento fica inalterado.
        </p>
      </div>
      {confirm ? (
        <footer key="discard" className="row">
          <b>Alterações por guardar</b>
          <div className="row">
            <button type="button" className="control" onClick={close}>
              Descartar
            </button>
            <button type="button" className="primary" autoFocus onClick={() => ask(false)}>
              Continuar a editar
            </button>
          </div>
        </footer>
      ) : (
        <footer key="edit" className="row">
          <div aria-live="polite">{feedback}</div>
          <div className="row">
            <button type="button" className="control" disabled={pending} onClick={dismiss}>
              Cancelar
            </button>
            <button
              className="primary"
              type="submit"
              disabled={
                pending || !items.length || !name.trim() || !!input.trim() || tooMany || unchanged
              }
            >
              {pending ? 'A consultar…' : locked ? 'Adicionar à carteira' : 'Guardar carteira'}
            </button>
          </div>
        </footer>
      )}
    </form>
  )
}

export function BookEditor({
  book,
  extra,
  close,
  saved,
}: Actions & { book?: OpenBook; extra?: Party[] }) {
  const { books } = useDesk()
  const dialog = useRef<HTMLDialogElement>(null)
  const request = useRef<() => void>(null)
  const draft = useRef<NewBook>(null)
  const [id, pick] = useState('')
  const selected = useQuery(id, () => (id ? window.nifrs.openBook(id) : Promise.resolve(null)))
  useLayoutEffect(() => {
    const el = dialog.current!
    el.showModal()
    el.querySelector('input')?.focus()
    return () => el.close()
  }, [])
  const selector =
    extra && books.value?.length ? (
      <label>
        Destino
        <select
          aria-label="Destino da carteira"
          className="control"
          value={id}
          onChange={(e) => pick(e.target.value)}
        >
          <option value="">Nova carteira</option>
          {books.value.map((b) => (
            <option key={b.id} value={b.id}>
              {b.name} · {count(b.size)}
            </option>
          ))}
        </select>
      </label>
    ) : undefined
  return (
    <dialog
      className="book-editor"
      aria-label="Carteira privada"
      ref={dialog}
      onCancel={(e) => {
        e.preventDefault()
        if (request.current) request.current()
        else close()
      }}
    >
      {id && !selected.value ? (
        <div className="editor-body">
          {selector}
          <Notice error={selected.error} />
          <button className="control" onClick={close}>
            Cancelar
          </button>
        </div>
      ) : (
        <Members
          key={id}
          request={request}
          draft={draft}
          initial={book ?? selected.value ?? undefined}
          extra={extra ?? []}
          choose={selector}
          close={close}
          saved={saved}
        />
      )}
    </dialog>
  )
}

export function StoreMembers({
  parties,
  compact = false,
}: {
  parties: Party[]
  compact?: boolean
}) {
  const [show, toggle] = useState(false)
  const [saved, changed] = useState<Book>()
  const { visit, books } = useDesk()
  const result =
    saved && books.value?.find((b) => b.id === saved.id && b.revision === saved.revision)
  const title = result ? 'Abrir carteira ' + result.name : 'Guardar em carteira'
  return (
    <>
      <button
        className={compact ? 'icon' : 'control'}
        disabled={parties.length > 500}
        title={parties.length > 500 ? 'A seleção excede o limite de 500 entidades.' : title}
        aria-label={title}
        onClick={() => (result ? visit('books', result.id) : toggle(true))}
      >
        {result ? <Check size={15} /> : <FolderPlus size={15} />}
        {!compact && (result ? 'Ver carteira' : 'Carteira')}
      </button>
      {show && (
        <BookEditor
          extra={parties}
          close={() => toggle(false)}
          saved={(b) => {
            changed(b)
            toggle(false)
          }}
        />
      )}
    </>
  )
}
