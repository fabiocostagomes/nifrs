import { randomUUID } from 'node:crypto'
import { chmodSync, mkdirSync } from 'node:fs'
import { join } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import {
  maxNote,
  noticeKey,
  validateReminders,
  type NoticeEdit,
  type NoticeRef,
  type SavedNotice,
} from './saved.ts'

const conflict = 'Este aviso foi alterado noutra janela. Volta a abri-lo antes de guardar.'

function reference(ref: NoticeRef): NoticeRef {
  const text = (value: string, limit: number) => {
    if (typeof value !== 'string' || value.length > limit || value.includes('\0'))
      throw new Error('Referência de aviso inválida.')
    return value
  }
  const day = (value: string | null) => {
    if (value !== null && (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}$/.test(value)))
      throw new Error('Data de aviso inválida.')
    return value
  }
  const id = text(ref.id, 200)
  const title = text(ref.title, 4096)
  if (!id.trim()) throw new Error('Falta o identificador do aviso.')
  if (ref.kind === 'plan')
    return {
      kind: ref.kind,
      id,
      title,
      edition: day(ref.edition),
      program: text(ref.program, 1024),
      start: day(ref.start),
      end: day(ref.end),
    }
  if (ref.kind === 'pt2030' || ref.kind === 'prr') return { kind: ref.kind, id, title }
  throw new Error('Fonte do aviso inválida.')
}

export class NoticeStore {
  private readonly db: DatabaseSync

  constructor(profile: string) {
    const dir = join(profile, 'privado')
    mkdirSync(dir, { recursive: true, mode: 0o700 })
    const file = join(dir, 'avisos.sqlite')
    this.db = new DatabaseSync(file)
    if (process.platform !== 'win32') chmodSync(file, 0o600)
    this.db.exec(`
      PRAGMA foreign_keys = ON;
      PRAGMA secure_delete = ON;
      PRAGMA busy_timeout = 1500;
      CREATE TABLE IF NOT EXISTS notices (
        key TEXT PRIMARY KEY, ref TEXT NOT NULL, favorite INTEGER NOT NULL,
        note TEXT NOT NULL, revision TEXT NOT NULL
      ) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS reminders (
        key TEXT NOT NULL REFERENCES notices(key) ON DELETE CASCADE,
        at INTEGER NOT NULL, notified INTEGER NOT NULL DEFAULT 0,
        PRIMARY KEY (key, at)
      ) WITHOUT ROWID;
      CREATE INDEX IF NOT EXISTS pending ON reminders(at) WHERE notified = 0;
    `)
  }

  close() {
    this.db.close()
  }

  // A lista nunca contém o texto das notas. Só o editor o pede.
  list() {
    const entries = new Map<string, SavedNotice>()
    const rows = this.db
      .prepare(`SELECT n.key, n.ref, n.favorite, n.note <> '' AS has_note, n.revision, r.at
      FROM notices n LEFT JOIN reminders r ON n.key = r.key ORDER BY n.key, r.at`)
    for (const row of rows.iterate()) {
      const key = String(row.key)
      if (!entries.has(key))
        entries.set(key, {
          ref: JSON.parse(String(row.ref)),
          favorite: !!row.favorite,
          hasNote: !!row.has_note,
          revision: String(row.revision),
          reminders: [],
        })
      if (row.at !== null) entries.get(key)!.reminders.push(Number(row.at))
    }
    return [...entries.values()]
  }

  note(ref: NoticeRef, revision: string | null) {
    const row = this.db
      .prepare('SELECT revision, note FROM notices WHERE key = ?')
      .get(noticeKey(reference(ref)))
    if ((row?.revision ?? null) !== revision) throw new Error(conflict)
    return String(row?.note ?? '')
  }

  save(edit: NoticeEdit, now = Date.now()) {
    const ref = reference(edit.ref)
    const key = noticeKey(ref)
    if (typeof edit.favorite !== 'boolean') throw new Error('Favorito inválido.')
    this.db.exec('BEGIN IMMEDIATE')
    try {
      const previous = this.note(ref, edit.revision)
      const note = edit.note === undefined ? previous : edit.note
      if (typeof note !== 'string' || note.length > maxNote || note.includes('\0'))
        throw new Error('Nota inválida. Usa até ' + maxNote + ' caracteres.')
      const old = this.db
        .prepare('SELECT at FROM reminders WHERE key = ?')
        .all(key)
        .map((r) => Number(r.at))
      const times = validateReminders(edit.reminders, old, now)
      if (!edit.favorite && !note.trim() && !times.length) {
        this.db.prepare('DELETE FROM notices WHERE key = ?').run(key)
      } else {
        this.db
          .prepare(
            `INSERT INTO notices (key, ref, favorite, note, revision) VALUES (?,?,?,?,?)
          ON CONFLICT(key) DO UPDATE SET ref=excluded.ref, favorite=excluded.favorite,
            note=excluded.note, revision=excluded.revision`,
          )
          .run(
            key,
            JSON.stringify(ref),
            Number(edit.favorite),
            note.trim() ? note : '',
            randomUUID(),
          )
        // Não rearmar lembretes já entregues ao editar uma nota ou retirar a estrela.
        const remove = this.db.prepare('DELETE FROM reminders WHERE key = ? AND at = ?')
        for (const t of old) if (!times.includes(t)) remove.run(key, t)
        const add = this.db.prepare('INSERT INTO reminders(key, at) VALUES (?,?)')
        for (const t of times) if (!old.includes(t)) add.run(key, t)
      }
      this.db.exec('COMMIT')
    } catch (error) {
      this.db.exec('ROLLBACK')
      throw error
    }
  }

  next() {
    const t = this.db.prepare('SELECT min(at) AS next FROM reminders WHERE notified=0').get()!.next
    return t === null ? null : Number(t)
  }

  // Uma única instância fica responsável pelo alerta. Continuam visíveis até serem concluídos.
  takeDue(now: number) {
    return Number(
      this.db.prepare('UPDATE reminders SET notified=1 WHERE notified=0 AND at<=?').run(now)
        .changes,
    )
  }
}
