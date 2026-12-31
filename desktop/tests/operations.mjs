import { _electron } from 'playwright-core'
import { constants, copyFile, mkdtemp, mkdir, readFile, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import assert from 'node:assert/strict'
import electron from 'electron'

// Edição de dezembro de 2026. Perfil e exportações exclusivos deste ensaio.
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/operacoes-'))
const db = join(work, 'fonte.sqlite')
const executable = process.argv[2]
const csv = join(work, 'operacoes.csv')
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
  const rows = main.locator('.project-results tbody tr')
  const search = main.locator('input[data-search]')
  const nif = main.getByLabel('NIF da entidade', { exact: true })
  const summary = main.locator('.project-summary')
  const info = dialog.locator('article:visible')
  const check = async (n, price) => {
    await summary.waitFor()
    const label = (await summary.innerText()).replace(/\s/g, '')
    assert.ok(label.startsWith(String(n) + 'operaç'), label)
    if (price) assert.ok(label.includes(price), label)
    assert.equal(await rows.count(), Math.min(n, 100))
  }
  async function shot(label) {
    await w.evaluate(() => document.fonts.ready)
    const overflow = await w.evaluate(() =>
      [
        ...document.querySelectorAll(
          'nav,main:not([hidden]),main:not([hidden]) :is(.toolbar,.top,.project-results,.project-footer),dialog[open] article:not([hidden])',
        ),
      ]
        .filter((el) => el.clientWidth && el.scrollWidth > el.clientWidth + 1)
        .map((el) => el.className),
    )
    assert.deepEqual(overflow, [], label)
    if (process.env.NIFRS_SHOTS)
      await w.screenshot({ path: join(process.env.NIFRS_SHOTS, label + '.png') })
  }
  await app.evaluate(({ BrowserWindow, dialog }, filePath) => {
    BrowserWindow.getAllWindows()[0].setContentSize(1020, 680)
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, csv)
  await nav('Operações')
  await check(27001)
  await button('Seguinte').click()
  await main.getByText(/Registos 101–200/).waitFor()
  await shot('operations-list')
  await nif.fill('PT 502 286 296')
  await check(15, '11807599,98')
  await button('Conclusões').click()
  const dates = main.getByRole('group', { name: 'Filtrar conclusões' })
  const phase = dates.getByLabel('Conclusão', { exact: true })
  await check(14)
  await dates.getByLabel('Conclusão desde').fill('2026-12-30')
  await check(13)
  assert.ok((await rows.first().innerText()).includes('PESSOAS-FSE+-01226400'))
  await dates.getByLabel('Conclusão até').fill('2027-01-31')
  await check(1)
  await shot('op-forecast')
  const agenda = join(work, 'conclusoes.ics')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, agenda)
  await button('Exportar').click()
  await button('Guardar calendário', dialog).click()
  await dialog.getByText('Calendário guardado com 1 evento.').waitFor()
  await shot('op-calendar')
  await button('Voltar', dialog).click()
  const events = (await readFile(agenda, 'utf8')).replaceAll('\r\n ', '')
  assert.equal(events.match(/BEGIN:VEVENT/g).length, 1)
  assert.ok(events.includes('DTSTART;VALUE=DATE:20270131'))
  assert.ok(events.includes('PESSOAS-FSE+-01226400'))
  assert.doesNotMatch(events, /502286296|NERLEI|VALARM/)
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, csv)
  await dates.getByLabel('Conclusão até').fill('2025-01-01')
  await main.getByText(/data final é anterior/).waitFor()
  await button('Limpar datas', dates).click()
  await phase.selectOption('registered')
  await check(1)
  await phase.selectOption('review')
  await main.getByText(/Sem operações para estes filtros/).waitFor()
  await nif.fill('')
  await check(4209)
  await search.fill('#COMPETE2030-FEDER-00009900')
  await check(1)
  await rows.first().click()
  await dialog.getByText(/A previsão de conclusão antecede o início registado/).waitFor()
  await shot('op-check-date')
  await w.keyboard.press('Escape')
  await button('Repor').click()
  await nif.fill('502286296')
  await check(15)
  await button('Abrir operação COMPETE2030-FEDER-03125600').click()
  await info.locator('.participants').waitFor()
  await button('Aviso COMPETE2030-2025-4', info).click()
  await button('Ver operações de 502286296 neste aviso', info).click()
  await summary.waitFor()
  assert.equal(await nif.inputValue(), '502286296')
  await button('Aviso COMPETE2030-2025-4').waitFor()
  await shot('operations-entity-call')
  await button('Retirar filtro de aviso').click()
  await check(15)
  await button('Exportar CSV').click()
  await button('Guardar CSV', dialog).click()
  await dialog.getByText(/CSV guardado com 15/).waitFor()
  const saved = await readFile(csv, 'utf8')
  const lines = saved.trimEnd().split('\r\n')
  assert.equal(lines.length, 16)
  assert.ok(
    lines
      .slice(1)
      .every((row) => row.includes('502286296') && row.includes('Participação individual')),
  )
  const consortium = lines.find((line) => line.includes('COMPETE2030-FEDER-03125600'))
  assert.match(consortium, /159821,044518/)
  assert.doesNotMatch(consortium, /793550,37/)
  await button('Voltar', dialog).click()
  await button('PT e MAR 2020').click()
  await check(28, '14441510,74')
  await rows.first().click()
  await info.getByText(/As quotas são estimativas/).waitFor()
  await shot('operation-pt2020')
  await w.keyboard.press('Escape')
  await button('PRR').click()
  await check(5, '2130925,87')
  await shot('operations-prr')
  await button('Repor').click()
  await search.fill('#01/C15-i05/2021.P25')
  await check(1, '8310150,68')
  await rows.first().click()
  await info.getByRole('table', { name: 'Valores individuais por participante' }).waitFor()
  assert.equal(
    await info
      .locator('.participants tbody tr')
      .filter({ hasText: 'Beneficiário Final' })
      .getByText('13', { exact: true })
      .count(),
    1,
  )
  await shot('operation-prr')
  await button('Aviso 01/C15-i05/2021', info).click()
  await button('Ver operações deste aviso', info).click()
  await check(6, '38382562,27')
  await shot('operations-prr-call')
  await nav('Aprovações')
  await search.fill('29/C02-i01/2026')
  await main.locator('tbody tr').filter({ hasText: '29/C02-i01/2026' }).first().click()
  await info.getByText('Distribuição, execução e atividades').click()
  await info.getByText('Com atividade identificada em 0 de 42 operações.').waitFor()
  await shot('activities-missing')
  await button('Ver operações sem atividade identificada', info).click()
  await check(42)
  await button('Retirar filtro de atividade').click()
  await check(42)
  await nav('Aprovações')
  await search.fill('MPr-2024-5')
  await main.locator('tbody tr').filter({ hasText: 'MPr-2024-5' }).first().click()
  await info.getByText('Distribuição, execução e atividades').click()
  await button('Ver operações da CAE 08', info).scrollIntoViewIfNeeded()
  await shot('activities-pt2030')
  await button('Ver operações da CAE 08', info).click()
  await check(3)
  await button('Aviso MPr-2024-5').click()
  await button('Ver operações deste aviso', info).click()
  await check(21, '32088229,71')
  await shot('operations-call')
  await button('Retirar filtro de aviso').click()
  await check(27001)
  await main.getByLabel('Estado da operação', { exact: true }).selectOption('Concluída')
  await summary.waitFor()
  assert.ok((await rows.allInnerTexts()).every((s) => s.includes('Concluída')))
  await button('PRR').click()
  await check(422032)
  await button('Exportar CSV').click()
  await button('Guardar CSV', dialog).click()
  await button('Cancelar exportação', dialog).click()
  await dialog.getByText('Exportação cancelada.').waitFor()
  assert.equal(await readFile(csv, 'utf8'), saved)
  await button('Voltar', dialog).click()
  await nav('Entidades')
  await search.fill('510265600')
  await main.locator('tbody .record-link').first().click()
  await button('Fundos', info).click()
  const coverage = info.getByText(
    'Estimativas em 105/105 operações para o aprovado e 104/105 para o executado.',
  )
  await coverage.scrollIntoViewIfNeeded()
  const earlier = info.getByRole('table', { name: 'Participações no Portugal 2020 e MAR 2020' })
  await earlier.getByText('Parte estimada').waitFor()
  assert.ok((await earlier.locator('tbody tr').count()) > 0)
  await shot('profile-quota')
  await button('Fechar', dialog).click()
  await search.fill('502286296')
  await main.locator('tbody .record-link').first().click()
  await button('Fundos', info).click()
  await button('Ver projetos como Beneficiário Final', info).click()
  await check(5)
  assert.equal(await nif.inputValue(), '502286296')
  assert.deepEqual(errors, [])
  console.log('OK · Operações, quotas individuais, avisos, PRR, filtros, retorno e CSV completo.')
} finally {
  await app?.close().catch(() => {})
  await rm(work, { recursive: true, force: true })
}
