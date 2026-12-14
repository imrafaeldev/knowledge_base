// Run from the repository root after building kg-cli and the web app.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "playwright";
import { checkGraph } from "./responsive-graph.mjs";

const temp = mkdtempSync(join(tmpdir(), "kg-responsive-"));
const db = ["--database-url", "sqlite:" + join(temp, "test.db")];
const kg = "target/debug/kg";
const project = "responsive-project-with-a-long-name";
const node = "concept:gateway";
const longTitle = "Canvas" + "Longo".repeat(30);
const socket = createServer().listen(0, "127.0.0.1");
await once(socket, "listening");
const addr = `127.0.0.1:${socket.address().port}`;
socket.close();
const origin = `http://${addr}`;
const projectUrl = `${origin}/#/p/${project}/`;

let server;
let browser;
try {
  execFileSync(kg, ["project", "create", project, ...db]);
  execFileSync(kg, ["add-node", ...db, "--project", project, "--by", "test", "--type", "concept",
    "--id", node, "--title", "Gateway", "--summary", "Nó para testar navegação e painéis.",
    "--source", "conversation:responsive-test", "--no-domain"]);
  execFileSync(kg, ["canvas", "create", ...db, "--project", project, "--by", "test", "--from-json", "-"], {
    input: JSON.stringify({
      titulo: longTitle, versao: 1, nos: [node], fontes: ["conversa:responsive-test"],
      blocos: [{ id: "intro", tipo: "markdown", texto: "Canvas ligado ao Gateway." }],
    }),
  });
  server = spawn(kg, ["serve", ...db, "--addr", addr, "--web", "apps/web/dist"], {
    env: { ...process.env, KG_AUTH_USER: "", KG_AUTH_PASSWORD: "", KG_READ_CACHE_PATH: "" },
    stdio: "inherit",
  });
  for (let n = 0; n < 50; n++) {
    if (await fetch(`${origin}/api/health`).then((r) => r.ok, () => false)) break;
    await sleep(100);
  }
  browser = await chromium.launch();
  const expected = ["Início", "Explorar", "Buscar", "Trabalho", "Mais"];
  for (const width of [320, 390]) {
    const context = await browser.newContext({ viewport: { width, height: 844 }, isMobile: true, hasTouch: true });
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    await page.goto(projectUrl + "search");
    const nav = page.getByRole("navigation", { name: "Navegação", exact: true });
    const explore = nav.getByRole("link", { name: "Explorar", exact: true });
    const labels = () => nav.locator(":scope > a, :scope > .nav-grupo > button").allTextContents();
    await explore.waitFor();
    assert.deepEqual(await labels(), expected);
    await explore.tap();
    await page.getByRole("button", { name: "Filtros", exact: true }).waitFor();
    assert.deepEqual(await labels(), expected);
    await page.getByRole("button", { name: "Filtros", exact: true }).tap();
    await page.getByRole("dialog", { name: "Explorar", exact: true }).waitFor();
    await page.goBack();
    await page.getByRole("dialog", { name: "Explorar", exact: true }).waitFor({ state: "hidden" });

    const more = nav.getByRole("button", { name: "Mais", exact: true });
    await more.tap();
    await page.getByRole("dialog", { name: "Mais" }).getByRole("link", { name: "Canvas", exact: true }).tap();
    await page.getByRole("heading", { name: "Canvas", exact: true }).waitFor();
    await more.tap();
    await page.getByRole("dialog", { name: "Mais" }).getByRole("link", { name: "Revisão", exact: true }).tap();
    await page.getByRole("heading", { name: "A revisar", exact: true }).waitFor();
    await nav.getByRole("button", { name: "Trabalho", exact: true }).tap();
    await page.getByRole("dialog", { name: "Trabalho" }).getByRole("link", { name: "Tarefas", exact: true }).tap();
    await page.getByRole("heading", { name: "Tarefas", exact: true }).waitFor();

    await page.goto(projectUrl + `graph?sel=${encodeURIComponent(node)}`);
    const details = page.getByRole("button", { name: "Detalhes", exact: true });
    await details.waitFor();
    assert.equal(await details.count(), 1);
    await details.tap();
    await page.getByRole("dialog", { name: "Detalhes" }).getByText("Gateway", { exact: true }).first().waitFor();
    await page.goBack();
    await page.getByRole("dialog", { name: "Detalhes" }).waitFor({ state: "hidden" });
    await page.getByRole("button", { name: /Explicado em 1 canvas/ }).first().tap();
    await page.getByRole("dialog", { name: "Canvas", exact: true }).getByText(longTitle, { exact: true }).first().waitFor();

    await page.goto(projectUrl + "graph?mud=2026-12-01");
    await page.locator(".mudancas-ctl input[type=date]").waitFor();
    assert.ok(await page.locator(".grafo-barra").evaluate((el) => el.scrollWidth <= el.clientWidth));
    await context.close();
  }

  for (const width of [768, 1024, 1440]) {
    const context = await browser.newContext({ viewport: { width, height: 900 } });
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    await page.goto(projectUrl + "home");
    const nav = page.getByRole("navigation", { name: "Seções" });
    await nav.getByRole("link", { name: "Buscar", exact: true }).waitFor();
    assert.deepEqual(await nav.locator(":scope > a, :scope > details > summary").allTextContents(), expected);
    assert.ok(await nav.evaluate((el) => el.getBoundingClientRect().right <= innerWidth));
    assert.ok(await page.locator(".topo").evaluate((el) => el.scrollWidth <= el.clientWidth));
    const more = nav.locator("summary").filter({ hasText: "Mais" });
    await more.focus();
    await more.press("Enter");
    await more.press("Tab");
    assert.equal(await page.evaluate(() => document.activeElement?.textContent), "Canvas");
    await page.keyboard.press("Escape");
    assert.equal(await page.evaluate(() => document.activeElement?.textContent), "Mais");
    await nav.getByRole("link", { name: "Canvas", exact: true }).waitFor({ state: "hidden" });
    await context.close();
  }
  console.log("OK • navegação móvel estável, controles do Grafo e menu desktop por teclado");
  await checkGraph(browser, projectUrl, node, longTitle);
} finally {
  await browser?.close();
  if (server && server.exitCode === null) {
    server.kill();
    await once(server, "exit");
  }
  rmSync(temp, { recursive: true, force: true });
}
