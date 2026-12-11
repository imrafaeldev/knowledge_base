// Modo Mudanças (visualizador-exploracao): período, marcas por operação, painel por dia, foco ao clicar, URL e acessibilidade.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
import { FIXTURE, servir, abrirNavegador, abrir, esperar } from "./ajuda.mjs";
import { EVENTOS } from "./diario_fixture.mjs";

const M = createRequire(import.meta.url)("../../knowledge/viewer/mudancas.js");

let browser, srv, srvVazio;
before(async () => {
  browser = await abrirNavegador();
  srv = await servir(FIXTURE.grafo, "teste", { diario: EVENTOS });
  srvVazio = await servir(FIXTURE.grafo, "teste", { diario: { "2025-01": [EVENTOS["2025-12"][0]] } });
});
after(async () => { await browser?.close(); srv?.fechar(); srvVazio?.fechar(); });

const classes = (page, id) => page.evaluate((i) => window.KGViewer.estado.cy.getElementById(i).classes(), id);
const comClasse = (page, c) => page.evaluate((k) => window.KGViewer.estado.cy.elements("." + k).map((e) => e.id()).sort(), c);
const hashParams = (page) => page.evaluate(() => Object.fromEntries(new URLSearchParams(location.hash.slice(1))));
const prontoMud = (page) => page.waitForFunction(() => window.KGViewer.estado.mudancas && !window.KGViewer.estado.mudancas.carregando);
const estiloNo = (page, id, prop) => page.evaluate(([i, p]) => window.KGViewer.estado.cy.getElementById(i).style(p), [id, prop]);

// ---------------------------------------------------------------- partes puras

test("3.1 período: só 24h, 7d, 30d e datas existentes valem", () => {
  for (const v of ["24h", "7d", "30d", "2026-01-05"]) assert.equal(M.periodoValido(v), v);
  for (const v of ["", null, undefined, "1h", "ontem", "2026-13-40", "2026-02-30", "2026-1-5"]) assert.equal(M.periodoValido(v), "", String(v));
});

test("3.1 a rota do diário recebe o início do período e o limite só com o relógio fixado", () => {
  const agora = new Date("2026-01-10T00:00:00Z");
  assert.equal(M.urlDiario("24h", agora, false), "diario.json?desde=2026-01-09T00%3A00%3A00Z");
  assert.equal(M.urlDiario("7d", agora, true), "diario.json?desde=2026-01-03T00%3A00%3A00Z&ate=2026-01-10T00%3A00%3A01Z");
  assert.equal(M.urlDiario("2025-12-20", agora, false), "diario.json?desde=2025-12-20T00%3A00%3A00Z");
});

test("3.1 marcas por nó: criado > alterado > revalidado; aresta marca as duas pontas como alterado", () => {
  const marcas = M.marcasPorNo(EVENTOS["2026-01"]);
  assert.equal(M.marcaPrincipal(marcas.get("conceito:hub-central")), "criado");
  assert.equal(M.marcaPrincipal(marcas.get("endpoint:post-withdraw")), "alterado");
  assert.equal(M.marcaPrincipal(marcas.get("evento:wallet-debited")), "revalidado");
  assert.equal(M.marcaPrincipal(marcas.get("servico:enginex-wallet")), "alterado");
  assert.equal(M.marcaPrincipal(marcas.get("conceito:titulo-longo")), "alterado");
  assert.equal(marcas.has("fluxo-antigo"), false, "canvas e remoção não marcam nós");
  const duplo = M.marcasPorNo([{ operacao: "criar", natureza: "no", id: "a:b" }, { operacao: "revalidar", natureza: "no", id: "a:b" }]);
  assert.deepEqual(duplo.get("a:b"), { criado: true, alterado: false, revalidado: true });
});

test("3.1 agrupamento por dia: dia mais recente primeiro, eventos do mais recente ao mais antigo", () => {
  const g = M.agruparPorDia([...EVENTOS["2025-12"], ...EVENTOS["2026-01"]]);
  assert.deepEqual(g.map((x) => x.dia), ["2026-01-09", "2026-01-08", "2026-01-05", "2025-12-20"]);
  assert.deepEqual(g[0].eventos.map((e) => M.hora(e.em)), ["23:00Z", "22:00Z", "15:30Z", "12:00Z", "10:00Z"]);
  assert.deepEqual(M.agruparPorDia([]), []);
});

// ---------------------------------------------------------------- navegador

