import test from 'node:test'
import assert from 'node:assert/strict'
import {
  crossings,
  exportRows,
  filterCrossings,
  listInput,
  matchedNifs,
  portfolioCsv,
  portfolioFromBatch,
} from '../src/portfolio.ts'

const a = { nif: '502286296', name: 'Associação' }
const b = { nif: '500330212', name: 'Moldes' }
const now = '2026-12-30'
function edition(code, members, match = 'mesma_designacao') {
  return {
    aviso: { codigo: code, fonte: 'pt2030' },
    correspondencia: match,
    total_entidades: members.length,
    entidades: members.map((p) => ({ nif: p.nif, nome: p.name, operacoes: 1, fundo_aprovado: 0 })),
  }
}
const forecast = {
  id: '8614',
  designacao: 'Internacionalização',
  programa: 'COMPETE2030',
  inicio_previsto: '2027-01-04',
  fim_previsto: '2027-12-30',
  historico: [
    edition('MPr-2024-5', [a, b]),
    edition('MPr-2025-14', [a]),
    edition('MPr-2023-3', [b], 'sugestao_programas'),
  ],
}
const earlier = {
  ...forecast,
  id: '22',
  inicio_previsto: '2026-10-10',
  historico: [edition('NORTE-2024-5', [a])],
}
const plan = {
  edicao: '2026-09-14',
  edicao_operacoes: '2026-12-15',
  avisos: [earlier, forecast],
  total: 2,
}

test('Lista temporária separa NIFs, admite colunas e deixa a validação e privacidade a cargo do Rust', () => {
  assert.deepEqual(listInput('NIPC\nPT 502 286 296,500.330.212;abc\t500-330-212'), [
    a.nif,
    b.nif,
    'invalido',
    b.nif,
  ])
  assert.deepEqual(listInput('502286296 500330212'), ['invalido'])
  for (const x of [null, 'NIF', '', '500330212\n'.repeat(501)]) assert.throws(() => listInput(x))
  const info = portfolioFromBatch(
    [
      { status: 'ok', nif: a.nif, summary: { nome_principal: a.name } },
      { status: 'invalid', nif: 'abc' },
      { status: 'not_found', nif: b.nif },
      { status: 'filtered_rgpd', nif: '[NIF-RGPD]' },
    ],
    5,
  )
  assert.deepEqual(info, { parties: [a], missing: [b.nif], invalid: 1, excluded: 1, duplicates: 1 })
})

test('Cada previsão agrupa os NIFs uma vez e mantém as operações de cada edição separadas', () => {
  const groups = crossings(plan, [a, a, b], now)
  assert.deepEqual(
    groups.map((g) => g.forecast.id),
    ['8614', '22'],
  )
  assert.deepEqual(
    groups[0].parties.map((p) => [p.nif, p.editions.length]),
    [
      [a.nif, 2],
      [b.nif, 1],
    ],
  )
  assert.equal(matchedNifs(groups).size, 2)
  assert.deepEqual(filterCrossings(groups, '', 'upcoming', '2027-01-04'), [groups[0]])
  assert.deepEqual(filterCrossings(groups, '', 'upcoming', '2027-01-05'), [])
  assert.equal(filterCrossings(groups, '', 'recurring', now)[0].parties.length, 1)
  for (const term of ['PT502286296', '502.286.296', 'associacao', 'MPr 2025 14']) {
    const hit = filterCrossings(groups, term, 'all', now)
    assert.deepEqual(
      hit[0].parties.map((p) => p.nif),
      [a.nif],
    )
  }
  assert.deepEqual(filterCrossings(groups, 'MPr-2023-3', 'all', now), [])
  assert.equal(filterCrossings(groups, 'internacionalizacao 8614', 'all', now).length, 1)
})

test('Amostras, listas com NIFs repetidos e contagens inválidas não produzem ausências enganadoras', () => {
  const sample = edition('MPr-2024-5', [a])
  assert.throws(() => crossings({ ...plan, total: 3 }, [a], now), /incompleto/)
  for (const bad of [
    { ...sample, total_entidades: 2 },
    edition('MPr-2024-5', [a, a]),
    { ...sample, entidades: [{ nif: b.nif, operacoes: 0 }] },
  ]) {
    const current = { ...plan, total: 1, avisos: [{ ...forecast, historico: [bad] }] }
    assert.throws(() => crossings(current, [b], now), /incompleta|inconsistentes/)
  }
})

test('A exportação conserva fonte, NIF e edição, neutraliza fórmulas e não inclui campos privados', () => {
  const groups = filterCrossings(
    crossings(plan, [{ ...a, name: '  =10+20;"X"\nLinha' }, b], now),
    '',
    'recurring',
    now,
  )
  const rows = exportRows({ ...plan, note: 'segredo' }, groups)
  assert.equal(rows.length, 2)
  assert.deepEqual(rows[1].slice(7), ['MPr-2025-14', '1', plan.edicao, plan.edicao_operacoes])
  const csv = portfolioCsv(rows)
  assert.ok(csv.startsWith('\uFEFF"NIF";"Entidade"'))
  assert.ok(csv.includes(`"'  =10+20;""X"" Linha"`))
  assert.equal(csv.trim().split('\r\n').length, 3)
  for (const text of ['segredo', b.nif, 'MPr-2023-3']) assert.ok(!csv.includes(text))
  for (const input of [[], [[]], [['x']], false]) assert.throws(() => portfolioCsv(input))
})
