// Página e índice de tarefas: dados, navegação, temas, responsividade e acessibilidade.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { RAIZ, abrirNavegador, auditarAxe, servirCanvas, semRolagemHorizontal } from "./ajuda.mjs";

const BASE = JSON.parse(readFileSync(join(RAIZ, "tests", "fixtures", "kg_busca.json"), "utf8"));
const TAREFA = "tarefa-ie-582";
function grafoTarefa() {
  const g = structuredClone(BASE.grafo);
  for (const n of g.nos) {
    if (["servico:enginex-wallet", "regra-negocio:saque-exige-kyc-aprovado"].includes(n.id))
      n.tags = [...n.tags, TAREFA];
  }
  g.nos.find((n) => n.id === "regra-negocio:saque-exige-kyc-aprovado").tipo = "decisao";
  g.nos.find((n) => n.id === "regra-negocio:saque-exige-kyc-aprovado").ciclo.proximaRevisao = "2026-01-01T00:00:00Z";
  return g;
}
const canvas = {
  id: "ie582-resumo", titulo: "Resumo IE-582", tags: [TAREFA], estado: "atual", revisao: 1,
  fontes: [], criadoEm: "2026-01-02T00:00:00Z", atualizadoEm: "2026-01-03T00:00:00Z",
  criadoPor: "teste", secoes: [],
};

let browser, srv;
before(async () => {
  browser = await abrirNavegador();
  srv = await servirCanvas(grafoTarefa(), [], {
    agora: BASE.agora,
    brutos: { "ie582-resumo": canvas },
  });
});
after(async () => { await browser?.close(); srv?.fechar(); });

async function abrirTarefa(path, viewport) {
  const ctx = await browser.newContext({ viewport: viewport || { width: 1440, height: 900 } });
  const page = await ctx.newPage();
  const erros = [], externas = [], falhas = [];
  page.on("pageerror", (e) => erros.push(e.message));
  page.on("request", (r) => { if (!r.url().startsWith(srv.url)) externas.push(r.url()); });
  page.on("response", (r) => { if (r.status() >= 400) falhas.push(`${r.status()} ${r.url()}`); });
  await page.goto(srv.url + path);
  if (path.startsWith("index.html")) await page.waitForSelector("body[data-pronto='1']");
  else if (path.includes("?t=")) await page.waitForFunction(() => document.querySelector("#pt-status")?.textContent === "");
  else await page.waitForSelector(".pt-cartao");
  return { page, ctx, erros, externas, falhas };
}

