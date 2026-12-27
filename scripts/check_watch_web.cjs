// Teste da página integrada com Chrome e uma sessão descartável em loopback.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const fs = require("node:fs");

async function check({ base, token, count }) {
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
    await page.goto(base + "/ui");
    assert.ok(await panel.isHidden());
    assert.ok(!requests.some(r => r.url().includes("/local/watch")));
    // Cobrir a abertura direta e a navegação no mesmo separador.
    if (!count) await page.goto("about:blank");
    await page.goto(base + "/ui#watch=" + token);
    await panel.waitFor();
    assert.equal(new URL(page.url()).hash.length, 0);
    if (!count) {
      await status.getByText(/watch add/).waitFor();
      assert.equal(await events.count(), 0);
    } else {
      await events.first().waitFor();
      assert.equal(await events.count(), count);
      assert.deepEqual(await page.locator("#watch-totals .kpi-val").allTextContents(), ["7", "1", "2", "3"]);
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
    console.log("OK · Chrome · sessão privada com", count, "alterações");
  } finally {
    await browser.close();
  }
}

check(JSON.parse(fs.readFileSync(0, "utf8"))).catch(error => {
  console.error(error);
  process.exitCode = 1;
});
