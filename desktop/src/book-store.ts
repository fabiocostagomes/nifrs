import { randomUUID } from 'node:crypto'
import { chmodSync, existsSync, mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { bookName, type Book, type BookEdit } from './books.ts'
import type { Portfolio } from './portfolio.ts'

type Read = (raw: string) => Promise<Portfolio>
const conflict =
  'A carteira foi alterada ou removida noutra janela. Fecha e volta a abrir a carteira.'
function summary(row: Record<string, unknown>): Book {
  return {
    id: String(row.id),
    name: String(row.name),
    revision: String(row.revision),
    updated: Number(row.updated),
    size: Number(row.size),
  }
}
const columns = 'id,name,revision,updated,json_array_length(nifs) AS size'

// Fica no perfil do utilizador, fora da base pública e dos históricos de acompanhamento.
// A consulta das carteiras vazias não cria o ficheiro.
export class BookStore {
  readonly file: string
  private connection?: DatabaseSync

  constructor(profile: string) {
    this.file = join(profile, 'privado', 'carteiras.sqlite')
  }
  private db() {
    if (!this.connection) {
      mkdirSync(dirname(this.file), { recursive: true, mode: 0o700 })
      const db = new DatabaseSync(this.file)
      try {
        if (process.platform !== 'win32') chmodSync(this.file, 0o600)
        db.exec(`
          PRAGMA busy_timeout=2000;
          PRAGMA secure_delete=ON;
          CREATE TABLE IF NOT EXISTS books (
            id TEXT PRIMARY KEY, name TEXT NOT NULL, folded TEXT NOT NULL UNIQUE,
            revision TEXT NOT NULL, updated INTEGER NOT NULL, nifs TEXT NOT NULL
          ) WITHOUT ROWID;
        `)
        this.connection = db
      } catch (error) {
        db.close()
        throw error
      }
    }
    return this.connection
  }
  close() {
    this.connection?.close()
    this.connection = undefined
  }
  list(): Book[] {
    if (!this.connection && !existsSync(this.file)) return []
    return this.db()
      .prepare('SELECT ' + columns + ' FROM books')
      .all()
      .map(summary)
      .sort((a, b) => a.name.localeCompare(b.name, 'pt-PT', { numeric: true }))
  }
  private memberList(id: string, revision?: string) {
    if (typeof id !== 'string' || (!this.connection && !existsSync(this.file)))
      throw new Error(conflict)
    const row = this.db()
      .prepare('SELECT ' + columns + ',nifs FROM books WHERE id=?')
      .get(id)
    if (!row || (revision !== undefined && row.revision !== revision)) throw new Error(conflict)
    const nifs = JSON.parse(String(row.nifs))
    if (
      !Array.isArray(nifs) ||
      nifs.length > 500 ||
      !nifs.every((n) => typeof n === 'string' && /^\d{9}$/.test(n))
    )
      throw new Error('A carteira contém dados inválidos.')
    return { book: summary(row), nifs: nifs as string[] }
  }
  requireVersion(id: string, revision: string) {
    if (typeof revision !== 'string') throw new Error(conflict)
    return this.memberList(id, revision).nifs
  }
  async open(id: string, read: Read, revision?: string) {
    const { book, nifs } = this.memberList(id, revision)
    const list = await read(nifs.join('\n'))
    if (
      list.invalid ||
      list.excluded ||
      list.duplicates ||
      list.parties.length + list.missing.length !== nifs.length
    )
      throw new Error('A carteira contém NIFs que a versão atual não permite consultar.')
    this.requireVersion(id, book.revision)
    return { book, list }
  }
  async save(edit: BookEdit, read: Read): Promise<Book> {
    const name = bookName(edit.name)
    if (
      !Array.isArray(edit.nifs) ||
      edit.nifs.length < 1 ||
      edit.nifs.length > 500 ||
      !edit.nifs.every((n) => typeof n === 'string' && /^\d{9}$/.test(n))
    )
      throw new Error('Indica entre 1 e 500 NIFs coletivos.')
    const nifs = [...new Set(edit.nifs)]
    if (edit.id !== undefined ? typeof edit.revision !== 'string' : edit.revision !== undefined)
      throw new Error(conflict)
    const id = edit.id ?? randomUUID()
    const original = new Set(edit.id === undefined ? [] : this.memberList(id, edit.revision).nifs)
    // Um NIF pode desaparecer numa base parcial. Mantê-lo se já pertencer à
    // carteira. As novas entradas têm de estar identificadas pelo motor Rust.
    const extra = nifs.filter((n) => !original.has(n))
    if (extra.length) {
      const result = await read(extra.join('\n'))
      const accepted = new Set(result.parties.map((p) => p.nif))
      if (!extra.every((n) => accepted.has(n)))
        throw new Error(
          'Só podes acrescentar entidades identificadas nesta base. Revê os NIFs da carteira.',
        )
    }
    const db = this.db()
    const folded = name.toLocaleLowerCase('pt-PT')
    const revision = randomUUID(),
      updated = Date.now()
    db.exec('BEGIN IMMEDIATE')
    try {
      if (db.prepare('SELECT 1 FROM books WHERE folded=? AND id<>?').get(folded, id))
        throw new Error('Já existe uma carteira com esse nome.')
      const values = [name, folded, revision, updated, JSON.stringify(nifs), id]
      if (edit.id === undefined) {
        db.prepare(
          'INSERT INTO books(name,folded,revision,updated,nifs,id) VALUES (?,?,?,?,?,?)',
        ).run(...values)
      } else {
        const result = db
          .prepare(
            'UPDATE books SET name=?,folded=?,revision=?,updated=?,nifs=? WHERE id=? AND revision=?',
          )
          .run(...values, edit.revision!)
        if (result.changes !== 1) throw new Error(conflict)
      }
      db.exec('COMMIT')
      return { id, name, revision, updated, size: nifs.length }
    } catch (error) {
      db.exec('ROLLBACK')
      throw error
    }
  }
  remove(id: string, revision: string) {
    if (
      typeof id !== 'string' ||
      typeof revision !== 'string' ||
      (!this.connection && !existsSync(this.file)) ||
      !this.db().prepare('DELETE FROM books WHERE id=? AND revision=?').run(id, revision).changes
    )
      throw new Error(conflict)
  }
}
