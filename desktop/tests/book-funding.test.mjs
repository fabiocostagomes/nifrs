import test from 'node:test'
import assert from 'node:assert/strict'
import { DatabaseSync } from 'node:sqlite'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fundingReport } from '../src/book-funding.ts'
import { readFunding } from '../src/book-reader.ts'
import { atomicExport } from '../src/export-file.ts'

const people = [
  { nif: '500100144', name: 'Açores' },
  { nif: '500391670', name: '=Teste' },
  { nif: '504615947', name: 'Entidade sem projetos' },
]
const all = { text: '', shared: false }
function database(t, sql) {
  const dir = mkdtempSync(join(tmpdir(), 'nifrs-financiamento-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const file = join(dir, 'fonte.sqlite')
  const db = new DatabaseSync(file)
  try {
    db.exec(sql)
  } finally {
    db.close()
  }
  const read = (fund, options = {}) =>
    readFunding(file, { funding: { parties: people, fund }, ...options })
  const report = (fund, filter = all) => fundingReport(people, read(fund).lines, filter)
  const csv = async (fund, filter, view) => {
    const dest = join(dir, 'analise.csv')
    const n = await atomicExport(dest, async (fd) =>
      read(fund, { export: { filter, view }, output: fd.fd }),
    )
    const text = readFileSync(dest, 'utf8')
    assert.equal(text.trimEnd().split('\r\n').length, n + 1)
    return text
  }
  return { read, report, csv }
}

const setup = `
CREATE TABLE fontes_sync(fonte TEXT PRIMARY KEY, last_modified TEXT,rows_kept INTEGER);
INSERT INTO fontes_sync VALUES ('pt2030_operacoes','2026-10-11T00:00:00Z',2),('pt2030_entidades','2026-10-04',3);
CREATE TABLE pt2030_operacoes(codigo_operacao TEXT PRIMARY KEY,fundo_aprovado REAL);
CREATE TABLE pt2030_entidades(codigo_operacao TEXT,nif TEXT,fundo_aprovado REAL,fundo_pago REAL);
INSERT INTO pt2030_operacoes VALUES ('CONJUNTA',1000),('ISOLADA',250),('SEM-VALOR',200);
INSERT INTO pt2030_entidades VALUES ('CONJUNTA','500100144',0,0),('CONJUNTA','500391670',500.12345,100),
('CONJUNTA','502286296',399.87655,200),('ISOLADA','500100144',150,25),('SEM-VALOR','500100144',NULL,NULL),
('AUSENTE','500391670',9999,500);
`

test('Projetos distintos e participações com montantes conhecidos respeitam a seleção', async (t) => {
  const { read, report, csv } = database(t, setup)
  const result = report('pt2030')
  assert.equal(result.participating, 2)
  assert.equal(result.projects.length, 3)
  assert.equal(result.common, 1)
  assert.deepEqual(result.totals, {
    value: 650.12345,
    progress: 125,
    entries: 4,
    known: 3,
    reported: 3,
  })
  assert.deepEqual(
    result.members.map((m) => [m.entries, m.shared, m.value]),
    [
      [1, 1, 500.12345],
      [3, 1, 150],
      [0, 0, null],
    ],
  )
  assert.equal(result.projects[2].value, null)
  const only = report('pt2030', { text: 'Acores', shared: false })
  assert.deepEqual([only.common, only.totals.value, only.visible], [0, 150, 1])
  assert.equal(report('pt2030', { text: 'PT 500.100.144', shared: true }).projects.length, 0)
  assert.deepEqual(read('pt2030').edition, { operations: '2026-10-11', participants: '2026-10-04' })
  const selected = { ...all, shared: true }
  assert.equal(report('pt2030', selected).members.length, 2)
  const projects = await csv('pt2030', selected, 'projects')
  assert.match(projects, /"'\=Teste"/)
  assert.match(projects, /"CONJUNTA";2;500,12345;100;"2026-10-11";"2026-10-04"/)
  assert.match(projects, /"CONJUNTA";2;0;0;/)
  assert.doesNotMatch(projects, /ISOLADA|502286296|504615947|AUSENTE/)
  const members = await csv('pt2030', all, 'members')
  assert.match(members, /"Açores";3;1;2;2;150;25;/)
  assert.match(members, /"Entidade sem projetos";0;0;0;0;;;/)
})

test('Um projeto do PRR agrupa parcelas e mantém o beneficiário direto separado do final', (t) => {
  const { report } = database(
    t,
    `
 CREATE TABLE prr_projetos(cd_projeto TEXT PRIMARY KEY);
 CREATE TABLE prr_entidades(cd_projeto TEXT,nif TEXT,papel_entidade TEXT,valor_contratado REAL,valor_pago REAL);
 INSERT INTO prr_projetos VALUES ('P1'),('P2');
 INSERT INTO prr_entidades VALUES ('P1','500100144','Beneficiário Final',50,10),('P1','500100144','Beneficiário Final',50,10),
 ('P1','500100144','Beneficiário Intermediário',1000,100),('P1','500391670','Beneficiário Final',100,80),
 ('P2','500100144','Beneficiário Direto',100,75),('P2','500391670','Fornecedor',90,75);`,
  )
  const final = report('final')
  assert.deepEqual(
    [
      final.projects.length,
      final.common,
      final.totals.value,
      final.totals.progress,
      final.totals.entries,
    ],
    [1, 1, 200, 100, 2],
  )
  assert.deepEqual(
    final.members.map((m) => m.entries),
    [1, 1, 0],
  )
  const direct = report('direct')
  assert.deepEqual(
    [direct.projects[0].code, direct.common, direct.totals.value, direct.totals.entries],
    ['P2', 0, 100, 1],
  )
})

test('A quota desconhecida não recebe a verba do consórcio e o MAR usa as datas das suas operações', (t) => {
  const { read, report } = database(
    t,
    `
 CREATE TABLE fontes_sync(fonte TEXT PRIMARY KEY,last_modified TEXT,rows_kept INTEGER);
 INSERT INTO fontes_sync VALUES ('pt2020_operacoes','2026-02-01',1),('pt2020_beneficiarios','2026-02-05',2),('mar2020_operacoes','2025-11-25',1);
 CREATE TABLE pt2020_operacoes(codigo_operacao TEXT PRIMARY KEY,programa_fonte TEXT,apoio_aprovado REAL,apoio_executado REAL);
 INSERT INTO pt2020_operacoes VALUES ('P20','PT2020',200,100),('MAR','MAR2020',500,500);
 CREATE TABLE pt2020_beneficiarios(codigo_operacao TEXT,nif TEXT,percentagem REAL);
 INSERT INTO pt2020_beneficiarios VALUES('P20','500100144',30),('P20','500391670',NULL),('MAR','500100144',100);`,
  )
  const r = report('pt2020')
  assert.deepEqual([r.totals.value, r.totals.progress, r.totals.known, r.common], [60, 30, 1, 1])
  assert.equal(read('pt2020').edition.participants, '2026-02-05')
  assert.equal(read('mar2020').edition.participants, '2025-11-25')
  assert.equal(report('mar2020').totals.value, 500)
})
test('Fontes incompletas e argumentos inválidos são distintos de uma pesquisa sem resultados', (t) => {
  const { read, report } = database(t, setup)
  assert.throws(() => read('direct'), /Faltam dados da fonte/)
  assert.throws(() => read('constructor'), /inválida/)
  assert.throws(() => report('pt2030', { text: '', shared: 0 }), /inválido/)
  assert.equal(report('pt2030', { text: 'Entidade sem projetos', shared: false }).participating, 0)
})

test('A agenda da carteira usa a data da operação uma vez e guarda o critério e as participações no CSV', async (t) => {
  const { report, csv } = database(
    t,
    setup +
      `
    ALTER TABLE pt2030_operacoes ADD COLUMN data_inicio TEXT;
    ALTER TABLE pt2030_operacoes ADD COLUMN data_conclusao_prevista TEXT;
    ALTER TABLE pt2030_operacoes ADD COLUMN data_conclusao_efetiva TEXT;
    UPDATE pt2030_operacoes SET data_inicio='2025-01-01',data_conclusao_prevista='2026-12-31';
    UPDATE pt2030_operacoes SET data_conclusao_efetiva='2026-10-12' WHERE codigo_operacao='SEM-VALOR';
    UPDATE pt2030_operacoes SET data_conclusao_prevista='2026-09-01' WHERE codigo_operacao='ISOLADA';`,
  )
  const since = { ...all, completion: { state: 'forecast', from: '2026-12-31', to: '2026-12-31' } }
  const result = report('pt2030', since)
  assert.deepEqual(
    result.projects.map((r) => r.code),
    ['CONJUNTA'],
  )
  assert.deepEqual(
    [result.members.length, result.common, result.totals.value, result.totals.entries],
    [2, 1, 500.12345, 2],
  )
  assert.deepEqual(
    report('pt2030', { ...all, completion: { state: 'forecast', from: '', to: '' } }).projects.map(
      (r) => r.code,
    ),
    ['ISOLADA', 'CONJUNTA'],
  )
  const projects = await csv('pt2030', since, 'projects')
  assert.ok(projects.includes('Referência no calendário'))
  assert.equal(projects.match(/CONJUNTA/g).length, 4)
  assert.equal(projects.match(/2026-12-31/g).length, 6)
  assert.ok(!projects.includes('ISOLADA'))
  assert.match(await csv('pt2030', since, 'members'), /Só data prevista/)
  const check = { ...all, completion: { state: 'review', from: '', to: '' } }
  assert.deepEqual(
    report('pt2030', check).projects.map((r) => r.code),
    ['SEM-VALOR'],
  )
  assert.ok((await csv('pt2030', check, 'projects')).includes('posterior à edição'))
  assert.throws(
    () =>
      report('pt2030', { ...all, completion: { state: 'registered', from: '2025-02-29', to: '' } }),
    /Data inválida/,
  )
})
