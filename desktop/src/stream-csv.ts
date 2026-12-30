import { writeFileSync } from 'node:fs'
import { csvCell } from './csv.ts'

// O descritor pertence à exportação atómica no processo principal. O leitor
// mantém em memória apenas um bloco, mesmo para centenas de milhar de linhas.
export function streamCsv<T>(
  output: number,
  columns: string[],
  rows: Iterable<T>,
  fields: (row: T) => string[],
  progress?: (count: number) => void,
) {
  let block = '\uFEFF' + columns.map(csvCell).join(';') + '\r\n'
  let total = 0
  for (const item of rows) {
    block += fields(item).join(';') + '\r\n'
    ++total
    if (total % 1000 === 0 || block.length >= 512 * 1024) {
      writeFileSync(output, block)
      progress?.(total)
      block = ''
    }
  }
  if (block) writeFileSync(output, block)
  return total
}
