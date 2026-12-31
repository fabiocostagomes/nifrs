import { test } from 'node:test'
import assert from 'node:assert/strict'
import { existsSync, mkdtempSync, rmSync, readFileSync, statSync } from 'node:fs'
import { join, dirname } from 'node:path'
import { tmpdir } from 'node:os'
import { BookStore } from '../src/book-store.ts'
import { bookName } from '../src/books.ts'

const a = '502286296',
  b = '500330212',
  c = '508085888'
function local(t) {
  const dir = mkdtempSync(join(tmpdir(), 'nifrs-carteiras-'))
  const left = new BookStore(dir)
  const right = new BookStore(dir)
  t.after(() => {
    left.close()
    right.close()
    rmSync(dir, { force: true, recursive: true })
  })
  return { left, right }
}
const reader =
  (valid = [a, b, c]) =>
  async (raw) => {
    const ids = raw.split('\n')
    return {
      parties: ids
        .filter((n) => valid.includes(n))
        .map((nif) => ({ nif, name: 'Nome fornecido pelo motor' })),
      missing: ids.filter((n) => !valid.includes(n)),
      duplicates: 0,
      excluded: 0,
      invalid: 0,
    }
  }
test('A lista vazia é só leitura e nenhuma entrada rejeitada cria dados privados', async (t) => {
  const { left } = local(t)
  assert.deepEqual(left.list(), [])
  for (const name of [' ', 'abc\n123', 'a'.repeat(81), null]) assert.throws(() => bookName(name))
  for (const nifs of [[], [a, 'abc'], [Number(a)], Array(501).fill(b)]) {
    await assert.rejects(left.save({ name: 'x', nifs }, reader()), /500 NIFs/)
  }
  await assert.rejects(left.save({ name: 'x', nifs: [a, '215123140'] }, reader()), /identificadas/)
  assert.equal(existsSync(left.file), false)
})
test('Persiste apenas a lista distinta. Os nomes são relidos e a falta numa edição não perde o NIF.', async (t) => {
  const { left, right } = local(t)
  const book = await left.save({ name: '  Ac\u0327ores    2  ', nifs: [a, b, a] }, reader())
  assert.equal(book.size, 2)
  assert.equal(book.name, 'Açores 2')
  await assert.rejects(right.save({ name: 'AÇORES 2', nifs: [c] }, reader()), /Já existe/)
  left.close()
  assert.deepEqual(right.list(), [book])
  if (process.platform !== 'win32') {
    assert.equal(statSync(left.file).mode & 0o777, 0o600)
    assert.equal(statSync(dirname(left.file)).mode & 0o777, 0o700)
  }
  const bytes = readFileSync(left.file)
  assert.equal(bytes.includes('Nome fornecido pelo motor'), false)
  const open = await right.open(book.id, reader([a]))
  assert.deepEqual(open.list.missing, [b])
  const next = await right.save({ ...book, name: 'Açores 3', nifs: [b, a, c] }, reader([a, c]))
  assert.equal(next.size, 3)
  assert.deepEqual(
    (await left.open(book.id, reader())).list.parties.map((p) => p.nif),
    [b, a, c],
  )
  await assert.rejects(
    right.open(book.id, async () => ({ ...open.list, excluded: 1 })),
    /versão atual/,
  )
  left.remove(next.id, next.revision)
  assert.deepEqual(right.list(), [])
  assert.equal(readFileSync(left.file).includes('Açores 3'), false)
})
test('Uma edição concorrente durante a validação de novos NIFs não é substituída nem apagada', async (t) => {
  const { left, right } = local(t)
  const first = await left.save({ name: 'Centro', nifs: [a] }, reader())
  let second
  await assert.rejects(
    left.save({ ...first, nifs: [a, b] }, async (raw) => {
      second = await right.save({ ...first, name: 'Novo nome', nifs: [a, c] }, reader())
      return reader()(raw)
    }),
    /alterada/,
  )
  assert.throws(() => left.remove(first.id, first.revision), /alterada/)
  assert.deepEqual(left.list(), [second])
  await assert.rejects(
    left.save({ name: 'Sem revisão', id: first.id, nifs: [a] }, reader()),
    /alterada/,
  )
  left.remove(second.id, second.revision)
  await assert.rejects(right.save({ ...second, nifs: [a] }, reader()), /alterada/)
})

test('Uma edição concorrente invalida o financiamento enquanto os nomes estão a ser lidos', async (t) => {
  const { left, right } = local(t)
  const initial = await left.save({ name: 'Primeira', nifs: [a, b] }, reader())
  await assert.rejects(
    left.open(
      initial.id,
      async (raw) => {
        await right.save({ ...initial, name: 'Segunda', nifs: [a] }, reader())
        return reader()(raw)
      },
      initial.revision,
    ),
    /outra janela/,
  )
  assert.throws(() => left.requireVersion(initial.id, initial.revision), /outra janela/)
  await assert.rejects(left.open(initial.id, reader(), initial.revision), /outra janela/)
})
