// Teste da rede de relações, da concentração e da comparação com Chrome.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

async function open(page, nif) {
  await page.fill("#query", nif);
  await page.press("#query", "Enter");
  await page.locator("#meta", { hasText: nif }).waitFor();
  await page.click("#explore > summary");
  await page.waitForSelector("#net-graph svg");
}

async function main(base) {
  const browser = await chromium.launch({ channel: "chrome" });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 1400 } });
    page.setDefaultTimeout(20000);
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    const nodes = page.locator(".net-node"), edges = page.locator(".net-edge");
    const fits = () => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth);
    // Todas as posições têm de ficar dentro da área, em qualquer estado.
    const inside = () => page.evaluate(() => {
      const box = document.querySelector("#net-graph svg").viewBox.baseVal;
      return [...document.querySelectorAll(".net-node .dot")].every(c =>
        c.cx.baseVal.value > 8 && c.cx.baseVal.value < box.width - 8 && c.cy.baseVal.value > 8 && c.cy.baseVal.value < box.height - 8);
    });

    await page.goto(base + "/ui");
    await open(page, "500051070");
    const first = await nodes.count();
    assert.ok(first > 5 && await inside());

    // Expandir, recolher e repor.
    await page.locator(".net-node:not(.root) text").first().click();
    const chosen = await page.locator('.net-node[aria-pressed="true"]').getAttribute("data-net-node");
    await page.click("[data-net-open]");
    await page.waitForSelector("[data-net-close]");
    assert.ok(await nodes.count() > first && await inside());
    assert.equal(await page.evaluate(() => document.activeElement.dataset.netNode), chosen);
    await page.click("[data-net-close]");
    assert.equal(await nodes.count(), first);

    // Teclado: uma única paragem de tabulação e setas entre entidades.
    assert.equal(await page.locator('.net-node[tabindex="0"]').count(), 1);
    await page.locator(".net-node.root").focus();
    await page.keyboard.press("ArrowLeft");
    assert.ok(!await page.evaluate(() => document.activeElement.classList.contains("root")));
    assert.equal(await page.evaluate(() => document.activeElement.getAttribute("aria-pressed")), "true");

    // Ocultar um tipo retira as ligações e as entidades que só dependiam dele.
    await page.click('[data-net-kind="contrato"]');
    assert.equal(await page.locator(".net-edge.net-contrato").count(), 0);
    assert.ok(await nodes.count() < first);
    await page.click("[data-net-reset]");
    assert.equal(await nodes.count(), first);
    assert.equal(await page.locator("#net-table tbody tr").count(), await edges.count());

    // Concentração e mudança de categoria.
    await page.waitForSelector("[data-market-cpv]");
    assert.ok(await page.getByText("Concentração por ano").isVisible());
    const select = page.locator('[data-market-cpv="adjudicante"]');
    const before = await select.inputValue();
    const next = await select.locator("option").nth(1).getAttribute("value");
    assert.notEqual(before, next);
    await select.selectOption(next);
    await page.waitForFunction(cpv => {
      const s = document.querySelector('[data-market="adjudicante"]');
      return !s.inert && s.querySelector("select").value === cpv;
    }, next);
    assert.ok(await fits());

    await page.setViewportSize({ width: 390, height: 844 });
    await page.waitForFunction(() => document.querySelector("#net-graph svg").viewBox.baseVal.width < 400);
    assert.ok(await fits() && await inside());

    await page.locator(".net-node:not(.root) .dot").first().click({ force: true });
    const target = await page.locator("#net-detail [data-open-nif]").getAttribute("data-open-nif");
    await page.click("#net-detail [data-open-nif]");
    await page.locator("#meta", { hasText: target }).waitFor();
    assert.ok(!await page.locator("#explore").evaluate(el => el.open));

    // Os indicadores são iguais com os nomes novos e com os de um servidor anterior à v0.17.
    const views = [];
    for (const removed of [["annual", "signing", "extra", "notices", "excluded"],
                           ["anos", "prazos_assinatura", "fontes", "anuncios", "anuncios_excluidos"]]) {
      await page.route("**/indicators", async route => {
        const response = await route.fetch(), data = await response.json();
        const local = [["dgal", { data: "2025-12-31", prazo_medio_dias: 12 }], ["apa", { registos: ["PT001"] }]];
        for (const [fonte, valores] of local) {
          data.fontes.push({ fonte, edicao: "2025", url: "", valores, origem: "local" });
          data.extra.push({ source: fonte, edition: "2025", url: "", values: valores, origin: "local" });
        }
        for (const name of removed) delete data[name];
        await route.fulfill({ response, json: data });
      });
      await page.goto(base + "/ui");
      await open(page, "508085888");
      await page.locator("#indicator-body table").first().waitFor();
      views.push(await page.locator("#indicator-body").innerHTML());
      await page.unroute("**/indicators");
    }
    assert.equal(views[0], views[1]);
    for (const text of ["Fornecedor", "ACSS", "CORDIS", "TED", "12 dias", "PT001"]) assert.ok(views[0].includes(text), text);
    assert.ok(!/undefined|NaN/.test(views[0]));

    // A página pública usa apenas os exemplos incluídos.
    await page.route("http://127.0.0.1:8080/**", route => route.abort());
    await page.goto(pathToFileURL(path.join(__dirname, "../site/index.html")).href);
    await open(page, "500051070");
    assert.ok(await nodes.count() > 5 && await inside());
    assert.match(await page.locator("#market-body").textContent(), /Liga a API local/);
    assert.deepEqual(errors, []);
    console.log("OK · Rede, concentração, comparação e indicadores na Web");
  } finally {
    await browser.close();
  }
}

main(process.argv[2]).catch(error => {
  console.error(error);
  process.exit(1);
});
