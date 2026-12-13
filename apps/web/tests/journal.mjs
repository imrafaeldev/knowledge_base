import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";

export async function checkJournal(browser, origin, project, kg, db) {
  const seed = (args, input) => execFileSync(kg, [...args, "--project", project, "--by", "test", ...db], {
    input: input && JSON.stringify(input),
  });
  const edge = "concept:test-offline|depends-on|concept:local-graph";
  seed(["link", "concept:test-offline", "depends-on", "concept:local-graph", "--description", "Relação de teste"]);
  seed(["canvas", "create", "--from-json", "-"], {
    versao: 1, titulo: "Canvas de teste", fontes: ["conversa:diario-teste"],
    blocos: [{ id: "intro", tipo: "markdown", texto: "Canvas de teste do Diário." }],
  });
  seed(["change", "create", "--from", "-"], {
    esquema: 1, id: "change-de-teste", titulo: "Change de teste", objetivo: "Testar o Diário",
    escopo: ["Diário"], naoObjetivos: ["Produção"], design: "Fixture de teste", decisoes: [], deltas: [], tarefas: [],
  });
  const context = await browser.newContext({ serviceWorkers: "block" });
  try {
    const page = await context.newPage();
    page.setDefaultTimeout(8000);
    const journal = `${origin}/#/p/${project}/journal?periodo=30d`;
    await page.goto(journal);
    for (const [id, path, selector] of [
      ["concept:test-offline", "graph?sel=concept%3Atest-offline", ".grafo-inspector"],
      [edge, `graph?sel=${encodeURIComponent(edge)}`, ".grafo-inspector"],
      ["canvas-de-teste", "canvas/canvas-de-teste", "h1"],
      ["change-de-teste", "changes/change-de-teste", "h1"],
    ]) {
      await page.getByRole("link", { name: id, exact: true }).first().click();
      assert.equal(page.url(), `${origin}/#/p/${project}/${path}`);
      await page.locator(selector).first().waitFor();
      await page.goBack();
      assert.equal(page.url(), journal);
    }
    await page.goto(`${journal}&operacao=create`);
    await page.getByRole("link", { name: "canvas-de-teste", exact: true }).click();
    await page.getByRole("heading", { name: "Canvas de teste", exact: true }).waitFor();
    await page.goBack();
    assert.equal(page.url(), `${journal}&operacao=create`);
    await page.goto(journal);

    const editor = page.locator(".kg-sync");
    const button = (name) => editor.getByRole("button", { name, exact: true });
    await page.getByRole("button", { name: "Editar", exact: true }).click();
    await button("Baixar para editar offline").click();
    await button("Nova edição").click();
    for (const [entity, id, label, effect] of [
      ["canvases", "canvas-de-teste", "Remover Canvas", "suas revisões serão removidos"],
      ["tasks", "offline-test", "Fechar tarefa", "mantendo seu dossiê"],
      ["changes", "change-de-teste", "Cancelar Change", "mantendo seu histórico"],
    ]) {
      await editor.getByLabel("Entidade").selectOption(entity);
      await editor.getByLabel("Operação").selectOption("delete");
      const record = editor.getByLabel("Registro");
      const option = record.locator("option").filter({ hasText: id });
      await record.selectOption(await option.getAttribute("value"));
      let message;
      page.once("dialog", async (confirmation) => {
        message = confirmation.message();
        await confirmation.dismiss();
      });
      await button(label).click();
      assert.match(message, new RegExp(`^${label}: ${id}\\nProjeto: ${project}\\n`));
      assert.ok(message.includes(effect));
      if (entity !== "tasks") assert.ok(message.includes("Revisão: 1"));
      await editor.getByText(/^0 pendente/).waitFor();
      await record.waitFor();
    }
    await button("Fechar").click();
    seed(["canvas", "remove", "canvas-de-teste", "--revision", "1"]);
    await page.route((url) => url.pathname === `/api/projects/${project}/journal`, async (route) => {
      const response = await route.fetch();
      const entries = await response.json();
      const at = new Date().toISOString();
      entries.push({ at, operation: "create", id: "entrada-sem-destino", nature: "metric" });
      await route.fulfill({ response, json: entries });
    });
    await page.reload();
    await page.getByText("entrada-sem-destino", { exact: true }).waitFor();
    assert.equal(await page.getByRole("link", { name: "entrada-sem-destino", exact: true }).count(), 0);
    const removal = page.locator(".diario li").filter({ has: page.locator(".op-remove") });
    assert.equal(await removal.getByText("canvas-de-teste", { exact: true }).count(), 1);
    assert.equal(await removal.getByRole("link").count(), 0);
    console.log("OK • destinos do Diário, retorno, eventos sem link e cancelamento sem enfileirar");
  } finally {
    await context.close();
  }
}
