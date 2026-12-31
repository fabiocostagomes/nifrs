// Amostras da base local escolhidas por check_interfaces.py. Sem dados de utilizador.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");

async function main(base, codes) {
  assert.ok(codes.length);
  const browser = await chromium.launch({ channel: "chrome" });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
    page.setDefaultTimeout(15000);
    const errors = [];
    const outside = [];
    page.on("pageerror", e => errors.push(e.message));
    await page.route("**/*", route => {
      const url = new URL(route.request().url());
      if (url.origin === base) return route.continue();
      outside.push(url.origin);
      return route.abort();
    });
    const body = page.locator("#operation-body");
    const rows = body.locator("tbody tr");
    const fail = page.locator("#operation-error");
    const query = page.locator("#operation-code");
    const request = async code => {
      await query.fill(code);
      await query.press("Enter");
    };
    const fits = async () => assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    const data = async code => (await page.request.get(base + "/api/v1/funding-operations/" + encodeURIComponent(code))).json();

    await page.goto(base + "/ui");
    await page.locator("#mode.live").waitFor();
    await page.click("#mode-operations");
    let known;
    for (const code of codes) {
      const op = await data(code);
      await request(code);
      await body.getByRole("heading", { name: "Montantes da operação" }).waitFor();
      const text = await body.innerText();
      assert.ok(text.includes(op.codigo));
      assert.ok(!/undefined|NaN|\bnull\b/.test(text));
      assert.equal(await rows.count(), op.participacoes.length);
      if (!op.beneficiario_identificado) assert.ok(text.includes("designação foi omitida"));
      if (op.quotas_estimadas) assert.ok(text.includes("Estimativas proporcionais"));
      if (op.fonte === "prr") assert.ok(text.includes("vários papéis"));
      if (op.participacoes.length) {
        const nif = op.participacoes[0].nif;
        const input = page.locator("#operation-member");
        await input.fill("PT " + nif.match(/.{3}/g).join(" "));
        assert.equal(await rows.count(), op.participacoes.filter(p => p.nif === nif).length);
        await input.fill("nifrs-sem-correspondencia");
        assert.equal(await rows.count(), 0);
        await input.fill("");
        assert.equal(await rows.count(), op.participacoes.length);
        if (!known || (op.fonte === "pt2030" && op.aviso_codigo)) known = op;
      }
      await fits();
      await page.setViewportSize({ width: 390, height: 820 });
      await fits();
      await page.setViewportSize({ width: 1280, height: 900 });
    }

    for (const text of ["../X-1", "NIFRS-AUSENTE-0"]) {
      await request(text);
      await fail.waitFor();
      assert.equal(await body.innerHTML(), "");
    }
    if (known) {
      await request(known.codigo);
      const nif = known.participacoes[0].nif;
      await body.locator(`[data-open-nif="${nif}"]`).first().click();
      await page.locator("#meta", { hasText: nif }).waitFor();
      const tab = known.fonte === "prr" ? "PRR" : known.fonte === "pt2030" ? "PT2030" : "PT2020";
      await page.locator("#tabs [role=tab]", { hasText: tab }).locator("visible=true").first().click();
      const link = page.locator("#content [data-open-operation]").first();
      const code = await link.getAttribute("data-open-operation");
      await link.click();
      await rows.first().waitFor();
      assert.equal(await query.inputValue(), code);
      assert.equal(await rows.first().locator("[data-open-nif]").getAttribute("data-open-nif"), nif);
      await page.click("#operation-return");
      assert.ok(await link.evaluate(el => el === document.activeElement));
      await link.click();
      await rows.first().waitFor();
      const call = body.locator("[data-open-call]").first();
      if (await call.count()) {
        const id = await call.getAttribute("data-open-call");
        await call.click();
        await page.locator("#call-name").waitFor();
        assert.equal(await page.locator("#call-body .meta code").textContent(), id);
        await page.click("#mode-operations");
      }
    }

    // Uma resposta tardia não deve escrever sobre a escolha seguinte.
    let release;
    const pending = new Promise(resolve => { release = resolve; });
    let answered;
    const handled = new Promise(resolve => { answered = resolve; });
    await page.route("**/funding-operations/NIFRS-LENTO-1", async route => {
      await pending;
      await route.fulfill({ json: { codigo: "NIFRS-LENTO-1", fonte: "prr", participacoes: [] } });
      answered();
    });
    const delayed = page.waitForRequest("**/funding-operations/NIFRS-LENTO-1");
    await request("NIFRS-LENTO-1");
    const late = await delayed;
    // Cancelado pela página ou respondido, o pedido tem de terminar antes da verificação.
    const ended = Promise.race(["requestfailed", "requestfinished"].map(event =>
      page.waitForEvent(event, r => r === late)));
    await request(codes[0]);
    await body.getByRole("heading", { name: "Montantes da operação" }).waitFor();
    release();
    await Promise.all([handled, ended]);
    await page.evaluate(() => new Promise(resolve => setTimeout(resolve, 100)));
    assert.ok((await body.innerText()).includes(codes[0]));
    await page.click("#mode");
    await page.click("#switch");
    await page.locator("#mode-operations").waitFor({ state: "hidden" });
    assert.equal(await body.innerHTML(), "");
    assert.equal(await query.inputValue(), "");
    assert.equal(await page.locator("#content [data-open-operation]").count(), 0);
    assert.deepEqual(errors, []);
    assert.deepEqual(outside, []);
    console.log("OK · Operações na Web, valores por participante, entidades, avisos e mudança de base.");
  } finally {
    await browser.close();
  }
}

main(process.argv[2], process.argv.slice(3)).catch(error => {
  console.error(error);
  process.exit(1);
});
