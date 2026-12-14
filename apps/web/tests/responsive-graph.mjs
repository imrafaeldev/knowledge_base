import assert from "node:assert/strict";

export async function checkGraph(browser, projectUrl, node, longTitle) {
  const context = await browser.newContext({ viewport: { width: 1024, height: 768 } });
  try {
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    const graph = projectUrl + `graph?sel=${encodeURIComponent(node)}&tipos=concept`;
    await page.goto(graph);
    const sidebar = page.locator(".grafo-lateral");
    const inspector = page.locator(".grafo-inspector");
    const focus = page.getByRole("button", { name: "Modo foco" });
    const toggleSide = page.locator(".grafo-barra").getByRole("button", { name: /barra lateral/ });
    const toggleInspector = page.locator(".grafo-barra").getByRole("button", { name: /inspector/ });
    const canvas = page.locator("#grafo-palco canvas").first();
    await inspector.getByText("Gateway", { exact: true }).first().waitFor();
    assert.equal(await sidebar.count(), 0);
    await canvas.waitFor();
    const canvasWidth = await canvas.evaluate((el) => el.clientWidth);
    assert.ok(canvasWidth >= 550, `palco: ${canvasWidth}px`);
    const canvasBounds = await canvas.boundingBox();
    const inspectorBounds = await inspector.boundingBox();
    assert.ok(canvasBounds.x + canvasBounds.width <= inspectorBounds.x, "O inspetor não deve cobrir o palco a 1024px.");

    const selectedUrl = page.url();
    await toggleSide.focus();
    await toggleSide.press("Enter");
    await sidebar.waitFor();
    assert.equal(await inspector.count(), 0);
    await focus.focus();
    await focus.press("Space");
    await sidebar.waitFor({ state: "hidden" });
    assert.equal(await focus.getAttribute("aria-pressed"), "true");
    await focus.press("Space");
    await sidebar.waitFor();
    assert.equal(await focus.getAttribute("aria-pressed"), "false");
    await toggleInspector.focus();
    await toggleInspector.press("Enter");
    await inspector.getByText("Gateway", { exact: true }).first().waitFor();
    assert.equal(await sidebar.count(), 0);
    assert.equal(page.url(), selectedUrl);

    await page.setViewportSize({ width: 1440, height: 900 });
    await sidebar.getByText(longTitle, { exact: true }).waitFor();
    const [width, scroll] = await sidebar.evaluate((el) => [el.clientWidth, el.scrollWidth]);
    assert.equal(scroll, width, `lateral: ${width}px, conteúdo: ${scroll}px`);
    await inspector.waitFor();
    await focus.click();
    await sidebar.waitFor({ state: "hidden" });
    await inspector.waitFor({ state: "hidden" });
    await focus.click();
    await sidebar.waitFor();
    await inspector.waitFor();
    assert.equal(page.url(), selectedUrl);
    console.log(`OK • ${canvasWidth}px livres a 1024px, painéis exclusivos, foco e lateral sem excesso`);
  } finally {
    await context.close();
  }
}
