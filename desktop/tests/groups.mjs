import { _electron } from 'playwright-core'
import { constants, copyFile, readFile, mkdtemp, mkdir, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import assert from 'node:assert/strict'
import electron from 'electron'

// Edição de dezembro de 2026. Perfil e base exclusivos deste ensaio.
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/grupos-'))
const db = join(work, 'fonte.sqlite')
const executable = process.argv[2]

const errors = []
let app
try {
  await copyFile(process.env.NIFRS_DB, db, constants.COPYFILE_FICLONE)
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
  const dialog = w.locator('dialog[open]').last()
  const button = (name, root = main) => root.getByRole('button', { name, exact: true }).first()
  const nav = (name) => button(name, w.locator('nav')).click()
  async function shot(label) {
    await w.evaluate(() => document.fonts.ready)
    const overflow = await w.evaluate(() =>
      [
        ...document.querySelectorAll(
          'nav,.status-bar,.group-heading,.group-summary,.group-filters,.group-grid,main:not([hidden]),main:not([hidden]) :is(.toolbar,.top,.group-title,.group-pages),dialog[open] article:not([hidden])',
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
  await nav('Concelhos')
  const search = main.locator('input[data-search]')
  await main.locator('tbody tr').first().waitFor()
  assert.equal(await main.locator('tbody tr').count(), 308)
  await search.fill('sao roque do pico')
  await main.getByText('São Roque do Pico', { exact: true }).waitFor()
  await search.fill('Porto')
  await button('Consultar').click()
  await button('Explorar entidades').waitFor()
  await shot('group-region')
  await main.getByTitle('Ver entidades em 62', { exact: true }).click()
  const status = main.locator('.group-summary [role="status"]')
  const table = main.getByRole('table', { name: 'Entidades do grupo' })
  await table.getByText('Porto', { exact: true }).first().waitFor()
  assert.match(await status.textContent(), /^93 de 1671 entidades/)
  await shot('group-municipality')
  assert.equal(await table.locator('tbody tr').count(), 50)
  await button('Mais entidades do grupo').click()
  assert.equal(await table.locator('tbody tr').count(), 43)
  const out = join(work, 'grupo.csv')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, out)
  await button('CSV').click()
  await main.getByText('CSV guardado · 93 entidades.').waitFor()
  const all = await readFile(out, 'utf8')
  assert.equal(all.trim().split('\n').length, 94)
  assert.ok(all.includes('PT/MAR 2020 · quota estimada'))
  await main.getByLabel('Fonte dos valores').selectOption('pt2030')
  await status.filter({ hasText: '18 de 1671 entidades' }).waitFor()
  assert.match((await status.textContent()).replace(/\s/g, ''), /15236520,21€/)
  assert.equal(await table.locator('tbody tr').count(), 18)
  assert.ok(
    await table.locator('tbody td:nth-child(4)').evaluateAll((cells) =>
      cells.every((el) => {
        const r = document.createRange()
        r.selectNodeContents(el)
        return r.getClientRects().length === 1
      }),
    ),
  )
  await shot('group-funded')
  await button('CSV').click()
  await main.getByText('CSV guardado · 18 entidades.').waitFor()
  const funded = await readFile(out, 'utf8')
  const sum = funded
    .trim()
    .split('\n')
    .slice(1)
    .reduce((total, row) => total + Number(row.split(';').at(-2).replace(',', '.')), 0)
  assert.ok(Math.abs(sum - 15236520.210991) < 0.00001)
  assert.equal(funded.trim().split('\n').length, 19)
  assert.ok(funded.includes('Portugal 2030 · aprovado') && !funded.includes('PRR'))
  await table.locator('tbody .record-link').first().click()
  await button('Fundos', dialog).click()
  await button('Fechar', dialog).click()
  await button('Guardar em carteira').click()
  await dialog.getByLabel('Nome da carteira').fill('Tecnologia · Porto')
  await button('Guardar carteira', dialog).click()
  await button('Abrir carteira Tecnologia · Porto').waitFor()
  const books = await w.evaluate(() => window.nifrs.books())
  assert.equal(books.length, 1)
  assert.equal(books[0].size, 18)
  await button('Repor').click()
  await status.filter({ hasText: '1671 de 1671 entidades' }).waitFor()
  await main.getByLabel('Sem CAE').check()
  assert.equal(await table.getByText('62010', { exact: true }).count(), 0)
  await nav('Setores')
  await search.fill('62')
  await button('Consultar').click()
  await button('Explorar entidades').click()
  await table.waitFor()
  assert.ok(await button('Guardar em carteira').isDisabled())
  await main.getByLabel('Concelho da entidade').selectOption('Porto')
  await main.getByLabel('Fonte dos valores').selectOption('pt2030')
  await status.filter({ hasText: '18 de 1045 entidades' }).waitFor()
  await button('CSV').click()
  await main.getByText('CSV guardado · 18 entidades.').waitFor()
  assert.equal(await readFile(out, 'utf8'), funded)
  await shot('group-activity')
  await button('Retrato').click()
  await button('Explorar entidades').waitFor()
  assert.deepEqual(errors, [])
  console.log(
    'OK · Concelhos, CAE, fontes, dois caminhos equivalentes, carteira e CSV de todas as páginas.',
  )
} finally {
  await app?.close()
  await rm(work, { recursive: true, force: true })
}
