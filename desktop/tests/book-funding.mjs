import { readFile } from 'node:fs/promises'
import { join } from 'node:path'
import assert from 'node:assert/strict'

// As três entidades participam no DigiPassPort, juntamente com outros quatro
// NIFs. O grupo deve somar só as três participações escolhidas.
export async function checkBookFunding({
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
  const file = join(work, 'grupo.csv')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, file)
  await button('Criar carteira').click()
  await editor().getByLabel('Nome da carteira').fill('Nome da lista reservado')
  await editor().getByLabel('NIFs a acrescentar').fill('502286296,501668454,500971285')
  await control('Adicionar NIFs').click()
  await editor()
    .getByText(/Adicionadas 3/)
    .waitFor()
  await control('Guardar carteira').click()
  await button('Financiamento').click()
  const funding = main().locator('.book-funding')
  const rows = funding.locator('tbody tr')
  const inspect = async (n, value) => {
    const stats = funding.locator('.funding-stats')
    await stats
      .locator('strong')
      .nth(1)
      .filter({ hasText: new RegExp('^' + n + '$') })
      .waitFor()
    if (value)
      assert.equal(
        (await stats.locator('strong').nth(2).innerText()).replace(/\s/g, ''),
        value + '€',
      )
  }
  async function save(n, dates = false) {
    await button(dates ? 'Exportar' : 'Exportar CSV', funding).click()
    const dialog = w.getByRole('dialog', { name: 'Exportar financiamento' })
    await button('Guardar CSV', dialog).click()
    await dialog.getByText('CSV guardado com ' + n + ' linhas.').waitFor()
    await button('Voltar', dialog).click()
    const text = await readFile(file, 'utf8')
    assert.doesNotMatch(text, /Nome da lista reservado|506971244|508726867|793550,37/)
    const lines = text.trimEnd().split('\r\n')
    assert.equal(lines.length, n + 1)
    return lines
  }
  await inspect(36, '20581204,74')
  assert.ok(!(await main().innerText()).includes('Carteira apagada.'))
  assert.equal(await rows.count(), 3)
  await funding.getByText(/41 participações/).waitFor()
  await shot('funding-members')
  assert.ok((await save(3)).some((line) => line.includes('502286296')))
  await button('Ver projetos de 502286296', funding).click()
  await inspect(15, '11807599,98')
  await button('Todas as entidades', funding).click()
  await inspect(36)
  await button('Conclusões', funding).click()
  const dates = funding.getByRole('group', { name: 'Filtrar conclusões' })
  const phase = dates.getByLabel('Conclusão', { exact: true })
  await inspect(33, '20226846,60')
  await dates.getByLabel('Conclusão desde').fill('2026-12-30')
  await inspect(31, '15673168,81')
  const calendar = await save(36, true)
  const agenda = join(work, 'grupo.ics')
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, agenda)
  await button('Exportar', funding).click()
  const modal = w.getByRole('dialog', { name: 'Exportar financiamento' })
  await button('Guardar calendário', modal).click()
  await modal.getByText('Calendário guardado com 31 eventos.').waitFor()
  await button('Voltar', modal).click()
  const events = (await readFile(agenda, 'utf8')).replaceAll('\r\n ', '')
  assert.equal(events.match(/BEGIN:VEVENT/g).length, 31)
  assert.ok(events.includes('DTSTART;VALUE=DATE:20261231'))
  assert.doesNotMatch(
    events,
    /Nome da lista reservado|502286296|501668454|500971285|NERLEI|AIDA|AEBRAGA|VALARM/,
  )
  await app.evaluate(({ dialog }, filePath) => {
    dialog.showSaveDialog = async () => ({ canceled: false, filePath })
  }, file)
  assert.ok(calendar[0].includes('Conclusão prevista'))
  assert.ok(calendar[1].includes('2026-12-31'))
  await dates.getByLabel('Conclusão até').fill('2026-12-31')
  await inspect(3, '1533463,71')
  assert.equal(await rows.count(), 3)
  await shot('book-timing')
  await dates.getByLabel('Conclusão até').fill('2026-12-29')
  await funding.getByText(/data final é anterior/).waitFor()
  await button('Limpar datas', dates).click()
  await phase.selectOption('registered')
  await inspect(3, '354358,14')
  await phase.selectOption('review')
  await funding.getByText(/Sem projetos para este critério/).waitFor()
  await button('Conclusões', funding).click()
  await inspect(36)
  const shared = funding.getByRole('checkbox', { name: /Só projetos partilhados/ })
  await shared.check()
  await inspect(4, '1045693,26')
  await funding.getByText(/9 participações/).waitFor()
  assert.equal(await rows.count(), 4)
  await rows.first().locator('summary').click()
  assert.match((await rows.first().innerText()).replace(/\s/g, ''), /515569,68€/)
  await shot('funding-projects')
  const selection = await save(9)
  assert.equal(selection.filter((row) => row.includes('COMPETE2030-FEDER-03125600')).length, 3)
  await button('COMPETE2030-FEDER-03125600', funding).click()
  const detail = w.locator('.record-dialog[open] .participants')
  await detail.waitFor()
  assert.equal(await detail.locator('tbody tr').count(), 7)
  await w.keyboard.press('Escape')
  await inspect(4)
  await button('PRR', funding).click()
  await inspect(17, '5057073,04')
  assert.ok(!(await shared.isChecked()))
  await funding.getByLabel('Papel do beneficiário').selectOption('direct')
  await inspect(0)
  await button('Portugal 2020', funding).click()
  await inspect(72, '23542988,94')
  assert.equal(await rows.count(), 50)
  await button('Seguinte', funding).click()
  assert.equal(await rows.count(), 22)
  const previous = await save(72)
  assert.ok(previous.slice(1).every((row) => row.endsWith('"2026-03-27";"2026-03-31"')))
  await button('MAR 2020', funding).click()
  await inspect(0)
  await shared.check()
  await funding.getByText('Não há projetos em comum', { exact: false }).waitFor()
  await button('Ver todos os projetos', funding).click()
  await button('Por entidade', funding).click()
  assert.equal(await rows.count(), 3)
  assert.ok((await rows.allInnerTexts()).every((s) => s.includes('—')))
}
