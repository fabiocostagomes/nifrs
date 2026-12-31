import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdir, mkdtemp, readFile, readdir, rm, stat, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { atomicExport, writeExport } from '../src/export-file.ts'
import {
  planCalendar,
  reminderCalendar,
  projectCalendar,
  calendarReference,
} from '../src/calendar.ts'
import { noticeKey } from '../src/saved.ts'
import { briefSelection, printBrief } from '../src/brief.ts'

const clock = Date.parse('2026-12-30T21:59:35.000Z')
const ref = {
  kind: 'plan',
  edition: '2026-09-14',
  id: '8614',
  title: 'Inovação, gestão; I&D\\Equipa\r\nBEGIN:VEVENT' + ' €/ação'.repeat(16),
  program: 'COMPETE2030',
  start: '2028-02-29',
  end: '2028-12-31',
}
const unfolded = (text) => text.replaceAll('\r\n ', '')
const uids = (text) =>
  unfolded(text)
    .split('\r\n')
    .filter((line) => line.startsWith('UID:'))

test('Calendário do plano usa marcos civis, datas exclusivas, referências estáveis e texto seguro', () => {
  const { text, count, missing } = planCalendar(
    [ref, ref, { ...ref, id: '2', start: null, end: null }],
    clock,
  )
  assert.equal(count, 2)
  assert.equal(missing, 1)
  assert.equal(text.match(/^BEGIN:VEVENT\r$/gm)?.length, 2)
  assert.ok(text.endsWith('END:VCALENDAR\r\n'))
  assert.ok(!text.replaceAll('\r\n', '').includes('\n'))
  for (const line of text.split('\r\n')) {
    assert.ok(Buffer.byteLength(line, 'utf8') <= 75, line)
    assert.ok(!line.includes('�'))
  }
  const lines = unfolded(text)
  assert.ok(
    lines.includes('Inovação\\, gestão\\; I&D\\\\Equipa\\nBEGIN:VEVENT' + ' €/ação'.repeat(16)),
  )
  for (const s of [
    'DTSTAMP:20261230T215935Z',
    'DTSTART;VALUE=DATE:20280229',
    'DTEND;VALUE=DATE:20280301',
    'DTSTART;VALUE=DATE:20281231',
    'DTEND;VALUE=DATE:20290101',
    'STATUS:TENTATIVE',
    'TRANSP:TRANSPARENT',
  ])
    assert.ok(lines.includes(s), s)
  assert.equal(uids(text).length, 2)
  assert.notEqual(uids(text)[0], uids(text)[1])
  assert.deepEqual(uids(text), uids(planCalendar([ref], clock + 5000).text))
  assert.notDeepEqual(
    uids(text),
    uids(planCalendar([{ ...ref, edition: '2027-01-03' }], clock).text),
  )
  assert.equal(planCalendar([{ ...ref, end: ref.start }]).count, 1)
  assert.equal(planCalendar([{ ...ref, start: null }]).count, 1)
  assert.throws(() => planCalendar([{ ...ref, start: '2027-02-29' }]), /inválida/)
  assert.throws(() => planCalendar([{ ...ref, end: '2028-01-02' }]), /anterior/)
  assert.throws(() => planCalendar([{ ...ref, start: null, end: null }]), /datas/)
})

test('Só exporta os lembretes futuros visíveis e recusa revisões desatualizadas', () => {
  const item = {
    ref,
    revision: 'r1',
    reminders: [clock - 5000, clock, Date.parse('2027-03-28T08:00:00Z')],
    note: 'Reservado',
  }
  const outside = { ...item, ref: { kind: 'prr', id: 'outra', title: 'Oculto' } }
  const key = noticeKey(ref)
  const chosen = { key, revision: 'r1' }
  const { count, text } = reminderCalendar([chosen, chosen], [item, outside], clock)
  assert.equal(count, 1)
  assert.ok(text.includes('DTSTART:20270328T080000Z'))
  for (const s of ['Oculto', 'Reservado', 'VALARM', 'ATTENDEE', 'mailto:', 'r1"'])
    assert.ok(!text.includes(s))
  assert.throws(() => reminderCalendar([chosen], [{ ...item, revision: 'r2' }], clock), /alterados/)
  assert.throws(() => reminderCalendar([chosen], [item], Date.parse('2028-01-01')), /futuros/)
})

