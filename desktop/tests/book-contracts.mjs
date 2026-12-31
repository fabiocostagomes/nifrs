import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import assert from 'node:assert/strict'

// Na edição de dezembro de 2026 a carteira tem dois fornecedores e um
// comprador. O contrato 10540136 tem os três e não pode contar duas vezes.
export async function checkBookContracts({
  app,
  w,
  button,
  editor,
  control,
  main,
  work,
  size,
  shot,
}) {
  await size(1020, 680)
  const file = join(work, 'contratos-da-carteira.csv')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, file)
  await button('Todas').click()
  await button('Nova carteira').click()
  const name = 'Exemplo de contratação'
  await editor().getByLabel('Nome da carteira').fill(name)
  await editor().getByLabel('NIFs a acrescentar').fill('600011712,500649995,503257400')
  await control('Adicionar NIFs').click()
  await editor()
    .getByText(/Adicionadas 3/)
    .waitFor()
  await control('Guardar carteira').click()
  await button('Contratação').click()
  const stats = main().getByLabel('Contratos da carteira').locator('strong')
  const rows = main().locator('tbody tr')
  const scope = main().getByLabel('Relação na carteira')
  async function check(n, amount) {
    await stats
      .nth(1)
      .filter({ hasText: new RegExp('^' + n + '$') })
      .waitFor()
    const value = (await stats.nth(2).innerText()).replace(/[\s€]/g, '')
    assert.equal(value, amount)
  }
  await check(47, '828009,85')
  await shot('book-orders')
  await button('Compradores').click()
  assert.equal(await rows.count(), 40)
  await button('Compras').click()
  await check(524, '53041168,38')
  assert.equal(await rows.count(), 50)
  await button('Mais partes').click()
  await button('Partes anteriores').click()
  await scope.selectOption('shared')
  await check(0, '—')
  await button('Fornecimentos').click()
  await check(10, '153059,88')
  assert.equal(await rows.count(), 8)
  const input = main().locator('input[data-search]')
  await input.fill('PT 600 011 712')
  assert.equal(await rows.count(), 1)
  await button('Limpar filtro da tabela').click()
  await scope.selectOption('internal')
  await check(1, '13527,54')
  await button('Membros da carteira').click()
  assert.equal(await rows.count(), 2)
  await shot('internal-award')
  await button('Ver contratos de 500649995 nesta carteira').click()
  await main()
    .locator('.plan-list')
    .getByText(/10540136/)
    .first()
    .waitFor()
  assert.equal(await main().getByLabel('NIF do fornecedor').inputValue(), '500649995')
  assert.equal(await main().getByLabel('NIF do comprador').inputValue(), '')
  await button('Repor').click()
  await main()
    .locator('.plan-list')
    .getByText(/10540136/)
    .first()
    .waitFor()
  await shot('book-order')
  await button('Totais').click()
  const dialog = w.locator('dialog[open]').last()
  await button('Exportar CSV', dialog).click()
  await dialog.getByText(/CSV guardado com/).waitFor()
  const text = await readFile(file, 'utf8')
  assert.ok(!text.includes(name))
  assert.equal(text.trim().split(/\r?\n/).length, 2)
  for (const s of ['10540136', '600011712', '500649995', '503257400', '13527,54'])
    assert.ok(text.includes(s), s)
  await w.keyboard.press('Escape')
  await button(name).click()
  await check(1, '13527,54')
  await button('Compradores').click()
  await button('Ver contratos de 600011712 nesta carteira').click()
  assert.equal(await main().getByLabel('NIF do comprador').inputValue(), '600011712')
  await button('Retirar filtro de carteira').click()
  await button('Anúncios').waitFor()
  await button('Totais').click()
  await dialog.getByText(/524/).first().waitFor()
  await w.keyboard.press('Escape')
}
