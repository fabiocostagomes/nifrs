// Cruza a tabela e a ficha com o mesmo pedido à API local. O perfil é descartável.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");

async function main(base, known, ids) {
  const browser = await chromium.launch({ channel: "chrome" });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
    page.setDefaultTimeout(15000);
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    await page.route("**/*", route => {
      if (new URL(route.request().url()).origin === base) return route.continue();
      errors.push("Pedido fora do servidor local");
      return route.abort();
    });
    await page.goto(base + "/ui");
    await page.locator("#mode.live").waitFor();
    await page.click("#mode-compare");
    // Ao abrir o separador, a pesquisa de exemplo pode ainda estar em curso.
    await page.click("#cmp-clear");
    await page.fill("#cmp-input", ids.join(","));
    const response = page.waitForResponse(r => {
      const url = new URL(r.url());
      return url.pathname === "/api/v1/compare" && url.searchParams.get("nifs") === ids.join(",");
    });
    await page.click("#cmp-run");
    const api = await response;
    assert.equal(new URL(api.url()).searchParams.get("cobertura"), "true");
    const entities = await api.json();
    assert.deepEqual(entities.map(e => e.nif), ids);
    // As primeiras amostras foram lidas da base. Só as fixas podem faltar numa edição.
    assert.ok(entities.slice(0, known).every(e => e.found), "Amostra da base ausente da comparação");
    const grid = page.locator("#cmp-table");
    await grid.locator("table").waitFor();
    const rows = grid.locator("tbody tr");
    const fields = [
      ["BASE (Anúncios)", "base_anuncios_count", "anuncios_sem_preco_base"],
      ["EU FTS (Contratado", "eu_fts_registos_count", "eu_fts_sem_contratado_ou_estimado"],
      ["EU FTS (Consumido", "eu_fts_registos_count", "eu_fts_sem_consumido"]
    ];
    let profile;
    for (const [i, e] of entities.entries()) {
      if (!e.found) continue;
      for (const [label, key, gap] of fields) {
        const missing = e.cobertura[gap], total = e.summary[key];
        if (!missing) continue;
        const row = rows.filter({ hasText: label });
        const cell = await row.locator("td").nth(i + 1).innerText();
        const expected = missing === total ? "Semvalor" : (total - missing) + "de" + total + "comvalor";
        assert.ok(cell.replace(/\s/g,"").includes(expected), label);
        if (key === "eu_fts_registos_count") profile = e;
      }
    }
    await page.setViewportSize({ width: 390, height: 820 });
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
    if (profile) {
      await page.setViewportSize({ width: 1280, height: 900 });
      await grid.locator('[data-open-nif="' + profile.nif + '"]').first().click();
      const content = page.locator("#content");
      await content.getByText("Cobertura parcial", { exact: false }).first().waitFor();
      await page.click("#view-4");
      await content.getByText("Montante consumido", { exact: false }).first().waitFor();
      const body = await content.innerText();
      assert.ok(!body.includes("Taxa de consumo EU FTS"));
      assert.ok(!/undefined|NaN|\bnull\b/.test(body));
    }
    assert.deepEqual(errors, []);
    console.log("OK · Cobertura de montantes na comparação e na ficha Web.");
  } finally { await browser.close(); }
}

main(process.argv[2], Number(process.argv[3]), process.argv.slice(4)).catch(e => { console.error(e); process.exitCode = 1; });
