import { _electron } from 'playwright-core'
import { constants, copyFile, mkdir, mkdtemp, readFile, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import assert from 'node:assert/strict'
import electron from 'electron'

// Clonar também a base pública para nunca criar um .watch.sqlite no perfil real.
assert.ok(process.env.NIFRS_DB)
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/cruzamentos-'))
const database = join(work, 'teste.sqlite')
const faults = []
const nif = '502286296'
let app
try {
  await copyFile(process.env.NIFRS_DB, database, constants.COPYFILE_FICLONE)
  const executable = process.argv[2]
  app = await _electron.launch({
    executablePath: executable ? resolve(executable) : electron,
    args: [
      ...(executable ? [] : ['.']),
      '--disable-gpu',
      '--ozone-platform=headless',
      '--user-data-dir=' + work,
      '--db=' + database,
    ],
  })
  assert.equal(await app.evaluate(({ app }) => app.getPath('userData')), work)
  const w = await app.firstWindow()
  w.setDefaultTimeout(15000)
  w.on('pageerror', (e) => faults.push(e.message))
  w.on('console', (e) => {
    if (e.type() === 'error') faults.push(e.text())
  })
  await w.context().setOffline(true)
  const size = async (width, height) =>
    app.evaluate(
      ({ BrowserWindow }, [x, y]) => BrowserWindow.getAllWindows()[0].setSize(x, y),
      [width, height],
    )
  await size(1246, 754)
  const shot = async (label) => {
    await w.evaluate(() => document.fonts.ready)
    if (process.env.NIFRS_SHOTS)
      await w.screenshot({ path: join(process.env.NIFRS_SHOTS, label + '.png') })
    const overflow = await w.evaluate(() =>
      [
        ...document.querySelectorAll(
          'main:not([hidden]), .toolbar, .top, .match-content, .record-dialog article, .tabs, .paste-list, .crossings, .crossings td, .inspector',
        ),
      ]
        .filter((el) => el.clientWidth && el.scrollWidth > el.clientWidth + 1)
        .map((el) => el.className),
    )
    assert.deepEqual(overflow, [], label)
  }
  const main = w.locator('main:visible')
  const dialog = w.locator('.record-dialog[open]')
  const detail = dialog.locator('article:visible')
  const table = main.locator('.crossings')
  const button = (name, root = main) => root.getByRole('button', { name, exact: true })
  const nav = (name) => button(name, w.locator('nav')).click()
  const paste = w.locator('.paste-list[open]')
  const search = main.locator('input[data-search]')
  await search.waitFor()
  await w.keyboard.press('ControlOrMeta+k')
  await main.locator('input[data-search]:focus').waitFor()
  await search.fill('universidade')
  const picked = main.locator('.entity-results tr[aria-selected=true]')
  await picked.waitFor()
  await search.press('ArrowDown')
  const second = main.locator('.entity-results tbody tr').nth(1)
  assert.equal(await search.getAttribute('aria-activedescendant'), await second.getAttribute('id'))
  const secondNif = (await second.locator('.nif').innerText()).trim()
  assert.ok((await second.innerText()).includes('Mesmo nome em'))
  await shot('keyboard')
  await search.press('Enter')
  await detail.getByText('NIF ' + secondNif, { exact: true }).waitFor()
  await w.keyboard.press('Escape')
  await dialog.waitFor({ state: 'hidden' })
  assert.ok(await search.evaluate((e) => document.activeElement === e))
  assert.equal(await search.inputValue(), 'universidade')
  await search.press('ArrowUp')
  assert.equal(
    await search.getAttribute('aria-activedescendant'),
    await main.locator('.entity-results tbody tr').first().getAttribute('id'),
  )
  await search.fill('PT 502 286 296')
  await search.press('Enter')
  await detail.getByText('NIF ' + nif, { exact: true }).waitFor()
  await w.keyboard.press('Escape')
  await dialog.waitFor({ state: 'hidden' })
  await search.fill('500330212')
  await search.press('Enter')
  await search.fill('NERLEI')
  await picked.getByText('NERLEI', { exact: true }).waitFor()
  assert.equal(await dialog.count(), 0)
  await search.press('Escape')
  assert.equal(await search.inputValue(), '')
  await nav('Acompanhar')
  await button('Cruzamentos').click()
  await button('Colar NIFs').click()
  await paste
    .locator('textarea')
    .fill('NIF\nPT 502 286 296\n500330212\n508085888\n502286296\n599999993\n215123140\nabc')
  await button('Cruzar lista', paste).click()
  await table.waitFor()
  assert.equal(await table.locator('tbody').count(), 3)
  assert.equal(await table.locator('tbody tr').count(), 4)
  assert.deepEqual(await w.evaluate(() => window.nifrs.watchList()), [])
  const summary = await main.locator('.list-info').innerText()
  for (const field of [
    'Repetidos',
    'Inválidos',
    'Sem registo na base',
    'Excluídos por privacidade',
  ])
    assert.ok(summary.includes(field + ' 1'))
  assert.ok(!(await w.locator('body').innerText()).includes('215123140'))
  await shot('portfolio')
  await size(1020, 680)
  await shot('portfolio-small')
  await main.locator('.portfolio-missing summary').click()
  await main.locator('.portfolio-missing').getByText('508085888').waitFor()
  await main.getByLabel('Filtrar cruzamentos').selectOption('recurring')
  assert.equal(await table.locator('tbody').count(), 1)
  assert.equal(await table.locator('tbody tr').count(), 2)
  await search.fill('PT 502 286 296')
  assert.equal(await table.locator('tbody tr').count(), 1)
  await button('Adicionar aos favoritos', table).click()
  await button('Adicionar nota privada', table).click()
  const editor = w.locator('.notice-editor[open]')
  await editor.locator('textarea').fill('Nota confidencial da lista')
  await button('Guardar', editor).click()
  await editor.waitFor({ state: 'hidden' })
  const csv = join(work, 'incentivos.csv')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, csv)
  await button('Exportar CSV').click()
  await main.getByText('CSV guardado com 2 participações.').waitFor()
  const text = await readFile(csv, 'utf8')
  assert.equal(text.trim().split('\r\n').length, 3)
  for (const code of ['MPr-2024-5', 'MPr-2025-14', nif, '8614', '2026-09-14', '2026-12-15'])
    assert.ok(text.includes(code))
  for (const field of [
    '500330212',
    '508085888',
    'Nota confidencial',
    '215123140',
    'MPr-2023',
    '8541',
  ])
    assert.ok(!text.includes(field))
  const destination = async (file) =>
    app.evaluate(({ dialog }, filePath) => {
      dialog.showSaveDialog = async () => ({ canceled: false, filePath })
    }, file)
  const report = join(work, 'oportunidades.html')
  await destination(report)
  await button('Relatório').click()
  await main.getByText(/Relatório HTML guardado/).waitFor()
  const html = await readFile(report, 'utf8')
  for (const field of [
    'NERLEI',
    nif,
    'MPr-2024-5',
    'MPr-2025-14',
    '8614',
    '412',
    '699',
    'Portugal 2030',
    'Início previsto',
  ])
    assert.ok(html.includes(field), field)
  for (const hidden of [
    '500330212',
    '508085888',
    '215123140',
    'Cefamol',
    'MPr-2023',
    'Nota confidencial',
    '<script',
    '<img',
    'file://',
  ])
    assert.ok(!html.includes(hidden), hidden)
  // Abrir o documento como uma página local isolada e verificar a impressão A4.
  const rendered = await app.evaluate(
    async ({ BrowserWindow }, [path, pdf]) => {
      const report = new BrowserWindow({
        show: false,
        webPreferences: { sandbox: true, nodeIntegration: false, contextIsolation: true },
      })
      try {
        await report.loadFile(path)
        report.setContentSize(880, 660)
        await report.webContents.executeJavaScript(
          'document.fonts.ready.then(()=>new Promise(resolve=>requestAnimationFrame(()=>resolve(true))))',
        )
        const result = await report.webContents.executeJavaScript(`({
        rows:[...document.querySelectorAll('tbody')].map(e=>e.rows.length),
        links:[...document.links].map(a=>a.hostname),
        external:performance.getEntriesByType('resource').length,
        overflow:document.documentElement.clientWidth>0 && document.documentElement.scrollWidth<=document.documentElement.clientWidth+1 ? false : [
          document.documentElement.clientWidth,document.documentElement.scrollWidth,...[...document.querySelectorAll('body *')].filter(e=>e.getBoundingClientRect().right>innerWidth).slice(0,5).map(e=>e.tagName)]
      })`)
        const data = await report.webContents.printToPDF({
          pageSize: 'A4',
          printBackground: true,
          preferCSSPageSize: true,
        })
        if (pdf) process.getBuiltinModule('fs').writeFileSync(pdf, data)
        return { ...result, signature: data.subarray(0, 5).toString() }
      } finally {
        report.destroy()
      }
    },
    [report, process.env.NIFRS_SHOTS ? join(process.env.NIFRS_SHOTS, 'aviso-8614.pdf') : null],
  )
  assert.deepEqual(rendered, {
    rows: [2, 2],
    links: ['portugal2030.pt', 'portugal2030.pt'],
    external: 0,
    overflow: false,
    signature: '%PDF-',
  })
  const calendar = join(work, 'datas.ics')
  await destination(calendar)
  await button('Exportar datas previstas').click()
  await main.getByText(/Calendário guardado · 2 datas/).waitFor()
  const events = (await readFile(calendar, 'utf8')).replaceAll('\r\n ', '')
  for (const field of ['20270104', '20271230', '8614', 'TENTATIVE', 'TRANSPARENT'])
    assert.ok(events.includes(field), field)
  for (const hidden of [nif, 'NERLEI', 'Cefamol', 'Nota confidencial', 'VALARM'])
    assert.ok(!events.includes(hidden))
  await button('NERLEI', table).click()
  await button('Avisos', dialog).click()
  await detail.locator('.crossings').waitFor()
  assert.equal(await detail.locator('.crossings tbody').count(), 3)
  await shot('profile-forecasts-small')
  await size(1246, 754)
  await shot('profile-forecasts')
  await button('Adicionar à comparação · ' + nif, detail).click()
  await button('Acompanhar', detail).click()
  await button('A acompanhar', detail).waitFor()
  await detail
    .locator('.cross-title .record-link')
    .filter({ hasText: 'Internacionalização' })
    .click()
  await detail.getByText('ID 8614').waitFor()
  await button('Retirar dos favoritos', detail).waitFor()
  await detail.locator('.recurring-link:enabled').waitFor()
  await shot('linked-notice')
  await button('Voltar', dialog).click()
  await button('MPr-2024-5 · 1 operação', detail).click()
  await detail.getByRole('table', { name: 'Entidades beneficiárias do aviso' }).waitFor()
  await w.keyboard.press('Escape')
  await detail.locator('.crossings').waitFor()
  await button('Fechar', dialog).click()
  assert.equal(await search.inputValue(), 'PT 502 286 296')
  await main.getByLabel('Origem dos NIFs').selectOption('watched')
  await table.waitFor()
  assert.equal(await table.locator('tbody').count(), 3)
  await nav('Comparar')
  await search.fill('500330212')
  await search.press('Enter')
  const approval = main.locator('.compare-grid tr').filter({ hasText: 'Portugal 2030 · aprovado' })
  await approval.locator('meter').first().waitFor()
  assert.equal(await approval.locator('meter').count(), 2)
  await shot('comparison-sources')
  await approval.locator('.source-origin').click()
  assert.equal(await main.locator('tbody tr').count(), 1)
  await button('pt2030_entidades').click()
  await main
    .locator('.source-details')
    .getByText(/Incorporada em/)
    .waitFor()
  await button('Repor').click()
  await search.fill('eu_fts_2025')
  await main.getByText('18 dez 2026').first().waitFor()
  await nav('Comparar')
  await button('Cruzar avisos').click()
  await table.waitFor()
  assert.equal(await main.getByLabel('Origem dos NIFs').inputValue(), 'comparison')
  assert.equal(await table.locator('tbody').count(), 3)
  await main.locator('.match-heading .source-origin').click()
  assert.equal(await search.inputValue(), 'pt2030')
  await button('pt2030_plano').click()
  await main.locator('.source-details').waitFor()
  await shot('plan-sources')
  await main.getByLabel('Estado das fontes').selectOption('warnings')
  const status = await w.evaluate(() => window.nifrs.status())
  if (status.warnings.some((msg) => msg.startsWith('pt2030_plano ')))
    await button('pt2030_plano').waitFor()
  await nav('Acompanhar')
  await main.getByLabel('Origem dos NIFs').selectOption('temporary')
  await button('Limpar lista').click()
  assert.equal(await main.locator('option[value=temporary]').count(), 0)
  await button('Colar NIFs').click()
  await paste.locator('textarea').fill('508085888')
  await button('Cruzar lista', paste).click()
  await main.getByText(/Sem participação identificada em edições/).waitFor()
  await nav('Fontes e dados')
  await button('Reler base').click()
  await w.locator('nav button[aria-current=page]').getByText('Visão geral').waitFor()
  await nav('Acompanhar')
  await button('Cruzamentos').click()
  await table.waitFor()
  assert.equal(await main.locator('option[value=temporary]').count(), 0)
  assert.equal((await w.evaluate(() => window.nifrs.watchList())).length, 1)
  // Preparar outra edição sem competir com as leituras em curso na janela.
  const partial = join(work, 'parcial.sqlite')
  await copyFile(process.env.NIFRS_DB, partial, constants.COPYFILE_FICLONE)
  const clone = new DatabaseSync(partial)
  try {
    clone.exec("DELETE FROM fontes_sync WHERE fonte='pt2030_entidades'")
  } finally {
    clone.close()
  }
  await app.evaluate(({ dialog }, path) => {
    dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [path] })
  }, partial)
  await nav('Fontes e dados')
  await button('Escolher base').click()
  await w.locator('nav button[aria-current=page]').getByText('Visão geral').waitFor()
  assert.equal((await w.evaluate(() => window.nifrs.status())).db_path, partial)
  await nav('Acompanhar')
  await button('Cruzamentos').click()
  await main.getByText(/O cruzamento precisa do plano/).waitFor()
  assert.ok(await button('Colar NIFs').isDisabled())
  assert.equal((await w.evaluate(() => window.nifrs.watchList())).length, 0)
  await nav('Comparar')
  for (const id of [nif, '500330212']) {
    await search.fill(id)
    await button('Adicionar à comparação · ' + id).click()
  }
  await button('Ver seleção (2)').click()
  await approval.getByText('Fonte ausente').waitFor()
  assert.equal(await approval.getByText('Sem fonte').count(), 2)
  assert.equal(await approval.locator('meter').count(), 0)
  await shot('missing-source')
  assert.deepEqual(faults, [])
  console.log('OK · NIF, lista temporária, favoritos, histórico, acompanhamento, comparação e CSV.')
} finally {
  await app?.close()
  await rm(work, { recursive: true, force: true })
}
