import { noticeShift } from '../src/proposals.ts'
import { contractEnds, estimateEnd } from '../src/deadlines.ts'
import { participationsCsv, selectedPeople } from '../src/participations.ts'
import test from 'node:test'
import assert from 'node:assert/strict'
import { DatabaseSync } from 'node:sqlite'
import { mkdtempSync, rmSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { parsePalette } from '../src/appearance.ts'
import { atomicExport } from '../src/export-file.ts'
import { contractOrigin, contractSeed } from '../src/book-contracts.ts'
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
test('CPV conserva códigos que coincidem com NIFs e inclui categorias além das três do resumo', (t) => {
  const file = fixture(t)
  const db = new DatabaseSync(file)
  try {
    db.exec(`
      INSERT INTO base_contrato_cpv VALUES ('100','15870000-7');
      UPDATE base_contratos SET cpv='18200000-1 - Casacos 215123140 ; 11111111-1 ; 22000000-2' WHERE id_contrato='100';
      UPDATE base_anuncios SET cpv='18200000-1 - Casacos 215123140 ; 15870000-7' WHERE id_anuncio='33333';
    `)
  } finally {
    db.close()
  }
  const [record] = lookup(file, { cpv: '15870000' })
  assert.equal(
    record.cpv,
    '18200000-1 - Casacos [NIF-RGPD] ; 11111111-1 ; 22000000-2 ; 15870000-7 ; 22000001-3',
  )
  assert.equal(
    lookup(file, { mode: 'notices', cpv: '15870000' })[0].cpv,
    '18200000-1 - Casacos [NIF-RGPD] ; 15870000-7',
  )
})
test('Fim estimado em dias de calendário, incluindo anos bissextos, sem escolher alterações incertas', () => {
  assert.equal(estimateEnd('2024-02-28', 2), '2024-03-01')
  assert.equal(estimateEnd('2025-02-29', 365), null)
  assert.equal(estimateEnd('2024-06-26', 365744304), null)
  assert.equal(estimateEnd('2026-01-01', 180.5), null)
  const term = (...values) =>
    contractEnds(
      '2026-01-01',
      365,
      values.map(([changed, days]) => ({ changed, days })),
    )
  assert.equal(contractEnds('2026-01-01', 365, null).state, 'unavailable')
  assert.equal(term(['2026-04-04', null]).latest, '2027-01-01')
  const shared = ['2026-02-01', 730]
  assert.deepEqual(term(shared, ['2026-02-03', null], ['2026-01-25', 395], shared), {
    initial: '2027-01-01',
    latest: '2028-01-01',
    changed: '2026-02-01',
    state: 'published',
  })
  assert.equal(term(shared, ['2026-02-01', 410]).state, 'conflict')
  assert.equal(term(shared, [null, 390]).state, 'undated')
  assert.equal(term(shared, ['2026-02-30', 400]).state, 'undated')
  assert.equal(term(shared, ['2026-04-01', 0]).state, 'invalid')
  assert.equal(term(shared, ['2026-04-01', 0]).latest, null)
})
test('Último prazo, diferenças, limiar de 180 dias e CSV usam a mesma modificação', async (t) => {
  const file = fixture(t)
  const filter = { mode: 'ending', deadline: 'latest', text: '', cpv: '', from: '', to: '' }
  assert.throws(() => lookup(file, filter), /não inclui modificações/)
  assert.throws(() => lookup(file, { ...filter, deadline: 'inválido' }), /Critério de prazo/)
  const db = new DatabaseSync(file)
  try {
    db.exec(`CREATE TABLE base_modificacoes(id_contrato TEXT,data_modificacao TEXT,prazo_alterado INTEGER);
    INSERT INTO base_modificacoes VALUES ('100','2026-02-01',400),('100','2026-02-02',365),('100','2026-02-02',365),
      ('101','2026-02-01',500), ('102','2026-12-05',180),('102','2026-12-07',NULL);
    INSERT INTO base_contratos(id_contrato,data_celebracao,prazo_execucao,preco_contratual) VALUES
      ('103','2026-01-01',600,1),('104','2026-01-01',730,1),('105','2026-01-01',730,1),
      ('106','2026-01-01',730,1),('107','2026-01-01',730,1),('108','2026-01-01',730,1),
      ('109','2026-01-01',730,1),('110','2026-01-01',730,1),('111','2026-01-01',730,1),
      ('112','2026-02-29',365,1),('113','2026-01-01',365744304,1);
    INSERT INTO base_modificacoes VALUES
      ('104','2026-03-01',350),('104','2026-03-01',400),('105',NULL,365),('105','2026-04-01',365),
      ('106','2026-01-15',365),('106','2026-03-01',0),('107','2026-02-29',400),('108','2026-01-01',179),
      ('109','2026-03-01',500.5),('110','2026-02-01',365744304),('111','2026-03-01',NULL);`)
  } finally {
    db.close()
  }
  const latest = lookup(file, filter)
  assert.deepEqual(
    latest.map((x) => [x.id, x.date, x.appliedDays, x.changeDay]),
    [
      ['100', '2027-01-01', 365, '2026-02-02'],
      ['102', '2027-05-30', 180, '2026-12-05'],
      ['103', '2027-08-24', 600, null],
      ['111', '2028-01-01', 730, null],
    ],
  )
  assert.equal(latest[1].initialEnd, '2027-03-01')
  assert.deepEqual(
    lookup(file, { ...filter, deadline: 'changed' }).map((x) => x.id),
    ['102'],
  )
  assert.deepEqual(
    lookup(file, { ...filter, from: '2027-05-30', to: '2027-05-30' }).map((x) => x.id),
    ['102'],
  )
  assert.deepEqual(
    lookup(file, { ...filter, buyer: '500051070', cpv: '22' }).map((x) => x.id),
    ['100'],
  )
  assert.deepEqual(
    procurement(file, { filter, totals: true }).map((r) => [r.year, r.count, r.value]),
    [
      ['2028', 1, 1],
      ['2027', 3, 111],
    ],
  )
  const out = file + '.csv'
  const result = await atomicExport(out, async (fd) =>
    procurement(file, { filter: { ...filter, deadline: 'changed' }, output: fd.fd }),
  )
  assert.equal(result, 1)
  const csv = readFileSync(out, 'utf8')
  assert.ok(csv.includes('Fim estimado pelo último prazo conhecido'))
  assert.match(csv, /"2027-05-30";10,00/)
  assert.match(csv, /"2027-03-01";180;"2026-12-05"/)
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

test('NIF do comprador e do fornecedor delimitam a relação nos dois sentidos', (t) => {
  const file = fixture(t)
  const both = { buyer: 'PT 500.051.070', supplier: '508 085 888' }
  assert.equal(lookup(file, both).length, 1)
  assert.equal(lookup(file, { ...both, text: 'Sinalização', cpv: '220' }).length, 1)
  assert.equal(lookup(file, { buyer: both.supplier, supplier: both.buyer }).length, 0)
  assert.equal(lookup(file, { text: 'PT 508-085-888' }).length, 1)
  assert.equal(lookup(file, { buyer: both.buyer, mode: 'notices' }).length, 2)
  assert.throws(() => lookup(file, { ...both, mode: 'notices' }), /comprador/)
  for (const buyer of ['123', '12ab', 'PT 12345678', true])
    assert.throws(() => lookup(file, { buyer }), /NIF|Filtro/)
  assert.throws(() => lookup(file, { supplier: '215123140' }), /coletivos/)
  assert.throws(() => lookup(file, { text: 'PT 215 123 140' }), /coletivos/)
})
test('Totais e CSV atravessam todas as páginas, distinguem preços em falta e não duplicam partes', async (t) => {
  const file = fixture(t)
  const db = new DatabaseSync(file)
  try {
    db.exec(`
      INSERT INTO base_anuncios VALUES ('33335','122/2026','Sem preço',NULL,NULL,NULL,'Concurso','500051070','Comprador');
      INSERT INTO base_contratos VALUES ('104','=SOMA(2) 215123140',NULL,'2025-01-01',0,'Concurso',120,'2025-01-01',NULL);
      INSERT INTO base_contratos VALUES ('105','Sem valor',NULL,'2025-06-01',NULL,'Concurso',180,'2025-01-01',NULL);
      WITH RECURSIVE seq(n) AS (SELECT 1 UNION ALL SELECT n+1 FROM seq WHERE n<105)
        INSERT INTO base_contratos SELECT cast(n+1000 AS text),'Mais um','222','2024-01-01',20.5,'Concurso',120,'2024-01-01',NULL FROM seq;
    `)
  } finally {
    db.close()
  }
  const filter = { mode: 'published', page: 1, cpv: '', text: '', from: '', to: '' }
  function totals(patch = {}) {
    return procurement(file, { filter: { ...filter, ...patch }, totals: true }).map((r) => ({
      ...r,
    }))
  }
  assert.deepEqual(
    totals().map((r) => [r.year, r.count, r.priced, r.value]),
    [
      ['2026', 3, 3, 310],
      ['2025', 2, 1, 0],
      ['2024', 105, 105, 2152.5],
    ],
  )
  assert.deepEqual(totals({ text: '500051070', cpv: '22' }), [
    { year: '2026', count: 1, priced: 1, lowest: 100, highest: 100, value: 100 },
  ])
  assert.deepEqual(
    totals({ mode: 'notices' }).map((r) => [r.year, r.count, r.priced, r.value]),
    [
      ['2027', 1, 1, 2000],
      [null, 2, 1, 50],
    ],
  )
  const out = file + '.csv'
  const result = await atomicExport(out, async (fd) => procurement(file, { filter, output: fd.fd }))
  assert.equal(result, 110)
  const csv = readFileSync(out, 'utf8')
  assert.equal(csv.charCodeAt(0), 0xfeff)
  assert.equal(csv.trimEnd().split('\r\n').length, 111)
  assert.equal(csv.match(/500000000/g).length, 1)
  assert.ok(csv.includes('Fornecedor A | Fornecedor B'))
  assert.ok(csv.includes(';20,50;'))
  assert.ok(csv.includes("'=SOMA(2) [NIF-RGPD]"))
  assert.ok(!csv.includes('215123140'))
  const abort = new AbortController()
  await assert.rejects(
    atomicExport(
      out,
      async (fd) => {
        await fd.writeFile('rascunho')
        abort.abort()
      },
      abort.signal,
    ),
    { name: 'AbortError' },
  )
  assert.equal(readFileSync(out, 'utf8'), csv)
})
test('Histórico separa valores finais, aditamentos e referências explícitas ao PRR', (t) => {
  const file = fixture(t)
  const record = (id, kind = 'contract') => procurement(file, { record: { id, kind } })
  // A edição anterior continua consultável sem as tabelas complementares.
  assert.equal(record('100').changes, null)
  assert.equal(record('100').prr, null)
  assert.equal(record('33333', 'notice').contracts, null)
  assert.throws(() => record('100 OR 1'), /inválido/)
  assert.throws(() => record('909'), /ausente/)
  assert.throws(() => lookup(file, { announcement: 'abc' }), /anúncio inválido/)
  assert.throws(() => lookup(file, { announcement: '33333', mode: 'notices' }), /anúncio inválido/)
  const db = new DatabaseSync(file)
  try {
    db.exec(`
      ALTER TABLE base_contratos ADD COLUMN id_anuncio TEXT;
      ALTER TABLE base_contratos ADD COLUMN n_anuncio TEXT;
      ALTER TABLE base_contratos ADD COLUMN preco_total_efetivo REAL;
      UPDATE base_contratos SET id_anuncio='33333', n_anuncio='120/2026' WHERE id_contrato IN ('100','101');
      UPDATE base_contratos SET id_anuncio='35000', n_anuncio='120/2026' WHERE id_contrato='102';
      UPDATE base_contratos SET preco_total_efetivo=210 WHERE id_contrato='101';
      CREATE TABLE base_modificacoes(id INTEGER PRIMARY KEY,id_contrato TEXT,data_modificacao TEXT,preco_alterado REAL,prazo_alterado INTEGER,fundamento TEXT);
      INSERT INTO base_modificacoes VALUES
      (3,'100','2026-03-01',NULL,410,'Correção 215123140'),
      (4,'100','2026-03-01',NULL,420,NULL),
      (5,'100','2026-02-01',123,390,NULL),
      (6,'100',NULL,180,395,NULL),
      (7,'101','2026-02-01',0,0,NULL);
      CREATE TABLE prr_contratos_publicos(cd_base_gov TEXT,cd_contrato TEXT,cd_projeto TEXT,montante_contratualizado REAL,ds_projeto TEXT);
      INSERT INTO prr_contratos_publicos VALUES
      ('100','a','C1',90,'Equipas 215123140'),
      ('100','b','C1',80,'Outras'),
      ('1000','c','C1',80,'Ignorar');
    `)
  } finally {
    db.close()
  }
  const detail = record('100')
  assert.equal(detail.notice.number, '120/2026')
  assert.equal(record('102').notice, null)
  assert.equal(record('33333', 'notice').contracts, 2)
  assert.equal(record('33334', 'notice').contracts, 0)
  assert.deepEqual(
    lookup(file, { announcement: '33333' }).map((x) => x.id),
    ['101', '100'],
  )
  assert.deepEqual(
    lookup(file, { announcement: '33333', buyer: '500051070' }).map((x) => x.id),
    ['100'],
  )
  assert.equal(detail.changes.length, 4)
  assert.deepEqual([detail.lastPrice, detail.lastDays], [123, 420])
  assert.deepEqual([detail.priceConflict, detail.daysConflict], [false, true])
  assert.deepEqual(
    detail.prr.map((x) => x.value),
    [90, 80],
  )
  assert.equal(detail.changes[1].reason, 'Correção [NIF-RGPD]')
  assert.equal(detail.prr[0].description, 'Equipas [NIF-RGPD]')
  assert.ok(!JSON.stringify(detail).includes('215123140'))
  const closed = record('101')
  assert.deepEqual([closed.effective, closed.lastPrice, closed.lastDays], [210, 0, 0])
})
test('O CSV de participantes protege o texto e conserva apenas as quotas individuais filtradas', () => {
  const first = {
    nif: '502286296',
    nome: '=A1; Agência',
    papel: 'Principal',
    percentagem: 20.14,
    aprovado: 159821.044518,
    executado: null,
    pago: 0,
    contratado: 188024.75,
    parcelas: 1,
  }
  const item = {
    codigo: 'P-FSE+-001',
    fonte: 'pt2030',
    edicao_entidades: '2026-12-15',
    aviso_codigo: 'MPr-2024-5',
    aprovado: 793550.37,
    participacoes: [
      first,
      { ...first, nif: '500391670', nome: 'Associação', papel: 'Participante' },
    ],
  }
  assert.equal(selectedPeople(item, 'agencia principal').length, 1)
  assert.equal(selectedPeople(item, 'PT 502-286-296')[0], first)
  assert.throws(() => participationsCsv(item, '', 1), /seleção mudou/)
  const csv = participationsCsv(item, '502286296', 1)
  assert.ok(csv.includes("'=A1; Agência"))
  assert.ok(csv.includes('20,14;159821,044518;;0'))
  assert.ok(!csv.includes('793550'))
  assert.ok(!csv.includes('500391670'))
  assert.ok(
    participationsCsv({ ...item, fonte: 'pt2020', quotas_estimadas: true }, '', 2).includes(
      'Aprovado estimado',
    ),
  )
  const prr = participationsCsv({ ...item, fonte: 'prr' }, '', 2)
  assert.ok(prr.includes('Parcelas') && prr.includes('188024,75') && !prr.includes('159821'))
})

test('Carteiras distinguem o papel, outros membros e relações internas sem repetir contratos', async (t) => {
  const file = fixture(t)
  const db = new DatabaseSync(file)
  try {
    db.exec(`
      INSERT INTO base_contrato_partes VALUES
        ('101','500051070','adjudicante'),('101','500051070','adjudicatario'),
        ('102','508085888','adjudicatario'), ('102','508085888','adjudicatario'),
        ('103','508085888','adjudicatario'),('103','500000000','adjudicatario'),
        ('103','500051070','adjudicante'), ('103','500051070','adjudicante'),
        ('104','508085888','adjudicatario'), ('104','500051070','adjudicante'),
        ('104','500391670','adjudicatario'),('105','500391670','adjudicante');
      INSERT INTO base_contratos (id_contrato,preco_contratual, data_publicacao)
        VALUES('103',NULL,NULL), ('104',100,'2026-03-01'),('105',99999,'2026-03-02');
    `)
  } finally {
    db.close()
  }
  const members = ['500051070', '508085888', '500000000', '500391670']
  const book = { id: 'ab', revision: 'cd', side: 'supplier', scope: 'all' }
  const summary = (patch = {}) =>
    procurement(file, { contractBook: { ...book, ...patch }, members })
  const base = { mode: 'published', from: '', to: '', cpv: '', text: '', book }
  const list = (patch = {}, extra = {}) =>
    procurement(file, { filter: { ...base, book: { ...book, ...patch }, ...extra }, members })
  const all = summary()
  assert.deepEqual(all.totals, { count: 5, priced: 4, value: 410, latest: '2026-03-01' })
  assert.equal(all.members.length, 3)
  assert.equal(all.members.find((x) => x.nif === '508085888').count, 4)
  assert.equal(all.others.find((x) => x.nif === '500051070').count, 4)
  const examples = [
    ['supplier', 'all', 5, 410],
    ['supplier', 'shared', 2, 100],
    ['supplier', 'internal', 3, 200],
    ['buyer', 'all', 4, 400],
    ['buyer', 'shared', 0, null],
    ['buyer', 'internal', 3, 200],
  ]
  for (const [side, scope, n, value] of examples) {
    const group = { ...book, side, scope }
    const result = summary(group)
    assert.equal(result.totals.count, n)
    assert.equal(result.totals.value, value)
    const items = list(group)
    assert.equal(items.length, n)
    assert.equal(new Set(items.map((x) => x.id)).size, n)
    for (const [rows, opposite] of [
      [result.members, false],
      [result.others, true],
    ]) {
      for (const row of rows) {
        const seed = contractSeed(group, row.nif, opposite)
        const target = contractOrigin(seed)
        assert.deepEqual(target.book, group)
        const details = list(group, target)
        assert.equal(details.length, row.count)
        assert.equal(details.filter((c) => c.price != null).length, row.priced)
        assert.equal(
          details.reduce((s, c) => s + (c.price || 0), 0),
          row.value ?? 0,
        )
      }
    }
  }
  assert.equal(list({ scope: 'shared' }, { cpv: '22', supplier: '500000000' }).length, 1)
  assert.equal(list({ scope: 'shared' }, { mode: 'ending' }).length, 1)
  assert.deepEqual(
    list({ scope: 'internal' }, { from: '2026-03-01' }).map((x) => x.id),
    ['104'],
  )
  const filter = { ...base, book: { ...book, scope: 'shared' } }
  const totals = procurement(file, { filter, members, totals: true })
  assert.equal(
    totals.reduce((n, x) => n + x.count, 0),
    2,
  )
  const output = file + '.csv'
  const exported = await atomicExport(output, async (fd) =>
    procurement(file, { filter, members, output: fd.fd }),
  )
  assert.equal(exported, 2)
  assert.equal(readFileSync(output, 'utf8').trim().split(/\r?\n/).length, 3)
  assert.throws(() => procurement(file, { filter }), /inválido/)
  assert.throws(() => list({ scope: 'constructor' }), /inválido/)
  assert.throws(() => list({ side: 'toString' }), /inválido/)
  assert.throws(() => list({}, { mode: 'notices' }), /anúncios/)
  assert.throws(() => procurement(file, { filter, members: ['215123140'] }), /inválido/)
  assert.throws(
    () => procurement(file, { filter, members: members.concat(Array(500).fill('500051070')) }),
    /inválido/,
  )
})

test('Anúncios com e sem data de publicação, vários atos e datas por confirmar', async (t) => {
  const file = fixture(t)
  const base = { mode: 'notices', from: '', to: '', cpv: '', text: '' }
  assert.equal(lookup(file, { ...base, due: 'review' })[0].notice.published, null)
  assert.throws(() => lookup(file, { ...base, act: 'change' }), /tipo de ato/)
  const db = new DatabaseSync(file)
  try {
    db.exec(`ALTER TABLE base_anuncios ADD COLUMN tipo_ato TEXT;
    ALTER TABLE base_anuncios ADD COLUMN data_publicacao TEXT;
    UPDATE base_anuncios SET tipo_ato='Anúncio de procedimento',data_publicacao='2026-03-01';
    INSERT INTO base_anuncios VALUES
    ('33335','120/2026','Mudança','22','2026-03-24',NULL,'Concurso','500051070','Comprador','Anúncio de Alteração','2026-03-25'),
    ('33336','120/2026','Prazo','22','2026-03-25',0,'Concurso','500051070','Comprador','Aviso de prorrogação de prazo','2026-03-25'),
    ('33337','123/2026','Outra','22','2026-02-30',1,'Concurso','508085888','Outro','Declaração de retificação de anúncio','2026-02-01'),
    ('33338','124/2026','Outro','22','2027-01-30',200,'Concurso','508085888','Outro','Anúncio de concurso urgente','2026-04-04')`)
  } finally {
    db.close()
  }
  const list = (q) => lookup(file, { ...base, ...q }).map((x) => x.id)
  assert.deepEqual(list({ due: 'review' }), ['33337', '33335'])
  assert.deepEqual(list({ act: 'change' }), ['33335'])
  assert.deepEqual(list({ act: 'urgent' }), ['33338'])
  assert.deepEqual(list({ act: 'extension', due: 'dated' }), ['33336'])
  assert.deepEqual(list({ act: 'correction', due: 'dated' }), [])
  assert.deepEqual(list({ due: 'missing' }), ['33334'])
  assert.throws(() => list({ act: 'toString' }), /inválido/)
  assert.throws(() => list({ due: 'constructor' }), /inválido/)
  const members = ['500051070']
  const filter = { ...base, book: { side: 'buyer', scope: 'all' } }
  const rows = procurement(file, { filter, members, totals: true })
  const sum = (k) => rows.reduce((n, r) => n + r[k], 0)
  assert.deepEqual(['count', 'priced', 'dated', 'review'].map(sum), [4, 3, 2, 1])
  assert.equal(
    procurement(file, { filter: { ...filter, cpv: '22', act: 'change' }, members })[0].price,
    null,
  )
  assert.equal(procurement(file, { filter: { ...filter, act: 'urgent' }, members }).length, 0)
  assert.throws(
    () =>
      procurement(file, {
        filter: { ...filter, book: { side: 'buyer', scope: 'shared' } },
        members,
      }),
    /anúncios/,
  )
  const csv = file + '.csv'
  const out = file + '.ics'
  const write = (filter, calendar = true) =>
    atomicExport(calendar ? out : csv, async (fd) =>
      procurement(file, { filter, members, output: fd.fd, calendar }),
    )
  assert.equal(await write(filter, false), 4)
  assert.match(readFileSync(csv, 'utf8'), /Anúncio de Alteração";"2026-03-25";"Data a confirmar"/)
  assert.equal(await write(filter), 2)
  const calendar = readFileSync(out, 'utf8')
  assert.match(calendar, /BASE #33333/)
  assert.match(calendar, /DTSTART;VALUE=DATE:20260325\r\nDTEND;VALUE=DATE:20260326/)
  assert.doesNotMatch(calendar, /3333[4578]\b|500051070|Comprador|VALARM|Aquisição/)
  assert.ok(calendar.split('\r\n').every((l) => Buffer.byteLength(l) <= 75))
  assert.equal(await write({ ...base, mode: 'ending' }), 1)
  const end = readFileSync(out, 'utf8')
  assert.match(end, /BASE #100/)
  assert.match(end, /DTSTART;VALUE=DATE:20270101/)
  assert.doesNotMatch(end, /SINALIZAÇÃO|500051070|Comprador|VALARM/)
  await assert.rejects(write({ ...base, mode: 'published' }), /calendário/)
  assert.equal(readFileSync(out, 'utf8'), end)
})

test('A agenda usa as ligações da edição inteira, mesmo com o sucessor fora da pesquisa', async (t) => {
  const file = fixture(t)
  const filter = { mode: 'notices', text: '', from: '', to: '', cpv: '' }
  const record = (id) => procurement(file, { record: { id, kind: 'notice' } })
  const list = (extra) => procurement(file, { filter: { ...filter, ...extra } })
  const out = file + '.ics'
  const save = (extra = {}, calendar = true) =>
    atomicExport(out, (fd) =>
      procurement(file, { filter: { ...filter, ...extra }, output: fd.fd, calendar }),
    )
  assert.equal(record('33333').series, null)
  assert.equal(list({ trail: 'current' }).length, list({}).length)
  assert.throws(() => list({ trail: 'earlier' }), /ligações/)
  assert.throws(() => list({ trail: 'constructor' }), /inválido/)
  const db = new DatabaseSync(file)
  try {
    db.exec(`
      DELETE FROM base_anuncios;
      ALTER TABLE base_anuncios ADD COLUMN data_publicacao TEXT;
      CREATE TABLE base_anuncios_anteriores(id_anuncio TEXT PRIMARY KEY,anterior_id TEXT,anterior_numero TEXT);
      CREATE VIEW base_anuncios_relacoes AS SELECT id_anuncio,anterior_id FROM base_anuncios_anteriores WHERE id_anuncio IN ('502','503');
      INSERT INTO base_anuncios_anteriores VALUES
        ('502','501','11/2026'),('503','502','12/2026'),('505','504','11/2026'),('506','999','9/2026');
      INSERT INTO base_anuncios(id_anuncio,n_anuncio,nif_entidade,data_publicacao,data_limite_propostas,preco_base) VALUES
        ('501','11/2026','500051070','2026-03-01','2026-07-01',100),
        ('502','12/2026','500051070','2026-03-02','2026-08-01',100),
        ('503','13/2026','500051070','2026-03-03','2026-06-01',0),
        ('504','11/2026','500051070','2026-04-04','2026-06-02',NULL),
        ('505','15/2026','500051070','2026-04-04','2026-06-03',NULL),
        ('506','16/2026','500051070','2026-04-04','2026-06-04',NULL),
        ('507','11/2026','500051070','2026-05-01',NULL,0);
    `)
  } finally {
    db.close()
  }
  assert.deepEqual(
    list({ trail: 'current' }).map((x) => x.id),
    ['507', '503'],
  )
  assert.deepEqual(
    list({ trail: 'uncertain' }).map((x) => x.id),
    ['504', '505', '506'],
  )
  assert.deepEqual(
    list({ trail: 'earlier' }).map((x) => x.id),
    ['501', '502'],
  )
  assert.deepEqual(
    list({ trail: 'last' }).map((x) => x.id),
    ['503'],
  )
  assert.equal(list({ text: '#507' })[0].notice.trail, 'alone')
  assert.equal(list({ text: '#501' })[0].notice.trail, 'earlier')
  for (const id of ['501', '502', '503']) {
    const series = record(id).series
    assert.deepEqual(
      series.entries.map((r) => [r.id, r.previous]),
      [
        ['501', null],
        ['502', '501'],
        ['503', '502'],
      ],
    )
    assert.equal(series.more, false)
    assert.equal(series.entries[2].initial, 0)
  }
  assert.equal(record('505').series.entries[0].unresolved, true)
  const totals = procurement(file, { filter, totals: true })
  const sum = (k) => totals.reduce((n, r) => n + (r[k] ?? 0), 0)
  assert.deepEqual(['count', 'dated', 'excluded', 'review'].map(sum), [7, 6, 5, 0])
  assert.equal(await save({ from: '2026-07-01' }), 0)
  assert.equal(await save(), 1)
  assert.match(readFileSync(out, 'utf8'), /BASE #503/)
  assert.doesNotMatch(readFileSync(out, 'utf8'), /BASE #50[124567]/)
  assert.equal(await save({}, false), 7)
  const csv = readFileSync(out, 'utf8')
  assert.match(csv, /Ligação entre atos/)
  assert.match(csv, /Há um ato posterior/)
  assert.match(csv, /Ligação a confirmar/)
  // Dois atos podem referir o mesmo anterior. No mesmo dia, nenhum fecha a série.
  const edit = (sql) => {
    const db = new DatabaseSync(file)
    try {
      db.exec(sql)
    } finally {
      db.close()
    }
  }
  const trails = () => ['503', '508'].map((id) => list({ text: '#' + id })[0].notice.trail)
  edit(`
    DROP VIEW base_anuncios_relacoes;
    CREATE VIEW base_anuncios_relacoes AS SELECT id_anuncio,anterior_id FROM base_anuncios_anteriores
      WHERE id_anuncio NOT IN ('505','506');
    INSERT INTO base_anuncios_anteriores VALUES ('508','502','12/2026');
    INSERT INTO base_anuncios(id_anuncio,n_anuncio,nif_entidade,data_publicacao,data_limite_propostas)
      VALUES ('508','17/2026','500051070','2026-03-03','2026-06-20');`)
  assert.deepEqual(trails(), ['uncertain', 'uncertain'])
  assert.equal(await save(), 0)
  edit("UPDATE base_anuncios SET data_publicacao='2026-03-04' WHERE id_anuncio='508'")
  assert.deepEqual(trails(), ['uncertain', 'last'])
  assert.equal(await save(), 1)
  assert.match(readFileSync(out, 'utf8'), /BASE #508/)
  // Uma série longa conserva o ato aberto e o anterior direto, por ordem.
  edit(`WITH RECURSIVE n(i) AS (SELECT 1000 UNION ALL SELECT i+1 FROM n WHERE i<1119)
    INSERT INTO base_anuncios(id_anuncio,n_anuncio,nif_entidade,data_publicacao)
      SELECT i,i||'/2025','500051070',date('2025-01-01','+'||(i-1000)||' days') FROM n;
    INSERT INTO base_anuncios_anteriores
      SELECT id_anuncio,id_anuncio-1,(id_anuncio-1)||'/2025' FROM base_anuncios
      WHERE length(id_anuncio)=4 AND id_anuncio<>'1000';`)
  for (const [id, first] of [
    ['1119', '1020'],
    ['1000', '1000'],
  ]) {
    const { entries, more } = record(id).series
    assert.equal(more, true)
    assert.equal(entries.length, 100)
    assert.equal(entries[0].id, first)
    assert.ok(entries.some((row) => row.id === id))
    assert.ok(entries.slice(1).every((row) => Number(row.id) > 1000 && row.previous))
  }
})

test('A diferença entre prazos usa dias civis e não atribui uma variação a datas incoerentes', () => {
  const date = (due) => ({ due, published: '2024-01-01' })
  assert.equal(noticeShift(date('2024-02-28'), date('2024-03-01')), 2)
  assert.equal(noticeShift(date('2024-03-31'), date('2024-04-01')), 1)
  assert.equal(noticeShift(date('2024-04-01'), date('2024-03-31')), -1)
  assert.equal(noticeShift(date('2024-03-31'), date('2024-03-31')), 0)
  for (const before of [undefined, date(null), date('2024-02-30'), date('2023-12-31')]) {
    assert.equal(noticeShift(before, date('2024-03-30')), null)
  }
})
