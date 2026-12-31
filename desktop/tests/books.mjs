import { checkBookContracts } from './book-contracts.mjs'
import { checkBookFunding } from './book-funding.mjs'
import { DatabaseSync } from 'node:sqlite'
import { _electron } from 'playwright-core'
import { constants, copyFile, mkdir, mkdtemp, readFile, rm, stat } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import assert from 'node:assert/strict'
import electron from 'electron'

assert.ok(process.env.NIFRS_DB)
await mkdir('.local', { recursive: true })
const work = await mkdtemp(resolve('.local/carteiras-'))
const database = join(work, 'teste.sqlite')
const bookFile = join(work, 'privado', 'carteiras.sqlite')
const faults = []
let app
let w
const start = async () => {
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
  w = await app.firstWindow()
  w.setDefaultTimeout(13000)
  w.on('pageerror', (e) => faults.push(e.message))
  w.on('console', (e) => {
    if (e.type() === 'error') faults.push(e.text())
  })
  await w.context().setOffline(true)
  await size(1246, 754)
  await nav('Carteiras')
}
const size = (x, y) =>
  app.evaluate(
    ({ BrowserWindow }, [x, y]) => BrowserWindow.getAllWindows()[0].setSize(x, y),
    [x, y],
  )
const main = () => w.locator('main:visible')
const button = (name, root = main()) => root.getByRole('button', { name, exact: true })
const nav = (name) => button(name, w.locator('nav')).click()
const editor = () => w.locator('.book-editor[open]')
const control = (name) => button(name, editor())
const table = () => main().getByRole('table', { name: 'Entidades da carteira' })
const shot = async (label) => {
  await w.evaluate(() => document.fonts.ready)
  if (process.env.NIFRS_SHOTS)
    await w.screenshot({ path: join(process.env.NIFRS_SHOTS, label + '.png') })
  const overflow = await w.evaluate(() =>
    [
      ...document.querySelectorAll(
        'main:not([hidden]),.toolbar,.top,.book-editor,.book-editor fieldset,.book-editor footer,.book-title,.books table,.record-dialog article,.books .page-scroll',
      ),
    ]
      .filter((el) => el.clientWidth && el.scrollWidth > el.clientWidth + 1)
      .map((el) => el.className),
  )
  assert.deepEqual(overflow, [], label)
}
const choose = (response) =>
  app.evaluate(({ dialog }, response) => {
    dialog.showMessageBox = async (options) => {
      if (
        options.defaultId !== 0 ||
        options.cancelId !== 0 ||
        options.buttons[1] !== 'Apagar carteira'
      )
        throw new Error('Confirmação inválida.')
      return { response }
    }
  }, response)
