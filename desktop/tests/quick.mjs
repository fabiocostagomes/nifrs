import { _electron } from 'playwright-core'
import { constants, copyFile, mkdtemp, mkdir, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import assert from 'node:assert/strict'
import electron from 'electron'

// Edição de dezembro de 2026. Perfil e base exclusivos deste ensaio.
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/pesquisa-'))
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
          'nav,.status-bar,.quick-find,.quick-entry,.quick-find footer,main:not([hidden]),main:not([hidden]) :is(.toolbar,.top,.project-results,.project-footer),dialog[open] article:not([hidden])',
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
  const quick = w.getByRole('dialog', { name: 'Pesquisa rápida' })
  const input = quick.getByRole('combobox')
  const rows = quick.getByRole('option')
  const trigger = button('Pesquisa rápida', w.locator('.status-bar'))
  const shortcut = process.platform === 'darwin' ? 'Meta+Shift+k' : 'Control+Shift+k'
  async function find(value) {
    await w.keyboard.press(shortcut)
    await input.waitFor()
    assert.equal(await input.inputValue(), '')
    assert.ok(await input.evaluate((el) => document.activeElement === el))
    await input.fill(value)
  }
  async function back() {
    await w.keyboard.press('Escape')
    await dialog.waitFor({ state: 'hidden' })
    assert.equal(await main.locator('input[data-search]').inputValue(), '8614')
  }
  await nav('Avisos previstos')
  await main.locator('input[data-search]').fill('8614')
  await main.getByRole('button', { name: /Beneficiários recorrentes.*9 de 22/ }).waitFor()
  await trigger.click()
  await input.waitFor()
  await shot('quick-guide')
  await w.keyboard.press('Escape')
  await find('PT 502 286 296')
  await w.keyboard.press('Enter')
  await dialog.getByText('NIF 502286296', { exact: true }).waitFor()
  await w.keyboard.press(shortcut)
  assert.equal(await quick.count(), 0)
  await back()
  await find('universidade')
  await rows.nth(2).waitFor()
  await quick.getByText('Nome partilhado · Confirma o NIF').first().waitFor()
  await shot('quick-name')
  await input.press('ArrowDown')
  assert.equal(await input.getAttribute('aria-activedescendant'), 'quick-hit-1')
  await input.press('ArrowUp')
  assert.equal(await input.getAttribute('aria-activedescendant'), 'quick-hit-0')
  await input.fill('8614')
  await rows.filter({ hasText: '8614' }).click()
  await dialog.locator('.dialog-title').filter({ hasText: 'Aviso previsto' }).waitFor()
  await back()
  await find('215123140')
  await quick.getByText(/só está disponível para entidades coletivas/).waitFor()
  assert.equal(await rows.count(), 0)
  assert.ok(!(await quick.innerText()).includes('215123140'))
  await input.fill('502286297')
  await quick.getByText(/dígito de controlo/).waitFor()
  await input.fill('MPr-2024-5')
  await rows.filter({ hasText: 'MPr-2024-5' }).first().waitFor()
  assert.ok((await rows.first().innerText()).includes('MPr-2024-5'))
  await input.press('Enter')
  await button('Ver operações deste aviso', dialog).waitFor()
  await back()
  await find('01/C15-i05/2021.P25')
  await rows.filter({ hasText: '01/C15-i05/2021.P25' }).waitFor()
  await shot('quick-prr')
  await w.keyboard.press('Enter')
  await dialog.locator('.operation-detail').waitFor()
  await back()
  await find('nerlei')
  await rows.first().waitFor()
  await input.fill('#10657232')
  await w.keyboard.press('Enter')
  await dialog.getByText(/Histórico do contrato #10657232/).waitFor()
  await back()
  await find('#365197')
  await rows.filter({ hasText: 'Anúncio' }).click()
  await button('Ver contrato deste anúncio', dialog).click()
  await main.getByText('BASE · Contrato 10657232', { exact: true }).waitFor()
  await nav('Avisos previstos')
  assert.equal(await main.locator('input[data-search]').inputValue(), '8614')
  await find('COMPETE2030-FEDER-03125600')
  await input.press('Enter')
  await dialog.getByRole('table', { name: 'Valores individuais por participante' }).waitFor()
  await back()
  await find('universidade')
  await button('Ver mais em Entidades', quick).click()
  await main.locator('.entity-results tbody tr').first().waitFor()
  assert.equal(await main.locator('input[data-search]').inputValue(), 'universidade')
  assert.ok((await main.locator('.entity-results tbody tr').count()) > 5)
  await nav('Avisos previstos')
  assert.equal(await main.locator('input[data-search]').inputValue(), '8614')
  assert.deepEqual(errors, [])
  console.log(
    'OK · Pesquisa rápida, validação, avisos, operações, contratos e conservação dos filtros.',
  )
} finally {
  await app?.close()
  await rm(work, { recursive: true, force: true })
}
