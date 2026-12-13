// Run from repository root after building kg-cli and the web app.
import { chromium } from "playwright";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import assert from "node:assert/strict";
import { setTimeout as sleep } from "node:timers/promises";
import { once } from "node:events";
import { createServer } from "node:net";
import { checkJournal } from "./journal.mjs";
import { checkSearch } from "./search.mjs";

const tmp = mkdtempSync(join(tmpdir(), "kg-pwa-"));
const db = ["--database-url", "sqlite:" + join(tmp, "test.db")];
const kg = "target/debug/kg";
execFileSync(kg, ["project", "create", "sync-test", ...db]);
const socket = createServer().listen(0, "127.0.0.1");
await once(socket, "listening");
const addr = "127.0.0.1:" + socket.address().port;
socket.close();
const origin = "http://" + addr;
const url = origin + "/api/projects/sync-test";
const server = spawn(kg, ["serve", "--web", "apps/web/dist", "--addr", addr, ...db], {
  env: { ...process.env, KG_AUTH_USER: "", KG_AUTH_PASSWORD: "", KG_READ_CACHE_PATH: "" },
  stdio: "inherit",
});
let browser;
try {
  for (let n = 0; n < 50; n++) {
    if (
      await fetch(origin + "/api/health").then(
        (r) => r.ok,
        () => false,
      )
    )
      break;
    await sleep(100);
  }
  const { database } = await (await fetch(url + "/sync/status")).json();
  assert.ok(database);
  const entityId = "concept:test-offline";
  async function push(action, base, patch) {
    const operations = [{ entity: "nodes", entityId, operationId: crypto.randomUUID(), action, base, patch }];
    const res = await fetch(url + "/sync/push", {
      method: "POST",
      headers: { origin, "x-kg-sync": "1", "Content-Type": "application/json" },
      body: JSON.stringify({ database, deviceId: "independent", operations }),
    });
    const result = (await res.json()).results[0].result;
    assert.equal(result.status, "applied", JSON.stringify(result));
  }
  await push("create", null, {
    type: "concept",
    title: "Teste de sincronização",
    summary: "Teste de edição sem rede",
    noDomain: true,
    sources: [{ kind: "conversation", reference: "Teste no Chromium" }],
  });
  const node = async () => (await (await fetch(url + "/graph")).json()).nodes[0];
  const before = await node();
  browser = await chromium.launch();
  const context = await browser.newContext();
  const page = await context.newPage();
  const failures = [];
  page.on("pageerror", (error) => failures.push(error.message));
  page.setDefaultTimeout(12000);
  const click = (name) => page.getByRole("button", { name, exact: true }).first().click();
  const dialog = page.locator(".kg-sync");
  await page.goto(origin + "/#/p/sync-test/home");
  await click("Editar");
  await page.evaluate(() => navigator.serviceWorker.ready.then(() => true));
  await click("Baixar para editar offline");
  await dialog.getByText("Nova edição").waitFor();
  await context.setOffline(true);
  await page.reload({ waitUntil: "domcontentloaded" });
  await click("Editar");
  await click("Nova edição");
  await dialog.getByLabel("Operação", { exact: true }).selectOption("update");
  await dialog.locator("select").last().selectOption("0");
  await dialog.getByLabel("Título", { exact: true }).fill("Título local");
  await dialog.getByLabel("Resumo", { exact: true }).fill("Resumo atualizado sem conexão");
  await click("Salvar localmente");
  await dialog.getByText("Salvo neste dispositivo.").waitFor();
  await page.reload({ waitUntil: "domcontentloaded" });
  await page.locator(".kg-edit").filter({ hasText: "1" }).click();
  await push("update", before, { title: "Título remoto", details: "Detalhes de outro agente" });
  await context.setOffline(false);
  await dialog.getByText("Alterações simultâneas").waitFor();
  assert.equal(await dialog.locator("fieldset").count(), 1);
  await dialog.locator("input[type=radio]").first().check();
  await click("Aplicar escolhas");
  await dialog.getByText(/^0 pendente/).waitFor();
  const after = await node();
  assert.equal(after.title, "Título local");
  assert.equal(after.summary, "Resumo atualizado sem conexão");
  assert.equal(after.details, "Detalhes de outro agente");
  // Queue two independent writes plus one that depends on the new domain.
  await context.setOffline(true);
  const create = async (entity, id, fields) => {
    await click("Nova edição");
    await dialog.getByLabel("Entidade", { exact: true }).selectOption(entity);
    await dialog.getByLabel("Identificador", { exact: true }).fill(id);
    for (const [field, value] of Object.entries(fields))
      await dialog.getByLabel(field, { exact: true }).fill(value);
    await click("Salvar localmente");
    await dialog.getByText("Nova edição").waitFor();
  };
  await create("domains", "offline", { Nome: "Local" });
  await create("tasks", "offline-test", {});
  await create("nodes", "concept:local-graph", {
    Título: "Grafo durável",
    Domínio: "offline",
    Resumo: "Sobrevive à recarga do navegador",
  });
  await dialog.getByText(/^3 pendente/).waitFor();
  let dropped = false;
  await page.route("**/sync/push", async (route) => {
    if (!dropped) {
      dropped = true;
      await route.fetch();
      await route.abort();
    } else await route.continue();
  });
  await context.setOffline(false);
  await dialog.getByText(/^0 pendente/).waitFor({ timeout: 20000 });
  assert.equal(dropped, true);
  const graph = await (await fetch(url + "/graph")).json();
  assert.equal(graph.nodes.find((n) => n.id === "concept:local-graph").domain, "offline");
  assert.equal(graph.tasks["offline-test"].state, "open");
  await checkSearch(browser, origin, "sync-test");
  await checkJournal(browser, origin, "sync-test", kg, db);

  await context.setOffline(true);
  await click("Nova edição");
  await dialog.getByLabel("Operação", { exact: true }).selectOption("delete");
  const record = dialog.getByLabel("Registro");
  const option = record.locator("option").filter({ hasText: "concept:test-offline" });
  await record.selectOption(await option.getAttribute("value"));
  let prompt;
  page.once("dialog", async (confirmation) => {
    prompt = confirmation.message();
    await confirmation.dismiss();
  });
  await click("Invalidar nó");
  assert.match(prompt, /Invalidar nó: concept:test-offline\nProjeto: sync-test\n.*obsoleto/);
  await dialog.getByText(/^0 pendente/).waitFor();
  await record.waitFor();
  page.once("dialog", (confirmation) => confirmation.accept());
  await click("Invalidar nó");
  await dialog.getByText(/^1 pendente/).waitFor();
  await context.setOffline(false);
  await dialog.getByText(/^0 pendente/).waitFor({ timeout: 20000 });
  const invalidated = (await (await fetch(url + "/graph")).json()).nodes.find((n) => n.id === entityId);
  assert.equal(invalidated.cycle.status, "obsolete");
  assert.equal(invalidated.cycle.history.filter((event) => event.result === "invalid").length, 1);
  assert.deepEqual(failures, []);
  console.log("OK • edição offline, reconexão, conflito por campo e confirmação de invalidação");
} finally {
  await browser?.close();
  if (server.exitCode === null) {
    server.kill();
    await once(server, "exit");
  }
  rmSync(tmp, { recursive: true, force: true });
}
