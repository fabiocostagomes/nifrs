import assert from 'node:assert/strict'
import test from 'node:test'
import {
  availableMetrics,
  emptyFilter,
  groupArgs,
  membersCsv,
  selectMembers,
} from '../src/cohort.ts'

const value = (n, partial = false) => ({ registos: 2, valor_eur: n, parcial: partial })
const data = {
  concelhos_normalizados: true,
  built_at: '2026-12-27',
  entidades: [
    {
      nif: '502286296',
      nome_principal: '=Alfa',
      sede: 'Évora',
      cae: '62010',
      pme: false,
      is_startup: false,
      pt2030: value(0),
    },
    {
      nif: '500330212',
      nome_principal: 'Beta',
      sede: 'EVORA',
      cae: '62015',
      pme: true,
      is_startup: true,
      pt2030: value(42.461352, true),
    },
    {
      nif: '501668454',
      nome_principal: 'Gama',
      sede: 'Évora Monte',
      cae: '47111',
      pme: null,
      is_startup: false,
      pt2030: value(null, true),
    },
    {
      nif: '500971285',
      nome_principal: 'Beta',
      sede: null,
      cae: null,
      pme: null,
      is_startup: false,
      pt2030: null,
    },
  ],
}
const select = (patch) => selectMembers(data, { ...emptyFilter, ...patch })
const ids = (patch) => select(patch).rows.map((r) => r.nif)

test('os dois filtros são cumulativos e o concelho é exato, com ou sem acentos', () => {
  assert.deepEqual(groupArgs({ cae: '01', region: 'PORTO' }), [
    'grupo',
    '--cae=01',
    '--concelho=PORTO',
  ])
  assert.deepEqual(groupArgs({ cae: '', region: '--help' }), ['grupo', '--concelho=--help'])
  for (const bad of [
    { cae: '', region: '' },
    { cae: 'a', region: '' },
    { cae: '01', region: 'a\0' },
  ])
    assert.throws(() => groupArgs(bad))
  assert.deepEqual(ids({ region: 'evora', cae: '62' }), ['502286296', '500330212'])
  assert.deepEqual(ids({ region: 'Évora', cae: '62015' }), ['500330212'])
  assert.deepEqual(ids({ region: '?', cae: '?' }), ['500971285'])
  assert.deepEqual(ids({ pme: 'yes', startup: true }), ['500330212'])
  assert.equal(ids({ pme: 'unknown' }).length, 2)
  assert.deepEqual(ids({ text: 'PT 502 286 296' }), ['502286296'])
  assert.throws(() => ids({ source: 'constructor' }))
})

test('filtrar por fonte mantém valores zero e incompletos, mas separa a ausência de registos', () => {
  const q = { source: 'pt2030' }
  assert.deepEqual(ids(q), ['500330212', '502286296', '501668454'])
  const { value, known, partial } = select(q)
  assert.equal(value, 42.461352)
  assert.equal(known, 2)
  assert.equal(partial, 2)
  assert.equal(select({ ...q, text: 'Gama' }).value, null)
  assert.deepEqual(availableMetrics({ sources: [{ fonte: 'pt2030_entidades', rows_kept: 10 }] }), [
    'pt2030',
  ])
})

test('o CSV reproduz as entidades na ordem apresentada e indica cobertura por fonte', () => {
  const csv = membersCsv(data, emptyFilter, ['pt2030'], ids({}))
  assert.equal(csv.trim().split('\n').length, 5)
  assert.ok(csv.includes('"\'=Alfa"'))
  assert.match(csv, /;2;0;"Com valor"/)
  assert.match(csv, /;2;42,461352;"Parcial"/)
  assert.match(csv, /;2;;"Sem valor"/)
  assert.match(csv, /;0;;"Sem registos"/)
  assert.throws(() => membersCsv(data, emptyFilter, ['pt2030'], ids({}).reverse()))
  assert.throws(() =>
    membersCsv(data, { ...emptyFilter, source: 'pt2030' }, [], ids({ source: 'pt2030' })),
  )
})
