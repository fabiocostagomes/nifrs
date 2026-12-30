import { createHash } from 'node:crypto'
import { date, names } from './model.ts'
import { noticeKey, type NoticeRef, type SavedNotice } from './saved.ts'

type Event = {
  identity: string
  title: string
  description: string
  when: { day: string } | { at: number }
}

function escapeText(text: string) {
  return text
    .replaceAll('\\', '\\\\')
    .replace(/\r\n|\n|\r/g, '\\n')
    .replace(/[\x00-\x1f\x7f]/g, ' ')
    .replace(/[,;]/g, '\\$&')
}

// Uma linha de continuação inclui o espaço inicial no limite de 75 octetos.
// Nunca cortar no interior de uma sequência UTF-8.
function fold(line: string) {
  let segment = '',
    bytes = 0
  const lines = []
  for (const char of line) {
    const n = Buffer.byteLength(char, 'utf8')
    if (bytes + n > 75) {
      lines.push(segment)
      segment = ' '
      bytes = 1
    }
    segment += char
    bytes += n
  }
  lines.push(segment)
  return lines.join('\r\n')
}

function instant(ms: number) {
  return new Date(ms)
    .toISOString()
    .replace(/[-:]/g, '')
    .replace(/\.\d{3}Z$/, 'Z')
}
function calendar(events: Event[], now: number) {
  const lines = [
    'BEGIN:VCALENDAR',
    'VERSION:2.0',
    'PRODID:-//nifrs//Avisos//PT',
    'CALSCALE:GREGORIAN',
  ]
  const stamp = instant(now)
  for (const e of events) {
    const uid = createHash('sha256').update(e.identity).digest('hex') + '@nifrs.local'
    lines.push(
      'BEGIN:VEVENT',
      'UID:' + uid,
      'DTSTAMP:' + stamp,
      'CLASS:PRIVATE',
      'TRANSP:TRANSPARENT',
    )
    if ('day' in e.when) {
      const day = e.when.day
      const next = new Date(day + 'T00:00:00Z')
      next.setUTCDate(next.getUTCDate() + 1)
      lines.push(
        'DTSTART;VALUE=DATE:' + day.replaceAll('-', ''),
        'DTEND;VALUE=DATE:' + next.toISOString().slice(0, 10).replaceAll('-', ''),
        'STATUS:TENTATIVE',
      )
    } else {
      lines.push('DTSTART:' + instant(e.when.at), 'DURATION:PT15M')
    }
    lines.push(
      'SUMMARY:' + escapeText(e.title),
      'DESCRIPTION:' + escapeText(e.description),
      'END:VEVENT',
    )
  }
  lines.push('END:VCALENDAR')
  return { text: lines.map(fold).join('\r\n') + '\r\n', count: events.length }
}

// Apenas marcos do plano. As datas civis não mudam com o fuso horário e
// o intervalo completo de candidaturas não ocupa a agenda do utilizador.
export function planCalendar(refs: NoticeRef[], now = Date.now()) {
  if (!Array.isArray(refs) || refs.length > 10000) throw new Error('Seleção de previsões inválida.')
  const events = new Map<string, Event>()
  let missing = 0
  for (const ref of refs) {
    if (ref.kind !== 'plan') throw new Error('Escolhe apenas previsões do plano.')
    for (const day of [ref.start, ref.end]) {
      if (
        day !== null &&
        (!/^\d{4}-\d{2}-\d{2}$/.test(day) || date(day) === '—' || day === '9999-12-31')
      )
        throw new Error('Data prevista inválida. Revê o plano.')
    }
    if (!ref.start && !ref.end) {
      missing++
      continue
    }
    if (ref.start && ref.end && ref.start > ref.end)
      throw new Error('O fim previsto é anterior ao início. Revê o plano.')
    const description = [
      'Portugal 2030 · Previsão ' + ref.id + ' · Plano de ' + date(ref.edition),
      names(ref.program),
      'Data indicativa. Confirma a publicação e as condições do aviso em https://portugal2030.pt/avisos/',
    ].join('\n')
    function add(label: string, day: string) {
      const identity = JSON.stringify(['plano', noticeKey(ref), day])
      events.set(identity, {
        identity,
        title: label + ' · ' + ref.title,
        description,
        when: { day },
      })
    }
    if (ref.start && ref.start === ref.end) add('Início e fim previstos', ref.start)
    else {
      if (ref.start) add('Início previsto', ref.start)
      if (ref.end) add('Fim previsto', ref.end)
    }
  }
  if (!events.size) throw new Error('Não há datas previstas nos avisos selecionados.')
  return { ...calendar([...events.values()], now), missing }
}

export type ReminderSelection = { key: string; revision: string | null }
export function reminderCalendar(
  chosen: ReminderSelection[],
  items: SavedNotice[],
  now = Date.now(),
) {
  if (!Array.isArray(chosen) || chosen.length > 10000)
    throw new Error('Seleção de lembretes inválida.')
  const all = new Map(items.map((item) => [noticeKey(item.ref), item]))
  const events = new Map<string, Event>()
  for (const { key, revision } of chosen) {
    const entry = all.get(key)
    if (!entry || entry.revision !== revision)
      throw new Error('Os lembretes foram alterados. Volta a abrir a lista.')
    const { ref } = entry
    const code =
      ref.kind === 'plan'
        ? 'Previsão ' + ref.id + ' · Plano de ' + date(ref.edition)
        : (ref.kind === 'prr' ? 'PRR' : 'Portugal 2030') + ' · ' + ref.id
    for (const at of entry.reminders) {
      if (at <= now) continue
      const identity = JSON.stringify(['lembrete', key, at])
      events.set(identity, {
        identity,
        title: 'Rever aviso · ' + (ref.title || ref.id),
        description: code + '\nLembrete pessoal do nifrs.',
        when: { at },
      })
    }
  }
  if (!events.size) throw new Error('Não há lembretes futuros na seleção.')
  return calendar(
    [...events.values()].sort(
      (a, b) => ('at' in a.when ? a.when.at : 0) - ('at' in b.when ? b.when.at : 0),
    ),
    now,
  )
}
