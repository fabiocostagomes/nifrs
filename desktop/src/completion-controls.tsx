import { CalendarRange } from 'lucide-react'
import { completions, hasDate } from './completion'
import type { CompletionFilter, CompletionState } from './completion'
import { estimateEnd } from './deadlines'
import { date, today } from './model'
import { Choice } from './shared'

type Options = { value?: CompletionFilter; change: (f?: CompletionFilter) => void }

export function CompletionButton({ value, change }: Options) {
  return (
    <button
      className="control"
      aria-pressed={!!value}
      onClick={() => change(value ? undefined : { state: 'forecast', from: '', to: '' })}
    >
      <CalendarRange size={15} />
      Conclusões
    </button>
  )
}
export function completionCaption(f: CompletionFilter) {
  return [completions[f.state], f.from && 'Desde ' + date(f.from), f.to && 'Até ' + date(f.to)]
    .filter(Boolean)
    .join(' · ')
}
export function CompletionControls({ value, change }: Options) {
  if (!value) return null
  const { state, from, to } = value
  return (
    <div className="toolbar completion-dates" role="group" aria-label="Filtrar conclusões">
      <Choice<CompletionState>
        label="Conclusão"
        value={state}
        options={completions}
        change={(next) =>
          change({ state: next, from: hasDate(next) ? from : '', to: hasDate(next) ? to : '' })
        }
      />
      {hasDate(state) && (
        <>
          <label>
            De{' '}
            <input
              className="control"
              type="date"
              aria-label="Conclusão desde"
              value={from}
              onChange={(e) => change({ ...value, from: e.target.value })}
            />
          </label>
          <label>
            até{' '}
            <input
              className="control"
              type="date"
              aria-label="Conclusão até"
              value={to}
              onChange={(e) => change({ ...value, to: e.target.value })}
            />
          </label>
          {state === 'forecast' && (
            <button
              className="link"
              onClick={() => {
                const now = today()
                change({ state, from: now, to: estimateEnd(now, 89)! })
              }}
            >
              Próximos 90 dias
            </button>
          )}
          {(from || to) && (
            <button className="link" onClick={() => change({ state, from: '', to: '' })}>
              Limpar datas
            </button>
          )}
        </>
      )}
      <span className="small">
        {state === 'review'
          ? 'Há datas inválidas ou fora de sequência. Abre a operação para conferir.'
          : state === 'missing'
            ? 'A fonte não indica uma conclusão prevista nem efetiva.'
            : state === 'registered'
              ? 'A data efetiva consta da fonte.'
              : 'Sem conclusão efetiva registada. Uma previsão passada, por si só, não indica atraso.'}
      </span>
    </div>
  )
}
