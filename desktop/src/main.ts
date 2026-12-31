import { readBeneficiaries, beneficiariesCsv } from './recurrence'
import { printComparison, comparisonCsv } from './comparison'
import { membersCsv, availableMetrics } from './cohort'
import { isDeepStrictEqual } from 'node:util'
import { changesCsv } from './change-history'
import {
  app,
  BrowserWindow,
  dialog,
  ipcMain,
  Menu,
  Notification,
  powerMonitor,
  shell,
} from 'electron'
import { existsSync, readFileSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
import { Worker } from 'node:worker_threads'
import { readFile } from 'node:fs/promises'
import { atomicExport, writeExport } from './export-file'
import { participationsCsv } from './participations'
import { printBrief } from './brief'
import { planCalendar, reminderCalendar } from './calendar'
import { queries } from './queries'
import { parsePalette } from './appearance'
import { NoticeStore } from './notice-store'
import { BookStore } from './book-store'
import type { BookQuery } from './book-funding'
import { portfolioCsv } from './portfolio'
import type { Request } from './local-reader'
import type { Bridge, ContractFilter } from './types'

const html = join(__dirname, 'index.html')
const file = process.platform === 'win32' ? 'nifrs.exe' : 'nifrs'
const binary = app.isPackaged
  ? join(process.resourcesPath, file)
  : resolve(__dirname, '../../target/debug', file)

function initialDatabase(preference: string) {
  const arg = process.argv.find((s) => s.startsWith('--db='))?.slice(5)
  if (arg) return resolve(arg)
  if (process.env.NIFRS_DB) return process.env.NIFRS_DB
  if (existsSync(preference)) return readFileSync(preference, 'utf8').trim()
  const fallback = process.argv.find((s) => s.startsWith('--fallback-db='))?.slice(14)
  if (fallback && existsSync(fallback)) return resolve(fallback)
  const dev = resolve(__dirname, '../../data/nifrs.sqlite')
  if (!app.isPackaged && existsSync(dev)) return dev
  // Sem opção explícita, o Rust resolve a localização habitual do nifrs.
  return undefined
}

async function palette() {
  if (process.platform !== 'linux') return null
  const root = join(app.getPath('home'), '.local/state/omarchy/current')
  try {
    const [colors, slug] = await Promise.all([
      readFile(join(root, 'theme/colors.toml'), 'utf8'),
      readFile(join(root, 'theme.name'), 'utf8').catch(() => ''),
    ])
    return parsePalette(colors, slug)
  } catch {
    return null
  }
}

// O SQLite síncrono das pesquisas fica fora da janela e do processo principal.
function localRead(file: string, req: Request, signal?: AbortSignal) {
  return new Promise((ok, fail) => {
    signal?.throwIfAborted()
    const worker = new Worker(join(__dirname, 'local-reader.cjs'), { workerData: { file, req } })
    const stop = () => void worker.terminate()
    const timeout = 'output' in req ? undefined : setTimeout(stop, 30000)
    signal?.addEventListener('abort', stop, { once: true })
    worker.on('message', ({ error, data, progress }) => {
      if (progress !== undefined) {
        for (const win of BrowserWindow.getAllWindows())
          win.webContents.send('export-progress', progress)
      } else if (error) fail(new Error(error))
      else ok(data)
    })
    worker.once('error', fail)
    worker.once('exit', (code) => {
      clearTimeout(timeout)
      signal?.removeEventListener('abort', stop)
      if (signal?.aborted) fail(signal.reason)
      else if (code) fail(new Error('A consulta local excedeu o tempo disponível.'))
    })
  })
}

async function destination(name: string, extension: string) {
  const result = await dialog.showSaveDialog({
    defaultPath: name + '.' + extension,
    filters: [{ name: extension.toUpperCase(), extensions: [extension] }],
  })
  if (result.canceled || !result.filePath) return false
  if (!result.filePath.toLowerCase().endsWith('.' + extension))
    throw new Error('Escolhe um ficheiro com extensão .' + extension + '.')
  return result.filePath
}
async function save(data: string, name: string, extension: string) {
  const path = await destination(name, extension)
  if (!path) return false
  await writeExport(path, data)
  return true
}

function openWindow() {
  const win = new BrowserWindow({
    title: 'nifrs',
    width: 1370,
    height: 900,
    minWidth: 1020,
    minHeight: 680,
    show: false,
    backgroundColor: process.platform === 'linux' ? '#101519' : '#fafafa',
    autoHideMenuBar: true,
    webPreferences: {
      preload: join(__dirname, 'preload.cjs'),
      nodeIntegration: false,
      contextIsolation: true,
      sandbox: true,
      webviewTag: false,
    },
  })
  win.webContents.setWindowOpenHandler(() => ({ action: 'deny' }))
  win.webContents.on('will-navigate', (event) => event.preventDefault())
  win.webContents.session.setPermissionRequestHandler((_contents, _permission, answer) =>
    answer(false),
  )
  win.once('ready-to-show', () => win.show())
  void win.loadFile(html)
}

// O processo principal continua a verificar a hora mesmo com a janela minimizada.
function reminderSchedule(store: NoticeStore) {
  let timer: NodeJS.Timeout | undefined
  function schedule() {
    clearTimeout(timer)
    let next: number | null
    try {
      next = store.next()
    } catch {
      timer = setTimeout(schedule, 60000)
      return
    }
    if (next === null) return
    const delay = next - Date.now()
    timer = delay > 60000 ? setTimeout(schedule, 60000) : setTimeout(check, Math.max(0, delay))
  }
  function check() {
    let n: number
    try {
      n = store.takeDue(Date.now())
    } catch {
      timer = setTimeout(schedule, 60000)
      return
    }
    schedule()
    if (!n) return
    try {
      const win = BrowserWindow.getAllWindows()[0]
      win?.webContents.send('reminders', false)
      if (!Notification.isSupported()) return
      const alert = new Notification({
        title: 'nifrs · Avisos',
        body: n === 1 ? 'Tens um lembrete por tratar.' : 'Tens ' + n + ' lembretes por tratar.',
      })
      alert.on('click', () => {
        if (!win || win.isDestroyed()) return
        if (win.isMinimized()) win.restore()
        win.show()
        win.webContents.send('reminders', true)
      })
      alert.show()
    } catch {
      // O lembrete continua por tratar na aplicação se o ambiente gráfico rejeitar o alerta.
    }
  }
  powerMonitor.on('resume', schedule)
  app.once('will-quit', () => {
    clearTimeout(timer)
    powerMonitor.off('resume', schedule)
    store.close()
  })
  return schedule
}

app.whenReady().then(() => {
  const preference = join(app.getPath('userData'), 'base.txt')
  let db = queries(binary, initialDatabase(preference))
  function handle<K extends keyof Bridge>(
    channel: K,
    callback: (...args: Parameters<Extract<Bridge[K], Function>>) => unknown,
  ) {
    ipcMain.handle(channel, (event, ...args) => {
      if (
        event.senderFrame !== event.sender.mainFrame ||
        event.senderFrame.url !== pathToFileURL(html).href
      )
        throw new Error('Origem inválida.')
      return callback(...(args as Parameters<Extract<Bridge[K], Function>>))
    })
  }
  handle('status', () => db.status())
  const books = new BookStore(app.getPath('userData'))
  app.once('will-quit', () => books.close())
  const readParties = async (raw: string) => {
    const current = db
    const result = await current.portfolio(raw)
    if (current !== db) throw new Error('A base mudou. Volta a consultar a carteira.')
    return result
  }
  handle('books', () => books.list())
  handle('openBook', (id) => books.open(id, readParties))
  async function selectedBook({ id, revision, fund }: BookQuery) {
    const { list } = await books.open(id, readParties, revision)
    return { parties: list.parties, fund }
  }
  handle('saveBook', (edit) => books.save(edit, readParties))
  handle('removeBook', async (id, revision) => {
    const saved = books.list().find((b) => b.id === id && b.revision === revision)
    if (!saved) throw new Error('A carteira mudou. Atualiza a lista.')
    const result = await dialog.showMessageBox({
      type: 'warning',
      message: 'Apagar a carteira «' + saved.name + '»?',
      detail:
        'Só será removida esta lista de NIFs. O acompanhamento e os avisos guardados mantêm-se.',
      buttons: ['Cancelar', 'Apagar carteira'],
      defaultId: 0,
      cancelId: 0,
    })
    if (result.response !== 1) return false
    books.remove(id, revision)
    return true
  })
  let privateStore: { store: NoticeStore; schedule: () => void } | undefined
  function notices() {
    if (!privateStore) {
      const store = new NoticeStore(app.getPath('userData'))
      privateStore = { store, schedule: reminderSchedule(store) }
    }
    return privateStore
  }
  handle('savedNotices', () => {
    const { store, schedule } = notices()
    schedule()
    return store.list()
  })
  handle('noticeNote', (ref, revision) => notices().store.note(ref, revision))
  handle('saveNotice', (edit) => {
    const { store, schedule } = notices()
    store.save(edit)
    schedule()
    return store.list()
  })
  handle('plan', () => db.plan())
  handle('portfolio', (raw) => db.portfolio(raw))
  handle('exportBrief', (doc) => save(printBrief(doc), 'nifrs-oportunidades', 'html'))
  handle('planCalendar', async (refs) => {
    const { text, count, missing } = planCalendar(refs)
    return (await save(text, 'nifrs-datas-previstas', 'ics')) ? { count, missing } : null
  })
  handle('reminderCalendar', async (chosen) => {
    const { text, count } = reminderCalendar(chosen, notices().store.list())
    return (await save(text, 'nifrs-lembretes', 'ics')) ? count : null
  })
  handle('exportPortfolio', (rows) => save(portfolioCsv(rows), 'nifrs-avisos-por-entidade', 'csv'))
  handle('history', () => db.history())
  handle('findOperation', (code) => db.findOperation(code))
  handle('operation', (code) => db.operation(code))
  handle('saveParticipations', async (code, q, expected) => {
    const current = db
    const item = await current.operation(code)
    const csv = participationsCsv(item, q, expected)
    if (current !== db) throw new Error('A base mudou. Volta a abrir a operação.')
    return save(csv, 'nifrs-participacoes', 'csv')
  })
  handle('call', (code) => db.call(code))
  handle('search', (...args) => db.search(...args))
  handle('profile', (nif) => db.profile(nif))
  handle('group', (q) => db.group(q))
  handle('exportGroup', async (q, filter, expected, edition) => {
    const current = db
    const [data, status] = await Promise.all([current.group(q), current.status()])
    if (db !== current || edition !== data.built_at || edition !== status.built_at)
      throw new Error('A edição da base mudou. Volta a abrir o grupo.')
    return save(
      membersCsv(data, filter, availableMetrics(status), expected),
      'nifrs-entidades-do-grupo',
      'csv',
    )
  })
  handle('catalog', (kind, text) => db.catalog(kind, text))
  handle('leaders', (source, options) => db.leaders(source, options))
  handle('doctor', () => db.doctor())
  handle('exportBeneficiaries', async (expected, ids) => {
    if (!Array.isArray(ids) || !ids.length || new Set(ids).size !== ids.length)
      throw new Error('Seleção de beneficiários inválida.')
    const current = db
    const report = await readBeneficiaries(expected.codes, current.call)
    if (db !== current || !isDeepStrictEqual(report, expected))
      throw new Error('Os avisos mudaram. Atualiza os dados e volta a exportar.')
    const selected = new Set(ids)
    const rows = report.rows.filter((row) => selected.has(row.nif))
    if (rows.length !== ids.length) throw new Error('Seleção de beneficiários inválida.')
    return save(beneficiariesCsv(report, rows), 'nifrs-beneficiarios', 'csv')
  })
  handle('exportComparison', async (entries, edition, format) => {
    if (
      !Array.isArray(entries) ||
      entries.length < 2 ||
      entries.length > 10 ||
      !['csv', 'html'].includes(format)
    )
      throw new Error('Comparação inválida.')
    const current = db
    const [data, status] = await Promise.all([
      current.compare(entries.map((e) => e.nif)),
      current.status(),
    ])
    if (db !== current || edition !== status.built_at || !isDeepStrictEqual(data, entries))
      throw new Error('A comparação mudou. Atualiza os dados e volta a exportar.')
    const output = format === 'csv' ? comparisonCsv(status, data) : printComparison(status, data)
    return save(output, 'nifrs-comparacao', format)
  })
  handle('compare', (ids) => db.compare(ids))
  handle('market', (nif, cpv) => db.market(nif, cpv))
  handle('indicators', (nif) => db.indicators(nif))
  handle('watchList', () => db.watchList())
  handle('follow', (nif) => db.follow(nif))
  handle('remove', async (nif) => {
    const current = db
    const item = (await current.watchList()).find((x) => x.nif === nif)
    if (!item) return false
    const choice = await dialog.showMessageBox({
      type: 'warning',
      message: 'Deixar de acompanhar ' + item.name + '?',
      detail: 'Também será apagado o histórico local deste NIF. Esta ação é irreversível.',
      buttons: ['Cancelar', 'Remover'],
      defaultId: 0,
      cancelId: 0,
    })
    return choice.response === 1 && db === current && (await current.remove(nif)).removed
  })
  handle('notifications', (mode) => db.notifications(mode))
  handle('syncWatch', () => db.syncWatch())
  handle('changes', (filter) => db.changes(filter))
  handle('exportChanges', async (filter, expected) => {
    const { summary } = await db.changes(filter)
    if (!isDeepStrictEqual(summary, expected))
      throw new Error('O histórico mudou. Atualiza as alterações e volta a exportar.')
    return save(changesCsv(filter, summary), 'nifrs-resumo-alteracoes', 'csv')
  })
  handle('verify', (nif, service) => db.verify(nif, service))
  handle('report', async (nif, format) =>
    save(await db.report(nif, format), 'nifrs-' + nif, format),
  )
  handle('batch', async () => {
    const current = db
    const result = await dialog.showOpenDialog({
      title: 'Abrir lista de NIFs',
      properties: ['openFile'],
      filters: [{ name: 'Lista de NIFs', extensions: ['csv', 'txt'] }],
    })
    if (result.canceled || !result.filePaths[0]) return false
    return save(await current.batch(result.filePaths[0]), 'nifrs-entidades', 'csv')
  })
  handle('months', async (year) => localRead((await db.status()).db_path, { year }))
  handle('baseRecord', async (record) => localRead((await db.status()).db_path, { record }))
  let exporting: AbortController | undefined
  handle('cancelExport', () => exporting?.abort())
  // O renderer só escolhe a carteira e a revisão. A lista válida é sempre
  // relida no processo principal, incluindo depois do diálogo de gravação.
  function contractMembers(filter: ContractFilter) {
    return filter.book !== undefined
      ? books.requireVersion(filter.book.id, filter.book.revision)
      : undefined
  }
  handle('exportContracts', (filter, expected, format) => {
    const calendar = format === 'ics'
    if (calendar && filter.mode === 'published')
      throw new Error('Escolhe prazos de propostas ou fins estimados.')
    return exportSelection(
      calendar
        ? filter.mode === 'notices'
          ? 'nifrs-prazos-propostas'
          : 'nifrs-fins-contratos'
        : filter.mode === 'notices'
          ? 'nifrs-anuncios'
          : 'nifrs-contratos',
      (output) => ({ filter, members: contractMembers(filter), output, calendar }),
      expected,
      () => contractMembers(filter),
      calendar ? 'ics' : 'csv',
    )
  })
  handle('exportOperations', (operations, expected, format) => {
    const calendar = format === 'ics'
    return exportSelection(
      calendar ? 'nifrs-conclusoes' : 'nifrs-operacoes',
      (output) => ({ operations, output, calendar }),
      expected,
      undefined,
      calendar ? 'ics' : 'csv',
    )
  })
  handle('exportBookFunding', async (query, filter, view, expected, format) => {
    const funding = await selectedBook(query)
    const calendar = format === 'ics'
    return exportSelection(
      calendar
        ? 'nifrs-conclusoes'
        : view === 'members'
          ? 'nifrs-financiamento-por-entidade'
          : 'nifrs-participacoes-da-carteira',
      (output) => ({ funding, export: { filter, view }, output, calendar }),
      expected,
      () => books.requireVersion(query.id, query.revision),
      calendar ? 'ics' : 'csv',
    )
  })
  async function exportSelection(
    name: string,
    request: (output: number) => Request,
    expected: number,
    validate?: () => void,
    extension: 'csv' | 'ics' = 'csv',
  ) {
    if (exporting) throw new Error('Já está em curso uma exportação.')
    const current = db
    const action = new AbortController()
    exporting = action
    try {
      const path = await destination(name, extension)
      if (!path) return null
      const { db_path } = await current.status()
      return await atomicExport(
        path,
        async (file) => {
          const count = await localRead(db_path, request(file.fd), action.signal)
          validate?.()
          if (typeof count !== 'number' || count !== expected || db !== current)
            throw new Error('Os resultados mudaram. Atualiza a pesquisa e volta a exportar.')
          return count
        },
        action.signal,
      )
    } catch (error) {
      if (action.signal.aborted) return null
      throw error
    } finally {
      exporting = undefined
    }
  }
  // Cada painel só precisa da consulta mais recente. Uma pesquisa longa
  // substituída ao escrever não deve competir com a atual nem com a agenda.
  function latest() {
    let active: AbortController | undefined
    // A preparação do pedido corre já com a vez reservada. Se fosse antes, um
    // pedido antigo mais lento a preparar podia cancelar o mais recente.
    return async (request: Request | (() => Promise<Request>)) => {
      active?.abort(new Error('Pesquisa substituída.'))
      const next = new AbortController()
      active = next
      try {
        const ready = typeof request === 'function' ? await request() : request
        return await localRead((await db.status()).db_path, ready, next.signal)
      } finally {
        if (active === next) active = undefined
      }
    }
  }
  const search = latest(),
    totals = latest(),
    agenda = latest(),
    quickContracts = latest(),
    quickNotices = latest()
  const projects = latest()
  const funding = latest()
  handle('bookFunding', async (query) => {
    const current = db
    const result = await funding(async () => ({ funding: await selectedBook(query) }))
    books.requireVersion(query.id, query.revision)
    if (current !== db) throw new Error('A base mudou. Volta a consultar a carteira.')
    return result
  })
  handle('operations', (operations) => projects({ operations }))
  const contractsForBook = latest()
  handle('bookContracts', async (book) => {
    const current = db
    const members = books.requireVersion(book.id, book.revision)
    const result = await contractsForBook({ contractBook: book, members })
    books.requireVersion(book.id, book.revision)
    if (current !== db) throw new Error('A base mudou. Volta a consultar a carteira.')
    return result
  })
  async function contractQuery(
    run: ReturnType<typeof latest>,
    filter: ContractFilter,
    totals = false,
  ) {
    const current = db
    const result = await run({ filter, members: contractMembers(filter), totals })
    contractMembers(filter)
    if (current !== db) throw new Error('A base mudou. Volta a consultar os contratos.')
    return result
  }
  handle('contractTotals', (filter) => contractQuery(totals, filter, true))
  handle('contracts', (filter, origin) => {
    // O mesmo ID pode existir nos contratos e nos anúncios. A pesquisa
    // rápida consulta ambos sem cancelar a página que fica por baixo.
    if (origin === 'quick')
      return contractQuery(filter.mode === 'notices' ? quickNotices : quickContracts, filter)
    return contractQuery(origin === 'agenda' ? agenda : search, filter)
  })
  handle('palette', palette)
  handle('open', (page) => {
    if (page === 'plan') return shell.openExternal('https://portugal2030.pt/plano-anual-de-avisos/')
    if (page === 'calls') return shell.openExternal('https://portugal2030.pt/avisos/')
    throw new Error('Página desconhecida.')
  })
  handle('choose', async () => {
    const result = await dialog.showOpenDialog({
      title: 'Abrir base do nifrs',
      properties: ['openFile'],
      filters: [{ name: 'Base SQLite do nifrs', extensions: ['sqlite', 'db'] }],
    })
    if (result.canceled) return false
    const path = result.filePaths[0]
    const next = queries(binary, path)
    await next.status()
    writeFileSync(preference, path, { mode: 0o600 })
    db = next
    return true
  })
  if (process.platform !== 'darwin') Menu.setApplicationMenu(null)
  openWindow()
  app.on('activate', () => {
    if (!BrowserWindow.getAllWindows().length) openWindow()
  })
})
app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit()
})