try {
  await copyFile(process.env.NIFRS_DB, database, constants.COPYFILE_FICLONE)
  await start()
  await button('Criar carteira').waitFor()
  await shot('books-empty')
  await button('Nova carteira').click()
  await editor().getByLabel('Nome da carteira').fill('Centro')
  await editor()
    .getByLabel('NIFs a acrescentar')
    .fill('NIF\nPT 502 286 296\n500330212\n502286296\n599999993\n215123140\nabc')
  assert.ok(await control('Guardar carteira').isDisabled())
  await control('Adicionar NIFs').click()
  await editor()
    .getByText(/Adicionadas 2/)
    .waitFor()
  for (const field of [
    'Repetidos',
    'Inválidos',
    'Sem registo na base',
    'Excluídos por privacidade',
  ])
    assert.ok((await editor().innerText()).includes(field + ' 1'))
  assert.ok(!(await editor().innerText()).includes('215123140'))
  await shot('books-editor')
  await w.keyboard.press('Escape')
  await control('Continuar a editar').click()
  assert.equal(await editor().getByLabel('Nome da carteira').inputValue(), 'Centro')
  await control('Cancelar').click()
  await control('Descartar').click()
  await editor().waitFor({ state: 'hidden' })
  await assert.rejects(stat(bookFile), { code: 'ENOENT' })
  await nav('Acompanhar')
  await button('Cruzamentos').click()
  await button('Colar NIFs').click()
  const paste = w.locator('.paste-list[open]')
  await paste.locator('textarea').fill('502286296,500330212,508085888,215123140')
  await button('Cruzar lista', paste).click()
  await main().locator('.crossings').waitFor()
  await button('Guardar em carteira').click()
  await editor().getByLabel('Nome da carteira').fill('Centro')
  await control('Guardar carteira').click()
  await button('Abrir carteira Centro').click()
  await table().waitFor()
  assert.equal(await table().locator('tbody tr').count(), 3)
  await button('Adicionar à comparação · 502286296').click()
  await shot('books-members')
  await button('Editar carteira').click()
  await control('Retirar 508085888').click()
  await editor().getByLabel('Nome da carteira').fill('Centro · Consultoria')
  await control('Guardar carteira').click()
  await main()
    .getByText(/2 de 2 entidades/)
    .waitFor()
  await button('Todas').click()
  await button('Centro · Consultoria').waitFor()
  await shot('books-list')
  await app.close()
  app = undefined
  assert.ok(!(await readFile(bookFile)).includes('215123140'))
  await start()
  await button('Centro · Consultoria').click()
  await button('Cruzar avisos').click()
  await main().locator('.crossings').waitFor()
  const source = main().getByLabel('Origem dos NIFs')
  assert.equal(await source.locator('option[value="temporary"]').count(), 0)
  assert.equal(await main().locator('.crossings tbody').count(), 3)
  const id = (await source.inputValue()).slice(5)
  await size(1020, 680)
  await shot('books-cross-small')
  await button('NERLEI').first().click()
  const profile = w.locator('.record-dialog[open]')
  await button('Guardar em carteira', profile).click()
  await editor().getByLabel('Destino da carteira').selectOption(id)
  await editor().getByText('Já pertencem à carteira').waitFor()
  assert.ok(await control('Adicionar à carteira').isDisabled())
  await shot('books-pick-small')
  await w.keyboard.press('Escape')
  await editor().waitFor({ state: 'hidden' })
  await button('Fechar', profile).click()
  await nav('Entidades')
  const search = main().locator('input[data-search]')
  await search.fill('508085888')
  await search.press('Enter')
  await button('Guardar em carteira', profile).click()
  // Trocar de destino e voltar atrás conserva o nome já escrito.
  const name = editor().getByLabel('Nome da carteira')
  await name.fill('Rascunho')
  await editor().getByLabel('Destino da carteira').selectOption(id)
  await control('Adicionar à carteira').waitFor()
  await editor().getByLabel('Destino da carteira').selectOption('')
  assert.equal(await name.inputValue(), 'Rascunho')
  await editor().getByLabel('Destino da carteira').selectOption(id)
  await control('Adicionar à carteira').click()
  await button('Abrir carteira Centro · Consultoria', profile).click()
  await main()
    .getByText(/3 de 3 entidades/)
    .waitFor()
  await shot('books-members-small')
  assert.deepEqual(await w.evaluate(() => window.nifrs.watchList()), [])
  // A edição parcial deve conservar os NIFs ausentes até o utilizador os retirar.
  const partial = join(work, 'parcial.sqlite')
  await copyFile(process.env.NIFRS_DB, partial, constants.COPYFILE_FICLONE)
  const clone = new DatabaseSync(partial)
  try {
    clone.exec(
      "PRAGMA foreign_keys=OFF; DELETE FROM entidades WHERE nif='500330212'; UPDATE entidades SET nome_principal='Novo nome' WHERE nif='502286296'",
    )
  } finally {
    clone.close()
  }
  async function changeBase(path) {
    await app.evaluate(({ dialog }, path) => {
      dialog.showOpenDialog = async () => ({ canceled: false, filePaths: [path] })
    }, path)
    await nav('Fontes e dados')
    await button('Escolher base').click()
    await w.locator('nav button[aria-current=page]').getByText('Visão geral').waitFor()
    await nav('Carteiras')
    await button('Centro · Consultoria').click()
    await table().waitFor()
  }
  await changeBase(partial)
  await table().getByText('Sem registo nesta edição').waitFor()
  await table().getByText('Novo nome').waitFor()
  await shot('books-absent')
  await button('Editar carteira').click()
  await control('Guardar carteira').click()
  await editor().waitFor({ state: 'hidden' })
  await changeBase(database)
  await main()
    .getByText(/3 de 3 entidades/)
    .waitFor()
  await table().getByText('NERLEI').waitFor()
  await button('Cruzar avisos').click()
  await main().locator('.crossings').waitFor()
  await button('Ver carteira').click()
  await table().waitFor()
  await choose(0)
  await button('Apagar carteira').click()
  await button('Apagar carteira').and(w.locator(':enabled')).waitFor()
  await table().waitFor()
  await choose(1)
  await button('Apagar carteira').click()
  await button('Criar carteira').waitFor()
  assert.deepEqual(await w.evaluate(() => window.nifrs.books()), [])
  await nav('Acompanhar')
  await main()
    .getByText(/A carteira foi removida/)
    .waitFor()
  await nav('Carteiras')
  await checkBookFunding({ app, w, button, editor, control, main, work, size, shot })
  await checkBookContracts({ app, w, button, editor, control, main, work, size, shot })
  assert.deepEqual(faults, [])
  console.log(
    'Carteiras · cancelamento, privacidade, reinício, cruzamentos, perfis, edição e remoção confirmados.',
  )
} finally {
  await app?.close()
  await rm(work, { recursive: true, force: true })
}