test('O relatório distingue dados gerais e individuais e nunca inclui outras entidades, notas ou sugestões', () => {
  const summary = {
    codigo: 'MPr-2024-5',
    fonte: 'pt2030',
    total_operacoes: 21,
    fundo_aprovado: 32088229.71,
    fundo_mediano: null,
  }
  const edition = {
    aviso: summary,
    correspondencia: 'mesma_designacao',
    entidades: [{ nif: '500330212', nome: 'Oculto' }],
  }
  const forecast = {
    id: '8614',
    designacao: '<script>abriu()</script> & "texto"',
    programa: 'A2030',
    inicio_previsto: '2027-01-04',
    fim_previsto: null,
    dotacao_fundo: 0,
    fundo: 'FEDER',
    regioes: null,
    tipo_beneficiario: 'Privada',
    modalidade: null,
    note: 'Nunca guardar',
    historico: [
      edition,
      { ...edition, correspondencia: 'sugestao', aviso: { ...summary, codigo: 'SUG' } },
    ],
  }
  const plan = {
    edicao: '2026-09-14',
    edicao_operacoes: '2026-12-15',
    avisos: [forecast],
    total: 1,
  }
  const party = {
    nif: '502286296',
    name: 'A & B',
    note: 'Detalhes privados',
    editions: [{ code: 'MPr-2024-5', operations: 1 }],
  }
  const result = briefSelection(plan, [{ forecast, parties: [party] }])
  const html = printBrief(result, '2026-12-30')
  for (const banned of [
    'SUG',
    '500330212',
    'Oculto',
    'Nunca guardar',
    'Detalhes privados',
    '<script>',
    '<img',
    '<iframe',
  ]) {
    assert.ok(!html.includes(banned), banned)
    if (!banned.startsWith('<')) assert.ok(!JSON.stringify(result).includes(banned))
  }
  for (const expected of [
    '&lt;script&gt;',
    '&amp; &quot;texto&quot;',
    'A &amp; B',
    '502286296',
    'MPr-2024-5',
    '>21<',
    'Mediana',
    '—',
    '@media print',
    "default-src 'none'",
  ])
    assert.ok(html.includes(expected), expected)
  assert.throws(
    () => briefSelection(plan, [{ forecast: { ...forecast, historico: [] }, parties: [party] }]),
    /histórico/,
  )
  assert.throws(() => printBrief({ ...result, forecasts: [] }), /Seleção/)
  result.forecasts[0].parties[0].nif = '<iframe>'
  assert.throws(() => printBrief(result), /Participação/)
})

test('Uma substituição guarda um ficheiro privado completo e limpa o temporário em caso de falha', async (t) => {
  const dir = await mkdtemp(join(tmpdir(), 'nifrs-export-'))
  t.after(() => rm(dir, { recursive: true, force: true }))
  const file = join(dir, 'teste.html')
  await writeFile(file, 'anterior', { mode: 0o644 })
  await assert.rejects(writeExport(file, null))
  assert.equal(await readFile(file, 'utf8'), 'anterior')
  await writeExport(file, 'atual')
  assert.equal(await readFile(file, 'utf8'), 'atual')
  if (process.platform !== 'win32') assert.equal((await stat(file)).mode & 0o777, 0o600)
  const folder = join(dir, 'pasta')
  await mkdir(folder)
  await assert.rejects(writeExport(folder, 'não escrever'))
  assert.deepEqual((await readdir(dir)).sort(), ['pasta', 'teste.html'])
})

test('Conclusões são dias livres, privados e provisórios, com identidade independente da revisão da data', async (t) => {
  const dir = await mkdtemp(join(tmpdir(), 'nifrs-conclusoes-'))
  t.after(() => rm(dir, { recursive: true, force: true }))
  const path = join(dir, 'projetos.ics')
  const base = {
    source: 'prr',
    code: '01/C05-i01/2025.P1',
    edition: '2026-03-31',
    planned: '2028-02-29',
    closed: null,
    origin: '2025-01-01',
    nif: '502286296',
    name: 'Reservado',
  }
  const save = (rows) =>
    atomicExport(path, async (file) => projectCalendar(file.fd, rows, undefined, clock))
  assert.equal(await save([base]), 1)
  const original = await readFile(path, 'utf8')
  assert.ok(original.endsWith('END:VCALENDAR\r\n'))
  assert.match(original, /DTSTART;VALUE=DATE:20280229/)
  assert.match(original, /DTEND;VALUE=DATE:20280301/)
  assert.match(original, /STATUS:TENTATIVE/)
  assert.match(original, /TRANSP:TRANSPARENT/)
  assert.doesNotMatch(original, /502286296|Reservado|VALARM/)
  for (const line of original.split('\r\n')) assert.ok(Buffer.byteLength(line) <= 75)
  const revised = { ...base, planned: '2028-03-01' }
  await save([revised])
  assert.deepEqual(uids(await readFile(path, 'utf8')), uids(original))
  const other = { ...base, code: '01/C05-i01/2025.P215123140' }
  await save([other])
  const text = unfolded(await readFile(path, 'utf8'))
  assert.match(text, /Ref\. [a-f0-9]{4}·[a-f0-9]{4}·[a-f0-9]{4}/)
  assert.ok(!text.includes('215123140'))
  assert.ok(text.includes(calendarReference(other)))
  for (const patch of [
    { closed: '2026-03-16' },
    { planned: '2020-01-01' },
    { planned: '2027-02-29' },
    { planned: '9999-12-31' },
  ]) {
    await assert.rejects(save([base, { ...base, ...patch }]), /sem previsão válida/)
    assert.equal(unfolded(await readFile(path, 'utf8')), text)
  }
})
