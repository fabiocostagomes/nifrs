import { groupArgs, type GroupQuery, type Cohort } from './cohort.ts'
import { historyArgs, type ChangePage, type ChangeFilter } from './change-history.ts'
import { execFile } from 'node:child_process'
import { promisify } from 'node:util'
import { filters, sources } from './types.ts'
import { listInput, portfolioFromBatch } from './portfolio.ts'
import { plainCode } from './model.ts'
import type {
  Call,
  Catalog,
  CatalogRow,
  Compared,
  Criteria,
  Entity,
  Fund,
  Indicators,
  Leaders,
  Market,
  Notifications,
  Plan,
  Operation,
  Profile,
  Ranking,
  RankOptions,
  Status,
  Summary,
  Watch,
} from './types'

const execute = promisify(execFile)

function identifier(nif: string) {
  if (typeof nif !== 'string' || !/^\d{9}$/.test(nif)) throw new Error('NIF inválido.')
  return nif
}
function term(text: string) {
  if (typeof text !== 'string' || text.length > 200 || text.includes('\0'))
    throw new Error('Pesquisa inválida.')
  return text.trim()
}
function filtersFor(options: Criteria) {
  const flags: string[] = []
  if (options.sede) flags.push('--sede=' + term(options.sede))
  if (options.cae) {
    if (!/^\d{1,5}$/.test(term(options.cae)))
      throw new Error('Indica até cinco algarismos para a CAE.')
    flags.push('--cae=' + options.cae)
  }
  if (options.pme) {
    if (!['true', 'false'].includes(options.pme)) throw new Error('Estatuto PME inválido.')
    flags.push('--pme=' + options.pme)
  }
  if (options.startup) flags.push('--startup')
  return flags
}

