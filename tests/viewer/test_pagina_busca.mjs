// Página de busca (spec grafo-conhecimento/pagina-de-busca): resultados, destaque, facetas, links profundos, celular e tema.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { RAIZ, FIXTURE, FIX_CANVAS, abrirNavegador, auditarAxe, servirCanvas, semRolagemHorizontal } from "./ajuda.mjs";

const BUSCA = JSON.parse(readFileSync(join(RAIZ, "tests", "fixtures", "kg_busca.json"), "utf8"));
const ler = (n) => JSON.parse(readFileSync(join(FIX_CANVAS, n + ".json"), "utf8"));
const CANVASES = [["nucleo", ler("nucleo")], ["leitura", ler("leitura")]];

/** Grafo da fixture de busca + os nós que os canvases citam (copiados da fixture de exploração). */
function grafoComCitados() {
  const g = structuredClone(BUSCA.grafo);
  const tem = new Set(g.nos.map((n) => n.id));
  const exp = new Map(FIXTURE.grafo.nos.map((n) => [n.id, n]));
  const citados = new Set(JSON.stringify(CANVASES).match(/[a-z-]+:[a-z0-9]+(?:-[a-z0-9]+)*/g));
  for (const id of citados) if (!tem.has(id) && exp.has(id)) { g.nos.push(exp.get(id)); tem.add(id); }
  return g;
}

let browser, srv;
before(async () => {
  browser = await abrirNavegador();
  srv = await servirCanvas(grafoComCitados(), CANVASES, { agora: BUSCA.agora });
});
after(async () => { await browser?.close(); srv?.fechar(); });

async function abrirBusca(consulta, opcoes = {}) {
  const { viewport, antes } = opcoes;
  const ctx = await browser.newContext({ viewport: viewport || { width: 1440, height: 900 } });
  if (antes) await ctx.addInitScript(antes);
  const page = await ctx.newPage();
  const erros = [], externas = [], metodos = [];
  page.on("pageerror", (e) => erros.push(e.message));
  page.on("dialog", (d) => { erros.push("dialog: " + d.message()); d.dismiss(); });
  page.on("request", (r) => { if (!r.url().startsWith(srv.url)) externas.push(r.url()); metodos.push(r.method()); });
  const p = new URLSearchParams(consulta);
  p.set("agora", BUSCA.agora);
  await page.goto(srv.url + "busca.html?" + p.toString());
  await page.waitForSelector("body[data-pronto='1']");
  return { page, ctx, erros, externas, metodos };
}

const ids = (page) => page.$$eval("#pb-lista > li", (x) => x.map((l) => l.dataset.id));

test("abrir por URL restaura consulta e filtro; somente leitura e sem requisições externas", async () => {
  const { page, ctx, erros, externas, metodos } = await abrirBusca("q=saque kyc&natureza=no");
  assert.equal(await page.inputValue("#pb-q"), "saque kyc");
  const naturezas = await page.$$eval("#pb-lista > li", (x) => x.map((l) => l.dataset.natureza));
  assert.ok(naturezas.length > 0 && naturezas.every((n) => n === "no"), naturezas.join());
  assert.match(await page.textContent("#pb-total"), new RegExp(`^${naturezas.length} resultados? para “saque kyc”`));
  assert.ok(await page.$eval("#pb-facetas-corpo input[value=no]", (c) => c.checked));
  assert.equal(await page.$eval("#pb-lista mark", (m) => m.textContent.toLowerCase()), "saque");
  assert.deepEqual([erros, externas], [[], []]);
  assert.ok(metodos.every((m) => m === "GET"));
  await ctx.close();
});

test("digitar busca sem recarregar e voltar no navegador restaura a busca anterior", async () => {
  const { page, ctx } = await abrirBusca("");
  await page.fill("#pb-q", "wallet");
  await page.press("#pb-q", "Enter");
  await page.waitForFunction(() => location.search.includes("q=wallet"));
  const primeira = await ids(page);
  await page.fill("#pb-q", "bonus");
  await page.press("#pb-q", "Enter");
  await page.waitForFunction(() => location.search.includes("q=bonus"));
  assert.notDeepEqual(await ids(page), primeira);
  await page.goBack();
  await page.waitForFunction(() => location.search.includes("q=wallet"));
  assert.equal(await page.inputValue("#pb-q"), "wallet");
  assert.deepEqual(await ids(page), primeira);
  await ctx.close();
});

