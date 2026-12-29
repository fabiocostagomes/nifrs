// Teste da página integrada com Chrome e uma sessão descartável em loopback.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs");

async function check({ base, token, count, editing }) {
  const browser = await chromium.launch({ channel: "chrome" });
  try {
    const page = await browser.newPage();
    page.setDefaultTimeout(10000);
    const errors = [], requests = [];
    page.on("pageerror", error => errors.push(error.message));
    page.on("request", r => requests.push(r));
    const panel = page.locator("#watch-history");
    const status = page.locator("#watch-status");
    const events = page.locator("#watch-events details");
    const download = async format => {
      const [file] = await Promise.all([page.waitForEvent("download"), page.click("#watch-" + format)]);
      const days = await page.inputValue("#watch-days");
      assert.equal(file.suggestedFilename(), "nifrs-resumo-" + days + "d." + format);
      const text = fs.readFileSync(await file.path(), "utf8");
      assert.ok(!text.includes(token));
      return text;
    };
    await page.goto(base + "/ui");
    // A CLI incorpora os estilos e o código da interface. Só os dados de
    // demonstração têm uma rota JavaScript própria.
    const assets = requests.filter(r => ["script", "stylesheet"].includes(r.resourceType()));
    assert.deepEqual(assets.map(r => new URL(r.url()).pathname), ["/demo-data.js"]);
    assert.ok(await panel.isHidden());
    assert.ok(!requests.some(r => r.url().includes("/local/watch")));
    // Cobrir a abertura direta e a navegação no mesmo separador.
    if (!count) await page.goto("about:blank");
    await page.goto(base + "/ui#watch=" + token);
    await panel.waitFor();
    assert.equal(new URL(page.url()).hash.length, 0);
    if (editing) {
      const message = page.locator("#watch-message");
      const saved = async pattern => {
        await message.getByText(pattern).waitFor();
        await page.waitForSelector("#watch-controls:not([inert])");
      };
      await page.fill("#watch-new", "516010085");
      await page.click("#watch-add button");
      await saved(/Entidade adicionada/);
      await page.selectOption("#watch-mode", "weekly");
      await page.click("#watch-notifications button");
      await saved(/Modo de notificação guardado/);
      await page.fill("#watch-threshold", "12.34");
      await page.click("#watch-subscription button:not(#watch-remove)");
      await saved(/Mínimo guardado/);
      await page.click("#watch-sync");
      await saved(/Novidades detetadas · 0/);
      assert.equal(await page.inputValue("#watch-threshold"), "12.34");
      assert.equal(await page.inputValue("#watch-mode"), "weekly");
      await page.setViewportSize({width: 390, height: 844});
      assert.ok(await panel.evaluate(el => el.scrollWidth <= el.clientWidth + 1));
      page.once("dialog", dialog => dialog.dismiss());
      await page.click("#watch-remove");
      assert.equal(await page.inputValue("#watch-target"), "516010085");
      page.once("dialog", dialog => dialog.accept());
      await page.click("#watch-remove");
      await saved(/Entidade e histórico removidos/);
      assert.ok(await page.isHidden("#watch-subscription"));
      page.once("dialog", dialog => dialog.accept());
      await page.selectOption("#watch-mode", "off");
      await page.click("#watch-notifications button");
      await saved(/Modo de notificação guardado/);
    } else if (!count) {
      await status.getByText(/watch add/).waitFor();
      assert.equal(await events.count(), 0);
    } else if (count > 200) {
      await events.first().waitFor();
      assert.equal(await events.count(), 200);
      await page.click("#watch-next");
      await page.locator("#watch-page").getByText("201–201 de 201").waitFor();
      assert.equal(await events.count(), 1);
      assert.ok(await page.isDisabled("#watch-next"));
      assert.match(await download("csv"), /"'=1\+1 <teste> ""A""";"PRR";"Primeira observação";"201"/);
      const html = await download("html");
      assert.match(html, /201 alterações/);
      assert.ok(html.includes("&lt;teste&gt;") && !html.includes("<teste>"));
      await page.click("#watch-prev");
      await page.locator("#watch-page").getByText("1–200 de 201").waitFor();
      assert.equal(await events.count(), 200);
    } else {
      await events.first().waitFor();
      assert.equal(await events.count(), count);
      assert.ok(await page.isHidden("#watch-manage"));
      assert.ok(await page.isHidden("#watch-sync"));
      assert.deepEqual(await page.locator("#watch-totals .kpi-val").allTextContents(), ["7", "1", "2", "3"]);
      await page.locator("#watch-trend button").last().click();
      assert.match(await page.innerText("#watch-bucket"), /contratos BASE.*financiamentos/);
      const contract = events.filter({hasText: "Contrato alterado"});
      await contract.locator("summary").click();
      assert.match(await contract.innerText(), /Antes.*5,00[\s\S]*Agora.*99,00/);
      await page.setViewportSize({width: 390, height: 844});
      await page.selectOption("#watch-nif", "516010085");
      await events.first().waitFor();
      await page.selectOption("#watch-days", "90");
      await events.first().waitFor();
      assert.equal(await page.locator("#watch-nif").inputValue(), "516010085");
      assert.ok(await panel.evaluate(el => el.scrollWidth <= el.clientWidth + 1));
      const last = requests.filter(r => r.url().includes("/local/watch")).at(-1);
      const params = new URL(last.url()).searchParams;
      assert.equal(params.get("days"), "90");
      assert.equal(params.get("nif"), "516010085");
      await page.locator("#watch-breakdown button").first().click();
      await events.first().waitFor();
      assert.equal(await page.inputValue("#watch-source"), "base");
      await page.selectOption("#watch-kind", "contract_changed");
      await events.first().waitFor();
      await page.fill("#watch-min", "99.01");
      await page.press("#watch-min", "Tab");
      await status.getByText(/Sem novidades/).waitFor();
      assert.ok(await page.isDisabled("#watch-csv"));
      await page.fill("#watch-min", "99");
      await page.press("#watch-min", "Tab");
      await events.first().waitFor();
      assert.equal(await events.count(), 1);
      for (const format of ["csv", "html"]) {
        const text = await download(format);
        assert.match(text, /516010085.*BASE.*Contrato alterado/);
        assert.ok(!text.includes("Indicador alterado"));
        if (format === "csv") assert.match(text, /"1";"90";"99"/);
        else assert.match(text, /Desde 99 €/);
      }
      await page.click("#watch-clear");
      await events.first().waitFor();
      assert.equal(await events.count(), count);
      await page.click("#mode-entities");
      assert.ok(await panel.isHidden());
      await page.click("#mode-watch");
      await panel.waitFor();
      await page.route("**/local/watch?*", route => route.fulfill({status: 503}));
      await page.click("#watch-refresh");
      await status.getByText(/indisponível/).waitFor();
      assert.equal(await events.count(), 0);
      await page.unroute("**/local/watch?*");
      await page.click("#watch-refresh");
      await events.first().waitFor();
    }
    const storage = await page.evaluate(() => JSON.stringify([localStorage, sessionStorage]));
    assert.ok(!storage.includes(token) && !storage.includes("516010085"));
    await page.reload();
    assert.ok(await panel.isHidden());
    for (const r of requests) {
      assert.ok(!r.url().includes(token));
      const headers = await r.allHeaders();
      const privateRoute = new URL(r.url()).pathname === "/local/watch";
      assert.equal(headers.authorization === "Bearer " + token, privateRoute);
    }
    assert.deepEqual(errors, []);
    console.log("OK · Chrome ·", editing ? "gestão de entidades e avisos" : `sessão privada com ${count} alterações`);
  } finally {
    await browser.close();
  }
}

check(JSON.parse(fs.readFileSync(0, "utf8"))).catch(error => {
  console.error(error);
  process.exitCode = 1;
});
