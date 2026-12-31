import { _electron } from 'playwright-core'
import { mkdtemp, rm, readFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import { DatabaseSync } from 'node:sqlite'
import assert from 'node:assert/strict'

// Perfil descartável e alertas intercetados. Nunca alterar a base pública.
assert.ok(process.env.NIFRS_DB && process.argv[2])
const dir = await mkdtemp(join(tmpdir(), 'nifrs-avisos-'))
const note = 'Pedir o orçamento à equipa.\nConfirmar condições com a associação.'
const faults = []
let app, w
const start = async (database) => {
  app = await _electron.launch({
    executablePath: resolve(process.argv[2]),
    args: [
      '--disable-gpu',
      '--ozone-platform=headless',
      '--user-data-dir=' + dir,
      '--db=' + resolve(database),
    ],
  })
  assert.equal(await app.evaluate(({ app }) => app.getPath('userData')), dir)
  w = await app.firstWindow()
  w.setDefaultTimeout(10000)
  w.on('pageerror', (e) => faults.push(e.message))
  w.on('console', (e) => {
    if (e.type() === 'error') faults.push(e.text())
  })
  await w.context().setOffline(true)
  await app.evaluate(({ Notification, BrowserWindow }) => {
    BrowserWindow.getAllWindows()[0].setSize(1246, 754)
    globalThis.alerts = []
    Notification.isSupported = () => true
    Notification.prototype.show = function () {
      globalThis.alerts.push(this)
    }
  })
  await w.locator('nav').waitFor()
}
const shot = async (label) => {
  await w.evaluate(() => document.fonts.ready)
  const issues = await w.evaluate(() =>
    [
      ...document.querySelectorAll(
        'main:not([hidden]),.inspector,.list-tools,.top,.toolbar,.saved-table,.notice-editor,.editor-body,.notice-tools,.status-bar,.page-scroll',
      ),
    ]
      .filter((el) => el.clientWidth && el.scrollWidth > el.clientWidth + 1)
      .map((el) => el.className),
  )
  assert.deepEqual(issues, [], label)
  if (process.env.NIFRS_SHOTS)
    await w.screenshot({ path: join(process.env.NIFRS_SHOTS, label + '.png') })
}
const main = () => w.locator('main:visible')
const editor = () => w.locator('.notice-editor[open]')
const click = (name, root = main()) => root.getByRole('button', { name, exact: true }).click()
const nav = (name) => click(name, w.locator('nav'))
const query = () => main().locator('input[data-search]')
const list = () => w.evaluate(() => window.nifrs.savedNotices())
const save = async () => {
  await click('Guardar', editor())
  await editor().waitFor({ state: 'hidden' })
}
try {
  await start(process.env.NIFRS_DB)
  await nav('Avisos previstos')
  await query().fill('8614')
  await main().getByText('ID 8614').waitFor()
  await click('Adicionar aos favoritos')
  await click('Adicionar nota privada')
  await editor().locator('textarea').fill(note)
  await click('Adicionar lembrete', editor())
  await click('Adicionar lembrete', editor())
  await shot('editor')
  const time = editor().locator('input').first()
  const tomorrow = await time.inputValue()
  await time.fill('2020-03-01T10:00')
  await click('Guardar', editor())
  await editor()
    .getByText(/futuras/)
    .waitFor()
  await time.fill(tomorrow)
  await save()
  const [entry] = await list()
  assert.equal(entry.reminders.length, 2)
  assert.equal(entry.favorite, true)
  assert.equal(entry.hasNote, true)
  assert.ok(!JSON.stringify(entry).includes('orçamento'))
  await query().fill('')
  await click('Só favoritos')
  assert.equal(await main().locator('.plan-row').count(), 1)
  await main().locator('.recurring-link:enabled').waitFor()
  await shot('favorite')
  const calendar = join(dir, 'plano.ics')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, calendar)
  await click('Exportar datas previstas')
  await main()
    .getByText(/2 datas previstas/)
    .waitFor()
  const dates = await readFile(calendar, 'utf8')
  assert.equal(dates.match(/BEGIN:VEVENT/g)?.length, 2)
  assert.ok(!dates.includes('orçamento'))
  assert.ok(dates.includes('20270104'))
  await click('Retirar dos favoritos')
  await main()
    .getByText(/Nenhum favorito/)
    .waitFor()
  await click('Só favoritos')
  await nav('Visão geral')
  await w.locator('.agenda .reminder-status').click()
  await click('Exportar lembretes')
  await main()
    .getByText(/2 lembretes futuros/)
    .waitFor()
  const times = (await readFile(calendar, 'utf8')).replaceAll('\r\n ', '')
  assert.equal(times.match(/BEGIN:VEVENT/g)?.length, 2)
  assert.ok(!times.includes('orçamento'))
  assert.ok(!times.includes('VALARM'))
  for (const at of entry.reminders)
    assert.ok(
      times.includes(
        new Date(at).toISOString().replaceAll('-', '').replaceAll(':', '').replace('.000Z', 'Z'),
      ),
    )
  await shot('reminder-export')
  await click('Ler nota')
  assert.equal(await editor().locator('textarea').inputValue(), note)
  await editor().locator('textarea').fill('alteração abandonada')
  await w.keyboard.press('Escape')
  await editor().getByText('Alterações por guardar').waitFor()
  await shot('unsaved')
  await click('Continuar a editar', editor())
  assert.equal(await editor().locator('textarea').inputValue(), 'alteração abandonada')
  await click('Cancelar', editor())
  await main().locator('tbody .record-link').first().click()
  assert.equal(await query().inputValue(), '8614')
  await main().getByText('MPr-2025-14', { exact: true }).click()
  const record = w.locator('.record-dialog[open]')
  await click('Adicionar aos favoritos', record)
  await click('Adicionar nota privada', record)
  await editor().locator('textarea').waitFor()
  await w.keyboard.press('Escape')
  await editor().waitFor({ state: 'hidden' })
  await click('Adicionar nota privada', record)
  await editor().locator('textarea').fill('Rever edição anterior')
  await save()
  await click('Fechar', record)
  await nav('Aprovações')
  await click('Só favoritos')
  await main().getByText('MPr-2025-14', { exact: true }).waitFor()
  assert.equal(await main().locator('tbody tr').count(), 1)
  await click('Só favoritos')
  await main().getByLabel('Fundo', { exact: true }).selectOption('prr')
  await query().fill('01/C05-i14.01/2025')
  await click('01/C05-i14.01/2025')
  await click('Adicionar lembrete', record)
  assert.equal(await editor().locator('input').count(), 1)
  await editor().locator('textarea').fill('Rascunho do PRR')
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].close())
  await editor().getByText('Alterações por guardar').waitFor()
  await click('Guardar', editor())
  await editor().waitFor({ state: 'hidden' })
  const prr = (await list()).find((n) => n.ref.kind === 'prr')
  assert.equal(prr.hasNote, true)
  assert.equal(prr.favorite, false)
  assert.equal(prr.reminders.length, 1)
  await click('Editar lembretes', record)
  await click('Limpar nota', editor())
  await click('Remover lembrete 1', editor())
  await save()
  assert.equal((await list()).length, 2)
  await app.close()
  app = undefined
  await start(process.env.NIFRS_DB)
  await nav('Acompanhar')
  await click('Avisos')
  const saved = main().locator('.saved-table')
  await saved.waitFor()
  assert.equal(await saved.locator('tbody tr').count(), 2)
  assert.ok(!(await w.locator('body').innerText()).includes('orçamento'))
  await click('Favoritos')
  assert.equal(await saved.locator('tbody tr').count(), 1)
  await click('Com nota')
  assert.equal(await saved.locator('tbody tr').count(), 2)
  await shot('saved')
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setSize(1020, 680))
  await shot('saved-small')
  // Simular a retoma da máquina depois da hora de um lembrete.
  const db = new DatabaseSync(join(dir, 'privado', 'avisos.sqlite'))
  try {
    db.prepare('UPDATE reminders SET at=? WHERE at=?').run(
      Math.floor(Date.now() / 60000) * 60000 - 60000,
      entry.reminders[0],
    )
  } finally {
    db.close()
  }
  await app.evaluate(({ powerMonitor }) => powerMonitor.emit('resume'))
  await w
    .locator('.status-bar')
    .getByText(/1 lembrete por tratar/)
    .waitFor()
  await shot('due')
  const alerts = await app.evaluate(() => globalThis.alerts.map((n) => [n.title, n.body]))
  assert.deepEqual(alerts, [['nifrs · Avisos', 'Tens um lembrete por tratar.']])
  await app.evaluate(() => globalThis.alerts[0].emit('click'))
  await main().getByRole('button', { name: 'Lembretes', exact: true, pressed: true }).waitFor()
  await click('Concluir')
  await w.locator('.status-bar .reminder-status').waitFor({ state: 'hidden' })
  await click('Ler nota')
  assert.equal(await editor().locator('textarea').inputValue(), note)
  await shot('editor-small')
  await click('Remover lembrete 1', editor())
  await save()
  await click('Todos')
  await query().fill('8614')
  assert.equal(await saved.locator('tbody tr').count(), 1)
  assert.equal(await app.evaluate(() => globalThis.alerts.length), 1)
  if (process.env.NIFRS_OLD_DB) {
    await app.close()
    app = undefined
    await start(process.env.NIFRS_OLD_DB)
    await nav('Acompanhar')
    await click('Avisos')
    await main()
      .getByText(/Fora do plano atual/)
      .waitFor()
    await query().fill('8614')
    await click('Ler nota')
    assert.equal(await editor().locator('textarea').inputValue(), note)
    await click('Limpar nota', editor())
    await save()
    assert.equal((await list()).length, 1)
  }
  assert.deepEqual(faults, [])
  console.log('OK · Favoritos, notas privadas, lembretes, retoma, histórico, PRR e reinício.')
} finally {
  await app?.close()
  await rm(dir, { recursive: true, force: true })
}
