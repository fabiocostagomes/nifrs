import { randomUUID } from 'node:crypto'
import { open, rename, rm, type FileHandle } from 'node:fs/promises'
import { dirname, join } from 'node:path'

// Um cancelamento, falta de espaço ou erro de escrita mantém intacta a versão
// anterior. O modo privado também se aplica ao substituir um ficheiro existente.
export function writeExport(path: string, data: string) {
  return atomicExport(path, (file) => file.writeFile(data, 'utf8'))
}

export async function atomicExport<T>(
  path: string,
  write: (file: FileHandle) => Promise<T>,
  signal?: AbortSignal,
) {
  const temp = join(dirname(path), '.nifrs-' + randomUUID() + '.tmp')
  const file = await open(temp, 'wx', 0o600)
  try {
    let result: T
    try {
      signal?.throwIfAborted()
      result = await write(file)
      await file.sync()
    } finally {
      await file.close()
    }
    signal?.throwIfAborted()
    await rename(temp, path)
    return result
  } catch (error) {
    await rm(temp, { force: true })
    throw error
  }
}
