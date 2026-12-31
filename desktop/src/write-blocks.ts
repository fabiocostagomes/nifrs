import { writeFileSync } from 'node:fs'

// O descritor pertence à exportação atómica no processo principal. O leitor
// mantém em memória apenas um bloco, mesmo para centenas de milhar de linhas.
export function writeBlocks<T>(
  output: number,
  prefix: string,
  rows: Iterable<T>,
  render: (item: T) => string,
  suffix: string,
  progress?: (count: number) => void,
) {
  let block = prefix
  let total = 0
  for (const item of rows) {
    block += render(item)
    ++total
    if (total % 1000 === 0 || block.length >= 512 * 1024) {
      writeFileSync(output, block)
      progress?.(total)
      block = ''
    }
  }
  block += suffix
  if (block) writeFileSync(output, block)
  return total
}
