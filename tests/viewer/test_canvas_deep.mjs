// Navegação deep no leitor (spec conhecimento-canvas/documentacao-profunda, "Navegação no leitor").
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FIXTURE, FIX_CANVAS, abrirNavegador, abrirCanvas, auditarAxe, semRolagemHorizontal, servirCanvas } from "./ajuda.mjs";

const ler = (n) => JSON.parse(readFileSync(join(FIX_CANVAS, "deep", n + ".json"), "utf8"));
const INDICE = ler("indice");
// o grafo do navegador não tem a fonte doc do teste Python: usa uma fonte de conversa
INDICE.documentacao.fontes[0].fonte = "conversa:leitura do serviço";

let browser, srv;
before(async () => {
  browser = await abrirNavegador();
  srv = await servirCanvas(FIXTURE.grafo, [["deep-indice", INDICE], ["deep-n1", ler("n1"), ], ["deep-n2", ler("n2")]]);
});
after(async () => { await browser?.close(); srv?.fechar(); });

const carregado = (page) => page.waitForFunction(() => document.querySelector("#deep") && !document.querySelector("#deep .vazio"));

test("índice: pedido, estado, capítulos por nível, página faltante, cobertura e alegações", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=deep-indice");
  await carregado(page);
  assert.equal(await page.textContent("#estado-deep"), "rascunho");
  assert.deepEqual(await page.$$eval(".deep-nivel h4", (x) => x.map((h) => h.textContent)), ["N1 · fundamentos", "N2 · funcionamento", "N3 · implementação"]);
  assert.match(await page.textContent(".deep-nivel [data-pagina=n3]"), /ainda não criada/);
  assert.match(await page.textContent(".deep-cobertura [data-pergunta=q-borda]"), /lacuna: falta o caso de KYC expirado/);
  assert.match(await page.textContent(".deep-alegacoes summary"), /2 fato observado, 1 inferência, 0 incerteza, 1 hipótese/);
  assert.equal(await page.$eval(".alegacao[data-alegacao=a-latencia] .natureza", (s) => s.textContent), "hipótese");
  await page.click(".deep-nivel [data-pagina=n1] a");
  await page.waitForFunction(() => location.hash.includes("c=deep-n1"));
  await carregado(page);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("página: trilha, nível, anterior/próxima, aprofundar e evidências por seção", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=deep-n1");
  await carregado(page);
  assert.match(await page.textContent(".deep-trilha"), /Saque com KYC.*A regra.*O que é a regra/);
  assert.equal(await page.textContent("#nivel-deep"), "N1 · fundamentos");
  assert.equal(await page.$("[data-pager=anterior]"), null);
  assert.match(await page.textContent("[data-ligacao=aprofundar]"), /Aprofundar: Como a regra funciona \(N2\)/);
  await page.waitForSelector("[data-evidencias=conceito]:not([hidden])");
  assert.deepEqual(await page.$$eval("[data-evidencias=conceito] .alegacao", (x) => x.map((l) => l.dataset.alegacao)), ["a-regra", "a-motivo"]);
  assert.ok(await page.$eval("[data-evidencias=extra]", (d) => d.hidden), "seção sem alegações não mostra o painel");
  await page.click("[data-ligacao=aprofundar]");
  await page.waitForFunction(() => location.hash.includes("c=deep-n2"));
  await carregado(page);
  assert.match(await page.textContent("[data-ligacao=fundamentos]"), /Fundamentos: O que é a regra \(N1\)/);
  assert.match(await page.textContent("[data-pager=proxima]"), /Edge cases/);
  // modos de leitura independentes do nível
  await page.click(".foco-botao");
  assert.equal(await page.textContent("#conteudo .foco-nav .pos"), "1 de 2");
  assert.ok(await page.isVisible(".deep-pager"), "a navegação da coleção continua visível com o Foco");
  assert.equal(await page.textContent("#nivel-deep"), "N2 · funcionamento");
  await ctx.close();
});

test("estado efetivo revisado e desatualizado aparece no índice e na galeria", async () => {
  srv.kgEntrada(JSON.stringify(ler("n3")), "canvas", "criar", "--id", "deep-n3", "--de-json", "-");
  const dd = JSON.parse(srv.kg("canvas", "mostrar", "deep-indice", "--json")).documentacao;
  dd.estado = "revisado";
  srv.kgEntrada(JSON.stringify({ documentacao: dd }), "canvas", "atualizar", "deep-indice", "--revisao", "1", "--de-json", "-");
  const { page, ctx } = await abrirCanvas(browser, srv, "c=deep-indice");
  await carregado(page);
  assert.equal(await page.textContent("#estado-deep"), "revisada");
  srv.kgEntrada(JSON.stringify({ descricao: "mudou" }), "canvas", "atualizar", "deep-n2", "--revisao", "1", "--de-json", "-");
  await page.goto(srv.url + "canvas.html?avulso=1#agora=2026-01-10T00:00:00Z");
  await page.waitForSelector("body[data-pronto='1']");
  assert.match(await page.textContent(".cartao-canvas[data-canvas=deep-indice]"), /revisão desatualizada/);
  assert.match(await page.textContent(".cartao-canvas[data-canvas=deep-n2]"), /página N2/);
  await ctx.close();
});

test("acessibilidade da navegação deep e 320 px", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=deep-indice");
  await carregado(page);
  for (const t of ["grafite", "papel"]) {
    await page.evaluate((x) => { document.documentElement.dataset.tema = x; }, t);
    assert.deepEqual(await auditarAxe(page), [], "índice " + t);
  }
  await page.goto(srv.url + "canvas.html?avulso=1#c=deep-n2");
  await page.waitForSelector("body[data-pronto='1']");
  await carregado(page);
  assert.deepEqual(await auditarAxe(page), [], "página");
  await page.setViewportSize({ width: 320, height: 800 });
  assert.ok(await semRolagemHorizontal(page));
  await ctx.close();
});
