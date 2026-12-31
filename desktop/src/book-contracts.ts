import type { Book } from './books'

export const contractSides = { supplier: 'Fornecimentos', buyer: 'Compras' }
export const contractScopes = {
  all: 'Todos os contratos',
  shared: 'Vários membros no mesmo papel',
  internal: 'Entre membros da carteira',
}
export type ContractSide = keyof typeof contractSides
export type ContractScope = keyof typeof contractScopes
export type ContractBook = Pick<Book, 'id' | 'revision'> & {
  side: ContractSide
  scope: ContractScope
}
export type Amounts = {
  count: number
  priced: number
  value: number | null
  latest: string | null
}
export type ContractMember = Amounts & { nif: string; name: string }
export type BookContracts = {
  totals: Amounts
  members: ContractMember[]
  others: ContractMember[]
}

export function contractSeed(book: ContractBook, nif = '', opposite = false) {
  const { id, revision, side, scope } = book
  const buyer = (side === 'buyer') !== opposite
  return ['book', id, revision, side, scope, buyer ? nif : '', buyer ? '' : nif].join(':')
}

export function contractOrigin(
  seed: string,
): { book: ContractBook; buyer: string; supplier: string } | undefined {
  const [kind, id, revision, side, scope, buyer, supplier] = seed.split(':')
  if (kind !== 'book' && kind !== 'notices-book') return
  if (
    !(side === 'supplier' || side === 'buyer') ||
    !(scope === 'all' || scope === 'shared' || scope === 'internal')
  )
    throw new Error('Filtro de carteira inválido.')
  return { book: { id, revision, side, scope }, buyer, supplier }
}

export function bookCaption(book: ContractBook) {
  return contractSides[book.side] + ' · ' + contractScopes[book.scope]
}

export function noticeSeed(book: ContractBook) {
  return 'notices-' + contractSeed({ ...book, side: 'buyer', scope: 'all' })
}
export function buysForBook(book: ContractBook) {
  return book.side === 'buyer' && book.scope === 'all'
}
