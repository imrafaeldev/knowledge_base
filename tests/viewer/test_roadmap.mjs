// Roadmap (Change roadmap-por-fase, visualizador/roadmap#tela-de-roadmap): raias por fase, realce de dependências,
// celular (iPhone 15), navegação e acessibilidade. Usa uma cópia das Changes reais do adgenda-ai.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { cpSync, existsSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { devices } from "playwright";
import { RAIZ, SAIDA, FIXTURE, abrirNavegador, auditarAxe, servir, semRolagemHorizontal } from "./ajuda.mjs";

const R = createRequire(import.meta.url)(join(RAIZ, "knowledge", "viewer", "roadmap.js"));
const ORIGEM = join(RAIZ, "data", "adgenda-ai", "changes");

let browser, srv;
before(async () => {
  browser = await abrirNavegador();
  srv = await servir(FIXTURE.grafo, "teste");
  cpSync(ORIGEM, join(srv.dir, "data", "teste", "changes"), { recursive: true });
  mkdirSync(SAIDA, { recursive: true });
});
after(async () => { await browser?.close(); srv?.fechar(); });

async function abrir(opcoes, caminho = "roadmap.html") {
  const ctx = await browser.newContext(opcoes || { viewport: { width: 1440, height: 900 } });
  const page = await ctx.newPage();
  const erros = [];
  page.on("pageerror", (e) => erros.push(e.message));
  await page.goto(srv.url + caminho);
  await page.waitForFunction(() => !document.querySelector("#rm-raias").hasAttribute("aria-busy"));
  return { ctx, page, erros };
}

test("partes puras: filtro, relacionados, andamento e rótulo curto", () => {
  const fases = [{ id: "F1", changes: [
    { id: "t-101-a", estado: "arquivada", pronta: false, dependencias: [], dependentes: ["t-102-b"] },
    { id: "t-102-b", estado: "rascunho", pronta: true, dependencias: ["t-101-a"], dependentes: [] }] }];
  assert.deepEqual(R.filtrar(fases, { estados: null, prontas: true })[0].changes.map((c) => c.id), ["t-102-b"]);
  assert.deepEqual(R.filtrar(fases, { estados: new Set(["proposta"]), prontas: false }), []);
  const rel = R.relacionados(fases, "t-102-b");
  assert.deepEqual([...rel.dependencias], ["t-101-a"]);
  assert.equal(R.andamento(fases[0].changes).texto, "1 de 2 arquivadas");
  assert.equal(R.curto("t-204-appointments"), "t-204");
  assert.equal(R.curto("roadmap-por-fase"), "roadmap-por-fase");
});

test("c1: abre as raias F0 a F5 e a raia sem fase", async () => {
  if (!existsSync(ORIGEM)) return;
  const { ctx, page, erros } = await abrir();
  assert.match(await page.title(), /^Roadmap — teste$/);
  const raias = await page.$$eval(".rm-raia h2", (l) => l.map((h) => h.firstChild.textContent));
  assert.deepEqual(raias, ["F0", "F1", "F2", "F3", "F4", "F5", "Sem fase"]);
  assert.ok(await page.locator(".rm-selo.rm-pronta").count() >= 1);
  await page.screenshot({ path: join(SAIDA, "roadmap-1440.png") });
  assert.deepEqual(await auditarAxe(page), []);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("c2: selecionar um cartão realça dependências e dependentes; Esc limpa; funciona pelo teclado", async () => {
  if (!existsSync(ORIGEM)) return;
  const { ctx, page, erros } = await abrir();
  const alvo = page.locator('.rm-cartao[data-id="t-204-appointments"]');
  await alvo.focus();
  await page.keyboard.press("Enter");
  assert.equal(await alvo.getAttribute("aria-pressed"), "true");
  const papeis = await page.$$eval(".rm-cartao[data-papel]", (l) => Object.fromEntries(l.map((b) => [b.dataset.id, b.dataset.papel])));
  assert.equal(papeis["t-204-appointments"], "atual");
  assert.equal(papeis["t-203-availability"], "dependencia");
  assert.equal(papeis["t-205-operation-engine"], "dependencia");
  assert.ok(await page.locator("#rm-raias.rm-com-foco").count(), "os demais cartões ficam esmaecidos");
  const [neutro, comPapel] = await Promise.all([
    page.locator('.rm-cartao:not([data-papel]) .rm-titulo').first().evaluate((e) => getComputedStyle(e).color),
    page.locator('.rm-cartao[data-papel="atual"] .rm-titulo').evaluate((e) => getComputedStyle(e).color)]);
  assert.notEqual(neutro, comPapel);
  assert.deepEqual(await auditarAxe(page), [], "esmaecer não pode derrubar o contraste");
  assert.equal(await page.locator("#rm-detalhe").isVisible(), true);
  assert.equal(await page.locator('#rm-detalhe a.rm-abrir').getAttribute("href"), "changes.html#m=t-204-appointments");
  await page.screenshot({ path: join(SAIDA, "roadmap-selecao-1440.png") });
  // ir para uma dependência pelo detalhe
  await page.locator('#rm-detalhe [data-ir="t-203-availability"]').click();
  assert.equal(await page.locator('.rm-cartao[data-id="t-203-availability"]').getAttribute("aria-pressed"), "true");
  await page.keyboard.press("Escape");
  assert.equal(await page.locator(".rm-cartao[data-papel]").count(), 0);
  assert.equal(await page.locator("#rm-detalhe").isVisible(), false);
  // filtro "prontas"
  await page.locator('[data-prontas="1"]').click();
  const visiveis = await page.locator(".rm-cartao").count();
  assert.equal(visiveis, await page.locator(".rm-cartao .rm-pronta").count());
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("c3: no iPhone 15 as raias empilham sem rolagem horizontal", async () => {
  if (!existsSync(ORIGEM)) return;
  const { ctx, page, erros } = await abrir({ ...devices["iPhone 15"] });
  assert.ok(await semRolagemHorizontal(page));
  const xs = await page.$$eval(".rm-raia", (l) => l.map((r) => Math.round(r.getBoundingClientRect().left)));
  assert.equal(new Set(xs).size, 1, "todas as raias na mesma coluna");
  await page.locator('.rm-cartao[data-id="t-204-appointments"]').tap();
  assert.equal(await page.locator("#rm-detalhe").isVisible(), true);
  assert.ok(await semRolagemHorizontal(page));
  await page.screenshot({ path: join(SAIDA, "roadmap-iphone15.png") });
  assert.deepEqual(await auditarAxe(page), []);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("c4: início e Changes levam ao roadmap do mesmo projeto", async () => {
  const ctx = await browser.newContext();
  const page = await ctx.newPage();
  await page.goto(srv.url);
  assert.equal(await page.locator('.in-nav a[href="roadmap.html"]').count(), 1);
  await page.goto(srv.url + "changes.html");
  const link = page.locator('.barra nav a[href="roadmap.html"]');
  assert.equal(await link.count(), 1);
  await page.waitForSelector("body[data-pronto]");
  assert.equal(await link.getAttribute("aria-current"), null, "o link do roadmap não é a aba atual");
  await ctx.close();
});
