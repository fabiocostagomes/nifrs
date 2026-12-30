import { randomUUID } from 'node:crypto'
import { open, rename, rm } from 'node:fs/promises'
import { dirname, join } from 'node:path'

// Um cancelamento, falta de espaço ou erro de escrita mantém intacta a versão
// anterior. O modo privado também se aplica ao substituir um ficheiro existente.
export async function writeExport(path: string, data: string) {
  const temp = join(dirname(path), '.nifrs-' + randomUUID() + '.tmp')
  const file = await open(temp, 'wx', 0o600)
  try {
    try {
      await file.writeFile(data, 'utf8')
      await file.sync()
    } finally {
      await file.close()
    }
    await rename(temp, path)
  } catch (error) {
    await rm(temp, { force: true })
    throw error
  }
}
