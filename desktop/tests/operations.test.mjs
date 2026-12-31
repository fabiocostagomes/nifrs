import test from 'node:test'
import assert from 'node:assert/strict'
import { DatabaseSync } from 'node:sqlite'
import { mkdtempSync, rmSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { operationSearch } from '../src/operation-search.ts'
import { atomicExport } from '../src/export-file.ts'

const a = '500100144',
  b = '500391670'
function setup(t, sql) {
  const dir = mkdtempSync(join(tmpdir(), 'nifrs-ops-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  const file = join(dir, 'base.sqlite')
  const db = new DatabaseSync(file)
  try {
    db.exec(sql)
  } finally {
    db.close()
  }
  function query(f = {}, fd, progress) {
    const settings = {
      source: 'pt2030',
      text: '',
      program: '',
      nif: '',
      status: '',
      calls: [],
      role: '',
      page: 0,
      ...f,
    }
    return operationSearch(file, settings, fd, progress)
  }
  return { query, output: join(dir, 'selecao.csv') }
}

const pt2030 = `
CREATE TABLE pt2030_operacoes(codigo_operacao TEXT PRIMARY KEY,nome TEXT,programa TEXT,estado TEXT,aviso_codigo TEXT,fundo_aprovado REAL,fundo_executado REAL,fundo_pago REAL);
CREATE TABLE pt2030_entidades(codigo_operacao TEXT,nif TEXT,fundo_aprovado REAL,fundo_executado REAL,fundo_pago REAL);
INSERT INTO pt2030_operacoes VALUES
('OP-1','Equipamento 215123140','Centro','Concluída','ACORES2030-2023-5',500,420,150),
('OP-2','Comércio','Centro','Aceite','PACS-2025-04',100,55,0),
('OP-3','Projeto reservado','Norte','Aceite','PACS-2025-4',250,50,5),
('OP-4','=Fórmula','Norte','Aceite','PACS-2025-4',NULL,0,0);
INSERT INTO pt2030_entidades VALUES
('OP-1','500100144',100,50,10),('OP-1','500391670',400,370,140),
('OP-2','500100144',0,0,0),('OP-4','500100144',NULL,NULL,0);`

test('Totais globais incluem operações sem beneficiário e nunca somam várias vezes o mesmo projeto', (t) => {
  const { query } = setup(t, pt2030)
  const all = query()
  assert.deepEqual([all.count, all.covered, all.total], [4, 3, 850])
  assert.equal(all.rows.find((r) => r.code === 'OP-3').title, null)
  assert.equal(query({ text: 'reservado' }).count, 0)
  assert.equal(query({ text: '215123140' }).count, 0)
  assert.equal(query({ text: 'equipamento' }).rows[0].title, 'Equipamento [NIF-RGPD]')
  assert.equal(query({ text: 'ACORES2030-2023-5' }).count, 1)
  assert.equal(query({ text: 'Comercio' }).total, 100)
  assert.equal(query({ text: '#OP-1' }).count, 1)
  assert.equal(query({ text: '#OP' }).count, 0)
  const selected = query({ nif: 'PT 500 100 144' })
  assert.deepEqual([selected.count, selected.covered, selected.total], [3, 2, 100])
  assert.deepEqual(
    selected.rows.map((row) => row.value),
    [100, 0, null],
  )
  const calls = ['PACS-2025-04', 'PACS-2025-4']
  assert.equal(query({ calls }).total, 350)
  assert.equal(query({ calls, nif: a }).total, 0)
  assert.equal(query({ calls, nif: b }).count, 0)
  assert.equal(query({ calls, program: 'Centro', status: 'Aceite' }).count, 1)
  assert.throws(() => query({ nif: '215123140' }), /coletivos/)
  assert.throws(() => query({ source: 'constructor' }), /inválido/)
  assert.throws(() => query({ page: -1 }), /inválido/)
  assert.throws(() => query({ calls: ["' OR 1=1 --"] }), /inválido/)
  assert.equal(query({ program: "' OR 1=1 --" }).count, 0)
})

test('Um NIF e um papel do PRR por vez, parcelas agrupadas e prefixos do aviso exatos', (t) => {
  const { query } = setup(
    t,
    `
    CREATE TABLE prr_projetos(cd_projeto TEXT PRIMARY KEY,ds_projeto TEXT,valor_aprovado REAL,valor_pago REAL,cd_investimento TEXT);
    CREATE TABLE prr_entidades(cd_projeto TEXT,nif TEXT,papel_entidade TEXT,valor_contratado REAL,valor_pago REAL);
    INSERT INTO prr_projetos VALUES
      ('01/C05-i14.01/2025.P1','Plataforma',1000,250,'C05-i14.01'),
      ('1/c05-I14-01/2025.P2','Reservado',2000,150,'C05-i14.01'),
      ('01/C05-i14.01/2024.P1','Edição antiga',500,200,'C05-i14.01'),
      ('C05-i16','Direto',500,120,'C05-i16');
    INSERT INTO prr_entidades VALUES
      ('01/C05-i14.01/2025.P1','500100144','Beneficiário Final',150,10),
      ('01/C05-i14.01/2025.P1','500100144','Beneficiário Final',150,10),
      ('01/C05-i14.01/2025.P1','500100144','Fornecedor',90,0),
      ('1/c05-I14-01/2025.P2','500391670','Beneficiário Intermediário',2000,150),
      ('C05-i16','500391670','Beneficiário Direto',450,110);
  `,
  )
  const f = { source: 'prr', calls: ['01/C05-i14.01/2025', '1/c05-I14-01/2025'] }
  assert.equal(query(f).total, 3000)
  assert.equal(query({ ...f, text: 'reservado' }).count, 0)
  const result = query({ ...f, nif: a })
  assert.deepEqual(
    [result.count, result.role, result.total, result.rows[0].paid],
    [1, 'Beneficiário Final', 300, 20],
  )
  assert.equal(query({ ...f, nif: a, role: 'Fornecedor' }).total, 90)
  assert.equal(query({ ...f, nif: b, role: 'Beneficiário Final' }).count, 0)
  assert.equal(query({ ...f, nif: b }).count, 0)
  assert.equal(query({ ...f, nif: b, role: 'Beneficiário Intermediário' }).total, 2000)
  assert.equal(query({ source: 'prr', text: 'Direto' }).rows[0].call, null)
})

test('PT e MAR 2020 separam quotas estimadas de totais e conservam frações desconhecidas', (t) => {
  const { query } = setup(
    t,
    `
    CREATE TABLE pt2020_operacoes(codigo_operacao TEXT PRIMARY KEY,programa_fonte TEXT,designacao TEXT,apoio_aprovado REAL,apoio_executado REAL);
    CREATE TABLE pt2020_beneficiarios(codigo_operacao TEXT,nif TEXT,percentagem REAL);
    INSERT INTO pt2020_operacoes VALUES ('PT-1','PT2020','A',300,100),('MAR-1','MAR2020','B',900,10);
    INSERT INTO pt2020_beneficiarios VALUES('PT-1','500100144',25),('MAR-1','500100144',NULL);`,
  )
  assert.equal(query({ source: 'earlier' }).total, 1200)
  const x = query({ source: 'earlier', nif: a })
  assert.deepEqual([x.count, x.covered, x.total], [2, 1, 75])
  assert.deepEqual(
    x.rows.map((r) => [r.source, r.executed, r.paid]),
    [
      ['pt2020', 25, null],
      ['mar2020', null, null],
    ],
  )
  assert.throws(() => query({ source: 'earlier', calls: ['X'] }), /inválido/)
  assert.throws(() => query({ source: 'prr' }), /não contém/)
})

test('O CSV conserva as colunas individuais e percorre todas as páginas, com progresso', async (t) => {
  const { query, output } = setup(
    t,
    pt2030 +
      `
  WITH RECURSIVE n(i) AS (SELECT 10 UNION ALL SELECT i+1 FROM n WHERE i<1010)
  INSERT INTO pt2030_operacoes SELECT 'P-'||i,'Nova','Sul','Aceite','A',9500,0,0 FROM n;
  INSERT INTO pt2030_entidades SELECT codigo_operacao,'500100144',25.12345,0,0 FROM pt2030_operacoes WHERE programa='Sul';`,
  )
  const updates = []
  const actual = await atomicExport(output, async (file) =>
    query({ page: 1, nif: a }, file.fd, (n) => updates.push(n)),
  )
  assert.equal(actual, 1004)
  assert.equal(updates[0], 1000)
  const csv = readFileSync(output, 'utf8')
  assert.ok(csv.includes("'=Fórmula") && csv.includes('25,12345'))
  assert.ok(!csv.includes('9500') && !csv.includes('215123140') && !csv.includes('500391670'))
  assert.equal(csv.trimEnd().split('\r\n').length, 1005)
})

test('Bases parciais ocultam o título sem participantes e não permitem pesquisar NIFs num campo de aviso inválido', (t) => {
  const { query } = setup(
    t,
    `
    CREATE TABLE pt2030_operacoes (codigo_operacao TEXT PRIMARY KEY, nome TEXT, aviso_codigo TEXT, fundo_aprovado REAL);
    INSERT INTO pt2030_operacoes VALUES('A','Nome privado','215123140',25),('B','Outro','MPr–2026–2a',NULL);`,
  )
  assert.deepEqual(
    query().rows.map((r) => [r.title, r.call]),
    [
      [null, null],
      [null, 'MPr–2026–2a'],
    ],
  )
  assert.equal(query({ text: '215123140' }).count, 0)
  assert.equal(query({ text: 'Nome privado' }).count, 0)
  assert.equal(query({ text: '2026' }).count, 1)
  assert.throws(() => query({ nif: a }), /não identifica/)
})

test('O filtro por atividade usa o projeto, ignora intermediários e inclui cada operação uma única vez', (t) => {
  const { query } = setup(
    t,
    pt2030 +
      `
   ALTER TABLE pt2030_operacoes ADD COLUMN cae_codigo TEXT;
   UPDATE pt2030_operacoes SET cae_codigo='02500' WHERE codigo_operacao='OP-2';
   CREATE TABLE prr_projetos(cd_projeto TEXT PRIMARY KEY,ds_projeto TEXT,valor_aprovado REAL,cd_investimento TEXT);
   CREATE TABLE prr_entidades(cd_projeto TEXT,nif TEXT,papel_entidade TEXT,valor_contratado REAL,valor_pago REAL,cae TEXT);
   INSERT INTO prr_projetos VALUES ('01/C02-i05/2024.P1','A',300,'C02-i05'),
     ('01/C02-i05/2024.P2','B',900,'C02-i05'), ('01/C02-i05/2024.P3','C',1200,'C02-i05');
   INSERT INTO prr_entidades VALUES ('01/C02-i05/2024.P1','500100144','Beneficiário Final',20,5,'2100'),
     ('01/C02-i05/2024.P1','500100144','Beneficiário Final',25,5,'02500'),
     ('01/C02-i05/2024.P1','500391670','Beneficiário Final',50,5,'10110'),
     ('01/C02-i05/2024.P2','500100144','Beneficiário Final',300,50,'0'),
     ('01/C02-i05/2024.P3','500391670','Beneficiário Intermediário',1200,5,'02500');
  `,
  )
  const f = { calls: ['PACS-2025-04', 'PACS-2025-4'] }
  assert.equal(query({ ...f, activity: '02' }).total, 100)
  assert.equal(query({ ...f, activity: 'missing' }).count, 2)
  const g = { source: 'prr', calls: ['01/C02-i05/2024'] }
  assert.equal(query({ ...g, activity: '02' }).total, 300)
  assert.equal(query({ ...g, activity: '10', nif: a }).total, 45)
  assert.equal(query({ ...g, activity: 'missing' }).total, 2100)
  assert.equal(query({ ...g, activity: 'missing', nif: a }).total, 300)
  for (const activity of ['00', '2', '22.6', 'cae', true])
    assert.throws(() => query({ ...g, activity }), /inválido/)
  assert.throws(() => query({ activity: '01' }), /inválido/)
})

test('Conclusões distinguem a última data da fonte, a previsão, os dados em falta e as incoerências', async (t) => {
  const { query, output } = setup(
    t,
    pt2030 +
      `
   CREATE TABLE fontes_sync(fonte TEXT,last_modified TEXT);
   INSERT INTO fontes_sync VALUES ('pt2030_operacoes','2026-03-31T12:00:00Z');
   ALTER TABLE pt2030_operacoes ADD COLUMN data_inicio TEXT;
   ALTER TABLE pt2030_operacoes ADD COLUMN data_conclusao_prevista TEXT;
   ALTER TABLE pt2030_operacoes ADD COLUMN data_conclusao_efetiva TEXT;
   UPDATE pt2030_operacoes SET data_inicio='2024-01-01',data_conclusao_prevista='2026-12-31';
   UPDATE pt2030_operacoes SET data_conclusao_efetiva='2026-03-31' where codigo_operacao='OP-1';
   UPDATE pt2030_operacoes SET data_conclusao_prevista='2026-01-01' where codigo_operacao='OP-2';
   UPDATE pt2030_operacoes SET data_conclusao_efetiva='2026-04-01' where codigo_operacao='OP-4';
   INSERT INTO pt2030_operacoes(codigo_operacao,data_inicio,data_conclusao_prevista,data_conclusao_efetiva) VALUES
     ('OP-5',NULL,NULL,NULL),('OP-6','2025-03-01','2025-02-28',NULL),
     ('OP-7','2024-03-01','2025-01-02','2024-02-29'),('OP-8',NULL,'2026-02-29',NULL),
     ('OP-9',NULL,NULL,'2024-02-29'),('OP-10','2024-05-01',NULL,'2026-02-31'),
     ('OP-11','2024-05-01','9999-12-31',NULL);`,
  )
  const period = (state, from = '', to = '') => ({ completion: { state, from, to } })
  const ids = (f) => query(f).rows.map((r) => r.code)
  assert.deepEqual(ids(period('forecast')), ['OP-2', 'OP-3'])
  assert.deepEqual(ids({ ...period('forecast'), nif: a }), ['OP-2'])
  assert.deepEqual(ids(period('forecast', '2026-12-31', '2026-12-31')), ['OP-3'])
  assert.deepEqual(ids(period('registered')), ['OP-9', 'OP-1'])
  assert.deepEqual(ids(period('missing')), ['OP-5'])
  assert.deepEqual(ids(period('review')).sort(), ['OP-10', 'OP-11', 'OP-4', 'OP-6', 'OP-7', 'OP-8'])
  const visible = query({ ...period('registered'), nif: a })
  assert.equal(visible.total, 100)
  assert.equal(visible.rows[0].edition, '2026-03-31')
  assert.throws(() => query(period('bad')), /Critério de conclusão/)
  assert.throws(() => query(period('forecast', '2026-02-29')), /Data inválida/)
  assert.throws(() => query(period('missing', '2026-03-31')), /intervalo/)
  assert.throws(() => query(period('registered', '2026-12-31', '2026-01-01')), /anterior/)
  assert.equal(await atomicExport(output, async (fd) => query(period('review'), fd.fd)), 6)
  const csv = readFileSync(output, 'utf8')
  assert.ok(csv.includes('A conclusão efetiva é posterior à edição da fonte.'))
  assert.ok(csv.includes('A previsão de conclusão antecede o início registado.'))
  assert.ok(!csv.includes('Projeto reservado'))
})
test('Edições sem datas continuam pesquisáveis e têm cobertura explícita', (t) => {
  const { query } = setup(t, pt2030)
  assert.equal(query({ completion: { state: 'missing', from: '', to: '' } }).count, 4)
  assert.equal(query({ completion: { state: 'forecast', from: '', to: '' } }).count, 0)
})