// A janela não escolhe o executável, as opções da CLI ou o caminho da base.
export function queries(binary: string, database?: string) {
  async function executeCommand(args: string[], input?: string) {
    const db = database ? ['--db', database] : []
    try {
      const result = execute(binary, [...db, ...args], {
        timeout: 60000,
        maxBuffer: 32 * 1024 * 1024,
        windowsHide: true,
        encoding: 'utf8',
      })
      if (input !== undefined) {
        // A lista temporária não aparece nos argumentos do processo nem é gravada em disco.
        result.child.stdin?.on('error', () => result.child.kill()).end(input)
      }
      return (await result).stdout
    } catch (e) {
      const error = e as { stderr?: string; stdout?: string; code?: string }
      if (error.code === 'ENOENT')
        throw new Error('Executável Rust indisponível. Compila o nifrs antes de abrir a aplicação.')
      const reason = error.stderr?.trim() || error.stdout?.trim()
      if (reason?.startsWith('{')) {
        let detail
        try {
          detail = JSON.parse(reason).error
        } catch {
          /* erro textual */
        }
        if (typeof detail === 'string') throw new Error(detail)
      }
      throw new Error(reason?.slice(0, 500) || 'Não foi possível consultar a base local.')
    }
  }
  const run = (...args: string[]) => executeCommand(args)
  async function optional<T>(...args: string[]): Promise<T | null> {
    const value = JSON.parse(await run('--json', ...args))
    return value?.found === false ? null : value
  }
  async function read<T>(...args: string[]): Promise<T> {
    const value = await optional<T>(...args)
    if (value === null) throw new Error('Não há registo nesta edição da base.')
    return value
  }
  return {
    status: () => read<Status>('status'),
    doctor: () => read<{ ok: boolean; version: string; warnings: string[] }>('doctor'),
    plan: () => read<Plan>('aviso', '--previstos', '--todos-beneficiarios', '--limit', '10000'),
    async portfolio(raw: string) {
      const ids = listInput(raw)
      const result = await executeCommand(['--json', 'batch'], ids.join('\n'))
      return portfolioFromBatch(JSON.parse(result), ids.length)
    },
    async history() {
      const list = await read<{ avisos: Summary[]; total: number }>('aviso', '--limit', '50000')
      if (list.total > list.avisos.length)
        throw new Error('A lista de aprovações excede o limite de leitura.')
      return list.avisos
    },
    async findOperation(code: string) {
      const row = await optional<Operation>('operacao', '--', term(code))
      if (!row) return null
      const { codigo, designacao, fonte } = row
      return { codigo, designacao, fonte }
    },
    operation(code: string) {
      return read<Operation>('operacao', '--', term(code))
    },
    async call(raw: string) {
      const code = plainCode(term(raw))
      if (!/^(?:[a-z0-9]+-\d{4}-\d+[a-z]?|\d+\/C\d+[a-z]?-i\d+[\da-z.-]*\/\d{4})$/i.test(code))
        throw new Error('Código de aviso inválido.')
      return read<Call>('aviso', '--limit', '50000', '--', code)
    },
    async search(text: string, fund: Fund = '', options: Criteria = {}) {
      const query = term(text)
      if (typeof fund !== 'string' || (fund && !Object.hasOwn(filters, fund)))
        throw new Error('Pesquisa inválida.')
      const args = filtersFor(options)
      if (fund) args.push('--fonte', fund)
      if (options.cpv) args.push('--cpv=' + term(options.cpv))
      if (!query && !args.length) return []
      return read<Entity[]>('search', '--limit', '101', ...args, ...(query ? ['--', query] : []))
    },
    async leaders(source: Ranking, options: RankOptions = {}) {
      if (typeof source !== 'string' || !Object.hasOwn(sources, source))
        throw new Error('Fonte inválida.')
      const args = filtersFor(options)
      if (options.year) {
        if (!/^\d{4}$/.test(term(options.year)) || ['pt2030', 'pt2020', 'prr'].includes(source))
          throw new Error('Ano inválido.')
        args.push('--ano=' + options.year)
      }
      if (options.role) args.push('--papel=' + term(options.role))
      if (source === 'bf' && options.tax) args.push('--imposto=' + term(options.tax))
      return read<Leaders>('top', source, '--limit', '100', ...args)
    },
    profile: async (nif: string) => read<Profile>('lookup', '--limit', '200', identifier(nif)),
    indicators: async (nif: string) => read<Indicators>('indicators', identifier(nif)),
    async market(nif: string, cpv = '') {
      if (cpv !== '' && !/^\d{2,8}$/.test(term(cpv)))
        throw new Error('O CPV deve ter entre dois e oito algarismos.')
      return read<Market>('market', identifier(nif), ...(cpv ? ['--cpv=' + cpv] : []))
    },
    async compare(ids: string[]) {
      if (
        !Array.isArray(ids) ||
        ids.length < 2 ||
        ids.length > 10 ||
        new Set(ids).size !== ids.length
      )
        throw new Error('Escolhe entre duas e dez entidades distintas.')
      return read<Compared[]>('compare', '--cobertura', ...ids.map(identifier))
    },
    group: async (q: GroupQuery) => read<Cohort>(...groupArgs(q)),
    async catalog(kind: 'region' | 'sector', text: string) {
      if (kind !== 'region' && kind !== 'sector') throw new Error('Consulta inválida.')
      const q = term(text)
      if (q && kind === 'sector' && !/^\d{2,5}$/.test(q))
        throw new Error('Indica entre dois e cinco algarismos para a CAE.')
      return q
        ? read<Catalog>(kind, '--top', '30', '--', q)
        : read<CatalogRow[]>(kind, '--top', '400')
    },
    watchList: () => read<Watch[]>('watch', 'list'),
    follow: async (nif: string) => read<{ added: boolean }>('watch', 'add', identifier(nif)),
    remove: async (nif: string) => read<{ removed: boolean }>('watch', 'remove', identifier(nif)),
    syncWatch: () => read<{ changes: number }>('watch', 'sync'),
    changes: async (filter: ChangeFilter) => read<ChangePage>(...historyArgs(filter)),
    async notifications(mode: Notifications | 'status') {
      if (!['on', 'off', 'weekly', 'status'].includes(mode)) throw new Error('Opção inválida.')
      return read<{ mode: Notifications }>('watch', 'notify', mode)
    },
    async verify(nif: string, service: 'vies' | 'ine') {
      if (service !== 'vies' && service !== 'ine') throw new Error('Serviço inválido.')
      const item = await read<{
        vies?: { status: string; name?: string }
        ine_cae?: { nome: string; cae: string; designacao?: string; erro?: string }
      }>('lookup', '--limit', '1', service === 'vies' ? '--vies' : '--ine-cae', identifier(nif))
      if (item.ine_cae?.erro) throw new Error(item.ine_cae.erro)
      if (item.ine_cae)
        return [item.ine_cae.nome, 'CAE Rev. 4 ' + item.ine_cae.cae, item.ine_cae.designacao]
          .filter(Boolean)
          .join(' · ')
      return item.vies?.status === 'valid'
        ? 'IVA UE ativo no VIES.'
        : item.vies?.status === 'invalid'
          ? 'Sem registo ativo no VIES.'
          : 'Serviço indisponível.'
    },
    async report(nif: string, format: 'html' | 'md') {
      if (format !== 'html' && format !== 'md') throw new Error('Formato inválido.')
      return run('report', identifier(nif), '--format', format, '--limit', '200')
    },
    batch: (path: string) => run('batch', '--format', 'csv', '--', path),
  }
}