test("seção casada de um canvas leva ao grafo com o canvas aberto nessa seção", async () => {
  const { page, ctx } = await abrirBusca("q=armadilha");
  const canvas = page.locator("#pb-lista > li[data-id=nucleo]");
  assert.equal(await canvas.getAttribute("data-natureza"), "canvas");
  const secao = canvas.locator(".pb-secao", { hasText: "Fluxo" });
  assert.match(await secao.getAttribute("href"), /^index\.html#c=nucleo&secao=fluxo/);
  await secao.click();
  await page.waitForURL(/index\.html#.*c=nucleo/);
  await page.waitForSelector("#leitor:not([hidden]) #leitor-quadro");
  assert.ok((await page.evaluate(() => location.hash)).includes("secao=fluxo"));
  await ctx.close();
});

test("texto com marcação aparece literalmente, sem executar", async () => {
  const { page, ctx, erros } = await abrirBusca("q=alert");
  const txt = await page.textContent("#pb-lista");
  assert.ok(txt.includes("<script>alert(1)</script>"), txt);
  assert.equal(await page.$$eval("#pb-lista script, #pb-lista img", (x) => x.length), 0);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("cartão de destaque para a entidade principal, com vizinhos, canvases e atalhos", async () => {
  const { page, ctx } = await abrirBusca("q=enginex-wallet");
  assert.equal(await page.isVisible("#pb-destaque"), true);
  assert.equal(await page.textContent("#pb-destaque .pb-dest-titulo"), "enginex-wallet");
  assert.match(await page.textContent("#pb-destaque .pb-dest-apelidos"), /Carteira digital/);
  const vizinhos = await page.$$eval("#pb-destaque .pb-dest-vizinhos li", (x) => x.length);
  assert.ok(vizinhos > 0 && vizinhos <= 6);
  assert.ok((await page.textContent("#pb-destaque .pb-dest-canvases")).includes("Carteira: saque com KYC"));
  assert.match(await page.getAttribute("#pb-destaque .pb-acao >> nth=0", "href"), /^index\.html#sel=servico:enginex-wallet/);
  // pelo apelido também
  await page.fill("#pb-q", "carteira digital");
  await page.press("#pb-q", "Enter");
  await page.waitForFunction(() => location.search.includes("carteira"));
  assert.equal(await page.textContent("#pb-destaque .pb-dest-titulo"), "enginex-wallet");
  await ctx.close();
});

test("consulta ambígua não mostra o cartão; filtro só de canvases também não", async () => {
  const { page, ctx } = await abrirBusca("q=ledger");
  // pré-condição do cenário: os dois primeiros têm pontuações próximas e nenhum título é igual a "ledger"
  const [a, b] = await page.evaluate(async () => {
    const [g, t] = await Promise.all([fetch("graph.json").then((r) => r.json()), fetch("canvas/textos.json").then((r) => r.json())]);
    return window.KGBusca.buscarTudo(g, "ledger", { canvases: t, agora: new Date(new URLSearchParams(location.search).get("agora")) })
      .resultados.slice(0, 2).map((r) => r.pontuacao);
  });
  assert.ok(a < 1.5 * b, `${a} × ${b}`);
  assert.equal(await page.isVisible("#pb-destaque"), false);
  await ctx.close();
  const so = await abrirBusca("q=enginex-wallet&natureza=canvas");
  assert.equal(await so.page.isVisible("#pb-destaque"), false);
  await so.ctx.close();
});

test("facetas filtram, contam ignorando a própria faceta e vão para a URL", async () => {
  const { page, ctx } = await abrirBusca("q=saque");
  const nTipos = await page.$$eval("[data-faceta=tipos] input", (x) => x.length);
  await page.check("#pb-facetas-corpo [data-faceta=dominios] input[value=carteira]");
  await page.waitForFunction(() => location.search.includes("dominios=carteira"));
  const doms = await page.$$eval("#pb-lista > li", (x) => x.map((l) => l.dataset.dominio));
  assert.ok(doms.length && doms.every((d) => d === "carteira"), doms.join());
  // a faceta de domínio continua listando os outros domínios (não conta o próprio filtro)
  assert.ok(await page.$$eval("[data-faceta=dominios] input", (x) => x.length) >= 1);
  assert.ok(await page.$$eval("[data-faceta=tipos] input", (x) => x.length) <= nTipos);
  assert.equal(await page.isVisible(".pb-limpar"), true);
  await page.click(".pb-limpar");
  await page.waitForFunction(() => !location.search.includes("dominios"));
  await ctx.close();
});

test("termo ausente: aviso com o termo riscado e resultados parciais", async () => {
  const { page, ctx } = await abrirBusca("q=saque xyzinexistente");
  assert.equal(await page.isVisible("#pb-aviso"), true);
  assert.match(await page.textContent("#pb-aviso"), /Nenhum resultado com todos os termos\. Faltando: xyzinexistente/);
  assert.equal(await page.textContent("#pb-aviso s"), "xyzinexistente");
  assert.ok((await ids(page)).length > 0);
  const vazio = await abrirBusca("q=qwertyuiop&tipos=servico");
  assert.match(await vazio.page.textContent("#pb-aviso"), /Nenhum resultado para “qwertyuiop”.*filtros ativos/s);
  await vazio.ctx.close();
  await ctx.close();
});

test("teclado: barra foca a busca, setas percorrem e Enter abre o resultado", async () => {
  const { page, ctx } = await abrirBusca("q=rollover");
  await page.click("#pb-total");
  await page.keyboard.press("/");
  assert.equal(await page.evaluate(() => document.activeElement.id), "pb-q");
  await page.keyboard.press("ArrowDown");
  const primeiro = await page.evaluate(() => document.activeElement.getAttribute("href"));
  assert.match(primeiro, /^index\.html#/);
  await page.keyboard.press("ArrowDown");
  assert.notEqual(await page.evaluate(() => document.activeElement.getAttribute("href")), primeiro);
  await page.keyboard.press("ArrowUp");
  assert.equal(await page.evaluate(() => document.activeElement.getAttribute("href")), primeiro);
  await page.keyboard.press("Enter");
  await page.waitForURL(/index\.html#/);
  await ctx.close();
});

test("celular: sem rolagem horizontal, facetas atrás de Filtros e destaque antes da lista", async () => {
  const { page, ctx } = await abrirBusca("q=enginex-wallet", { viewport: { width: 360, height: 780 } });
  assert.ok(await semRolagemHorizontal(page));
  assert.equal(await page.isVisible("#pb-facetas-corpo"), false);
  await page.click("#pb-btn-facetas");
  assert.equal(await page.isVisible("#pb-facetas-corpo"), true);
  assert.equal(await page.getAttribute("#pb-btn-facetas", "aria-expanded"), "true");
  const y = await page.evaluate(() => [document.querySelector("#pb-destaque").getBoundingClientRect().top,
    document.querySelector("#pb-lista").getBoundingClientRect().top]);
  assert.ok(y[0] < y[1], y.join());
  assert.ok(await semRolagemHorizontal(page));
  await ctx.close();
});

test("tema compartilhado com o grafo e acessibilidade", async () => {
  const { page, ctx } = await abrirBusca("q=saque", { antes: () => localStorage.setItem("kg-viewer:tema", JSON.stringify("pergaminho")) });
  assert.equal(await page.getAttribute("html", "data-tema"), "pergaminho");
  assert.match(await page.getAttribute("#pb-voltar", "href"), /^index\.html/);
  assert.deepEqual(await auditarAxe(page), []);
  await ctx.close();
});