test("3.1 o controle do cabeçalho liga o modo, escolhe o período e grava na URL", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "");
  assert.equal(await page.getAttribute("#btn-mudancas", "aria-pressed"), "false");
  assert.equal(await page.isHidden("#mud-periodo"), true);
  assert.equal((await hashParams(page)).mud, undefined);
  await page.click("#btn-mudancas");
  await prontoMud(page);
  assert.equal(await page.getAttribute("#btn-mudancas", "aria-pressed"), "true");
  assert.equal((await hashParams(page)).mud, "7d", "padrão 7 dias");
  assert.deepEqual(await page.$$eval("#mud-periodo option", (o) => o.map((x) => x.value)), ["24h", "7d", "30d", "data"]);
  await page.selectOption("#mud-periodo", "24h");
  await prontoMud(page);
  assert.equal((await hashParams(page)).mud, "24h");
  await page.selectOption("#mud-periodo", "data");
  await page.fill("#mud-data", "2025-12-01");
  await page.dispatchEvent("#mud-data", "change");
  await page.waitForFunction(() => window.KGViewer.estado.mudancas.periodo === "2025-12-01");
  assert.equal((await hashParams(page)).mud, "2025-12-01");
  await page.click("#btn-mudancas");
  assert.equal(await page.getAttribute("#btn-mudancas", "aria-pressed"), "false");
  assert.equal((await hashParams(page)).mud, undefined, "desligar limpa a URL");
  assert.equal(await page.isHidden("#mudancas"), true);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("3.2 24 h: nós marcados pela forma do contorno por operação e o resto atenuado", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "mud=24h");
  await prontoMud(page);
  assert.deepEqual(await comClasse(page, "mud-criado"), ["conceito:hub-central"]);
  assert.deepEqual(await comClasse(page, "mud-alterado"), ["conceito:titulo-longo", "endpoint:post-withdraw", "servico:enginex-wallet"]);
  assert.deepEqual(await comClasse(page, "mud-revalidado"), ["evento:wallet-debited"]);
  assert.equal(await estiloNo(page, "conceito:hub-central", "outline-style"), "solid");
  assert.equal(await estiloNo(page, "endpoint:post-withdraw", "outline-style"), "dashed");
  assert.equal(await estiloNo(page, "evento:wallet-debited", "outline-style"), "dotted");
  const cores = await Promise.all(["conceito:hub-central", "endpoint:post-withdraw", "evento:wallet-debited"].map((id) => estiloNo(page, id, "outline-color")));
  assert.equal(new Set(cores).size, 3, "cor e forma distintas por operação");
  const fora = await comClasse(page, "mud-fora");
  assert.ok(fora.includes("decisao:usar-kafka"), "criado há 5 dias fica fora das 24 h");
  assert.ok(!fora.includes("conceito:hub-central"));
  await page.waitForFunction(() => window.KGViewer.estado.cy.getElementById("decisao:usar-kafka").style("opacity") === "0.3");
  // nós visíveis e posições não mudam: a marca é só estilo
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.nodes().length > 20), true);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("3.2 o painel lista os eventos agrupados por dia, com operação, item, autor e tarefa", async () => {
  const { page, ctx } = await abrir(browser, srv, "mud=7d");
  await prontoMud(page);
  const dias = await page.$$eval("#mudancas .dia-mud", (h) => h.map((x) => x.textContent.trim().split(" ")[0]));
  assert.deepEqual(dias, ["2026-01-09", "2026-01-08", "2026-01-05"], "30 dias antigos ficam de fora dos 7");
  const linhas = await page.$$eval("#mudancas .evento-mud", (b) => b.map((x) => x.textContent.replace(/\s+/g, " ").trim()));
  assert.equal(linhas.length, 7);
  const hub = linhas.find((l) => l.includes("Hub central da plataforma"));
  assert.match(hub, /10:00Z/);
  assert.match(hub, /criou/);
  assert.match(hub, /ana · ie-600/);
  assert.match(linhas.find((l) => l.includes("POST /v1/withdraw")), /atualizou.*\(resumo, nivel\).*bia/);
  assert.match(linhas.find((l) => l.includes("wallet.debited")), /revalidou \(inalterado\)/);
  assert.match(linhas.find((l) => l.includes("ligou") || l.includes("→")), /ligou.*→.*relacionado-a/);
  assert.match(linhas.find((l) => l.includes("fluxo-antigo")), /removeu.*removido/);
  assert.match(linhas.find((l) => l.includes("conceito:fantasma")), /removido/, "nó que não existe mais vem marcado");
  assert.match(await page.textContent("#mudancas .resumo-mud"), /7 eventos em \d+ nós/);
  assert.match(await page.textContent("#mudancas .legenda-mud"), /criado\s*3.*alterado\s*3.*revalidado\s*1/);
  await ctx.close();
});

