import { _electron } from 'playwright-core'
import { constants, copyFile, mkdir, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import assert from 'node:assert/strict'
import electron from 'electron'
import { DatabaseSync } from 'node:sqlite'

// Esta prova usa dados da edição portuguesa de dezembro de 2026.
// Nunca subscrever entidades, mudar preferências ou exportar para a base do utilizador.
assert.ok(process.env.NIFRS_DB, 'Define NIFRS_DB com uma base completa.')
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/teste-'))
const database = join(work, 'teste.sqlite')
const linux = process.platform === 'linux'
const current = join(work, '.local/state/omarchy/current')
const colors = join(current, 'theme/colors.toml')
const night = 'background = "#091729"\nforeground = "#f3ead9"\naccent = "#ff933d"'
const faults = []
let app
try {
  await copyFile(process.env.NIFRS_DB, database, constants.COPYFILE_FICLONE)
  // A DGAL e a APA são importadas à parte e têm formatos próprios.
  const extra = new DatabaseSync(database + '.indicators.sqlite')
  extra.exec(`
    CREATE TABLE editions(source TEXT PRIMARY KEY, edition TEXT, url TEXT);
    CREATE TABLE indicators(source TEXT, nif TEXT, payload TEXT, PRIMARY KEY(source, nif));
    INSERT INTO editions VALUES ('apa','ensaio',''),('dgal','ensaio','');
    INSERT INTO indicators VALUES
      ('apa','508085888','{"registos":["PT00001"]}'),
      ('dgal','508085888','{"data":"2025-12-31","prazo_medio_dias":17}');
  `)
  extra.close()
  // Simular trocas de paleta apenas na pasta pessoal temporária do teste.
  if (linux) {
    await mkdir(join(current, 'theme'), { recursive: true })
    await writeFile(join(current, 'theme.name'), 'noite-de-teste')
    await writeFile(colors, night)
  }
  const executable = process.argv[2]
  app = await _electron.launch({
    executablePath: executable ? resolve(executable) : electron,
    env: linux ? { ...process.env, HOME: work } : process.env,
    args: [
      ...(executable ? [] : ['.']),
      '--disable-gpu',
      '--ozone-platform=headless',
      '--user-data-dir=' + work,
      '--db=' + database,
    ],
    timeout: 25000,
  })
  const w = await app.firstWindow()
  w.setDefaultTimeout(15000)
  w.on('pageerror', (e) => {
    faults.push(e.message)
    console.error(e.message)
  })
  w.on('console', (e) => {
    if (e.type() === 'error') faults.push(e.text())
  })
  await w.context().setOffline(true)
  const main = w.locator('main:visible')
  const search = main.locator('input[data-search]')
  const dialog = w.locator('dialog[open]')
  const nav = (name) => w.locator('nav').getByRole('button', { name, exact: true }).click()
  const button = (name, root = main) => root.getByRole('button', { name, exact: true }).first()
  const profile = async (nif) => {
    await search.fill(nif)
    await main.locator('tbody .record-link').first().click()
    await dialog.getByText('NIF ' + nif, { exact: true }).waitFor()
  }
  const shot = async (label) => {
    await w.evaluate(() => document.fonts.ready)
    const lettering = await w.evaluate(() => {
      const family = getComputedStyle(document.documentElement).fontFamily
      const sample = document.querySelectorAll(
        'nav .nav-item, main:not([hidden]) :is(h1, input, select, .leader, td), .status-bar, #theme-menu button, dialog[open] :is(h2, td)',
      )
      return {
        bundled: Array.from(document.fonts).some(
          (f) => f.status === 'loaded' && f.family.includes('JetBrains Mono'),
        ),
        different: [...sample]
          .filter((e) => e.clientWidth && getComputedStyle(e).fontFamily !== family)
          .map((e) => e.tagName),
      }
    })
    assert.deepEqual(lettering, { bundled: true, different: [] }, label)
    const errors = await w.evaluate(() =>
      [
        ...document.querySelectorAll(
          'nav,main:not([hidden]),main:not([hidden]) .top,.record-dialog article:not([hidden]),.inspector,.toolbar,.contract-totals,.totals-body',
        ),
      ]
        .filter((el) => el.clientWidth && el.scrollWidth > el.clientWidth + 1)
        .map((el) => el.className),
    )
    assert.deepEqual(errors, [], label)
    if (process.env.NIFRS_SHOTS)
      await w.screenshot({ path: join(process.env.NIFRS_SHOTS, label + '.png') })
  }
  const db = await w.evaluate(() => window.nifrs.status())
  assert.equal(db.db_path, database)
  assert.equal(await w.evaluate(() => window.nifrs.linux), linux)
  const settings = w.getByRole('button', { name: 'Definições' })
  const menu = w.getByRole('menu', { name: 'Cores da aplicação' })
  const theme = (name) => menu.getByRole('menuitemradio', { name, exact: true })
  const themeShortcut = process.platform === 'darwin' ? 'Meta+,' : 'Control+,'
  const defaultMode = linux ? 'Omarchy' : 'Sistema'
  const background = () =>
    w.evaluate(() => getComputedStyle(document.documentElement).backgroundColor)
  const checkTheme = async (stored, applied = stored) => {
    await menu.waitFor({ state: 'hidden' })
    await w.locator('html[data-theme=' + applied + ']').waitFor()
    assert.equal(await w.evaluate(() => localStorage.getItem('appearance')), stored)
  }
  await main.locator('.plot button:not(:disabled)').last().waitFor()
  await main.locator('.leader').first().waitFor()
  await shot('home-min')
  assert.equal(await menu.isVisible(), false)
  // Exercitar cliques reais no ícone e nas margens, antes ignorados pelo seletor nativo.
  await settings.click()
  await theme(defaultMode).waitFor()
  assert.equal(await theme('Omarchy').isVisible(), linux)
  if (linux) assert.match(await theme('Omarchy').innerText(), /Noite De Teste/)
  assert.equal(await theme(defaultMode).getAttribute('aria-checked'), 'true')
  await shot('theme-menu')
  await w.keyboard.press('Escape')
  await menu.waitFor({ state: 'hidden' })
  await nav('Recolher barra lateral')
  await settings.click({ position: { x: 2, y: 2 } })
  await theme('Claro').click({ position: { x: 3, y: 7 } })
  await checkTheme('light')
  const light = await background()
  await shot('light-min')
  await w.keyboard.press(themeShortcut)
  await menu.locator('[aria-checked=true]:focus').waitFor()
  await w.keyboard.press('ArrowDown')
  await w.keyboard.press('Enter')
  await checkTheme('dark')
  assert.notEqual(await background(), light)
  await shot('dark-min')
  await w.reload()
  await settings.waitFor()
  await checkTheme('dark')
  await settings.click()
  assert.equal(await theme('Escuro').getAttribute('aria-checked'), 'true')
  await main.locator('h1').click()
  await checkTheme('dark')
  await nav('Mostrar barra lateral')
  await w.emulateMedia({ colorScheme: 'light' })
  await settings.click()
  await theme('Sistema').click()
  await checkTheme('system', 'light')
  await w.emulateMedia({ colorScheme: 'dark' })
  await checkTheme('system', 'dark')
  if (linux) {
    const refocus = () => w.evaluate(() => window.dispatchEvent(new Event('focus')))
    const expectBackground = (color) =>
      w.waitForFunction(
        (bg) => document.documentElement.style.getPropertyValue('--bg') === bg,
        color,
      )
    await settings.click()
    await theme('Omarchy').click()
    await expectBackground('#091729')
    await checkTheme('omarchy', 'dark')
    await writeFile(colors, 'background = "#fffefa"\nforeground = "#142832"\naccent = "#006956"')
    await refocus()
    await expectBackground('#fffefa')
    await checkTheme('omarchy', 'light')
    await shot('omarchy-light')
    await rm(colors)
    await refocus()
    await expectBackground('')
    await checkTheme('omarchy', 'dark')
    await settings.click()
    assert.equal(await theme('Omarchy').count(), 0)
    assert.equal(await theme('Sistema').getAttribute('aria-checked'), 'true')
    await w.keyboard.press('Escape')
    await writeFile(colors, night)
    await refocus()
    await expectBackground('#091729')
    await checkTheme('omarchy', 'dark')
  }
  await w.emulateMedia({ colorScheme: null })
  await button('Contratos', main.locator('.trend')).click()
  await main.locator('.plot button:not(:disabled)').last().click()
  await main.locator('.contract-info h2').waitFor()
  assert.match(await main.getByLabel('De', { exact: true }).inputValue(), /\d{4}-\d{2}-01/)
  const firstContract = await main.locator('.contract-info .eyebrow').innerText()
  await button('Seguinte').click()
  await main.getByText('Registos 101–200').waitFor()
  assert.notEqual(await main.locator('.contract-info .eyebrow').innerText(), firstContract)
  await button('Anterior').click()
  await main.getByText('Registos 1–100').waitFor()
  assert.equal(await main.locator('.contract-info .eyebrow').innerText(), firstContract)
  await search.fill('#10657232')
  await button('Procurar #10657232 sem os outros filtros').click()
  await button('Ver histórico').click()
  await dialog.getByRole('table', { name: 'Modificações do contrato' }).waitFor()
  assert.equal(await dialog.locator('tbody').first().locator('tr').count(), 2)
  assert.match(
    (await dialog.locator('tfoot').innerText()).replace(/\s/g, ''),
    /\+32920,00€\+15dias/,
  )
  await dialog.getByText('28.A/C09-i01.04/2024').waitFor()
  await shot('base-history')
  await button('C09-i01.04', dialog).click()
  await dialog.locator('.operation-detail .eyebrow').filter({ hasText: 'C09-i01.04' }).waitFor()
  assert.equal(await dialog.count(), 1)
  await w.keyboard.press('Escape')
  await dialog.waitFor({ state: 'hidden' })
  await button('Ver histórico').click()
  await button('Anúncio 287/2024', dialog).click()
  await main.getByText('BASE · Anúncio 365197', { exact: true }).waitFor()
  await button('Ver procedimento').click()
  await button('Ver contrato deste anúncio', dialog).waitFor()
  await shot('base-notice')
  await button('Ver contrato deste anúncio', dialog).click()
  await main.getByText('BASE · Contrato 10657232', { exact: true }).waitFor()
  await button('Totais').click()
  await dialog.getByRole('table', { name: 'Totais anuais' }).waitFor()
  assert.match(await dialog.innerText(), /Anúncio #365197/)
  await w.keyboard.press('Escape')
  await button('Retirar filtro de anúncio').click()
  await button('A terminar').click()
  await main.locator('.contract-info .caution').waitFor()
  await shot('ending')
  const term = main.getByRole('combobox', { name: 'Prazo para estimar o fim' })
  assert.equal(await term.inputValue(), 'initial')
  await main.getByLabel('De', { exact: true }).fill('2027-01-05')
  await main.getByLabel('até', { exact: true }).fill('2027-01-05')
  await search.fill('#10437231')
  await main.getByText('Sem registos para estes filtros.').waitFor()
  await term.selectOption('latest')
  const estimate = main.locator('.contract-info')
  await estimate.getByText('BASE · Contrato 10437231', { exact: true }).waitFor()
  assert.match((await estimate.innerText()).replace(/\s/g, ''), /1096dias/)
  await estimate.getByText('05 jan 2026', { exact: true }).waitFor()
  await estimate.getByText('05 jan 2027', { exact: true }).waitFor()
  await estimate.getByText('30 dez 2025', { exact: true }).waitFor()
  await shot('ending-latest')
  await button('Ver histórico').click()
  await dialog.getByText('Prazo de 30 dez 2025 · 05 jan 2027').waitFor()
  await shot('ending-history')
  await w.keyboard.press('Escape')
  await term.selectOption('changed')
  await button('Totais').click()
  await dialog.getByRole('table', { name: 'Totais anuais' }).waitFor()
  assert.match(await dialog.innerText(), /Só prazos alterados/)
  assert.equal(await dialog.locator('tbody tr').count(), 1)
  await w.keyboard.press('Escape')
  await button('Repor').click()
  assert.equal(await term.inputValue(), 'initial')

  await button('Anúncios').click()
  await main.getByLabel('De', { exact: true }).fill('2026-01-01')
  await main.locator('.party .record-link').first().click()
  await dialog.locator('article:visible h2').waitFor()
  await w.keyboard.press('Escape')
  // Ver os dois lados de uma relação, seguir a seleção até a todos os anos
  // e garantir que as exportações incluem mais do que a primeira página.
  await nav('Entidades')
  await profile('502286296')
  await button('Fundos', dialog).click()
  await button('COMPETE2030-FEDER-03125600', dialog).click()
  const opSheet = dialog.locator('article:visible .operation-detail')
  const people = opSheet.getByRole('table', { name: 'Valores individuais por participante' })
  await people.waitFor()
  assert.equal(await people.locator('tbody tr').count(), 7)
  assert.match((await opSheet.locator('.stats').innerText()).replace(/\s/g, ''), /793550,37/)
  assert.match(
    (await people.locator('tr[data-origin=true]').innerText()).replace(/\s/g, ''),
    /159821,04/,
  )
  await shot('operation-pt2030')
  await opSheet.getByLabel('NIF, nome ou papel').fill('PT 502 286 296')
  assert.equal(await people.locator('tbody tr').count(), 1)
  const participations = join(work, 'participacoes.csv')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, participations)
  await button('Exportar CSV', opSheet).click()
  await opSheet.getByText('Participações guardadas em CSV.').waitFor()
  const parts = (await readFile(participations, 'utf8')).trim().split('\r\n')
  assert.equal(parts.length, 2)
  assert.match(parts[1], /502286296/)
  assert.match(parts[1], /159821,044518/)
  assert.doesNotMatch(parts[1], /793550/)
  await button('Aviso COMPETE2030-2025-4', opSheet).click()
  await dialog
    .locator('article:visible')
    .getByText(/Entidades beneficiárias/)
    .waitFor()
  await button('Voltar', dialog).click()
  assert.equal(await opSheet.getByLabel('NIF, nome ou papel').inputValue(), 'PT 502 286 296')
  // A partir da ficha de outro participante, a operação passa a destacar esse NIF.
  await opSheet.getByLabel('NIF, nome ou papel').fill('')
  const partner = people.locator('tbody tr:not([data-origin=true])').first()
  const partnerId = (await partner.innerText()).match(/\b\d{9}\b/)[0]
  await partner.getByRole('button').first().click()
  await dialog.locator('article:visible h2').waitFor()
  await button('Fundos', dialog.locator('article:visible')).click()
  await button('COMPETE2030-FEDER-03125600', dialog.locator('article:visible')).click()
  await people.waitFor()
  assert.match(await people.locator('tr[data-origin=true]').innerText(), new RegExp(partnerId))
  await button('Voltar', dialog).click()
  await button('Relações', dialog).click()
  await dialog.getByRole('button', { name: /Ver contratos com Ordem dos Contabilistas/ }).click()
  const buyer = main.getByLabel('NIF do comprador')
  const supplier = main.getByLabel('NIF do fornecedor')
  await main.locator('.contract-info h2').waitFor()
  assert.equal(await buyer.inputValue(), '503692310')
  assert.equal(await supplier.inputValue(), '502286296')
  assert.equal(await main.locator('.plan-row').count(), 2)
  await shot('shared-contracts')
  await button('Inverter papéis').click()
  await main.getByText('Sem registos para estes filtros.').waitFor()
  await button('Inverter papéis').click()
  await button('Totais').click()
  await dialog.getByRole('table', { name: 'Totais anuais' }).waitFor()
  assert.equal(await dialog.locator('tbody tr').count(), 2)
  assert.ok((await dialog.locator('h2').innerText()).replace(/\s/g, '').includes('19950,00'))
  await shot('shared-contract-totals')
  await button('2024', dialog).click()
  await main.locator('.contract-info h2').waitFor()
  assert.equal(await main.locator('.plan-row').count(), 1)
  await main.getByText('BASE · Contrato 10606738', { exact: true }).waitFor()
  await button('Repor').click()
  // Aguarda o resultado sem filtros. A pesquisa de Repor também é diferida.
  await main.locator('.contract-info h2').waitFor()
  const superseded = await w.evaluate(async () => {
    const filter = { mode: 'published', from: '', to: '', cpv: '', text: 'serviços' }
    const slow = window.nifrs.contracts(filter).then(
      () => 'done',
      (e) => e.message,
    )
    const results = await Promise.all([
      slow,
      window.nifrs.contracts({ ...filter, text: '#10606738' }),
      window.nifrs.contracts({ ...filter, mode: 'notices', text: '' }, 'agenda'),
    ])
    return [results[0], results[1][0].id, results[2].length]
  })
  assert.match(superseded[0], /Pesquisa substituída/)
  assert.deepEqual(superseded.slice(1), ['10606738', 101])
  await search.fill('PT 502 286 296')
  await main.locator('.contract-info h2').waitFor()
  assert.equal(await main.locator('.plan-row').count(), 2)
  await button('NERLEI').click()
  await button('Contratos', dialog).click()
  await button('Ver todos os contratos', dialog).click()
  assert.equal(await supplier.inputValue(), '502286296')
  assert.equal(await buyer.inputValue(), '')
  await buyer.fill('PT 500 051 070')
  await supplier.fill('')
  await main.locator('.contract-info h2').waitFor()
  await button('Seguinte').click()
  await main.getByText('Registos 101–200').waitFor()
  await button('Totais').click()
  const prices = dialog.getByRole('table', { name: 'Totais anuais' })
  await prices.waitFor()
  const totalRows = await prices.locator('tbody tr td:nth-child(2)').allTextContents()
  const expected = totalRows.reduce((n, x) => n + Number(x.replace(/\s/g, '')), 0)
  assert.ok(expected > 200)
  const contractsCsv = join(work, 'contratos.csv')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, contractsCsv)
  await button('Exportar CSV', dialog).click()
  await dialog.getByText(/CSV guardado com/).waitFor()
  const lines = (await readFile(contractsCsv, 'utf8')).trim().split('\r\n')
  assert.equal(lines.length, expected + 1)
  assert.equal(new Set(lines.slice(1).map((l) => l.split(';')[0])).size, expected)
  assert.ok(lines.slice(1).every((l) => l.includes('500051070')))
  await button('Fechar', dialog).click()
  await button('Repor').click()
  await button('Totais').click()
  await button('Exportar CSV', dialog).click()
  await button('Cancelar exportação', dialog).click()
  await dialog.getByText('Exportação cancelada.').waitFor()
  assert.equal((await readFile(contractsCsv, 'utf8')).trim(), lines.join('\r\n'))
  await button('Fechar', dialog).click()
  await nav('Entidades')
  await search.fill('')
  await nav('Visão geral')
  await w.keyboard.press(process.platform === 'darwin' ? 'Meta+k' : 'Control+k')
  await w.locator('main:visible input[data-search]:focus').waitFor()
  await profile('508085888')
  await button('Acompanhar', dialog).click()
  await button('A acompanhar', dialog).waitFor()
  await dialog.getByRole('button', { name: /Adicionar à comparação/ }).click()
  for (const [tab, check] of [
    ['Fundos', 'Fundos europeus de gestão direta · EU FTS'],
    ['Contratos', 'Contratos no período'],
    ['AT e IGF', 'Benefícios fiscais · AT'],
    ['Relações', 'Fornecedores'],
    ['Mercado', 'Principal contraparte'],
    ['Indicadores', 'ACSS ·'],
  ]) {
    await button(tab, dialog).click()
    await dialog.locator('article:visible').getByText(check).first().waitFor()
    await shot('profile-' + tab)
    if (tab === 'Indicadores') {
      const page = dialog.locator('article:visible')
      await page.getByText('PT00001', { exact: true }).waitFor()
      await page.getByText('Prazo médio de pagamento (dias)', { exact: true }).waitFor()
    }
    if (tab === 'Contratos') {
      await button('Análise', dialog).click()
      await dialog.getByText('Histórico do Portal BASE', { exact: true }).waitFor()
      await dialog.getByText('Concursos com um só concorrente', { exact: true }).waitFor()
      await shot('contract-analysis')
    }
  }
  const html = join(work, 'ficha.html')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, html)
  await dialog.getByLabel('Exportar dossiê').selectOption('html')
  await dialog.getByText('Dossiê guardado.').waitFor()
  assert.ok((await readFile(html, 'utf8')).includes('508085888'))
  await button('Fechar', dialog).click()
  await nav('Acompanhar')
  await main.getByText('508085888', { exact: true }).waitFor()
  await button('Alterações').click()
  await main.getByText('Sem novidades detetadas neste período.').waitFor()
  const sample = new DatabaseSync(database)
  try {
    sample.exec(
      "BEGIN; UPDATE entidades SET sede='Sede de teste' WHERE nif='508085888'; UPDATE meta SET value='2026-12-29T11:00:00Z' WHERE key='built_at'; COMMIT;",
    )
  } finally {
    sample.close()
  }
  await button('Sincronizar').click()
  await main.locator('.change summary').first().click()
  await main.locator('.change').getByText('Sede de teste', { exact: true }).waitFor()
  await main.locator('.change').getByText('Évora', { exact: true }).waitFor()
  await shot('change')
  await button('Entidades').click()
  await app.evaluate(({ dialog }) => {
    dialog.showMessageBox = async () => ({ response: 0 })
  })
  await button('Remover').click()
  await main.locator('button:enabled').filter({ hasText: 'Remover' }).waitFor()
  assert.equal((await w.evaluate(() => window.nifrs.watchList())).length, 1)
  await app.evaluate(({ dialog }) => {
    dialog.showMessageBox = async () => ({ response: 1 })
  })
  await button('Remover').click()
  await main.getByText('Ainda não acompanhas entidades').waitFor()
  await nav('Entidades')
  const csv = join(work, 'entrada.csv'),
    out = join(work, 'saida.csv')
  await writeFile(csv, 'nif\n500051070\n508085888\n')
  await app.evaluate(
    ({ dialog }, [path, filePath]) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [path] })
      dialog.showSaveDialog = async () => ({ canceled: false, filePath })
    },
    [csv, out],
  )
  await button('Enriquecer lista').click()
  await main.getByText('Lista enriquecida guardada em CSV.').waitFor()
  assert.ok((await readFile(out, 'utf8')).includes('500051070'))
  await main.getByLabel('Fonte da entidade').selectOption('prr')
  await search.fill('500051070')
  await main.getByRole('button', { name: /Adicionar à comparação/ }).click()
  await nav('Comparar')
  await main.locator('table.compare-grid').waitFor()
  assert.equal(await main.locator('thead th').count(), 3)
  const widths = await main
    .locator('table.compare-grid thead th:not(:first-child)')
    .evaluateAll((cells) => cells.map((c) => c.clientWidth))
  assert.ok(Math.max(...widths) - Math.min(...widths) <= 1)
  await shot('compare')
  await main.locator('.compare-grid th .record-link').first().click()
  await button('Contratos', dialog).click()
  const link = dialog.locator('.contract-number').first()
  const contract = (await link.textContent()).trim()
  await link.click()
  await main.getByText('BASE · Contrato ' + contract, { exact: true }).waitFor()
  assert.equal(await main.locator('.plan-row').count(), 1)
  await nav('Avisos previstos')
  await button('Filtros').click()
  await w.locator('select[name=history]').selectOption('comparable')
  await button('Aplicar filtros', dialog).click()
  await search.fill('8614')
  await main.getByRole('button', { name: /Beneficiários recorrentes.*9 de 22/ }).click()
  const report = dialog.locator('.recurrence')
  const rows = report.locator('tbody tr')
  assert.equal(await rows.count(), 9)
  const headers = await report.locator('th button').allTextContents()
  assert.deepEqual(
    headers.map((text) => text.trim()),
    ['MPr-2024-5', 'MPr-2025-14'],
  )
  await shot('beneficiarios-recorrentes')
  for (const [label, expected] of [
    [/Só 2024/, 5],
    [/Só 2025/, 8],
    [/Todas/, 22],
    [/Nas duas edições/, 9],
  ]) {
    await report.getByRole('button', { name: label }).click()
    assert.equal(await rows.count(), expected)
  }
  const find = report.getByRole('textbox')
  await find.fill('madeira e mobiliario')
  assert.equal(await rows.count(), 1)
  const cells = await rows.locator('td').allTextContents()
  assert.deepEqual(cells.slice(1, 4), ['500940495', '2', '2'])
  await find.fill('502286296')
  await button('NERLEI', report).click()
  await dialog.getByText('NIF 502286296', { exact: true }).waitFor()
  await button('Voltar', dialog).click()
  assert.equal(await find.inputValue(), '502286296')
  await button('MPr-2024-5', report).click()
  await dialog
    .getByRole('table', { name: 'Entidades beneficiárias do aviso' })
    .locator('tbody .record-link')
    .first()
    .waitFor()
  await w.keyboard.press('Escape')
  assert.equal(await find.inputValue(), '502286296')
  await button('Fechar', dialog).click()
  assert.equal(await search.inputValue(), '8614')
  await search.fill('8606')
  await main.getByRole('button', { name: /Beneficiários recorrentes.*0 de 12/ }).click()
  await report.getByText(/Não há NIFs em comum/).waitFor()
  assert.equal(await rows.count(), 12)
  await button('Fechar', dialog).click()
  await button('Limpar').click()
  await nav('Aprovações')
  await main.getByLabel('Fundo', { exact: true }).selectOption('prr')
  await search.fill('01/C05-i14.01/2025')
  await button('01/C05-i14.01/2025').click()
  await dialog
    .getByRole('table', { name: 'Entidades beneficiárias do aviso' })
    .locator('tbody .record-link')
    .first()
    .waitFor()
  await shot('prr')
  await w.keyboard.press('Escape')
  await nav('Setores')
  await search.fill('62')
  await button('Consultar').click()
  await main.getByText('Portugal · INE, CAE Rev. 3').waitFor()
  await shot('sector')
  await nav('Concelhos')
  await search.fill('Porto')
  await button('Consultar').click()
  await main.getByText('Finanças municipais · INE').waitFor()
  await shot('region')
  await nav('Rankings')
  for (const source of [
    'base',
    'prr',
    'bf',
    'igf',
    'base-mod',
    'base-anuncios',
    'pt2030',
    'pt2020',
    'eu-fts',
  ]) {
    await main.getByLabel('Fonte da classificação').selectOption(source)
    await main.locator('tbody .record-link').first().waitFor()
  }
  await nav('Fontes e dados')
  await search.fill('cordis')
  assert.equal(await main.locator('tbody tr').count(), 1)
  await button('Verificar base').click()
  await main.getByText(/Verificação local concluída/).waitFor()
  assert.deepEqual(faults, [])
  console.log(
    'OK · Temas, contratos, pesquisas, fichas, comparação, acompanhamento, dossiê, CSV, PRR, setores, concelhos, rankings e diagnóstico.',
  )
} finally {
  await app?.close()
  await rm(work, { recursive: true, force: true })
}
