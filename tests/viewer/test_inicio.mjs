// Tela inicial (inicio.html): atividade recente do diário, links para o grafo, redirecionamento de links antigos,
// celular (iPhone 15) e acessibilidade.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { join } from "node:path";
import { RAIZ, FIXTURE, abrirNavegador, auditarAxe, servir, semRolagemHorizontal } from "./ajuda.mjs";
import { EVENTOS } from "./diario_fixture.mjs";

const I = createRequire(import.meta.url)(join(RAIZ, "knowledge", "viewer", "inicio.js"));

let browser, srv, srvVazio;
before(async () => {
  browser = await abrirNavegador();
  srv = await servir(FIXTURE.grafo, "teste", { diario: EVENTOS, agora: FIXTURE.agora });
  srvVazio = await servir(FIXTURE.grafo, "teste", { diario: { "2025-01": [EVENTOS["2025-12"][0]] }, agora: FIXTURE.agora });
});
after(async () => { await browser?.close(); srv?.fechar(); srvVazio?.fechar(); });

async function abrirInicio(s, viewport, url = "") {
  const ctx = await browser.newContext({ viewport: viewport || { width: 1280, height: 900 } });
  const page = await ctx.newPage();
  const erros = [];
  page.on("pageerror", (e) => erros.push(e.message));
  await page.goto(s.url + url);
  return { ctx, page, erros };
}
const pronto = (page) => page.waitForFunction(() => !document.querySelector("#in-conteudo").hasAttribute("aria-busy"));

test("partes puras: variação semanal, nome do dia, agrupamento e verbos", () => {
  assert.deepEqual(I.variacao(15, 10), { texto: "+50% vs. semana anterior", sentido: "sobe" });
  assert.deepEqual(I.variacao(5, 10), { texto: "−50% vs. semana anterior", sentido: "desce" });
  assert.equal(I.variacao(3, 0).sentido, "");
  assert.equal(I.nomeDia("2026-01-10", "2026-01-10"), "Hoje");
  assert.equal(I.nomeDia("2026-01-09", "2026-01-10"), "Ontem");
  assert.equal(I.nomeDia("2026-01-05", "2026-01-10"), "seg, 05/01");
  const g = I.agruparPorDia([{ ultimo: "2026-01-09T10:00:00Z" }, { ultimo: "2026-01-09T08:00:00Z" }, { ultimo: "2026-01-05T09:00:00Z" }]);
  assert.deepEqual(g.map((d) => [d.dia, d.itens.length]), [["2026-01-09", 2], ["2026-01-05", 1]]);
  assert.equal(I.verbos(["criar", "atualizar", "ligar"]), "criou, atualizou e ligou");
  assert.equal(I.verbos(["ligar", "manutencao"]), "ligou");
  assert.equal(I.verbos(["manutencao"]), "manutenção");
});

test("a raiz abre a atividade recente, com indicadores, gráfico e links para o grafo", async () => {
  const { ctx, page, erros } = await abrirInicio(srv);
  await pronto(page);
  assert.match(await page.title(), /^Início — teste$/);
  const kpis = await page.$$eval(".in-kpis li", (l) => l.map((x) => [x.querySelector(".in-kpi-rot").textContent, x.querySelector(".in-kpi-num").textContent]));
  assert.deepEqual(kpis, [["Escritas em 7 dias", "7"], ["Itens tocados", "7"], ["Itens criados", "3"], ["Agentes ativos", "2"]]);
  assert.equal(await page.locator(".in-dias .in-barra").count(), 14);
  assert.match(await page.locator(".in-dias").getAttribute("aria-label"), /7 no total/);
  // removido: sem link; existente: abre o nó no grafo
  assert.equal(await page.locator(".in-removido", { hasText: "conceito:fantasma" }).count(), 1);
  const link = page.locator('.in-item a[href="index.html#sel=decisao%3Ausar-kafka"]');
  assert.equal(await link.count(), 1);
  assert.equal(await page.locator('a[href="tarefa.html?t=ie-600"]').count(), 1);
  assert.equal(await page.locator("#in-todos").count(), 0, "com KG_PROJETO não há lista de projetos");
  await link.click();
  await page.waitForSelector("body[data-pronto='1']");
  assert.match(page.url(), /\/index\.html#sel=decisao%3Ausar-kafka/);
  assert.equal(await page.locator('#link-inicio[href="./"]').count(), 1);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("link antigo da raiz com estado do grafo (#…) cai no grafo", async () => {
  const { ctx, page } = await abrirInicio(srv, null, "#sel=decisao%3Ausar-kafka");
  await page.waitForSelector("body[data-pronto='1']");
  assert.match(page.url(), /\/index\.html#sel=decisao%3Ausar-kafka$/);
  await ctx.close();
});

test("sem escritas na janela: aviso e indicadores zerados", async () => {
  const { ctx, page, erros } = await abrirInicio(srvVazio);
  await pronto(page);
  assert.match(await page.textContent("#in-status"), /Nenhuma escrita no grafo nos últimos 14 dias/);
  assert.equal(await page.locator(".in-kpis li .in-kpi-num").first().textContent(), "0");
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("celular (iPhone 15): uma coluna, barra inferior fixa, alvos de toque e axe sem violações nos temas", async () => {
  const { ctx, page, erros } = await abrirInicio(srv, { width: 393, height: 852 });
  await pronto(page);
  assert.ok(await semRolagemHorizontal(page), "sem rolagem horizontal");
  const nav = await page.$eval(".in-nav", (e) => ({ pos: getComputedStyle(e).position, base: Math.round(e.getBoundingClientRect().bottom) }));
  assert.deepEqual(nav, { pos: "fixed", base: 852 });
  const alturas = await page.$$eval(".in-nav a, .in-abrir, #in-tema", (l) => l.map((e) => e.getBoundingClientRect().height));
  assert.ok(alturas.every((h) => h >= 44), `alvos ≥ 44px: ${alturas}`);
  const kpis = await page.$$eval(".in-kpis li", (l) => new Set(l.map((e) => Math.round(e.getBoundingClientRect().left))).size);
  assert.equal(kpis, 2, "indicadores em duas colunas");
  for (const tema of ["grafite", "papel"]) {
    await page.evaluate((t) => { document.documentElement.dataset.tema = t; }, tema);
    assert.deepEqual(await auditarAxe(page), [], `axe no tema ${tema}`);
  }
  assert.deepEqual(erros, []);
  await ctx.close();
});
