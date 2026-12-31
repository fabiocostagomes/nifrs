import test from 'node:test'
import assert from 'node:assert/strict'
import { quickFind } from '../src/quick-find.ts'

const plan = {
  avisos: [
    {
      id: '8614',
      designacao: 'Internacionalização das PME',
      programa: 'COMPETE 2030',
      inicio_previsto: '2027-01-04',
    },
  ],
}
const approved = async () => [{ codigo: 'MPr-2024-5', designacao: 'Internacionalização' }]
const index = { plan, approved, notices: true, contracts: true }

test('A pesquisa rápida envia o NIF isolado para a validação do lote e não para a pesquisa por texto', async () => {
  const seen = []
  const api = {
    portfolio: async (nif) => {
      seen.push(nif)
      return {
        parties: nif === '502286296' ? [{ nif, name: 'NERLEI' }] : [],
        missing: [],
        excluded: Number(nif === '215123140'),
      }
    },
    search: async () => {
      seen.push('texto')
      return []
    },
  }
  const exact = await quickFind('PT 502-286.296', api, index)
  assert.deepEqual(
    exact.hits.map((h) => h.target),
    [{ type: 'profile', id: '502286296' }],
  )
  const excluded = await quickFind('215 123–140', api, index)
  assert.equal(excluded.hits.length, 0)
  assert.match(excluded.notes[0], /coletivas/)
  assert.ok(!JSON.stringify(excluded).includes('215123140'))
  assert.equal((await quickFind('identificador 215123140', api, index)).hits.length, 0)
  assert.deepEqual(seen, ['502286296', '215123140'])
})

test('Um código exato precede as sugestões e distingue o plano dos avisos com aprovações', async () => {
  const api = {
    search: async () => [{ nome_principal: 'Internacionalização', nif: '502286296' }],
    findOperation: async (q) => (q === 'C1.2' ? { codigo: q, designacao: null } : null),
  }
  const byName = await quickFind('internacionalizacao', api, index)
  assert.deepEqual(
    byName.hits.map((h) => h.target.type),
    ['profile', 'forecast', 'call'],
  )
  assert.deepEqual(
    (await quickFind('8614', api, index)).hits.map((h) => h.target),
    [{ type: 'forecast', id: '8614' }],
  )
  assert.deepEqual((await quickFind('mpr-2024-5', api, index)).hits[0].target, {
    type: 'call',
    id: 'MPr-2024-5',
  })
  const op = (await quickFind('C1.2', api, index)).hits[0]
  assert.deepEqual(op.target, { type: 'operation', id: 'C1.2' })
  assert.equal(op.title, 'Sem designação pública')
  assert.deepEqual((await quickFind(' - ', api, index)).hits, [])
  assert.deepEqual((await quickFind('A', api, index)).hits, [])
})

test('Distingue o ID de um contrato e o de um anúncio, incluindo quando coincidem', async () => {
  const api = {
    contracts: async (f, origin) => {
      assert.equal(origin, 'quick')
      assert.equal(f.from, '')
      assert.equal(f.text, '#10657232')
      return [
        { id: '10657232', description: f.mode },
        { id: '106572320', description: 'Não selecionar' },
      ]
    },
  }
  assert.deepEqual(
    (await quickFind('#10657232', api, index)).hits.map((h) => h.target.kind),
    ['contract', 'notice'],
  )
  assert.deepEqual(
    (await quickFind('#10657232', api, { ...index, notices: false })).hits.map(
      (h) => h.target.kind,
    ),
    ['contract'],
  )
  assert.match((await quickFind('#1065x', api, index)).notes[0], /número/)
  assert.match((await quickFind('#10657232', api, {})).notes[0], /não inclui/)
})

test('Uma fonte indisponível não oculta resultados nem divulga erros técnicos', async () => {
  const entities = Array.from({ length: 10 }, (_, i) => ({
    nome_principal: 'ABC',
    nif: String(500000000 + i),
  }))
  const result = await quickFind(
    'ABC',
    { search: async () => entities },
    {
      approved: async () => {
        throw new Error('/pasta/privada')
      },
    },
  )
  assert.equal(result.more, true)
  assert.equal(result.hits.length, 5)
  assert.ok(result.hits.every((hit) => hit.repeated))
  assert.equal(new Set(result.hits.map((h) => h.target.id)).size, 5)
  assert.deepEqual(result.notes, ['Não foi possível consultar avisos.'])
})

test('Um código estruturado do PRR só consulta a operação exata mesmo com dígitos semelhantes a um NIF', async () => {
  const seen = []
  const api = {
    findOperation: async (code) => {
      seen.push(code)
      return { codigo: code }
    },
    search: async () => {
      seen.push('texto')
      return []
    },
  }
  const code = '01/C04-i01/2025.P215123140'
  const result = await quickFind(code, api, {
    approved: async () => {
      seen.push('avisos')
      return []
    },
  })
  assert.deepEqual(
    result.hits.map((h) => h.target),
    [{ type: 'operation', id: code }],
  )
  assert.deepEqual(seen, [code])
})
