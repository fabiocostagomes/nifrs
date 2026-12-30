import test from 'node:test'
import assert from 'node:assert/strict'
import { comparisonCsv, printComparison } from '../src/comparison.ts'
import { comparisonMeasure, indicators } from '../src/coverage.ts'

const db = {
  built_at: '2026-12-27T23:51:50Z',
  db_path: '/segredo/privado.sqlite',
  sources: ['base_anuncios_2026', 'eu_fts_2024', 'pt2020_operacoes', 'pt2020_beneficiarios'].map(
    (fonte) => ({ fonte, rows_kept: 1 }),
  ),
}
const field = 'base_anuncios_preco_base_eur'
function sample(id = 0) {
  const nif = String(500000000 + id)
  return {
    nif,
    found: true,
    cobertura: {
      anuncios_sem_preco_base: 2,
      eu_fts_sem_contratado_ou_estimado: 4,
      eu_fts_sem_consumido: 0,
    },
    summary: {
      nif,
      nome_principal: '=A1;"<script>\n& parceiro',
      sede: null,
      cae: '00001',
      base_anuncios_count: 3,
      [field]: 27.123,
      eu_fts_registos_count: 4,
      eu_fts_contratado_eur: 0,
      eu_fts_consumido_eur: 0,
      pt2020_operacoes_count: 2,
      pt2020_quota_estimada_eur: 5,
      pt2020_sem_estimativa_count: 1,
      nota: 'NÃO EXPORTAR',
    },
  }
}

test('A comparação separa zero, subtotal, ausência da fonte, registos e valores em falta', () => {
  const e = sample()
  assert.deepEqual(comparisonMeasure(e, field, true), {
    value: 27.123,
    records: 3,
    missing: 2,
    covered: '1 de 3 com valor',
    status: 'Parcial',
  })
  assert.equal(comparisonMeasure(e, 'pt2020_quota_estimada_eur', true).missing, 1)
  assert.equal(comparisonMeasure(e, 'eu_fts_contratado_eur', true).value, 'Sem valor')
  assert.equal(comparisonMeasure(e, 'eu_fts_consumido_eur', true).value, 0)
  assert.equal(comparisonMeasure(e, 'eu_fts_consumido_eur', false).value, 'Sem fonte')
  assert.equal(comparisonMeasure(e, field, false).missing, null)
  assert.equal(comparisonMeasure({ found: false }, field, true).records, null)
  delete e.cobertura
  e.summary.base_anuncios_count = 0
  assert.equal(comparisonMeasure(e, field, true).value, 'Sem registos')
})

test('Relatório A4 repete apenas a referência em grupos de duas outras entidades e codifica os campos', () => {
  const entries = Array.from({ length: 10 }, (_, i) => sample(i))
  const html = printComparison(db, entries)
  assert.equal((html.match(/<article>/g) ?? []).length, 5)
  assert.equal(html.split('Ref. · ' + entries[0].nif).length, 6)
  for (const e of entries.slice(1)) assert.equal(html.split(e.nif).length, 2)
  assert.match(html, /&lt;script&gt; &amp; parceiro/)
  assert.match(html, /default-src 'none'/)
  assert.match(html, /0 de 4 com valor/)
  assert.doesNotMatch(html, /<script>|<a |privado|NÃO EXPORTAR/)
})

test('CSV distingue as lacunas dos montantes numéricos e não executa nomes como fórmulas', () => {
  const csv = comparisonCsv(db, [sample(), { found: false, nif: '500000001' }])
  const rows = csv.trim().split('\r\n')
  assert.equal(rows.length, 1 + 2 * Object.keys(indicators).length)
  assert.match(rows[1], /^"500000000";"'=A1;""/)
  assert.match(
    rows.find((r) => r.includes(field)),
    /;3;2;27,123;"Parcial"$/,
  )
  assert.match(
    rows.find((r) => r.includes('eu_fts_contratado_eur')),
    /;4;4;;"Sem valor"$/,
  )
  assert.match(
    rows.find((r) => r.includes('eu_fts_consumido_eur')),
    /;4;0;0;"Com valor"$/,
  )
  assert.match(rows.at(-1), /;;;;"NIF ausente"$/)
  assert.doesNotMatch(csv, /privado|NÃO EXPORTAR/)
})
