// Teste do histórico dos avisos na Web com Chrome.
const { chromium } = require("playwright");
const assert = require("node:assert/strict");
const path = require("node:path");
const { pathToFileURL } = require("node:url");

async function main(base) {
  const browser = await chromium.launch({ channel: "chrome" });
  try {
    const page = await browser.newPage({ viewport: { width: 1280, height: 1000 } });
    page.setDefaultTimeout(20000);
    const errors = [];
    page.on("pageerror", error => errors.push(error.message));
    const fits = () => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth);
    const body = page.locator("#call-body"), name = page.locator("#call-name"), rows = page.locator("#call-body tbody tr");
    const clean = async () => assert.ok(!/undefined|NaN|null/.test(await body.innerText()));
    const search = async text => {
      await page.fill("#call-query", text);
      await page.press("#call-query", "Enter");
    };
    const get = async query => (await page.request.get(`${base}/api/v1/funding-calls${query}`)).json();
    const recent = await get("?limit=20");
    const samples = [];
    for (const source of ["Portugal 2030", "PRR"]) {
      const [first] = (await get(`?q=${encodeURIComponent(source)}&limit=1`)).avisos;
      if (first) samples.push(first);
    }
    assert.ok(samples.length);

    await page.goto(base + "/ui");
    await page.locator("#mode.live").waitFor();
    await page.click("#mode-calls");
    await rows.first().waitFor();
    assert.equal(await rows.count(), recent.avisos.length);
    await clean();

    for (const { codigo } of samples) {
      // Os códigos do PRR têm barras e podem vir copiados de um documento.
      await search(codigo.includes("/") ? "Aviso N.º " + codigo : codigo.toLowerCase());
      await name.waitFor();
      const call = await get(`/${encodeURIComponent(codigo)}?limit=20`);
      assert.equal(await page.locator("#call-body .meta code").textContent(), codigo);
      assert.equal((await name.textContent()).trim(), call.designacao);
      assert.equal(await page.locator("#call-body .link-btn.mono[data-open-nif]").count(), call.entidades.length);
      assert.equal(await page.locator("[data-call-list]").count(), 0);
      await clean();
      assert.ok(await fits());
    }

    // Da lista para o aviso, de volta à lista e daí para uma entidade.
    await page.click("#call-recent");
    await page.locator("[data-open-call]").first().click();
    await name.waitFor();
    assert.equal(await page.evaluate(() => document.activeElement.id), "call-name");

    // Mudar o limite mantém o aviso aberto e a lista de onde veio.
    const listed = () => page.waitForFunction(n => document.querySelectorAll("#call-body [data-open-call]").length === n, recent.avisos.length);
    await page.click("[data-call-list]");
    await listed();
    let several;
    for (const { codigo } of recent.avisos) {
      const call = await get(`/${encodeURIComponent(codigo)}?limit=20`);
      if (call.entidades.length > 1) { several = call; break; }
    }
    if (several) {
      const shown = async n => {
        await page.waitForFunction(n => document.querySelectorAll("#call-body .link-btn.mono[data-open-nif]").length === n, n);
        assert.equal(await page.locator("#call-body .meta code").textContent(), several.codigo);
      };
      const setLimit = async n => {
        await page.fill("#call-limit", String(n));
        await page.press("#call-limit", "Enter");
      };
      await page.locator(`[data-open-call="${several.codigo}"]`).click();
      await shown(several.entidades.length);
      await setLimit(1);
      await shown(1);
      await page.press("#call-limit", "Enter");
      await shown(1);
      // Uma segunda mudança antes da primeira resposta conserva o aviso.
      const slow = url => url.search === "?limit=2";
      const waiting = page.waitForRequest(request => slow(new URL(request.url())));
      await page.route(slow, () => {});
      await setLimit(2);
      await waiting;
      await setLimit(20);
      await shown(several.entidades.length);
      await page.unroute(slow);
      await page.fill("#call-limit", "1");
      await page.click("#call-run");
      await shown(1);
      await page.fill("#call-limit", "20");
      await page.click("[data-call-list]");
      await listed();
    }
    await search(samples[0].codigo);
    await name.waitFor();

    // Um texto sem resultados indica onde confirmar.
    await search("xpto inexistente");
    await page.getByText("Nenhum aviso com operações aprovadas").waitFor();
    assert.equal(await body.locator("a").count(), 2);
    await search("---");
    await page.locator("#call-error:not([hidden])").waitFor();
    assert.equal(await body.innerHTML(), "");

    // A ficha de uma entidade abre o aviso de um projeto.
    const beneficiary = (await get(`/${encodeURIComponent(samples.at(-1).codigo)}?limit=1`)).entidades[0];
    if (beneficiary) {
      await search(samples.at(-1).codigo);
      await body.locator(`[data-open-nif="${beneficiary.nif}"]`).first().click();
      await page.locator("#meta", { hasText: beneficiary.nif }).waitFor();
      await page.locator("#tabs [role=tab]", { hasText: /^(PRR|PT2030)/ }).locator("visible=true").first().click();
      const link = page.locator("#content [data-open-call]").first();
      const code = await link.getAttribute("data-open-call");
      await link.click();
      await name.waitFor();
      assert.equal(await page.locator("#call-body .meta code").textContent(), code);
    }

    await page.setViewportSize({ width: 390, height: 844 });
    assert.ok(await fits());
    await page.click("#call-recent");
    await rows.first().waitFor();
    const whole = () => page.evaluate(() => [...document.querySelectorAll("#call-body .table-wrap")]
      .every(box => box.scrollWidth <= box.clientWidth));
    assert.ok(await fits() && await whole());
    await page.locator("#call-body [data-open-call]").first().click();
    await name.waitFor();
    assert.ok(await fits() && await whole());

    // O plano não substitui a pesquisa histórica. Abrir o retrato de uma
    // edição deve conservar o ID e a data de início ao voltar.
    const hasPlan = (await (await page.request.get(base + "/api/v1/status")).json())
      .sources.some(s => s.fonte === "pt2030_plano");
    await page.selectOption("#call-mode", "planned");
    if (hasPlan) {
      const plan = await get("/planned?limit=200");
      await body.locator(".planned-call").first().waitFor();
      await clean();
      assert.ok(await fits() && await whole());
      // Uma edição pode ter apoios aprovados e todos os valores individuais a zero.
      const noAmounts = h => h.aviso.fundo_aprovado > 0 && h.entidades.length &&
        h.entidades.every(e => e.fundo_aprovado === 0);
      const noShares = plan.avisos.find(p => p.historico.some(noAmounts));
      const item = noShares || plan.avisos.find(p => p.historico.length);
      if (item) {
        await page.fill("#call-from", item.inicio_previsto);
        await search(item.id);
        const code = (item.historico.find(noAmounts) || item.historico[0]).aviso.codigo;
        const link = body.locator(`[data-open-call="${code}"]`).first();
        await link.waitFor();
        if (noShares) assert.match(await body.innerText(), /0 € para cada entidade/);
        assert.ok(await fits() && await whole());
        await link.click();
        await name.waitFor();
        assert.equal(await body.locator(".meta code").textContent(), code);
        if (noShares) assert.match(await body.innerText(), /0 € para cada entidade/);
        await page.click("[data-call-list]");
        await link.waitFor();
        assert.equal(await page.inputValue("#call-from"), item.inicio_previsto);
        assert.equal(await page.inputValue("#call-query"), item.id);
      }
      await page.click("#call-recent");
      const unmatched = plan.avisos.find(p => !p.historico.length);
      if (unmatched) {
        await search(unmatched.id);
        await body.getByText("Sem histórico comparável na base.").first().waitFor();
      }
      await page.click("#call-recent");
      await body.locator(".planned-call").first().waitFor();
      const exact = plan.avisos.flatMap(p => p.historico).find(h =>
        h.correspondencia === "mesma_designacao" && h.entidades.length);
      if (exact) {
        const nif = exact.entidades[0].nif;
        const subset = await get(`/planned?beneficiario=${nif}&limit=20`);
        const field = page.locator("#call-nif");
        const formatted = "PT " + nif.match(/.../g).join(" ");
        await field.fill(formatted);
        await field.press("Enter");
        const selected = body.getByText("NIF " + nif + " · Apenas edições", { exact: false });
        await selected.waitFor();
        assert.ok(subset.total > 0);
        assert.equal(await body.locator(".planned-call").count(), subset.avisos.length);
        assert.equal(await body.locator(`[data-open-nif]:not([data-open-nif="${nif}"])`).count(), 0);
        assert.doesNotMatch(await body.innerText(), /Sugestão|0 € para cada entidade/);
        assert.ok(await fits() && await whole());
        await body.locator("[data-open-call]").first().click();
        await name.waitFor();
        await page.click("[data-call-list]");
        await selected.waitFor();
        assert.equal(await field.inputValue(), formatted);
        await body.locator("[data-open-nif]").first().click();
        await page.locator("#meta", { hasText: nif }).waitFor();
        await page.locator("#tabs [role=tab]", { hasText: /^PT2030/ }).locator("visible=true").click();
        await page.locator(`#content [data-entity-plan="${nif}"]`).click();
        await selected.waitFor();
        assert.equal(await field.inputValue(), nif);
        const calls = [];
        const record = req => calls.push(req.url());
        page.on("request", record);
        await field.fill("215123140");
        await field.press("Enter");
        await page.locator("#call-error:not([hidden])").waitFor();
        page.off("request", record);
        assert.ok(calls.every(url => !url.includes("215123140")));
        assert.doesNotMatch(await body.innerText(), /215123140/);
        await page.click("#call-recent");
        await body.locator(".planned-call").first().waitFor();
        assert.equal(await field.inputValue(), "");
      }
    } else {
      await page.getByText(/nifrs update/).filter({ visible: true }).first().waitFor();
    }
    await page.selectOption("#call-mode", "history");
    assert.ok(await page.locator("#call-nif").isHidden());
    await rows.first().waitFor();

    // Um servidor anterior a esta vista não tem a rota.
    await page.route("**/api/v1/funding-calls**", route =>
      route.fulfill({ status: 404, json: { error: "Rota inexistente." } }));
    await page.click("#call-recent");
    await page.getByText("é anterior a esta vista").waitFor();

    // A página pública usa apenas os avisos incluídos.
    await page.route("http://127.0.0.1:8080/**", route => route.abort());
    // Simular uma ligação lenta entre a instalação dos atalhos e a carga das vistas.
    let resume;
    const paused = new Promise(resolve => { resume = resolve; });
    await page.route("**/js/sectors.js", async route => {
      await paused;
      await route.continue();
    });
    await page.goto(pathToFileURL(path.join(__dirname, "../site/index.html")).href, { waitUntil: "commit" });
    await page.waitForFunction(() => !!document.getElementById("mode-calls")?.onclick);
    assert.equal(await page.evaluate(() => typeof loadAggregates), "undefined");
    await page.keyboard.press("2");
    assert.equal(await page.evaluate(() => state.tab), 0);
    for (const id of ["mode-aggregates", "mode-calls"]) {
      await page.locator("#" + id).click({ force: true, noWaitAfter: true });
      assert.equal(await page.getAttribute("#mode-entities", "aria-selected"), "true");
    }
    resume();
    await page.waitForLoadState();
    await page.click("#mode-calls");
    await rows.first().waitFor();
    const total = await page.evaluate(() => Object.keys(window.NIFRS_DEMO.avisos).length);
    assert.equal(await rows.count(), total);
    for (let i = 0; i < total; i++) {
      await page.locator("#call-body tbody tr").nth(i).locator("[data-open-call]").click();
      await name.waitFor();
      await clean();
      assert.ok(await fits());
      await page.click("[data-call-list]");
      await rows.first().waitFor();
    }
    // A pesquisa por código e o limite seguem as regras da API.
    await search("mpr-2023-02");
    await name.waitFor();
    assert.equal(await page.locator("#call-body .meta code").textContent(), "MPr-2023-2");
    await page.click("#call-recent");
    await rows.first().waitFor();
    await search("MPr - 2023 - 02");
    await name.waitFor();
    assert.equal(await page.locator("#call-body .meta code").textContent(), "MPr-2023-2");
    await search("COMPETE2030-2024-1");
    await page.getByText("A demonstração contém apenas alguns avisos").waitFor();
    await search("Aviso N.º 2/C16-i04/2025");
    await name.waitFor();
    await page.fill("#call-limit", "1");
    await page.press("#call-limit", "Enter");
    await page.getByText("E mais 127 entidades.").waitFor();
    await page.click("#call-recent");
    await page.getByText(`E mais ${total - 1} avisos.`).waitFor();
    assert.equal(await rows.count(), 1);
    await search("xpto");
    await page.getByText("A demonstração contém apenas alguns avisos").waitFor();
    await page.click("#mode-entities");
    await page.locator("#tabs [role=tab]", { hasText: "PT2030" }).click();
    await page.locator("#content [data-open-call]").first().click();
    await name.waitFor();
    assert.deepEqual(errors, []);
    console.log("OK · Histórico dos avisos na Web");
  } finally {
    await browser.close();
  }
}

main(process.argv[2]).catch(error => {
  console.error(error);
  process.exit(1);
});
