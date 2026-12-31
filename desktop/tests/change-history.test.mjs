import test from 'node:test'
import assert from 'node:assert/strict'
import {
  asCents,
  fieldDelta,
  changeTarget,
  formatField,
  historyArgs,
  changesCsv,
} from '../src/change-history.ts'

const nif = '502286296'
const q = { nif, days: 30, source: 'pt2030', kind: 'changed', minimum: 121, offset: 200 }

test('o montante de referência é convertido em cêntimos sem arredondar a pesquisa', () => {
  for (const [s, n] of [
    ['', 0],
    ['0,01', 1],
    ['1 234,5', 123450],
    ['9\u00a0000.07', 900007],
    ['12.34', 1234],
    [' 0 ', 0],
    ['90071992547409,91', Number.MAX_SAFE_INTEGER],
  ])
    assert.equal(asCents(s), n)
  for (const s of ['-2', '1 2', '1.000,00', '12,3,4', '4e2', '€ 1', '0,019', '9'.repeat(20)])
    assert.equal(asCents(s), null)
  assert.deepEqual(historyArgs(q), [
    'watch',
    'history',
    '--limit',
    '50',
    '--days',
    '30',
    '--min-cents',
    '121',
    '--offset',
    '200',
    '--nif',
    nif,
    '--source',
    'pt2030',
    '--kind',
    'changed',
  ])
  for (const bad of [
    { nif: '1' },
    { kind: '--help' },
    { source: 'constructor' },
    { source: '__proto__' },
    { days: 8 },
    { offset: -1 },
    { minimum: 1.55 },
    { minimum: NaN },
  ])
    assert.throws(() => historyArgs({ ...q, ...bad }))
})

test('o resumo exporta todos os grupos filtrados sem campos de detalhe nem fórmulas', () => {
  const summary = {
    days: 30,
    total: 201,
    groups: [
      {
        nif,
        name: '  =Nome;"Empresa"',
        source: 'pt2030',
        kind: 'changed',
        count: 201,
        previous: 'privado',
      },
    ],
    thresholds: 'privado',
  }
  const csv = changesCsv(q, summary)
  assert.ok(csv.startsWith('\ufeff'))
  assert.ok(csv.includes('"\'  =Nome;""Empresa"""'))
  assert.ok(csv.includes('"201";"30";"1,21"'))
  assert.equal(csv.includes('privado'), false)
  for (const text of ['90071992547409,90', '0,05', '245,00'])
    assert.ok(changesCsv({ ...q, minimum: asCents(text) }, summary).includes(`"30";"${text}"`))
  assert.throws(() => changesCsv(q, { ...summary, total: 202 }))
  assert.throws(() => changesCsv({ ...q, source: 'prr' }, summary))
})

test('ligações de alterações conservam o identificador, o papel e os limites entre fontes', () => {
  const key = '["01/C15-i05/2021.P25","Beneficiário Final"]'
  assert.deepEqual(changeTarget({ source: 'prr', key }), {
    project: '01/C15-i05/2021.P25',
    contract: '',
    label: '01/C15-i05/2021.P25 · Beneficiário Final',
  })
  assert.equal(changeTarget({ source: 'pt2020', key: 'MAR20-001' }).project, 'MAR20-001')
  assert.equal(
    changeTarget({ source: 'base_modificacoes', key: '["10657232",null,"Ato"]' }).contract,
    '10657232',
  )
  assert.equal(changeTarget({ source: 'base', key: '123/4' }).contract, '')
  assert.equal(changeTarget({ source: 'igf', key: '[123]' }).contract, '')
  assert.equal(changeTarget({ source: 'ted', key: '[abc' }).label, '[abc')
})

test('apresenta variações entre medições conhecidas sem inventar o valor inicial', () => {
  assert.match(fieldDelta('pago', 10.02, 10.05), /^\+0,03/)
  assert.equal(fieldDelta('prazo', 30, 29), '-1 dia')
  assert.equal(fieldDelta('percentagem', 10, 10.1), '+0,1 p.p.')
  for (const [a, b] of [
    [10, null],
    [undefined, 20],
    [0, 0],
  ])
    assert.equal(fieldDelta('preco', a, b), null)
  assert.equal(fieldDelta('cae', 10, 12), null)
  assert.equal(formatField('percentagem', 0), '0 %')
  assert.equal(formatField('ano', 2021), '2021')
  assert.equal(formatField('pme', null), '—')
})
