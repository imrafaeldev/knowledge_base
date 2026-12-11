// Trilhas: índice, condutor, persistência local e navegação no espaço único.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { FIXTURE, abrirNavegador, abrir, servirCanvas, semRolagemHorizontal } from "./ajuda.mjs";

const trilha = {
  versao: 1, titulo: "Trilha de carteira", descricao: "Introdução à carteira.",
  blocos: [{ id: "intro", tipo: "markdown", texto: "Comece pelo fluxo de saque." }],
  trilha: { publico: "iniciante", dominio: "carteira", passos: [
    { id: "fluxo", canvas: "nucleo", secao: "fluxo", porque: "Entenda primeiro o fluxo.", minutos: 5 },
    { id: "servico", no: "servico:enginex-wallet", porque: "Depois veja o serviço.", minutos: 3 },
  ] },
};

let browser, srv;
before(async () => {
  browser = await abrirNavegador();
  srv = await servirCanvas(FIXTURE.grafo, [
    ["nucleo", JSON.parse((await import("node:fs")).readFileSync(new URL("../fixtures/canvas/nucleo.json", import.meta.url), "utf8"))],
    ["trilha-carteira", trilha],
  ]);
});
after(async () => { await browser?.close(); srv?.fechar(); });

test("condutor navega para canvas e nó, atualiza URL e guarda o passo atual", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "t=trilha-carteira&passo=1");
  await page.locator("#trilha-condutor:not([hidden])").waitFor();
  await page.waitForFunction(() => location.hash.includes("c=nucleo") && location.hash.includes("secao=fluxo"));
  assert.match(await page.locator("#trilha-porque").textContent(), /Entenda primeiro/);
  assert.match(await page.locator("#trilha-progresso").textContent(), /1 de 2/);
  await page.locator("#trilha-proximo").click();
  await page.waitForFunction(() => location.hash.includes("sel=servico%3Aenginex-wallet") || location.hash.includes("sel=servico:enginex-wallet"));
  assert.match(await page.locator("#trilha-porque").textContent(), /Depois veja o serviço/);
  assert.match(await page.locator("#trilha-progresso").textContent(), /2 de 2/);
  assert.equal(await page.locator("#trilha-proximo").isDisabled(), true);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("retomar abre o passo guardado; condutor responsivo e acessível nos dois temas", async () => {
  const { page, ctx } = await abrir(browser, srv, "", {
    antes: () => localStorage.setItem("kg-viewer:trilha:trilha-carteira", JSON.stringify({ passo: 2, vistos: [1, 2] })),
  });
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.locator("#sec-trilhas").evaluate((e) => e.hidden), false);
  await page.locator("#sec-trilhas").evaluate((e) => { e.open = true; });
  await page.locator("#filtros").evaluate((e) => e.classList.remove("recolhido"));
  await page.locator("#trilhas-lista .trilha-continuar").click();
  await page.locator("#trilha-condutor:not([hidden])").waitFor();
  await page.waitForFunction(() => location.hash.includes("passo=2") && location.hash.includes("sel="));
  assert.match(await page.locator("#trilha-porque").textContent(), /Depois veja o serviço/);
  await page.locator("#trilha-fechar").click();
  await page.goto(srv.url + "index.html");
  await page.waitForSelector("body[data-pronto='1']");
  await page.locator("#sec-trilhas").evaluate((e) => { e.open = true; });
  await page.locator("#filtros").evaluate((e) => e.classList.remove("recolhido"));
  await page.locator("#trilhas-lista .trilha-continuar").click();
  await page.waitForFunction(() => location.hash.includes("passo=2") && location.hash.includes("sel="));
  await page.setViewportSize({ width: 390, height: 844 });
  for (const tema of ["grafite", "papel"]) {
    await page.evaluate((t) => { document.documentElement.dataset.tema = t; }, tema);
    assert.ok(await semRolagemHorizontal(page), `overflow horizontal no tema ${tema}`);
    assert.ok(await page.locator("#trilha-condutor").isVisible());
    assert.equal(await page.evaluate(() => {
      const a = document.querySelector("#trilha-condutor").getBoundingClientRect();
      const b = document.querySelector("#previa").getBoundingClientRect();
      return !document.querySelector("#previa").hidden && a.bottom > b.top && b.bottom > a.top;
    }), false, "condutor não deve cobrir a prévia do nó");
    assert.equal(await page.evaluate(() => {
      const a = document.querySelector("#trilha-condutor").getBoundingClientRect();
      const b = document.querySelector("#controles").getBoundingClientRect();
      return a.bottom > b.top && b.bottom > a.top;
    }), false, "condutor não deve cobrir os controles do grafo");
  }
  await ctx.close();
});

test("projetos lista trilhas com link profundo para o visualizador", async () => {
  const { page, ctx } = await abrir(browser, srv);
  await page.goto(srv.url + "projetos/");
  const link = page.locator(".trilhas a");
  await link.waitFor();
  assert.equal(await link.textContent(), "Trilha de carteira");
  assert.match(await link.getAttribute("href"), /index\.html#t=trilha-carteira&passo=1$/);
  await ctx.close();
});