test("índice lista tarefas em cartões com nós, canvases, specs e pendentes", async () => {
  const { page, ctx, erros } = await abrirTarefa("tarefa.html");
  assert.equal(await page.locator(".pt-cartao").count(), 1);
  assert.equal(await page.locator(".pt-cartao-id").first().textContent(), "ie-582");
  assert.match(await page.locator(".pt-cartao").first().getAttribute("href"), /^tarefa\.html\?t=ie-582$/);
  const rotulo = await page.locator(".pt-cartao").first().getAttribute("aria-label");
  assert.match(rotulo, /2 nós, 1 canvas, 0 specs, 1 pendente/);
  assert.equal(await page.locator(".pt-cartao-destaque").first().textContent(), "Saque exige KYC aprovado");
  await page.locator(".pt-busca").fill("nada-disso");
  assert.equal(await page.locator(".pt-cartao").count(), 0);
  assert.ok(await page.locator(".pt-vazio-busca").isVisible());
  await page.locator(".pt-busca").fill("");
  await page.locator(".pt-filtro[data-valor='encerrada']").click();
  assert.equal(await page.locator(".pt-cartao").count(), 0);
  await page.locator(".pt-filtro[data-valor='todas']").click();
  assert.equal(await page.locator(".pt-cartao").count(), 1);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("índice móvel sem overflow e sem violações axe", async () => {
  const { page, ctx } = await abrirTarefa("tarefa.html", { width: 390, height: 844 });
  for (const tema of ["grafite", "papel"]) {
    await page.evaluate((t) => { document.documentElement.dataset.tema = t; }, tema);
    assert.ok(await semRolagemHorizontal(page), `overflow horizontal no tema ${tema}`);
  }
  assert.deepEqual(await auditarAxe(page), []);
  await ctx.close();
});

test("página exibe destaque, seções com atalhos, canvas, specs, pendente e relações com links profundos", async () => {
  const { page, ctx, erros, externas, falhas } = await abrirTarefa("tarefa.html?t=ie-582");
  assert.ok((await page.locator("#pt-conteudo").boundingBox()).width > 900, "conteúdo desktop não deve ficar preso à coluna global do main");
  assert.equal(await page.locator(".pt-hero .pt-titulo").textContent(), "ie-582");
  assert.equal(await page.locator(".pt-hero .pt-lede").textContent(), "Saque exige KYC aprovado");
  const titulos = await page.locator(".pt-secao h2").allTextContents();
  assert.deepEqual(titulos, ["Decisões1", "Conhecimento1", "Canvases1", "Specs0", "Pendentes1", "Relações1"]);
  assert.equal(await page.locator(".pt-indice-secoes a").count(), titulos.length);
  assert.equal(await page.locator(".pt-indice-secoes a").first().getAttribute("href"), "#sec-decisoes");
  assert.ok((await page.locator("#sec-canvases").textContent()).includes("Resumo IE-582"));
  assert.ok((await page.locator("#sec-pendentes").textContent()).includes("vencido"));
  assert.match(await page.locator(".pt-no h3 a").first().getAttribute("href"), /^index\.html#sel=/);
  assert.match(await page.locator(".pt-acoes a").filter({ hasText: "Abrir no espaço" }).getAttribute("href"), /^index\.html#c=/);
  assert.equal(await page.locator(".pt-migalha").getAttribute("href"), "tarefa.html");
  assert.deepEqual([erros, externas, falhas], [[], [], []]);
  await ctx.close();
});

test("link de tarefa nos filtros e cabeçalho; vista móvel sem overflow e sem violações axe graves", async () => {
  const { page, ctx } = await abrirTarefa("index.html");
  assert.equal(await page.locator("header").getByRole("link", { name: "Tarefas" }).getAttribute("href"), "tarefa.html");
  await page.locator("#sec-tarefas").evaluate((e) => { e.hidden = false; e.open = true; });
  await page.locator("#f-tarefas input").first().check();
  assert.match(await page.locator("#link-pagina-tarefa").getAttribute("href"), /^tarefa\.html\?t=/);
  assert.ok(await semRolagemHorizontal(page));
  const violacoes = await auditarAxe(page);
  assert.deepEqual(violacoes, []);
  await ctx.close();
});

test("página funciona nos temas em viewport móvel: topo numa linha, sem overflow e sem violações axe", async () => {
  const { page, ctx } = await abrirTarefa("tarefa.html?t=ie-582", { width: 390, height: 844 });
  for (const tema of ["grafite", "papel", "pergaminho"]) {
    await page.evaluate((t) => { document.documentElement.dataset.tema = t; }, tema);
    assert.ok(await semRolagemHorizontal(page), `overflow horizontal no tema ${tema}`);
    assert.ok(await page.locator(".pt-titulo").isVisible());
    const topo = await page.locator(".pt-topo").boundingBox();
    assert.ok(topo.height <= 60, `topo quebrou em várias linhas no tema ${tema} (${topo.height}px)`);
    const hero = await page.locator(".pt-hero").boundingBox();
    assert.ok(hero.y >= topo.y + topo.height, "destaque sobreposto ao topo");
  }
  assert.deepEqual(await auditarAxe(page), []);
  await ctx.close();
});

test("Copiar Markdown usa o conteúdo exato da rota da tarefa", async () => {
  const { page, ctx } = await abrirTarefa("tarefa.html?t=ie-582");
  await ctx.grantPermissions(["clipboard-read", "clipboard-write"], { origin: srv.url.slice(0, -1) });
  const esperado = await page.evaluate(async () => (await fetch("tarefa/ie-582.md")).text());
  await page.locator("#pt-copiar").click();
  await page.waitForFunction(() => document.querySelector("#pt-copiar")?.textContent === "Copiado");
  assert.equal(await page.evaluate(() => navigator.clipboard.readText()), esperado);
  await ctx.close();
});
