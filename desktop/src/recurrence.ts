import type { Call, Edition } from './types'

// O motor já comparou a designação e o conjunto de programas da previsão.
// As sugestões permanecem no histórico, fora do cruzamento.
export function comparableEditions(history: Edition[]) {
  const distinct = new Map<string, Edition>()
  for (const entry of history) {
    if (entry.correspondencia !== 'mesma_designacao' || entry.aviso.fonte !== 'pt2030') continue
    const key = entry.aviso.codigo.toUpperCase().replace(/-0+(?=\d+[A-Z]?$)/, '-')
    distinct.set(key, entry)
  }
  return [...distinct.values()].sort((a, b) =>
    a.aviso.codigo.localeCompare(b.aviso.codigo, 'pt', { numeric: true }),
  )
}

type Participation = { nif: string; name: string; operations: number[] }
export type Recurrence = Awaited<ReturnType<typeof compareBeneficiaries>>

export async function compareBeneficiaries(
  history: Edition[],
  published: string | null,
  read: (code: string) => Promise<Call>,
) {
  const editions = comparableEditions(history)
  if (editions.length < 2) throw new Error('São necessárias duas edições comparáveis.')
  const entities = new Map<string, Participation>()
  const codes = editions.map((entry) => entry.aviso.codigo)
  const unidentified: string[] = []
  // O plano mostra apenas três exemplos por aviso. Pedir a lista completa ao Rust,
  // uma edição de cada vez, e conservar as operações em colunas independentes.
  for (const [index, entry] of editions.entries()) {
    const code = codes[index]
    const call = await read(code)
    if (
      call.fonte !== 'pt2030' ||
      call.codigo !== code ||
      call.edicao !== published ||
      call.total_entidades !== entry.total_entidades ||
      call.total_operacoes !== entry.aviso.total_operacoes
    ) {
      throw new Error('O histórico mudou. Em Fontes e dados, escolhe Reler base.')
    }
    if (call.total_entidades !== call.entidades.length)
      throw new Error('Lista de beneficiários incompleta em ' + code + '.')
    if (call.operacoes_sem_entidade) unidentified.push(code)
    for (const { nif, nome, operacoes } of call.entidades) {
      const row = entities.get(nif) ?? {
        nif,
        name: '',
        operations: Array<number>(codes.length).fill(0),
      }
      if (
        !/^\d{9}$/.test(nif) ||
        row.operations[index] ||
        !Number.isInteger(operacoes) ||
        operacoes < 1
      )
        throw new Error('Dados de beneficiários inconsistentes em ' + code + '.')
      if (nome) row.name = nome
      row.operations[index] = operacoes
      entities.set(nif, row)
    }
  }

  const collator = new Intl.Collator('pt-PT', { sensitivity: 'base' })
  const rows = [...entities.values()]
    .map((row) => {
      const appearances = row.operations.filter(Boolean).length
      const group =
        appearances > 1
          ? 'recurring'
          : codes.length > 2
            ? 'single'
            : row.operations[0]
              ? 'first'
              : 'last'
      return { ...row, appearances, group }
    })
    .sort(
      (a, b) =>
        b.appearances - a.appearances ||
        collator.compare(a.name, b.name) ||
        a.nif.localeCompare(b.nif),
    )
  const recurring = rows.filter((row) => row.group === 'recurring').length
  return { codes, rows, recurring, unidentified, published }
}