test("3.2 clicar num evento foca o item no grafo (nó, relação) e o item removido só avisa", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "mud=24h");
  await prontoMud(page);
  await page.click('#mudancas .evento-mud[data-id="evento:wallet-debited"]');
  await page.waitForFunction(() => new URLSearchParams(location.hash.slice(1)).get("sel") === "evento:wallet-debited");
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.getElementById("evento:wallet-debited").selected()), true);
  assert.match(await page.textContent("#detalhes"), /wallet\.debited/);
  assert.equal((await hashParams(page)).mud, "24h", "o modo continua ligado");
  await page.click('#mudancas .evento-mud[data-natureza="aresta"]');
  await page.waitForFunction(() => /titulo-longo/.test(new URLSearchParams(location.hash.slice(1)).get("sel") || ""));
  await page.dispatchEvent('#mudancas .evento-mud[data-id="fluxo-antigo"]', "click");
  await page.waitForFunction(() => /removido/.test(document.querySelector("#anuncio").textContent));
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("3.1 compartilhar: abrir a URL com o modo em outra aba mostra o mesmo período", async () => {
  const a = await abrir(browser, srv, "mud=2025-12-20");
  await prontoMud(a.page);
  const url = a.page.url();
  const dias = await a.page.$$eval("#mudancas .dia-mud", (h) => h.length);
  const b = await a.ctx.browser().newContext({ viewport: { width: 1440, height: 900 } });
  const pagina = await b.newPage();
  await pagina.goto(url);
  await pagina.waitForSelector("body[data-pronto='1']");
  await prontoMud(pagina);
  assert.equal(await pagina.evaluate(() => window.KGViewer.estado.mudancas.periodo), "2025-12-20");
  assert.equal(await pagina.getAttribute("#btn-mudancas", "aria-pressed"), "true");
  assert.equal(await pagina.inputValue("#mud-data"), "2025-12-20");
  assert.equal(await pagina.$$eval("#mudancas .dia-mud", (h) => h.length), dias);
  assert.equal(dias, 4, "a data inicial inclui dezembro");
  await pagina.reload();
  await pagina.waitForSelector("body[data-pronto='1']");
  await prontoMud(pagina);
  assert.equal(await pagina.evaluate(() => window.KGViewer.estado.mudancas.periodo), "2025-12-20", "sobrevive ao recarregamento");
  await b.close();
  await a.ctx.close();
});

test("3.1 período sem mudanças: o painel avisa e o grafo fica sem atenuação", async () => {
  const { page, ctx, erros } = await abrir(browser, srvVazio, "mud=30d");
  await prontoMud(page);
  assert.match(await page.textContent("#mudancas"), /Não houve mudanças neste período/);
  assert.deepEqual(await comClasse(page, "mud-fora"), []);
  for (const c of ["mud-criado", "mud-alterado", "mud-revalidado"]) assert.deepEqual(await comClasse(page, c), [], c);
  assert.equal(await estiloNo(page, "servico:enginex-wallet", "opacity"), "1");
  assert.equal(await page.getAttribute("#btn-mudancas", "aria-pressed"), "true");
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("3.1 período inválido na URL é ignorado; sem rota do diário o painel explica", async () => {
  const a = await abrir(browser, srv, "mud=ontem");
  assert.equal(await a.page.getAttribute("#btn-mudancas", "aria-pressed"), "false");
  assert.equal(await a.page.evaluate(() => window.KGViewer.estado.mudancas), null);
  await a.ctx.close();
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const page = await ctx.newPage();
  await page.route("**/diario.json*", (r) => r.fulfill({ status: 404, body: "nao" }));
  await page.goto(srv.url + "index.html#agora=" + encodeURIComponent(FIXTURE.agora) + "&mud=7d");
  await page.waitForSelector("body[data-pronto='1']");
  await prontoMud(page);
  assert.match(await page.textContent("#mudancas"), /Não foi possível ler o diário/);
  assert.deepEqual(await comClasse(page, "mud-fora"), []);
  await ctx.close();
});

test("3.1 só leitura: o modo faz apenas GET e nenhuma requisição externa", async () => {
  const { page, ctx, metodos, externas } = await abrir(browser, srv, "");
  await page.click("#btn-mudancas");
  await prontoMud(page);
  await page.selectOption("#mud-periodo", "30d");
  await prontoMud(page);
  assert.deepEqual([...new Set(metodos)], ["GET"]);
  assert.deepEqual(externas, []);
  await ctx.close();
});

test("3.2 as marcas convivem com seleção, lentes e troca de tema", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "mud=24h");
  await prontoMud(page);
  await page.selectOption("#f-lente", "idade");
  await esperar(page, 100);
  assert.deepEqual(await comClasse(page, "mud-criado"), ["conceito:hub-central"], "lente não apaga a marca");
  await page.evaluate(() => window.KG.trocarTema("papel"));
  await esperar(page, 150);
  assert.deepEqual(await comClasse(page, "mud-revalidado"), ["evento:wallet-debited"]);
  assert.equal(await estiloNo(page, "evento:wallet-debited", "outline-style"), "dotted");
  await page.evaluate(() => window.KG.trocarTema("grafite"));
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("3.3 celular: o controle cabe no cabeçalho, com alvo de 44 px, e o painel lista os eventos", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "", { viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true });
  await page.click("#btn-mudancas");
  await prontoMud(page);
  await page.waitForFunction(() => document.body.dataset.folha === "painel" &&
    getComputedStyle(document.querySelector("#painel")).visibility === "visible");
  const caixa = await page.locator("#btn-mudancas").boundingBox();
  assert.ok(caixa.width >= 44 && caixa.height >= 44, JSON.stringify(caixa));
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1), true, "sem rolagem horizontal");
  assert.equal(await page.locator("#mudancas").isVisible(), true, "o histórico fica visível ao ativar no celular");
  const sel = await page.locator("#mud-periodo").boundingBox();
  assert.ok(sel.x + sel.width <= 390 && sel.x >= 0);
  assert.equal(await page.$$eval("#mudancas .evento-mud", (b) => b.length), 7);
  assert.deepEqual(erros, []);
  await ctx.close();
});
