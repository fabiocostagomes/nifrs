import test from 'node:test'
import assert from 'node:assert/strict'
import { emptyFilters, select } from '../src/model.ts'
import { compareBeneficiaries } from '../src/recurrence.ts'

const published = '2026-12-15'
const entity = (nif, nome, operacoes = 1) => ({ nif, nome, operacoes, fundo_aprovado: 0 })
const edition = (codigo, ...entidades) => ({
  codigo,
  fonte: 'pt2030',
  edicao: published,
  entidades,
  total_entidades: entidades.length,
  total_operacoes: entidades.reduce((n, e) => n + e.operacoes, 0),
  operacoes_sem_entidade: 0,
})
const earlier = edition(
  'MPr-2024-5',
  entity('500000001', 'Nome igual', 3),
  entity('500000002', 'B'),
  entity('500000003', 'C'),
  entity('500000004', 'Nome anterior', 2),
)
const later = edition(
  'MPr-2025-14',
  entity('500000005', 'Nome igual'),
  entity('500000004', 'Nome atual'),
)
const preview = (call, correspondencia = 'mesma_designacao') => ({
  correspondencia,
  aviso: { codigo: call.codigo, fonte: call.fonte, total_operacoes: call.total_operacoes },
  total_entidades: call.total_entidades,
  entidades: call.entidades.slice(0, 3),
})
const pair = [preview(later), preview(earlier)]

test('Só compara códigos distintos do PT2030 com designação e programas correspondentes', async () => {
  const similar = [
    preview(earlier),
    preview(later, 'sugestao'),
    preview(later, 'sugestao_programas'),
    preview({ ...later, fonte: 'prr' }),
    preview({ ...earlier, codigo: 'mpr-2024-05' }),
  ]
  const items = [[], similar, pair].map((historico, i) => ({ id: String(i), historico }))
  assert.deepEqual(select(items, '', { ...emptyFilters, history: 'comparable' }), [items[2]])
  await assert.rejects(compareBeneficiaries(similar, published, assert.fail), /duas edições/)
})

test('Cruza as listas completas por NIF, mesmo com mudança de nome e fundo individual zero', async () => {
  const reads = []
  const result = await compareBeneficiaries(
    [...pair, preview(edition('MPr-2023-5'), 'sugestao_programas')],
    published,
    async (code) => {
      reads.push(code)
      return code === earlier.codigo ? earlier : later
    },
  )
  assert.deepEqual(reads, [earlier.codigo, later.codigo])
  assert.equal(result.rows.length, 5)
  assert.equal(result.recurring, 1)
  assert.equal(result.rows[0].name, 'Nome atual')
  assert.deepEqual(result.rows[0].operations, [2, 1])
  assert.deepEqual(
    result.rows.filter((e) => e.name === 'Nome igual').map((e) => e.group),
    ['first', 'last'],
  )
})

test('Bastam duas presenças em três edições e as operações ficam separadas por código', async () => {
  const third = edition('MPr-2025-17', entity('500000001', 'Nome igual'))
  const calls = [earlier, later, third]
  const result = await compareBeneficiaries(
    calls.map((c) => preview(c)),
    published,
    async (code) => calls.find((c) => c.codigo === code),
  )
  assert.equal(result.recurring, 2)
  assert.deepEqual(result.rows.find((row) => row.nif === '500000001').operations, [3, 0, 1])
  assert.equal(result.rows.find((row) => row.nif === '500000005').group, 'single')
})

test('Uma edição sem beneficiários identificados não cria recorrências', async () => {
  const missing = { ...edition('MPr-2025-17'), total_operacoes: 1, operacoes_sem_entidade: 1 }
  const result = await compareBeneficiaries(
    [preview(earlier), preview(missing)],
    published,
    async (code) => (code === earlier.codigo ? earlier : missing),
  )
  assert.equal(result.recurring, 0)
  assert.equal(result.rows.length, 4)
  assert.deepEqual(result.unidentified, [missing.codigo])
})

test('Recusa uma contagem parcial, incoerente ou de outra edição da base', async () => {
  for (const change of [
    { entidades: later.entidades.slice(0, 1) },
    { entidades: [later.entidades[0], later.entidades[0]] },
    { edicao: '2026-12-30' },
    { codigo: 'MPr-2025-15' },
    { total_operacoes: 50 },
  ]) {
    await assert.rejects(
      compareBeneficiaries(pair, published, async (code) =>
        code === earlier.codigo ? earlier : { ...later, ...change },
      ),
      /incompleta|inconsistentes|histórico mudou/,
    )
  }
})
