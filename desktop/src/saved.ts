import type { Forecast, Summary } from './types'

// Uma previsão pertence a uma edição do plano. Um código publicado pertence a um fundo.
export type NoticeRef =
  | {
      kind: 'plan'
      id: string
      title: string
      edition: string | null
      program: string
      start: string | null
      end: string | null
    }
  | { kind: 'pt2030' | 'prr'; id: string; title: string }

export function forecastRef(item: Forecast, edition: string | null): NoticeRef {
  return {
    kind: 'plan',
    id: item.id,
    title: item.designacao,
    edition,
    program: item.programa,
    start: item.inicio_previsto,
    end: item.fim_previsto,
  }
}

export function callRef(call: Pick<Summary, 'fonte' | 'codigo' | 'designacao'>): NoticeRef {
  return { kind: call.fonte, id: call.codigo, title: call.designacao }
}

export function noticeKey(ref: NoticeRef) {
  if (ref.kind !== 'plan') return JSON.stringify([ref.kind, ref.id.toUpperCase()])
  return JSON.stringify([ref.kind, ref.edition, ref.id, ref.program, ref.title, ref.start, ref.end])
}

export type SavedNotice = {
  ref: NoticeRef
  favorite: boolean
  hasNote: boolean
  reminders: number[]
  revision: string | null
}
export type NoticeEdit = Omit<SavedNotice, 'hasNote'> & { note?: string }
export const maxNote = 8000
export const maxReminders = 32

// O seletor usa a hora local. Depois de guardar, cada lembrete é um instante absoluto.
export function localMinute(d: Date) {
  return new Date(d.getTime() - d.getTimezoneOffset() * 60000).toISOString().slice(0, 16)
}

export function reminderTime(value: string) {
  const d = new Date(value)
  // Inclui a hora inexistente na mudança para o horário de verão.
  if (!Number.isFinite(d.getTime()) || localMinute(d) !== value)
    throw new Error('Indica uma data e hora locais válidas.')
  return d.getTime()
}

export function morning(d: Date, offset: number) {
  return localMinute(new Date(d.getFullYear(), d.getMonth(), d.getDate() + offset, 9))
}

export function validateReminders(times: number[], previous: number[], now: number) {
  if (!Array.isArray(times) || times.length > maxReminders)
    throw new Error('Limite de ' + maxReminders + ' lembretes por aviso.')
  for (const t of times) {
    if (!Number.isSafeInteger(t) || t % 60000 || t < 0 || t >= Date.UTC(10000, 0))
      throw new Error('Data ou hora inválida.')
    if (t <= now && !previous.includes(t)) throw new Error('Escolhe uma data e hora futuras.')
  }
  if (new Set(times).size !== times.length)
    throw new Error('Já tens um lembrete para esta hora neste aviso.')
  return [...times].sort((a, b) => a - b)
}
