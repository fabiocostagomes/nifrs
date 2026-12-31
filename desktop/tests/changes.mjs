import { DatabaseSync } from 'node:sqlite'
import { _electron } from 'playwright-core'
import { constants, copyFile, readFile, mkdtemp, mkdir, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import assert from 'node:assert/strict'
import electron from 'electron'

// Edição de dezembro de 2026. Perfil e base exclusivos deste ensaio.
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/alteracoes-'))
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
          'nav,.status-bar,.history-tools,.history-filters,.history-count,.change,main:not([hidden]),main:not([hidden]) :is(.toolbar,.top,.change-info,.change-list),dialog[open] article:not([hidden])',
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
  await w.locator('nav').getByRole('button', { name: 'Acompanhar', exact: true }).waitFor()
  await w.evaluate(async () => {
    await window.nifrs.follow('502286296')
    await window.nifrs.follow('500330212')
  })
  // Dados de ensaio na cópia temporária do histórico. A operação existe na edição pública.
  const history = new DatabaseSync(db + '.watch.sqlite')
  try {
    history.exec(`
      BEGIN;
      WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i+1 FROM n WHERE i<201)
      INSERT INTO changes(nif,source,item,detected_at,current)
      SELECT '502286296','prr',i,strftime('%Y-%m-%dT%H:%M:%SZ','now'),
             '[{"contratado":245,"pago":120},{"contratado":95,"pago":40}]' FROM n;
      INSERT INTO changes(nif,source,item,detected_at,snapshot,previous,current)
      VALUES ('500330212','base','10657232',strftime('%Y-%m-%dT%H:%M:%SZ','now'),NULL,NULL,
              '[{"preco":73445,"adjudicante":1}]'),
             ('502286296','pt2030','["COMPETE2030-FEDER-03125600","Entidade"]',
              strftime('%Y-%m-%dT%H:%M:%SZ','now'),'2026-12-27T21:35:10+00:00',
              '[{"aprovado":159821.04,"pago":5}]','[{"aprovado":159821.04,"pago":8.21}]');
      COMMIT;
    `)
  } finally {
    history.close()
  }
  await nav('Acompanhar')
  await button('Alterações').click()
  await main.getByText('203 alterações · 2 entidades').waitFor()
  assert.equal(await main.locator('.change').count(), 50)
  await main.locator('.change summary').first().click()
  await main.getByText(/\+3,21/).waitFor()
  await shot('change-overview')
  await main.getByRole('button', { name: 'COMPETE2030-FEDER-03125600' }).click()
  await dialog
    .locator('.participants tr[data-origin="true"]')
    .getByText(/502286296/)
    .first()
    .waitFor()
  await w.keyboard.press('Escape')
  await dialog.waitFor({ state: 'hidden' })
  await main.getByLabel('Fonte da alteração').selectOption('prr')
  await main.getByText('201 alterações · 1 entidade', { exact: true }).waitFor()
  await main.locator('.change summary').first().click()
  const first = main.locator('.change tbody tr').first()
  await first.getByText(/245,00/).waitFor()
  await first.getByText(/120,00/).waitFor()
  await shot('change-lines')
  for (let i = 1; i <= 4; i++) {
    await button('Mais alterações').click()
    await main.getByText(50 * i + 1 + '–' + Math.min(50 * i + 50, 201) + ' de 201').waitFor()
  }
  assert.equal(await main.locator('.change').count(), 1)
  assert.ok(await button('Mais alterações').isDisabled())
  const output = join(work, 'resumo.csv')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, output)
  await button('Resumo CSV').click()
  await main.getByText('Resumo guardado · 201 alterações.').waitFor()
  const csv = await readFile(output, 'utf8')
  assert.equal(csv.trim().split('\n').length, 2)
  assert.ok(csv.includes('"201";"30";"0,00"'))
  assert.ok(!/500330212|contratado|COMPETE2030/.test(csv))
  const minimum = main.getByLabel('Montante de referência mínimo')
  await minimum.fill('245,01')
  await main.getByText('Sem novidades detetadas neste período.').waitFor()
  await minimum.fill('245,00')
  await main.getByText('1–50 de 201').waitFor()
  await minimum.fill('-1')
  await main.getByText(/Indica um montante positivo/).waitFor()
  assert.ok(await button('Resumo CSV').isDisabled())
  await button('Limpar filtros').click()
  await main.getByText('203 alterações · 2 entidades').waitFor()
  await main.getByLabel('Tipo de alteração').selectOption('purchase')
  await main.getByText('1 alteração · 1 entidade', { exact: true }).waitFor()
  await main.locator('.change summary').first().click()
  await button('Contrato #10657232').waitFor()
  await button('Entidades').click()
  await button('Ver alterações de 502286296').click()
  await main.getByText('202 alterações · 1 entidade').waitFor()
  assert.equal(await main.getByLabel('Entidade acompanhada').inputValue(), '502286296')
  await main.getByLabel('Fonte da alteração').selectOption('pt2030')
  await main.getByText('1 alteração · 1 entidade', { exact: true }).waitFor()
  await main.locator('.change summary').first().click()
  await main.getByText(/\+3,21/).waitFor()
  await shot('change-filtered')
  assert.deepEqual(errors, [])
  console.log('OK · Alterações, filtros, agrupamento por parcela, navegação e resumo CSV completo.')
} finally {
  await app?.close()
  await rm(work, { recursive: true, force: true })
}
