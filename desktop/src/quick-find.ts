import { asNif } from './identifiers.ts'
import { date, fold, matches, sharedNames } from './model.ts'
import { publicText } from './public-text.ts'
import type { Bridge, Contract, Plan, Summary } from './types'
import type { Destination } from './shared'

export type BaseHit = { kind: 'notice' | 'contract'; item: Contract }
export type Hit = {
  label: string
  code: string
  title: string
  repeated?: boolean
  target: Exclude<Destination, { type: 'recurring' }> | BaseHit
}
type Answer = { hits: Hit[]; notes: string[]; more?: boolean }
type SearchApi = Pick<Bridge, 'portfolio' | 'search' | 'findOperation' | 'contracts'>
type Index = {
  plan?: Plan
  approved?: () => Promise<Summary[]>
  notices: boolean
  contracts: boolean
}

function entity(nif: string, name: string): Hit {
  return { label: 'Entidade', code: nif, title: name, target: { type: 'profile', id: nif } }
}

function possibleCode(q: string) {
  return (
    q.length <= 160 &&
    /[a-z]/i.test(q) &&
    /\d/.test(q) &&
    /^[\p{L}\p{N}_.+ /-]+$/u.test(q) &&
    q.split('/').every((s) => s && s !== '.' && s !== '..')
  )
}

function forecastRows(plan: Plan | undefined, q: string) {
  const numeric = /^\d+$/.test(q)
  return (plan?.avisos ?? [])
    .filter((f) => f.id === q || (!numeric && matches(f.designacao + ' ' + f.programa, q)))
    .slice(0, 5)
    .map((f): Hit => ({
      label: 'Previsão',
      code: f.id,
      title: f.designacao + ' · ' + date(f.inicio_previsto),
      target: { type: 'forecast', id: f.id },
    }))
}

function approvedRows(list: Summary[], q: string) {
  const key = q.toLowerCase()
  const exact = list.filter((c) => c.codigo.toLowerCase() === key)
  const rows = exact.length ? exact : list.filter((c) => matches(c.codigo + ' ' + c.designacao, q))
  return rows.slice(0, 5).map((c): Hit => ({
    label: 'Aviso',
    code: c.codigo,
    title: c.designacao,
    target: { type: 'call', id: c.codigo },
  }))
}

async function baseRows(api: SearchApi, mode: 'published' | 'notices', id: string): Promise<Hit[]> {
  const result = await api.contracts({ mode, from: '', to: '', cpv: '', text: '#' + id }, 'quick')
  return result
    .filter((c) => c.id === id)
    .map((item): Hit => ({
      label: mode === 'published' ? 'Contrato' : 'Anúncio',
      code: '#' + id,
      title: item.description,
      target: { kind: mode === 'published' ? 'contract' : 'notice', item },
    }))
}

// Uma fonte indisponível não oculta os resultados das outras. Esperar pelo
// conjunto antes de ativar o primeiro resultado evita trocar de alvo ao escrever.
export async function quickFind(raw: string, api: SearchApi, index: Index): Promise<Answer> {
  const q = raw.trim()
  const notes: string[] = []
  if (q.length < 2) return { hits: [], notes }
  const nif = asNif(q)
  if (nif) {
    const row = await api.portfolio(nif)
    if (row.invalid) notes.push('Verifica o dígito de controlo do NIF.')
    if (row.excluded) notes.push('A consulta só está disponível para entidades coletivas.')
    if (row.missing.length) notes.push('O NIF não consta desta edição.')
    return { hits: row.parties.map((p) => entity(p.nif, p.name)), notes }
  }
  // Há códigos PRR com partes que passam o dígito de controlo de um NIF.
  // Aceitar apenas a consulta exata da operação, sem pesquisar texto livre.
  const protectedCode = publicText(q) !== q
  if (protectedCode && !(possibleCode(q) && /^\d+\/C\d+[A-Za-z]?-i[\da-z.-]+\/\d{4}\..+/i.test(q)))
    return { hits: [], notes: ['Usa apenas identificadores de entidades coletivas.'] }
  let more = false
  const tasks: { label: string; read: () => Promise<Hit[]> }[] = []
  const id = /^#(\d{1,20})$/.exec(q)?.[1]
  if (id) {
    if (index.contracts)
      tasks.push({ label: 'contratos', read: () => baseRows(api, 'published', id) })
    if (index.notices) tasks.push({ label: 'anúncios', read: () => baseRows(api, 'notices', id) })
    if (!tasks.length) notes.push('Esta edição não inclui contratos nem anúncios.')
  } else if (q.startsWith('#')) {
    notes.push('Depois de #, indica apenas o número do contrato ou do anúncio.')
  } else if (fold(q)) {
    if (possibleCode(q)) {
      tasks.push({
        label: 'operações',
        read: async () => {
          const op = await api.findOperation(q)
          if (!op) return []
          return [
            {
              label: 'Operação',
              code: op.codigo,
              title: op.designacao || 'Sem designação pública',
              target: { type: 'operation', id: op.codigo },
            },
          ]
        },
      })
    }
    const names = !protectedCode && !/^\d+$/.test(q)
    if (names)
      tasks.push({
        label: 'entidades',
        read: async () => {
          const entries = await api.search(q)
          more = entries.length > 5
          const repeated = sharedNames(entries)
          return entries.slice(0, 5).map((e) => ({
            ...entity(
              e.nif,
              [e.nome_principal, e.sede, e.cae && 'CAE ' + e.cae].filter(Boolean).join(' · '),
            ),
            repeated: repeated.has(e.nif),
          }))
        },
      })
    if (!protectedCode)
      tasks.push({ label: 'previsões', read: async () => forecastRows(index.plan, q) })
    const approved = index.approved
    if (approved && names)
      tasks.push({ label: 'avisos', read: async () => approvedRows(await approved(), q) })
  }
  const collected = await Promise.allSettled(tasks.map(async (t) => t.read()))
  const hits = collected.flatMap((r, i) => {
    if (r.status === 'fulfilled') return r.value
    notes.push('Não foi possível consultar ' + tasks[i].label + '.')
    return []
  })
  const exact = (hit: Hit) => Number(hit.code.toLowerCase() === q.toLowerCase())
  hits.sort((a, b) => exact(b) - exact(a))
  return { hits, notes, more }
}
