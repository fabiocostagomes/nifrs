import test from 'node:test'
import assert from 'node:assert/strict'
import { DatabaseSync } from 'node:sqlite'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { parsePalette } from '../src/appearance.ts'
import { procurement } from '../src/procurement.ts'
import { includesSource } from '../src/model.ts'
import { queries } from '../src/queries.ts'

test('Omarchy usa apenas cores sólidas com contraste suficiente', () => {
  const text =
    'background = "#101018"\nforeground = "#ececee"\naccent = "#111111"\ncolor4 = "#ffaabb" # cor'
  assert.deepEqual(parsePalette(text, 'meu-tema\n'), {
    name: 'Meu Tema',
    bg: '#101018',
    fg: '#ececee',
    accent: '#ffaabb',
    dark: true,
  })
  const light = parsePalette(
    'background="#ffffff"\nforeground="#121212"\naccent="#abcdef; url(foo)"',
    'claro',
  )
  assert.equal(light.dark, false)
  assert.equal(light.accent, light.fg)
  assert.equal(parsePalette('background="#ffffff"\nforeground="#eeeeee"', 'claro'), null)
  assert.equal(parsePalette('accent="red"', 'claro'), null)
})
test('A lista de fontes distingue famílias e anos sem confundir o plano com aprovações', () => {
  const db = {
    sources: ['base_anuncios_2026', 'gleif_elf', 'pt2030_plano', 'igf_doacoes_2022'].map(
      (fonte) => ({ fonte, rows_kept: 1 }),
    ),
  }
  for (const s of ['base', 'gleif', 'pt2030', 'base-convites', 'base-mod'])
    assert.equal(includesSource(db, s), false)
  for (const s of ['', 'base-anuncios', 'igf']) assert.equal(includesSource(db, s), true)
})
test('Rejeita parâmetros e opções fora do contrato antes de executar a CLI', async () => {
  const api = queries('/sem/executavel')
  await assert.rejects(api.compare(['500051070', '500051070']), /distintas/)
  await assert.rejects(api.leaders('toString'), /Fonte inválida/)
  await assert.rejects(api.search('', 'prr', { cae: '--db' }), /CAE/)
  await assert.rejects(api.report('500051070', 'csv'), /Formato/)
  await assert.rejects(api.verify('500051070', 'outro'), /Serviço/)
  await assert.rejects(api.market('500051070', '--cpv'), /CPV/)
})

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'nifrs-base-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const file = join(dir, 'teste.sqlite')
  const db = new DatabaseSync(file)
  try {
    db.exec(`
 CREATE TABLE entidades(nif TEXT,nome_principal TEXT);
 CREATE TABLE base_contrato_partes(id_contrato TEXT, nif TEXT,papel TEXT);
 CREATE TABLE base_contrato_cpv(id_contrato TEXT, codigo TEXT);
 CREATE TABLE base_contratos(id_contrato TEXT, objeto TEXT, cpv TEXT, data_publicacao TEXT,
   preco_contratual REAL, tipo_procedimento TEXT, prazo_execucao INTEGER, data_celebracao TEXT, data_fecho TEXT);
 CREATE TABLE base_anuncios(id_anuncio TEXT, n_anuncio TEXT,descricao TEXT, cpv TEXT, data_limite_propostas TEXT,
   preco_base REAL,modelo_anuncio TEXT, nif_entidade TEXT,designacao_entidade TEXT);
 INSERT INTO entidades VALUES ('500051070','Comprador'),('508085888','Fornecedor A'),('500000000','Fornecedor B');
 INSERT INTO base_contrato_partes VALUES ('100','500051070','adjudicante'),('100','508085888','adjudicatario'),
   ('100','500000000','adjudicatario'),('100','500000000','adjudicatario');
 INSERT INTO base_contrato_cpv VALUES ('100','11111111-1'),('100','22000000-2'),('100','22000001-3');
 INSERT INTO base_contratos VALUES
 ('100','SINALIZAÇÃO [x] 123 456–789 PT500051070','11111111-1 ; 22000000-2 ; 22000001-3','2026-01-02',100,'Concurso',365,'2026-01-01',NULL),
 ('101','Encerrado',NULL,'2026-01-12',200,'Concurso',365,'2026-01-01','2026-08-03'),
 ('102','Prazo curto',NULL,'2026-02-01',10,'Concurso',90,'2026-12-01',NULL);
 INSERT INTO base_anuncios VALUES ('33333','120/2026','Aquisição de quadros','001 ; 22222222-2','2027-02-10',2000,'Concurso','500051070','Comprador');
 INSERT INTO base_anuncios VALUES ('33334','121/2026','Sem data',NULL,NULL,50,'Concurso','500051070','Comprador');
 `)
  } finally {
    db.close()
  }
  return file
}

function lookup(file, options) {
  return procurement(file, {
    filter: { from: '', to: '', cpv: '', text: '', mode: 'published', ...options },
  })
}
test('Totais mensais, várias partes e vários CPV não multiplicam preços ou contratos', (t) => {
  const file = fixture(t)
  assert.deepEqual(
    procurement(file, { year: '2026' }).map((row) => ({ ...row })),
    [
      { month: '2026-01', total: 2, value: 300 },
      { month: '2026-02', total: 1, value: 10 },
    ],
  )
  const rows = lookup(file, { cpv: '22', text: '500051070' })
  assert.equal(rows.length, 1)
  assert.equal(rows[0].parties.length, 3)
  assert.equal(rows[0].description, 'SINALIZAÇÃO [x] [NIF-RGPD] PT500051070')
  assert.equal(lookup(file, { text: 'sinalizacao [x]' }).length, 1)
  assert.equal(lookup(file, { text: '[.*]' }).length, 0)
  assert.equal(lookup(file, { text: '123 456' }).length, 0)
  assert.equal(lookup(file, { text: "' OR 1=1 --" }).length, 0)
})
test('Datas inclusivas, fechos, prazo mínimo e anúncios por número, ID e CPV secundário', (t) => {
  const file = fixture(t)
  const rows = lookup(file, { mode: 'ending', from: '2027-01-01', to: '2027-01-01' })
  assert.deepEqual(
    rows.map((row) => row.id),
    ['100'],
  )
  assert.equal(lookup(file, { mode: 'ending' }).length, 1)
  assert.equal(lookup(file, { mode: 'notices', text: '#33334' })[0].date, null)
  assert.equal(lookup(file, { mode: 'notices', from: '2026-01-01' }).length, 1)
  assert.equal(lookup(file, { text: '#100' })[0].id, '100')
  assert.throws(() => lookup(file, { page: -1 }), /Filtro/)
  for (const text of ['33333', '120/2026', 'aquisicao', '500051070']) {
    const match = lookup(file, { mode: 'notices', text, cpv: '22' })
    assert.equal(match[0].date, '2027-02-10')
    assert.equal(match[0].parties[0].name, 'Comprador')
  }
  assert.throws(() => lookup(file, { from: '2026-02-29' }), /Data inválida/)
  assert.throws(() => lookup(file, { from: '2026-03-01', to: '2026-02-01' }), /anterior/)
  assert.throws(() => lookup(file, { cpv: '*' }), /Filtro/)
  assert.throws(() => procurement(file, { year: '2026-01' }), /Ano inválido/)
})
