import { CalendarPlus } from 'lucide-react'
import { count } from './model'
import { forecastRef } from './saved'
import type { Forecast } from './types'
import type { useTask } from './shared'

export function CalendarButton({
  rows,
  edition,
  task,
  compact = false,
}: {
  rows: Forecast[]
  edition: string | null
  task: ReturnType<typeof useTask>
  compact?: boolean
}) {
  const dated = rows.filter((r) => r.inicio_previsto || r.fim_previsto).length
  const toCalendar = () =>
    task.start(async () => {
      const result = await window.nifrs.planCalendar(rows.map((r) => forecastRef(r, edition)))
      if (!result) return
      return (
        'Calendário guardado · ' +
        count(result.count) +
        (result.count === 1 ? ' data prevista.' : ' datas previstas.') +
        (result.missing
          ? ' Sem datas em ' +
            count(result.missing) +
            (result.missing === 1 ? ' aviso.' : ' avisos.')
          : '')
      )
    })
  return (
    <button
      className={compact ? 'icon' : 'control'}
      aria-label="Exportar datas previstas"
      title={
        dated
          ? 'Calendário (.ics) com inícios e fins previstos dos avisos visíveis. Sem NIFs nem notas.'
          : 'Sem datas para exportar.'
      }
      disabled={task.pending || !dated}
      onClick={toCalendar}
    >
      <CalendarPlus size={15} />
      {!compact && 'Calendário'}
    </button>
  )
}
