import { useState } from 'react'
import { Bell, CalendarPlus, Check, FilePenLine, Star } from 'lucide-react'
import { count, date, matches, names } from './model'
import { Favorite, reminderLabel, useNotices } from './private-notices'
import { forecastRef, noticeKey, type SavedNotice } from './saved'
import { Notice, SearchBox, Toggle, useDesk, useTask, type Remote } from './shared'
import type { Plan } from './types'

function SavedRow({ item, current }: { item: SavedNotice; current: boolean }) {
  const { visit, open } = useDesk()
  const { edit, save, busy, now } = useNotices()
  const task = useTask()
  const { ref, reminders } = item
  const next = reminders[0]
  const due = next <= now
  const title = ref.title || ref.id
  const source =
    ref.kind === 'plan'
      ? 'Previsão ' + ref.id + ' · ' + names(ref.program) + ' · Plano de ' + date(ref.edition)
      : (ref.kind === 'prr' ? 'PRR' : 'Portugal 2030') + ' · ' + ref.id
  return (
    <tr>
      <td>
        <Favorite item={item} compact />
      </td>
      <td>
        {current ? (
          <button
            className="record-link"
            onClick={() =>
              ref.kind === 'plan' ? visit('plan', ref.id) : open({ type: 'call', id: ref.id })
            }
          >
            {title}
          </button>
        ) : (
          <strong>{title}</strong>
        )}
        <small>
          {source}
          {current ? '' : ' · Fora do plano atual'}
        </small>
        {task.feedback}
      </td>
      <td>
        <button
          className={item.hasNote ? 'link' : 'muted-action'}
          onClick={() => edit(item, 'note')}
          aria-haspopup="dialog"
        >
          <FilePenLine size={14} />
          {item.hasNote ? 'Ler nota' : 'Adicionar'}
        </button>
      </td>
      <td>
        <button
          className={next ? 'record-link' : 'muted-action'}
          onClick={() => edit(item, 'reminders')}
          aria-haspopup="dialog"
        >
          <Bell size={14} />
          {next ? reminderLabel(next) : 'Agendar'}
        </button>
        {next && (
          <small className={due ? 'pending-time' : ''}>
            {due ? 'Por tratar' : 'Agendado'}
            {reminders.length > 1 && ' · +' + count(reminders.length - 1)}
          </small>
        )}
      </td>
      <td>
        {due && (
          <button
            className="link"
            disabled={busy || task.pending}
            onClick={() => task.start(() => save({ ...item, reminders: reminders.slice(1) }))}
          >
            <Check size={15} />
            Concluir
          </button>
        )}
      </td>
    </tr>
  )
}

export function SavedList({ plan, reminders }: { plan: Remote<Plan>; reminders: boolean }) {
  const task = useTask()
  const { items, busy, error, reload, now } = useNotices()
  const [query, search] = useState('')
  const [mode, pick] = useState<'all' | 'favorites' | 'notes' | 'reminders'>(
    reminders ? 'reminders' : 'all',
  )
  const available = new Set(
    plan.value?.avisos.map((p) => noticeKey(forecastRef(p, plan.value!.edicao))),
  )
  const rows = [...items.values()]
    .filter((item) => {
      if (
        (mode === 'favorites' && !item.favorite) ||
        (mode === 'notes' && !item.hasNote) ||
        (mode === 'reminders' && !item.reminders.length)
      )
        return false
      const { ref } = item
      return matches(
        [ref.id, ref.title, ref.kind === 'plan' ? ref.program : ref.kind].join(' '),
        query,
      )
    })
    .sort(
      (a, b) =>
        (a.reminders[0] ?? Infinity) - (b.reminders[0] ?? Infinity) ||
        a.ref.title.localeCompare(b.ref.title, 'pt-PT'),
    )
  const future = rows.filter((r) => r.reminders.some((t) => t > now))
  const calendar = () =>
    task.start(async () => {
      const result = await window.nifrs.reminderCalendar(
        future.map((r) => ({ key: noticeKey(r.ref), revision: r.revision })),
      )
      if (result)
        return (
          'Calendário guardado · ' +
          count(result) +
          (result === 1 ? ' lembrete futuro.' : ' lembretes futuros.')
        )
    })
  return (
    <>
      <div className="toolbar saved-tools">
        <Toggle
          label="Avisos guardados"
          value={mode}
          change={pick}
          options={{
            all: 'Todos',
            favorites: 'Favoritos',
            notes: 'Com nota',
            reminders: 'Lembretes',
          }}
        />
        <SearchBox hint="Aviso, ID ou programa" value={query} change={search} />
      </div>
      {error ? (
        <Notice>
          {error}
          <button className="link" onClick={reload}>
            Tentar novamente
          </button>
        </Notice>
      ) : !items.size ? (
        busy ? (
          <Notice />
        ) : (
          <Notice>
            <Star />
            <strong>Ainda não tens avisos guardados</strong>
            <span>
              Em Avisos previstos ou Aprovações, abre um aviso para o marcar como favorito, escrever
              uma nota ou agendar um lembrete.
            </span>
          </Notice>
        )
      ) : (
        <div className="page-scroll">
          <div className="row spread">
            <p className="muted">
              {count(rows.length)} {rows.length === 1 ? 'aviso' : 'avisos'} · Só neste computador.
              As notas aparecem ao escolher «Ler nota».
            </p>
            {mode === 'reminders' && (
              <button
                className="control"
                title="Ficheiro de calendário (.ics) com o título e a hora dos lembretes futuros visíveis. Sem notas nem alertas adicionais."
                disabled={busy || task.pending || !future.length}
                onClick={calendar}
              >
                <CalendarPlus size={15} />
                Exportar lembretes
              </button>
            )}
          </div>
          {mode === 'reminders' && task.feedback}
          {rows.length ? (
            <table className="saved-table" aria-label="Os meus avisos">
              <thead>
                <tr>
                  <th aria-label="Favorito" />
                  <th>Aviso</th>
                  <th>Nota privada</th>
                  <th>Próximo lembrete</th>
                  <th />
                </tr>
              </thead>
              <tbody>
                {rows.map((item) => {
                  const key = noticeKey(item.ref)
                  return (
                    <SavedRow
                      key={key}
                      item={item}
                      current={item.ref.kind !== 'plan' || available.has(key)}
                    />
                  )
                })}
              </tbody>
            </table>
          ) : (
            <Notice>Nenhum aviso corresponde aos filtros.</Notice>
          )}
        </div>
      )}
    </>
  )
}
