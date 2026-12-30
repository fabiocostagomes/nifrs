import test from 'node:test'
import assert from 'node:assert/strict'
import {
  comparisonValue,
  coverage,
  measured,
  sourceWarnings,
  support2020,
  estimatedShare,
} from '../src/coverage.ts'
import { date, includesSource } from '../src/model.ts'

const status = (...keys) => ({ sources: keys.map((fonte) => ({ fonte, rows_kept: 1 })) })

test('Datas de edição HTTP e ISO mantêm o dia da fonte e rejeitam dados impossíveis', () => {
  assert.equal(date('Fri, 18 Dec 2026 14:08:05 GMT'), '18 dez 2026')
  assert.equal(date('Wed, 07 Oct 2026 00:01:04 +0100'), '07 out 2026')
  assert.equal(date('2026-03-01T00:01:00+02:00'), '01 mar 2026')
  assert.equal(date('2024-02-29'), '29 fev 2024')
  for (const stamp of [
    null,
    '',
    '2026-02-29',
    'Fri, 31 Feb 2026 10:11:12 GMT',
    '2026-00-05',
    'incerta',
  ])
    assert.equal(date(stamp), '—')
})

test('A cobertura distingue períodos em falta, edições vazias e famílias com o mesmo prefixo', () => {
  const db = status(
    'base_anuncios_2026',
    'base_contratos_2025',
    'base_modificacoes_2026',
    'eu_fts_2021',
    'eu_fts_2020',
    'eu_fts_2023',
    'eu_fts_notas',
  )
  db.sources.push(
    { fonte: 'eu_fts_2022', rows_kept: 0 },
    { fonte: 'pt2030_entidades', rows_kept: 0 },
  )
  assert.equal(coverage(db, 'eu').period, '2020–2021, 2023')
  assert.equal(coverage(db, 'eu').sources.length, 4)
  assert.equal(coverage(db, 'historical').available, false)
  assert.equal(coverage(db, 'changes').available, true)
  assert.equal(coverage(status('base_modificacoes_2026'), 'changes').available, false)
  assert.equal(coverage(db, 'pt2030').available, false)
  assert.equal(includesSource(db, 'pt2030'), false)
  assert.equal(coverage(status('mar2020_operacoes'), 'earlier').period, 'MAR 2020')
  assert.equal(coverage(status('pt2020_beneficiarios'), 'earlier').available, false)
  assert.equal(
    coverage(status('pt2020_beneficiarios', 'pt2020_operacoes'), 'earlier').period,
    'PT 2020',
  )
})
test('A comparação distingue zero com atividade, falta de registos, fonte e NIF', () => {
  const found = {
    found: true,
    summary: {
      pt2030_fundo_aprovado_eur: 0,
      pt2030_operacoes_count: 1,
      base_anuncios_count: 0,
      base_anuncios_preco_base_eur: 0,
    },
  }
  assert.equal(comparisonValue(found, 'pt2030_fundo_aprovado_eur', true), 0)
  assert.equal(comparisonValue(found, 'pt2030_fundo_aprovado_eur', false), 'Sem fonte')
  assert.equal(comparisonValue(found, 'base_anuncios_preco_base_eur', true), 'Sem registos')
  assert.equal(comparisonValue({ found: false }, 'pt2030_fundo_aprovado_eur', true), 'NIF ausente')
  assert.equal(measured(undefined, 3, true), 'Sem informação')
  assert.equal(measured(-730, 1, true), -730)
})
test('Os alertas do diagnóstico aplicam-se apenas à edição ou família indicada', () => {
  const warnings = [
    'pt2030_plano sem data de atualização válida',
    'base_contratos sem edição posterior a 2022',
    'base_contratos_2022 tem uma data futura',
  ]
  assert.deepEqual(sourceWarnings({ warnings }, 'pt2030_entidades'), [])
  assert.deepEqual(sourceWarnings({ warnings }, 'pt2030_plano'), [warnings[0]])
  assert.deepEqual(sourceWarnings({ warnings }, 'base_contratos_2021'), [warnings[1]])
  assert.deepEqual(sourceWarnings({ warnings }, 'base_contratos_2022'), warnings.slice(1))
})

test('Apoio PT2020 com quota zero, percentagem ausente e execução parcial', () => {
  const data = {
    total_operacoes: 3,
    operacoes_sem_percentagem: 1,
    operacoes_sem_aprovado_estimado: 1,
    operacoes_sem_executado_estimado: 3,
    apoio_aprovado_proporcional_estimado: 200,
    apoio_executado_proporcional_estimado: 0,
  }
  const view = support2020(data)
  assert.equal(view.approved, 200)
  assert.equal(view.executed, null)
  assert.ok(view.coverage.includes('2/3'))
  assert.ok(view.coverage.includes('0/3'))
  assert.ok(view.coverage.includes('Sem percentagem em 1 de 3'))
  const older = support2020({
    total_operacoes: 2,
    apoio_aprovado_proporcional_estimado: 100,
    apoio_executado_proporcional_estimado: 0,
  })
  assert.equal(older.coverage, null)
  assert.equal(older.executed, 0)
  assert.equal(estimatedShare(4500, 0), 0)
  assert.equal(estimatedShare(4500, 12.5), 562.5)
  assert.equal(estimatedShare(4500, null), null)
  assert.equal(estimatedShare(null, 100), null)
  const field = 'pt2020_quota_estimada_eur'
  const row = {
    found: true,
    summary: { pt2020_operacoes_count: 2, [field]: 0, pt2020_sem_estimativa_count: 2 },
  }
  assert.equal(comparisonValue(row, field, true), 'Sem estimativa')
  assert.equal(comparisonValue(row, field, false), 'Sem fonte')
  row.summary.pt2020_sem_estimativa_count = 0
  assert.equal(comparisonValue(row, field, true), 0)
})
