import { csvCell } from './csv.ts'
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

type Participation = { nif: string; name: string; operations: number[]; amounts: (number | null)[] }
type ReadCall = (code: string) => Promise<Call>
export type Recurrence = ReturnType<typeof joinBeneficiaries>
export type RecurringRow = Recurrence['rows'][number]

export async function compareBeneficiaries(
  history: Edition[],
  published: string | null,
  read: ReadCall,
) {
  const editions = comparableEditions(history)
  if (editions.length < 2) throw new Error('São necessárias duas edições comparáveis.')
  const calls: Call[] = []
  // A seleção automática só admite edições comparáveis do plano atual.
  for (const entry of editions) {
    const call = await read(entry.aviso.codigo)
    if (
      call.fonte !== 'pt2030' ||
      call.codigo !== entry.aviso.codigo ||
      call.edicao !== published ||
      call.total_entidades !== entry.total_entidades ||
      call.total_operacoes !== entry.aviso.total_operacoes
    ) {
      throw new Error('O histórico mudou. Em Fontes e dados, escolhe Reler base.')
    }
    calls.push(call)
  }
  return joinBeneficiaries(calls)
}

// Também serve para reler edições durante a exportação, sem repetir a escolha automática.
export async function readBeneficiaries(codes: string[], read: ReadCall) {
  if (
    !Array.isArray(codes) ||
    codes.length < 2 ||
    codes.length > 50 ||
    new Set(codes).size !== codes.length
  )
    throw new Error('Escolhe avisos distintos.')
  const calls: Call[] = []
  for (const code of codes) {
    const c = await read(code)
    if (c.codigo !== code) throw new Error('Confirma o código do aviso.')
    calls.push(c)
  }
  return joinBeneficiaries(calls)
}

function joinBeneficiaries(calls: Call[]) {
  const entities = new Map<string, Participation>()
  const source = calls[0].fonte,
    published = calls[0].edicao
  const codes = calls.map((c) => c.codigo)
  const unidentified: string[] = []
  const zeroes: string[] = []
  const seen = new Set<string>()
  for (const [index, call] of calls.entries()) {
    if (call.fonte !== source) throw new Error('Escolhe dois avisos do mesmo fundo.')
    if (call.edicao !== published) throw new Error('A edição da base mudou. Volta a ler os avisos.')
    const code = call.codigo
    for (const alias of [code, ...(call.codigos_origem ?? [])]) {
      if (seen.has(alias.toUpperCase())) throw new Error('Os avisos partilham um código de origem.')
    }
    for (const alias of [code, ...(call.codigos_origem ?? [])]) seen.add(alias.toUpperCase())
    if (
      call.total_entidades > 0 &&
      call.fundo_aprovado > 0 &&
      call.entidades.every((e) => e.fundo_aprovado === 0)
    )
      zeroes.push(code)
    if (call.total_entidades !== call.entidades.length)
      throw new Error('Lista de beneficiários incompleta em ' + code + '.')
    if (call.operacoes_sem_entidade) unidentified.push(code)
    for (const { nif, nome, operacoes, fundo_aprovado } of call.entidades) {
      const row = entities.get(nif) ?? {
        nif,
        name: '',
        amounts: Array<number | null>(codes.length).fill(null),
        operations: Array<number>(codes.length).fill(0),
      }
      if (
        !/^\d{9}$/.test(nif) ||
        row.operations[index] ||
        !Number.isFinite(fundo_aprovado) ||
        !Number.isInteger(operacoes) ||
        operacoes < 1
      )
        throw new Error('Dados de beneficiários inconsistentes em ' + code + '.')
      if (nome) row.name = nome
      row.operations[index] = operacoes
      row.amounts[index] = fundo_aprovado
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
  return {
    codes,
    source,
    rows,
    recurring,
    unidentified,
    published,
    zeroes,
    calls: calls.map(
      ({
        fonte,
        codigo,
        codigos_origem,
        designacao,
        total_operacoes,
        total_entidades,
        operacoes_sem_entidade,
        fundo_aprovado,
        fundo_por_operacao,
      }) => ({
        fonte,
        codigo,
        codigos_origem,
        designacao,
        total_operacoes,
        total_entidades,
        operacoes_sem_entidade,
        fundo_aprovado,
        median: fundo_por_operacao?.mediana ?? null,
      }),
    ),
  }
}

export function beneficiariesCsv(report: Recurrence, rows: RecurringRow[]) {
  const prr = report.source === 'prr'
  const header = ['NIF', 'Entidade', 'Fonte', 'Edição dos dados', 'Avisos com participação']
  for (const code of report.codes)
    header.push(
      code + ' · operações',
      code +
        (prr ? ' · contratado como beneficiário final EUR' : ' · aprovado para a entidade EUR'),
    )
  const lines = [header.map(csvCell).join(';')]
  for (const row of rows) {
    const fields = [
      ...[row.nif, row.name, prr ? 'PRR' : 'Portugal 2030', report.published].map(csvCell),
      String(row.appearances),
    ]
    for (const [i, n] of row.operations.entries()) {
      const amount = row.amounts[i]
      fields.push(String(n), amount == null ? '' : String(amount).replace('.', ','))
    }
    lines.push(fields.join(';'))
  }
  return '\uFEFF' + lines.join('\r\n') + '\r\n'
}
