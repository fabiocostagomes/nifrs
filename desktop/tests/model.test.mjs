import test from 'node:test'
import assert from 'node:assert/strict'
import {
  budgetTotal,
  callYear,
  emptyFilters,
  indicatorRows,
  millions,
  ordered,
  select,
  timeline,
  sharedNames,
} from '../src/model.ts'
import { queries } from '../src/queries.ts'
import { matcher, publicText } from '../src/public-text.ts'

const base = {
  id: '1',
  designacao: 'Internacionalização das PME',
  programa: 'NORTE2030 | CENTRO2030',
  regioes: 'Centro | Norte',
  tipo_beneficiario: 'Privada | Pública',
  inicio_previsto: '2027-01-04',
  dotacao_fundo: 1000,
  historico: [{ correspondencia: 'mesma_designacao' }, { correspondencia: 'sugestao' }],
}
const all = [
  base,
  {
    ...base,
    id: '2',
    programa: 'CENTRO2030',
    inicio_previsto: '2026-10-10',
    historico: [{ correspondencia: 'sugestao_programas' }],
  },
  { ...base, id: '3', inicio_previsto: null, historico: [] },
  { ...base, id: '4', dotacao_fundo: 5000, historico: [] },
]
const ids = (items) => items.map((p) => p.id)

test('Nomes iguais são assinalados apenas para NIFs distintos e com designação conhecida', () => {
  const rows = [
    ['A', ' Associação  de Évora'],
    ['B', 'ASSOCIAÇÃO DE ÉVORA'],
    ['C', 'Associação de Évora, IP'],
    ['D', 'Clube'],
    ['D', 'Clube'],
    ['E', ''],
    ['F', '  '],
  ].map(([nif, nome_principal]) => ({ nif, nome_principal }))
  assert.deepEqual(
    [...sharedNames(rows)],
    [
      ['A', 2],
      ['B', 2],
    ],
  )
})

test('A dotação total exige montantes conhecidos e cada linha conta uma vez', () => {
  assert.equal(budgetTotal(all), 8000)
  assert.equal(budgetTotal([base, { ...base, dotacao_fundo: null }]), null)
  assert.equal(budgetTotal([{ ...base, dotacao_fundo: 0 }]), 0)
})

test('Pesquisa combina campos, compara programas inteiros e inclui a data limite', () => {
  assert.deepEqual(
    ids(
      select(all, 'internacionalizacao norte', {
        ...emptyFilters,
        region: 'Norte',
        program: 'NORTE2030',
        beneficiary: 'Pública',
        since: '2027-01-04',
      }),
    ),
    ['1', '4'],
  )
  assert.deepEqual(select(all, '', { ...emptyFilters, program: 'NORTE' }), [])
  assert.deepEqual(select(all, '', { ...emptyFilters, since: '2027-01-05' }), [])
})
test('Sugestões nunca substituem uma edição correspondente e as previsões sem histórico continuam visíveis', () => {
  for (const [history, expected] of [
    ['exact', ['1']],
    ['similar', ['2']],
    ['none', ['3', '4']],
  ]) {
    assert.deepEqual(ids(select(all, '', { ...emptyFilters, history })), expected)
  }
})
test('Ordenação mantém os avisos passados e sem data e desempata por dotação', () => {
  assert.deepEqual(ids(ordered(all, false, '2026-12-30')), ['4', '1', '2', '3'])
  assert.deepEqual(ids(ordered(all, false, '2027-02-01')), ['2', '4', '1', '3'])
  assert.deepEqual(ids(all), ['1', '2', '3', '4'])
})
test('O calendário inclui meses vazios e não arredonda valores pequenos para zero', () => {
  assert.deepEqual(timeline(all), ['2026-10', '2026-11', '2026-12', '2027-01'])
  assert.deepEqual(timeline([all[2]]), [])
  assert.equal(millions(50000), '<0,1')
  assert.equal(millions(7500000), '7,5')
})
test('A ponte de leitura rejeita opções de linha de comandos e fontes desconhecidas', async () => {
  const api = queries('/not-a-binary')
  await assert.rejects(api.call('--help'), /inválido/)
  await assert.rejects(api.profile('500971315 --vies'), /inválido/)
  await assert.rejects(api.search('a', '--db'), /inválida/)
  await assert.rejects(api.search('a'.repeat(201), 'pt2030'), /inválida/)
})
test('Códigos com travessões mantêm o ano e chegam ao motor com hífenes', async () => {
  for (const c of ['PACS-2025-04', 'PACS–2025–04', 'pacs‑2025‑04', '02/C21-i11.01–RAM/2025'])
    assert.equal(callYear(c), '2025')
  assert.equal(callYear('PACS'), '')
  // O erro tem de vir da falta do executável e não da validação do código.
  const api = queries('/not-a-binary')
  for (const c of ['PACS–2025–04', '02/C21-i11.01–RAM/2024'])
    await assert.rejects(api.call(c), (e) => !/inválido/.test(e.message))
})
test('Um número antes do NIF pessoal não impede a sua ocultação', () => {
  assert.equal(publicText('Exemplo 123 456 789'), 'Exemplo [NIF-RGPD]')
  assert.equal(publicText('Exemplo 100 123 456 789.'), 'Exemplo 100 [NIF-RGPD].')
  assert.equal(publicText('1 2 123456789 e 215 123 140'), '1 2 [NIF-RGPD] e [NIF-RGPD]')
  for (const s of ['Ref 2151231401 e 215123141', '509 257 585', '', '12 34'])
    assert.equal(publicText(s), s)
  assert.equal(matcher('123 456')('Exemplo 100 123 456 789'), false)
})
test('Os indicadores locais aceitam uma lista, um só registo ou identificadores', () => {
  const rows = [{ ano: '2025', atos: 3 }]
  assert.deepEqual(indicatorRows(rows), rows)
  const municipality = { data: '2025-12-31', prazo_medio_dias: null }
  assert.deepEqual(indicatorRows(municipality), [municipality])
  assert.deepEqual(indicatorRows({ registos: ['PT12345', 'PT99999'] }), [
    { registo: 'PT12345' },
    { registo: 'PT99999' },
  ])
})
