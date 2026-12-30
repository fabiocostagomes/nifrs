import { _electron } from 'playwright-core'
import { constants, copyFile, readFile, mkdtemp, mkdir, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import assert from 'node:assert/strict'
import electron from 'electron'

// Edição de dezembro de 2026. Perfil e base exclusivos deste ensaio.
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/comparacao-'))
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
          'nav,.status-bar,main:not([hidden]),main:not([hidden]) :is(.toolbar,.top,.comparison-tools),dialog[open] article:not([hidden])',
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
  await nav('Comparar')
  const search = main.locator('input[data-search]')
  const ids = ['502790024', '504527380', '503933813', '502286296']
  for (const id of ids) {
    await search.fill(id)
    await button('Adicionar à comparação · ' + id).click()
  }
  await search.fill('')
  const table = main.locator('.compare-grid')
  await table.getByText('0 de 4 com valor', { exact: true }).waitFor()
  await table.getByText('52 de 53 com valor', { exact: true }).waitFor()
  await table.getByText('44 de 53 com valor', { exact: true }).waitFor()
  const prices = table.locator('tr').filter({ hasText: 'Anúncios · preço base' })
  assert.match((await prices.textContent()).replace(/\s/g, ''), /1394de1402comvalor/)
  assert.match(await prices.locator('td').nth(1).textContent(), /Sem valor/)
  await main.getByLabel('Entidade de referência').selectOption(ids[1])
  await shot('comparison-small')
  const scroll = main.locator('.page-scroll:has(table.compare-grid)')
  await scroll.evaluate((el) => (el.scrollLeft = el.scrollWidth))
  await shot('comparison-pinned')
  const [label, ref, last] = await table
    .locator('thead th')
    .evaluateAll((cells) =>
      [cells[0], cells[1], cells.at(-1)].map((c) => c.getBoundingClientRect().toJSON()),
    )
  assert.ok(Math.abs(label.right - ref.left) <= 1 && ref.right < last.left && last.right < 1020)
  await scroll.evaluate((el) => (el.scrollLeft = 0))
  const out = join(work, 'comparacao.html')
  const csv = join(work, 'comparacao.csv')
  const ready = async (file) =>
    app.evaluate(({ dialog }, filePath) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath })
    }, file)
  const save = () => button('Exportar comparação').click()
  await ready(out)
  await save()
  await main.getByText('Comparação guardada.').waitFor()
  const html = await readFile(out, 'utf8')
  assert.equal((html.match(/<article>/g) ?? []).length, 2)
  assert.equal(html.split('Ref. · ' + ids[1]).length, 3)
  assert.equal(html.split(ids[3]).length, 2)
  assert.match(html, /52 de 53 com valor/)
  assert.doesNotMatch(html, /<script|file:\/\/|fonte\.sqlite/)
  await ready(csv)
  await main.getByLabel('Formato da comparação').selectOption('csv')
  await save()
  await w.waitForFunction(() =>
    document.querySelector('.feedback')?.innerText.includes('Comparação guardada.'),
  )
  const lines = (await readFile(csv, 'utf8')).trim().split('\r\n')
  assert.equal(lines.length, 45)
  assert.ok(lines[1].startsWith('"' + ids[1] + '"'))
  assert.match(
    lines.find((s) => s.includes(ids[0]) && s.includes('base_anuncios_preco_base_eur')),
    /;4;4;;"Sem valor"$/,
  )
  assert.match(
    lines.find((s) => s.includes(ids[1]) && s.includes('eu_fts_consumido_eur')),
    /;53;9;[\d,]+;"Parcial"$/,
  )
  const stale = await w.evaluate(async (ids) => {
    const data = await window.nifrs.compare(ids)
    data[0].summary.nome_principal = 'Alterada'
    try {
      await window.nifrs.exportComparison(data, (await window.nifrs.status()).built_at, 'csv')
      return false
    } catch (e) {
      return String(e).includes('A comparação mudou')
    }
  }, ids)
  assert.ok(stale)
  await app.evaluate(({ BrowserWindow }) =>
    BrowserWindow.getAllWindows()[0].setContentSize(1246, 754),
  )
  await shot('comparison-large')
  const dialog = w.locator('dialog[open]').last()
  await table.locator('thead .record-link').first().click()
  await button('Fundos', dialog).click()
  await dialog.getByText(/44 de 53 com valor/).waitFor()
  await dialog.getByText(/52 de 53 com valor/).waitFor()
  await w.keyboard.press('Escape')
  await table.locator('thead .record-link').nth(1).click()
  await button('Contratos', dialog).click()
  await button('Anúncios', dialog).click()
  await dialog.getByText(/0 de 4 com valor/).waitFor()
  assert.deepEqual(errors, [])
  console.log(
    'OK · Comparação, referência, fichas, preços em falta, montantes parciais, HTML e CSV.',
  )
} finally {
  await app?.close()
  await rm(work, { recursive: true, force: true })
}
