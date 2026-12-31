import { _electron } from 'playwright-core'
import { constants, copyFile, readFile, mkdtemp, mkdir, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import assert from 'node:assert/strict'
import electron from 'electron'
import { DatabaseSync } from 'node:sqlite'

// Edição de dezembro de 2026. Perfil e base exclusivos deste ensaio.
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/propostas-'))
const db = join(work, 'fonte.sqlite')
const executable = process.argv[2]

const errors = []
let app
try {
  await copyFile(process.env.NIFRS_DB, db, constants.COPYFILE_FICLONE)
  const source = new DatabaseSync(db, { readOnly: true })
  const linked = !!source
    .prepare("SELECT 1 FROM sqlite_schema WHERE name='base_anuncios_relacoes' AND type='view'")
    .get()
  source.close()
  app = await _electron.launch({
    executablePath: executable ? resolve(executable) : electron,
    env: { ...process.env, HOME: work },
    args: [
      ...(executable ? [] : ['.']),
      '--disable-gpu',
      '--ozone-platform=headless',
      '--user-data-dir=' + work,
      '--db=' + db,
    ],
    timeout: 25000,
  })
  const w = await app.firstWindow()
  w.setDefaultTimeout(20000)
  w.on('pageerror', (e) => errors.push(e.message))
  w.on('console', (e) => {
    if (e.type() === 'error') errors.push(e.text())
  })
  await w.context().setOffline(true)
  const main = w.locator('main:visible')
  const button = (name, root = main) => root.getByRole('button', { name, exact: true }).first()
  const nav = (name) => button(name, w.locator('nav')).click()
  async function shot(label) {
    await w.evaluate(() => document.fonts.ready)
    const overflow = await w.evaluate(() =>
      [
        ...document.querySelectorAll(
          'nav,.status-bar,main:not([hidden]),main:not([hidden]) :is(.toolbar,.top,.deadline-tools),dialog[open] article:not([hidden])',
        ),
      ]
        .filter((el) => el.clientWidth && el.scrollWidth > el.clientWidth + 1)
        .map((el) => el.className),
    )
    assert.deepEqual(overflow, [], label)
    if (process.env.NIFRS_SHOTS)
      await w.screenshot({ path: join(process.env.NIFRS_SHOTS, label + '.png') })
  }

  await app.evaluate(({ BrowserWindow }) =>
    BrowserWindow.getAllWindows()[0].setContentSize(1020, 680),
  )
  await nav('Carteiras')
  await button('Nova carteira').click()
  const modal = w.locator('dialog[open]').last()
  await modal.getByLabel('Nome da carteira').fill('Compradores privados')
  await modal.getByLabel('NIFs a acrescentar').fill('500900469,508142156,509540716')
  await button('Adicionar NIFs', modal).click()
  await modal.getByText(/Adicionadas 3/).waitFor()
  await button('Guardar carteira', modal).click()
  await button('Contratação').click()
  await button('Compras').click()
  await button('Ver anúncios').waitFor()
  await shot('proposal-buyers')
  await button('Ver anúncios').click()
  const from = main.getByLabel('De', { exact: true })
  const to = main.getByLabel('até', { exact: true })
  const kind = main.getByRole('combobox', { name: 'Tipo de ato' })
  const due = main.getByRole('combobox', { name: 'Estado do prazo para propostas' })
  await from.fill('2026-12-31')
  await to.fill('')
  const totals = async (pattern) => {
    await button('Totais').click()
    await modal.getByRole('table', { name: 'Totais anuais' }).waitFor()
    assert.match((await modal.locator('h2').innerText()).replace(/\s/g, ''), pattern)
  }
  async function save(file, label, feedback) {
    const dest = join(work, file)
    await app.evaluate(({ dialog }, filePath) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath })
    }, dest)
    await button(label, modal).click()
    await modal.getByText(feedback).waitFor()
    const content = await readFile(dest, 'utf8')
    assert.doesNotMatch(content, /Compradores privados/)
    return content
  }
  const close = () => w.keyboard.press('Escape')
  await button('Ver procedimento').waitFor()
  const trail = main.getByRole('combobox', { name: 'Relação entre atos' })
  if (linked) await trail.waitFor()
  else assert.equal(await trail.count(), 0)
  await shot('proposal-book')
  await totals(/^73anúncios/)
  await shot('proposal-totals')
  const eligible = linked ? 69 : 73
  if (linked) await modal.getByText(/O calendário exclui 4/).waitFor()
  const calendar = await save(
    'prazos.ics',
    'Guardar calendário',
    new RegExp('Calendário guardado · ' + eligible + ' datas'),
  )
  assert.equal(calendar.match(/BEGIN:VEVENT/g)?.length, eligible)
  assert.equal(new Set(calendar.match(/UID:[^\r]+/g)).size, eligible)
  assert.doesNotMatch(calendar, /500900469|508142156|509540716|VALARM|€/)
  const csv = await save('propostas.csv', 'Exportar CSV', /CSV guardado com 73 registos/)
  assert.equal(csv.trim().split(/\r?\n/).length, 74)
  assert.match(csv, /N.º do anúncio.*Ato.*Publicação.*Prazo/)
  await close()
  await to.fill('2027-01-31')
  await totals(/^32anúncios/)
  await close()
  await button('Retirar filtro de carteira').click()
  await to.fill('')
  await totals(/^856anúncios/)
  await close()
  if (linked) {
    await trail.selectOption('earlier')
    await totals(/^43anúncios/)
    assert.equal(await button('Guardar calendário', modal).count(), 0)
    await close()
    await trail.selectOption('current')
    await totals(/^813anúncios/)
    await close()
    await trail.selectOption('all')
  }
  await kind.selectOption('change')
  await totals(/^149anúncios/)
  await close()
  await shot('proposal-changes')
  await kind.selectOption('all')
  await due.selectOption('review')
  assert.equal(await from.inputValue(), '')
  await totals(/^208anúncios/)
  assert.equal(await button('Guardar calendário', modal).count(), 0)
  await close()
  await shot('proposal-review')
  await due.selectOption('missing')
  assert.equal(await from.isDisabled(), true)
  await totals(/^1285anúncios/)
  assert.equal(await button('Guardar calendário', modal).count(), 0)
  await close()
  await due.selectOption('all')
  const search = main.locator('input[data-search]')
  await search.fill('#423530')
  await main.locator('.contract-info').getByText('BASE · Anúncio 423530', { exact: true }).waitFor()
  await button('Ver procedimento').click()
  if (linked) {
    const chain = modal.getByRole('table', { name: 'Atos ligados por referência' })
    await chain.waitFor()
    assert.equal(await chain.locator('tbody tr').count(), 2)
    assert.match(await chain.innerText(), /08 set 2029/)
    assert.match(await chain.innerText(), /08 out 2029/)
    assert.match(await chain.innerText(), /\+30 dias/)
    await shot('proposal-chain')
    await button('#420979', modal).click()
    await main
      .locator('.contract-info')
      .getByText('BASE · Anúncio 420979', { exact: true })
      .waitFor()
    await button('Consultar atos').click()
    await button('#423530', modal).waitFor()
    await close()
    await search.fill('#378392')
    await main
      .locator('.contract-info')
      .getByText('BASE · Anúncio 378392', { exact: true })
      .waitFor()
    await button('Ver procedimento').click()
    await modal.getByText(/Ligação a confirmar/).waitFor()
    assert.equal(await chain.count(), 0)
    await close()
    await search.fill('#452220')
    await main
      .locator('.contract-info')
      .getByText('BASE · Anúncio 452220', { exact: true })
      .waitFor()
    await button('Ver procedimento').click()
    await chain.waitFor()
    assert.equal(await chain.locator('tbody tr').count(), 19)
    await chain.locator('tbody tr').last().scrollIntoViewIfNeeded()
    await shot('proposal-many')
  } else await modal.getByText(/Esta edição não inclui referências a atos anteriores/).waitFor()
  await close()
  await button('A terminar').click()
  await from.fill('2027-01-05')
  await to.fill('2027-01-05')
  await main.locator('input[data-search]').fill('#10437231')
  await main.getByRole('combobox', { name: 'Prazo para estimar o fim' }).selectOption('latest')
  await main
    .locator('.contract-info')
    .getByText('BASE · Contrato 10437231', { exact: true })
    .waitFor()
  await totals(/^1contrato/)
  const changed = await save('fim.ics', 'Guardar calendário', /Calendário guardado · 1 data\./)
  assert.match(changed, /DTSTART;VALUE=DATE:20270105/)
  assert.match(changed, /#10437231/)
  assert.deepEqual(errors, [])
  console.log('OK · Compradores em carteira, tipos de ato, prazos, CSV e calendários BASE.')
} finally {
  await app?.close()
  await rm(work, { recursive: true, force: true })
}
