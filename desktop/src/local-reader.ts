import { parentPort, workerData } from 'node:worker_threads'
import { procurement, type Request as BaseRequest } from './procurement'
import { operationSearch } from './operation-search'
import { readFunding, type BookRequest } from './book-reader'
import type { ProjectsFilter } from './types'

export type Request =
  BaseRequest | BookRequest | { operations: ProjectsFilter; output?: number; calendar?: boolean }

if (parentPort) {
  try {
    const { file, req }: { file: string; req: Request } = workerData
    const update = (progress: number) => parentPort!.postMessage({ progress })
    const data =
      'funding' in req
        ? readFunding(file, req, update)
        : 'operations' in req
          ? operationSearch(file, req.operations, req.output, update, req.calendar)
          : procurement(file, req, update)
    parentPort.postMessage({ data })
  } catch (e) {
    parentPort.postMessage({ error: e instanceof Error ? e.message : 'Consulta indisponível.' })
  }
}
