import type { Portfolio } from './portfolio'

export type Book = {
  id: string
  name: string
  revision: string
  updated: number
  size: number
}

export type BookEdit = {
  id?: string
  revision?: string
  name: string
  nifs: string[]
}
export type OpenBook = { book: Book; list: Portfolio }
export type Origin = 'watched' | 'temporary' | 'comparison' | `book:${string}`

export function bookName(value: string) {
  if (typeof value !== 'string' || /[\x00-\x1f\x7f]/.test(value))
    throw new Error('Nome de carteira inválido.')
  const name = value.normalize('NFC').trim().replace(/\s+/gu, ' ')
  if (!name || name.length > 80) throw new Error('Indica um nome com um máximo de 80 caracteres.')
  return name
}
