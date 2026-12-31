import { writeBlocks } from './write-blocks.ts'
import { csvCell } from './csv.ts'

export function streamCsv<T>(
  output: number,
  columns: string[],
  rows: Iterable<T>,
  fields: (row: T) => string[],
  progress?: (count: number) => void,
) {
  return writeBlocks(
    output,
    '\uFEFF' + columns.map(csvCell).join(';') + '\r\n',
    rows,
    (item) => fields(item).join(';') + '\r\n',
    '',
    progress,
  )
}
