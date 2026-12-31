import { _electron } from 'playwright-core'
import { constants, copyFile, readFile, mkdtemp, mkdir, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import assert from 'node:assert/strict'
import electron from 'electron'

// Edição de dezembro de 2026. Perfil e base exclusivos deste ensaio.
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/avisos-'))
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
  const button = (name, root = main) => root.getByRole('button', { name, exact: true }).first()
  const nav = (name) => button(name, w.locator('nav')).click()
  async function shot(label) {
    await w.evaluate(() => document.fonts.ready)
    const overflow = await w.evaluate(() =>
      [
        ...document.querySelectorAll(
          'nav,.status-bar,main:not([hidden]),main:not([hidden]) :is(.toolbar,.top,.approval-head,.comparisons-bar),dialog[open] article:not([hidden]),dialog[open] .compare-call-actions,dialog[open] .participation-groups',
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
  await nav('Aprovações')
  const search = main.locator('input[data-search]')
  const detail = w.locator('dialog[open]').last()
  const view = detail.locator('article:not([hidden])')
  const report = view.locator('.recurrence')
  const rows = report.locator('tbody tr')
  const click = (code) => button(code).click()
  const file = join(work, 'beneficiarios.csv')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, file)
  const save = async () => {
    await button('Exportar beneficiários em CSV', report).click()
    await report.getByText(/CSV guardado/).waitFor()
    return (await readFile(file, 'utf8')).trim().split('\r\n')
  }
  await button('Comparar avisos').click()
  await search.fill('MPr-2024-5')
  await click('MPr-2024-5')
  await main.getByText(/Seleciona outro aviso do mesmo fundo/).waitFor()
  await search.fill('C06-i02')
  assert.equal(await main.locator('tbody tr').count(), 0)
  await search.fill('MPr-2025-14')
  await shot('pair-select')
  await click('MPr-2025-14')
  await report.getByRole('button', { name: /Nos dois avisos 9/ }).waitFor()
  assert.equal(await rows.count(), 9)
  await button('Montantes', report).click()
  await report.getByText(/A fonte regista 0/).waitFor()
  await shot('pair-values')
  const csv = await save()
  assert.equal(csv.length, 10)
  assert.match(
    csv.find((s) => s.includes('502286296')),
    /;2;1;2981628,36;1;0$/,
  )
  await button('Guardar em carteira', report).click()
  await detail.getByLabel('Nome da carteira').fill('Nove em comum')
  await button('Guardar carteira', detail).click()
  await button('Abrir carteira Nove em comum', report).waitFor()
  assert.equal((await w.evaluate(() => window.nifrs.books()))[0].size, 9)
  await report.getByRole('textbox').fill('502286296')
  await button('Ver operações de 502286296 em MPr-2024-5', report).click()
  await main.getByText('COMPETE2030-FEDER-01474900', { exact: false }).first().waitFor()
  await nav('Aprovações')
  if (await button('Terminar comparação').isVisible()) await button('Terminar comparação').click()
  await search.fill('01/C06-i02/2022')
  await click('01/C06-i02/2022')
  const page = view.getByLabel('Página de beneficiários')
  await page.waitFor()
  await page.selectOption('231')
  assert.equal(
    await view.getByLabel('Entidades beneficiárias do aviso').locator('tbody tr').count(),
    8,
  )
  await view.locator('.related-calls summary').click()
  await button('Comparar com 03/C06-i02/2023', view).click()
  await report.getByRole('button', { name: /Nos dois avisos 1795/ }).waitFor()
  assert.equal(await rows.count(), 50)
  assert.ok(await button('Guardar em carteira', report).isDisabled())
  await shot('pair-prr')
  await button('Página seguinte de beneficiários', report).click()
  assert.equal(await page.inputValue(), '1')
  await page.selectOption('35')
  assert.equal(await rows.count(), 45)
  const common = await save()
  assert.equal(common.length, 1796)
  assert.ok(common[0].includes('contratado como beneficiário final'))
  await report.getByRole('button', { name: /Todas/ }).click()
  assert.equal(await page.inputValue(), '0')
  await page.selectOption('348')
  assert.equal(await rows.count(), 30)
  const all = await save()
  assert.equal(all.length, 17431)
  assert.equal(new Set(all.slice(1).map((s) => s.slice(1, 10))).size, 17430)
  assert.ok(!all.join('\n').includes('Nove em comum'))
  await report.getByRole('textbox').fill(all.at(-1).slice(1, 10))
  assert.equal(await rows.count(), 1)
  await button('Voltar', detail).click()
  assert.equal(await page.inputValue(), '231')
  await button('Fechar', detail).click()
  assert.deepEqual(errors, [])
  console.log(
    'OK · Comparação manual, beneficiários, carteira, operações, PRR e exportações completas.',
  )
} finally {
  await app?.close()
  await rm(work, { recursive: true, force: true })
}
