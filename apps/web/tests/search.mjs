import assert from "node:assert/strict";

export async function checkSearch(browser, origin, project) {
  const context = await browser.newContext({ serviceWorkers: "block" });
  try {
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    await page.goto(`${origin}/#/p/${project}/search?natureza=node`);
    const field = page.getByRole("searchbox");
    const report = page.locator(".pb-total");
    const search = async (term) => {
      await field.fill(term);
      await report.filter({ hasText: `“${term}”` }).waitFor();
      await field.press("Enter");
    };
    await search("Título local");
    await search("Grafo durável");
    const length = await page.evaluate(() => history.length);
    await field.press("Enter");
    assert.equal(await page.evaluate(() => history.length), length);
    await page.goBack();
    await report.filter({ hasText: "“Título local”" }).waitFor();
    assert.equal(await field.inputValue(), "Título local");
    await page.goForward();
    await report.filter({ hasText: "“Grafo durável”" }).waitFor();

    await page.locator('.pb-dest-titulo a, .pb-link').first().click();
    await page.locator(".grafo-barra").waitFor();
    await page.goBack();
    await report.filter({ hasText: "“Grafo durável”" }).waitFor();
    assert.match(page.url(), /natureza=node/);

    const failedTerm = "termo-da-falha";
    let failed = 0;
    const match = (url) => url.pathname === `/api/projects/${project}/search` && url.searchParams.get("q") === failedTerm;
    await page.route(match, async (route) => {
      failed++;
      await route.fulfill({ status: 503, json: { error: { message: "Falha de teste" } } });
    });
    await field.fill(failedTerm);
    const retry = page.getByRole("button", { name: "Tentar de novo" });
    await retry.waitFor();
    assert.equal(failed, 1);
    assert.equal(await report.count(), 0);
    assert.equal(await page.getByText("Grafo durável", { exact: true }).count(), 0);
    await page.unroute(match);
    await retry.click();
    await report.filter({ hasText: `0 resultados para “${failedTerm}”` }).waitFor();
    console.log("OK • histórico da Busca, retorno ao filtro e recuperação de HTTP 503");
  } finally {
    await context.close();
  }
}
