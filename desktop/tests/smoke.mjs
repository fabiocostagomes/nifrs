import { _electron } from 'playwright-core'
import { mkdtemp, rm } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { tmpdir } from 'node:os'
import assert from 'node:assert/strict'
import electron from 'electron'

const profile = await mkdtemp(join(tmpdir(), 'nifrs-desktop-'))
const executable = process.argv[2]
const alternate = process.env.NIFRS_OLD_DB
const faults = []
let app
try {
  app = await _electron.launch({
    executablePath: executable ? resolve(executable) : electron,
    args: [
      ...(executable ? [] : ['.']),
      '--disable-gpu',
      '--ozone-platform=headless',
      '--user-data-dir=' + profile,
    ],
    timeout: 20000,
  })
  const w = await app.firstWindow()
  w.setDefaultTimeout(10000)
  w.on('pageerror', (e) => faults.push(e.message))
  w.on('console', (e) => {
    if (e.type() === 'error') faults.push(e.text())
  })
  await w.context().setOffline(true)
  const shot = async (label) => {
    assert.equal(await w.evaluate(() => document.documentElement.scrollWidth > innerWidth), false)
    if (process.env.NIFRS_SHOTS)
      await w.screenshot({ path: join(process.env.NIFRS_SHOTS, label + '.png') })
  }
  const button = (name) => w.getByRole('button', { name, exact: true }).first()
  const byText = (text) => w.getByText(text, { exact: true }).first()
  await button('Avisos previstos').click()
  await w.locator('main:visible .plan-row').first().waitFor()
  const result = await w.evaluate(async () => {
    const [plan, db] = await Promise.all([window.nifrs.plan(), window.nifrs.status()])
    return { plan, db, require: typeof window.require, online: navigator.onLine }
  })
  const { plan, db } = result
  assert.equal(result.require, 'undefined')
  assert.equal(result.online, false)
  assert.equal(await w.locator('main:visible .plan-row').count(), plan.total)
  await shot('initial')
  await button('Dotação').click()
  assert.ok(
    await w.locator('.bar span').evaluateAll((labels) =>
      labels.every((label) => {
        const box = label.getBoundingClientRect()
        const month = label.closest('.month').getBoundingClientRect()
        return box.x >= month.x && box.right <= month.right
      }),
    ),
  )
  await shot('budget')
  await button('Avisos').click()
  const month = w.locator('.month:not(:disabled)').first()
  await month.click()
  assert.equal(await month.getAttribute('aria-pressed'), 'true')
  await month.click()
  await w.getByLabel('Programa', { exact: true }).selectOption({ index: 1 })
  assert.ok((await w.locator('main:visible .plan-row').count()) < plan.total)
  await w.getByLabel('Programa', { exact: true }).selectOption('')
  await button('Filtros').click()
  await w.locator('select[name=history]').selectOption('none')
  await button('Aplicar filtros').click()
  const noHistory = plan.avisos.filter((p) => !p.historico.length).length
  assert.equal(await w.locator('main:visible .plan-row').count(), noHistory)
  await button('Limpar').click()
  await app.evaluate(({ BrowserWindow }) => BrowserWindow.getAllWindows()[0].setSize(1370, 900))
  await shot('plan')
  const search = w.locator('main:not([hidden]) input[data-search]')
  await search.fill('semresultado000999')
  await button('Ver todos os avisos').click()
  const match =
    plan.avisos.find((p) =>
      p.historico.some((h) => h.total_entidades > 1 && h.entidades[0].fundo_aprovado === 0),
    ) || plan.avisos.find((p) => p.historico.some((h) => h.total_entidades > 0))
  assert.ok(match, 'A base de teste precisa de uma previsão com beneficiários.')
  const edition = match.historico.find((h) => h.total_entidades > 0)
  await search.fill(match.id)
  await w.locator('main:visible .plan-row').filter({ hasText: match.designacao }).first().click()
  await shot('detail')
  await w.locator('.inspector').getByText(edition.aviso.codigo, { exact: true }).click()
  const modal = w.locator('dialog[open]')
  const beneficiaries = modal.getByRole('table', { name: 'Entidades beneficiárias do aviso' })
  await beneficiaries.waitFor()
  assert.equal(
    await beneficiaries.locator('tbody tr').count(),
    Math.min(50, edition.total_entidades),
  )
  if (edition.aviso.fundo_aprovado > 0 && edition.entidades[0].fundo_aprovado === 0)
    await modal.getByText(/0 € por entidade/).waitFor()
  await shot('approval')
  const nif = edition.entidades[0].nif
  await modal.locator('input').fill(nif)
  await beneficiaries.locator('tbody .record-link').first().click()
  await modal.getByText('NIF ' + nif, { exact: true }).waitFor()
  await modal.getByRole('button', { name: 'Fundos', exact: true }).click()
  await modal.getByText('Portugal 2020 e MAR 2020', { exact: true }).waitFor()
  await shot('profile')
  await button('Voltar').click()
  assert.equal(await modal.locator('input').inputValue(), nif)
  await w.keyboard.press('Escape')
  await modal.waitFor({ state: 'hidden' })
  assert.equal(await search.inputValue(), match.id)
  await button('Aprovações').click()
  await search.fill(edition.aviso.codigo)
  await button(edition.aviso.codigo).click()
  await beneficiaries.locator('tbody .record-link').first().waitFor()
  await button('Fechar').click()
  await button('Entidades').click()
  await search.fill(nif)
  await w.locator('main:visible tbody tr').filter({ hasText: nif }).first().click()
  await modal.getByText('NIF ' + nif, { exact: true }).waitFor()
  await button('Fechar').click()
  if (db.sources.some((s) => s.fonte === 'pt2020_beneficiarios')) {
    await w.getByLabel('Fonte da entidade').selectOption('pt2020')
    await search.fill('')
    await w.locator('main:visible tbody tr').first().waitFor()
  }
  await w.locator('.data-link').click()
  await w.getByText(db.db_path, { exact: true }).waitFor()
  assert.equal(await w.locator('main:visible tbody tr').count(), db.sources.length)
  await shot('sources')
  await button('Reler base').click()
  await button('Avisos previstos').click()
  await w.locator('main:visible .plan-row').first().waitFor()
  if (alternate) {
    await app.evaluate(({ dialog }, path) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [path] })
    }, resolve(alternate))
    await w.locator('.data-link').click()
    await button('Escolher base').click()
    await button('Avisos previstos').click()
    await byText('O plano não consta desta base.').waitFor()
    await w.getByRole('button', { name: 'Consultar aprovações' }).click()
    await w.locator('main:visible tbody tr').first().waitFor()
    await shot('old-history')
  }
  assert.deepEqual(faults, [])
  console.log(
    'OK · Plano, filtros, edições, fichas, navegação e base local sem rede.',
    plan.total,
    'previsões,',
    db.sources.length,
    'fontes.',
  )
} finally {
  if (app) await app.close()
  await rm(profile, { recursive: true, force: true })
}
