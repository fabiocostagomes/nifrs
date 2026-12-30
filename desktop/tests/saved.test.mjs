import test from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync, rmSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { NoticeStore } from '../src/notice-store.ts'
import {
  forecastRef,
  noticeKey,
  callRef,
  localMinute,
  reminderTime,
  morning,
} from '../src/saved.ts'

const item = {
  id: '8614',
  designacao: 'Internacionalização das PME',
  programa: 'COMPETE2030',
  inicio_previsto: '2027-01-04',
  fim_previsto: '2027-12-30',
}
const ref = forecastRef(item, '2026-09-14')
const favorite = { ref, favorite: true, revision: null, reminders: [] }
const now = Date.UTC(2026, 11, 30)
const first = now + 60000
const second = first + 60000
const secret = 'Confirmar com o cliente\nNotas do dossiê <i>à parte</i>'

function fixture(t) {
  const dir = mkdtempSync(join(tmpdir(), 'nifrs-privado-'))
  t.after(() => rmSync(dir, { recursive: true, force: true }))
  return dir
}

test('A lista omite as notas. Tirar a estrela mantém a nota e os lembretes, mesmo ao reabrir', (t) => {
  const dir = fixture(t)
  let store = new NoticeStore(dir)
  store.save({ ...favorite, note: secret, reminders: [second, first] }, now)
  const [saved] = store.list()
  assert.equal(saved.hasNote, true)
  assert.equal('note' in saved, false)
  assert.deepEqual(saved.reminders, [first, second])
  store.save({ ...saved, favorite: false }, now)
  store.close()
  if (process.platform !== 'win32') {
    assert.equal(statSync(join(dir, 'privado')).mode & 0o077, 0)
    assert.equal(statSync(join(dir, 'privado', 'avisos.sqlite')).mode & 0o077, 0)
  }
  store = new NoticeStore(dir)
  const [reopened] = store.list()
  assert.equal(reopened.favorite, false)
  assert.equal(store.note(ref, reopened.revision), secret)
  store.save({ ...reopened, note: '', reminders: [] }, now)
  assert.deepEqual(store.list(), [])
  assert.equal(store.next(), null)
  store.close()
})

test('Não associa notas a um ID reutilizado, a outro programa ou ao código histórico', (t) => {
  const store = new NoticeStore(fixture(t))
  const other = forecastRef(item, '2027-01-01')
  const changed = { ...ref, program: 'NORTE2030' }
  const code = callRef({ fonte: 'pt2030', codigo: 'MPr-2025-14', designacao: item.designacao })
  const refs = [ref, other, changed, code, { ...code, kind: 'prr' }]
  assert.equal(new Set(refs.map(noticeKey)).size, refs.length)
  store.save({ ...favorite, note: secret }, now)
  for (const other of refs.slice(1)) assert.equal(store.note(other, null), '')
  store.close()
})

test('Os lembretes vencidos são entregues uma vez e ficam por tratar até à conclusão', (t) => {
  const dir = fixture(t)
  const store = new NoticeStore(dir)
  const duplicate = new NoticeStore(dir)
  store.save({ ...favorite, reminders: [first, second] }, now)
  assert.equal(store.next(), first)
  assert.equal(store.takeDue(now), 0)
  assert.equal(store.takeDue(first), 1)
  assert.equal(duplicate.takeDue(first), 0)
  const [saved] = store.list()
  store.save({ ...saved, note: secret }, first)
  assert.equal(store.next(), second)
  assert.equal(store.takeDue(first), 0)
  assert.throws(() => duplicate.save({ ...saved, note: 'outro' }, first), /outra janela/)
  store.close()
  duplicate.close()
  const reopened = new NoticeStore(dir)
  assert.equal(reopened.takeDue(second + 60000), 1)
  assert.equal(reopened.takeDue(second + 60001), 0)
  const [pending] = reopened.list()
  assert.deepEqual(pending.reminders, [first, second])
  reopened.save({ ...pending, reminders: [second + 120000] }, second)
  assert.equal(reopened.next(), second + 120000)
  reopened.close()
})

test('Horas inválidas, passadas, repetidas ou edições obsoletas não apagam dados', (t) => {
  const store = new NoticeStore(fixture(t))
  store.save({ ...favorite, note: secret }, now)
  const [saved] = store.list()
  for (const reminders of [[now - 60000], [NaN], [first + 1], [first, first], ['amanhã']])
    assert.throws(() => store.save({ ...saved, reminders, note: '' }, now))
  assert.throws(() => store.save({ ...saved, note: 'a'.repeat(8001) }, now))
  assert.throws(() => store.save(favorite, now), /outra janela/)
  assert.equal(store.note(ref, saved.revision), secret)
  assert.deepEqual(store.list(), [saved])
  store.close()
})

test('Conserva a hora local e rejeita datas impossíveis', () => {
  assert.equal(morning(new Date(2026, 11, 31, 20), 1), '2027-01-01T09:00')
  for (const text of ['2026-12-31T23:59', '2027-07-12T08:30'])
    assert.equal(localMinute(new Date(reminderTime(text))), text)
  for (const invalid of ['', '2027-02-29T09:00', '2027-03-22T32:00'])
    assert.throws(() => reminderTime(invalid))
})
