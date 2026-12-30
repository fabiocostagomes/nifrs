import { useLayoutEffect, useRef, useState } from 'react'
import { Search, X } from 'lucide-react'
import { coverage } from './coverage'
import { quickFind } from './quick-find'
import type { BaseHit, Hit } from './quick-find'
import { has, useDesk, useQuery } from './shared'
import type { Summary } from './types'

export function QuickDialog({
  close,
  showBase,
  history,
}: {
  close: () => void
  showBase: (hit: BaseHit) => void
  history: () => Promise<Summary[]>
}) {
  const { db, plan, open, visit } = useDesk()
  const ref = useRef<HTMLDialogElement>(null)
  const [query, change] = useState('')
  const [cursor, move] = useState(0)
  const enter = useRef(false)
  const text = query.trim()
  const ready = text.length >= 2
  const canSearchCalls = has(db, 'pt2030_operacoes') || has(db, 'prr_projetos')
  const { value, error } = useQuery(
    JSON.stringify([text, !!plan.value]),
    () =>
      quickFind(text, window.nifrs, {
        plan: plan.value,
        approved: canSearchCalls ? history : undefined,
        contracts: coverage(db, 'contracts').available,
        notices: coverage(db, 'calls').available,
      }),
    180,
  )
  const hits = value?.hits ?? []
  const active = hits[cursor] ? cursor : 0
  function select(hit: Hit) {
    close()
    if ('kind' in hit.target) showBase(hit.target)
    else open(hit.target)
  }
  useLayoutEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    dialog.querySelector('input')?.focus()
    return () => dialog.close()
  }, [])
  useLayoutEffect(() => {
    if (enter.current && (value || error)) {
      enter.current = false
      const exact = hits.filter((hit) => hit.code.toLowerCase() === text.toLowerCase())
      if ((hits.length === 1 || exact.length === 1) && !value?.notes.length && !hits[0]?.repeated)
        select(hits[0])
    }
    ref.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' })
  }, [value, error, active])
  return (
    <dialog
      ref={ref}
      className="quick-find"
      aria-label="Pesquisa rápida"
      onCancel={(e) => {
        e.preventDefault()
        close()
      }}
      onClick={(e) => {
        if (e.target === e.currentTarget) close()
      }}
    >
      <div className="quick-entry">
        <Search size={18} />
        <input
          role="combobox"
          aria-label="Pesquisar na base local"
          aria-controls="quick-list"
          aria-expanded={hits.length > 0}
          aria-autocomplete="list"
          aria-activedescendant={hits.length ? 'quick-hit-' + active : undefined}
          spellCheck={false}
          autoComplete="off"
          maxLength={200}
          placeholder="Nome, NIF, código ou #contrato"
          value={query}
          onChange={(e) => {
            enter.current = false
            move(0)
            change(e.target.value)
          }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing) return
            if (e.key === 'Enter') {
              e.preventDefault()
              if (e.repeat) return
              if (hits[active]) select(hits[active])
              else enter.current = ready && !value && !error
            } else if (hits.length && (e.key === 'ArrowDown' || e.key === 'ArrowUp')) {
              e.preventDefault()
              move((active + (e.key === 'ArrowDown' ? 1 : -1) + hits.length) % hits.length)
            }
          }}
        />
        <button className="icon" aria-label="Fechar pesquisa" onClick={close}>
          <X size={16} />
        </button>
      </div>
      {!ready && (
        <dl className="quick-hints">
          <dt>Entidade</dt>
          <dd>Nome ou NIF coletivo</dd>
          <dt>Avisos</dt>
          <dd>Designação, código ou número da previsão</dd>
          <dt>Operação</dt>
          <dd>Código completo, tal como publicado</dd>
          <dt>Portal BASE</dt>
          <dd># seguido do ID de contrato ou anúncio</dd>
        </dl>
      )}
      <div id="quick-list" role="listbox" aria-label="Resultados rápidos" hidden={!hits.length}>
        {hits.map((hit, i) => (
          <div
            id={'quick-hit-' + i}
            key={hit.label + hit.code}
            role="option"
            aria-selected={i === active}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => select(hit)}
          >
            <span>{hit.label}</span>
            <div>
              <strong>
                {hit.code}
                {hit.repeated && <small>Nome partilhado · Confirma o NIF</small>}
              </strong>
              <span>{hit.title}</span>
            </div>
          </div>
        ))}
      </div>
      <div role="status">
        {ready &&
          (error ? (
            <p>Não foi possível consultar a base local.</p>
          ) : !value ? (
            <p>A pesquisar…</p>
          ) : value.notes.length ? (
            value.notes.map((n) => <p key={n}>{n}</p>)
          ) : !hits.length ? (
            <p>Sem resultados nesta edição.</p>
          ) : null)}
      </div>
      <footer>
        <span>
          <kbd>↑</kbd> <kbd>↓</kbd> Selecionar
        </span>
        <span>
          <kbd>Enter</kbd> Abrir
        </span>
        <span>
          <kbd>Esc</kbd> Voltar
        </span>
        {value?.more && (
          <button
            className="link"
            onClick={() => {
              close()
              visit('entities', text)
            }}
          >
            Ver mais em Entidades
          </button>
        )}
        <span>Até 5 por categoria</span>
      </footer>
    </dialog>
  )
}
