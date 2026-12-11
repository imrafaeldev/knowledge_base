// Acessibilidade: axe-core (WCAG 2.1 A/AA, sem violações graves ou críticas), anúncios, gavetas e zoom de 200%.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { join } from "node:path";
import { AQUI, FIXTURE, servir, abrirNavegador, abrir, tap, esperar } from "./ajuda.mjs";
import { EVENTOS } from "./diario_fixture.mjs";

let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servir(FIXTURE.grafo); });
after(async () => { await browser?.close(); srv?.fechar(); });
const AXE = join(AQUI, "node_modules", "axe-core", "axe.min.js");

async function auditar(page, contexto) {
  await page.addScriptTag({ path: AXE });
  const r = await page.evaluate(async (ctx) => {
    const res = await window.axe.run(ctx || document, { runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] } });
    return res.violations.filter((v) => v.impact === "serious" || v.impact === "critical")
      .map((v) => `${v.id} (${v.impact}): ${v.nodes.slice(0, 3).map((n) => n.target.join(" ")).join(" | ")}`);
  }, contexto || null);
  return r;
}

test("11.1 verificação automática: página, inspector, palette e ajuda sem violações graves", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  assert.deepEqual(await auditar(page), [], "página carregada");
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#detalhes h3");
  assert.deepEqual(await auditar(page), [], "inspector com nó");
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("wallet");
  await page.waitForSelector("#palette [role=option]");
  assert.deepEqual(await auditar(page, "#palette"), [], "palette aberta");
  await page.keyboard.press("Escape");
  await page.keyboard.press("?");
  await page.waitForSelector("#ajuda[open]");
  assert.deepEqual(await auditar(page, "#ajuda"), [], "ajuda aberta");
  await ctx.close();
});

test("11.1 verificação automática em todos os temas: página, inspector e seletor de temas", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#detalhes h3");
  for (const t of ["papel", "forja", "ultravioleta", "acido", "pergaminho", "algodao-doce", "maresia"]) {
    await page.evaluate((x) => window.KG.trocarTema(x), t);
    await esperar(page, 120);
    assert.deepEqual(await auditar(page), [], t);
  }
  await page.click("#btn-tema");
  await page.waitForSelector("#seletor-tema[open]");
  assert.deepEqual(await auditar(page, "#seletor-tema"), [], "seletor de temas");
  await ctx.close();
});

test("11.1 seleção anunciada com título, tipo e status", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("enginex wallet");
  await page.waitForSelector("#palette [role=option]");
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => document.querySelector("#anuncio").textContent.includes("enginex-wallet"));
  const t = await page.textContent("#anuncio");
  assert.match(t, /enginex-wallet, servico, (ativo|vencido|suspeito)/);
  assert.equal(await page.getAttribute("#anuncio", "aria-live"), "polite");
  assert.ok(await page.getAttribute("#cy", "aria-label"));
  assert.ok(await page.getAttribute("#cy", "aria-describedby"));
  await ctx.close();
});

test("11.1 janela estreita (900 px): gavetas sobre o canvas e sem rolagem horizontal", async () => {
  const { page, ctx } = await abrir(browser, srv, "", { viewport: { width: 900, height: 800 } });
  const r = await page.evaluate(() => ({
    rolagem: document.documentElement.scrollWidth > document.documentElement.clientWidth,
    filtros: getComputedStyle(document.querySelector("#filtros")).position,
    painel: getComputedStyle(document.querySelector("#painel")).position,
    cyLargura: document.querySelector("#centro").getBoundingClientRect().width,
  }));
  assert.equal(r.rolagem, false);
  assert.equal(r.filtros, "absolute");
  assert.equal(r.painel, "absolute");
  assert.ok(r.cyLargura >= 880, "o canvas ocupa a largura toda");
  // as gavetas abrem e fecham pelos botões do cabeçalho
  await page.click("#btn-filtros");
  assert.equal(await page.getAttribute("#btn-filtros", "aria-expanded"), "false");
  await page.click("#btn-filtros");
  assert.equal(await page.getAttribute("#btn-filtros", "aria-expanded"), "true");
  await ctx.close();
});

test("11.1 zoom do navegador em 200% continua utilizável", async () => {
  // 200% de zoom em 1440 × 900 equivale a uma janela CSS de 720 × 450: faixa small (móvel)
  const { page, ctx, erros } = await abrir(browser, srv, "", { viewport: { width: 720, height: 450 } });
  const r = await page.evaluate(() => ({
    rolagem: document.documentElement.scrollWidth > document.documentElement.clientWidth,
    buscaInline: getComputedStyle(document.querySelector(".busca")).display,
    buscaMovel: !document.querySelector("#btn-busca-movel").hidden &&
      getComputedStyle(document.querySelector("#btn-busca-movel")).display !== "none",
    nav: !document.querySelector("#nav-movel").hidden,
  }));
  assert.equal(r.rolagem, false);
  assert.equal(r.buscaInline, "none", "cabeçalho compacto na faixa small");
  assert.ok(r.buscaMovel, "busca do cabeçalho abre a paleta");
  assert.ok(r.nav, "barra inferior visível");
  await page.click("#btn-busca-movel");
  await page.waitForSelector("#palette[open]");
  const caixa = await page.locator("#palette").boundingBox();
  assert.ok(caixa.width <= 720 && caixa.x >= 0);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("lentes: axe sem violações graves nas seis lentes, em todos os temas, com legenda, filtro de faixa e inspector", async () => {
  const { page, ctx } = await abrir(browser, srv, "lente=confianca");
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#valor-lente");
  for (const l of ["confianca", "idade", "procedencia", "autor", "cobertura"]) {
    await page.selectOption("#f-lente", l);
    await page.waitForSelector("#legenda [data-faixa]");
    assert.deepEqual(await auditar(page), [], "lente " + l);
  }
  await page.selectOption("#f-lente", "idade");
  await page.click("#legenda [data-faixa]");
  await page.waitForSelector("#chips .chip[data-chip='faixa']");
  for (const t of ["papel", "forja", "ultravioleta", "acido", "pergaminho", "algodao-doce", "maresia", "grafite"]) {
    await page.evaluate((x) => window.KG.trocarTema(x), t);
    await esperar(page, 120);
    assert.deepEqual(await auditar(page), [], "lente idade no tema " + t);
  }
  await ctx.close();
});

test("lentes: a faixa da legenda é botão com nome acessível e responde ao teclado", async () => {
  const { page, ctx } = await abrir(browser, srv, "lente=cobertura");
  const b = page.locator("#legenda [data-faixa]").first();
  assert.match(await b.getAttribute("aria-label"), /nós.*Filtrar por esta faixa|faixa de risco/);
  await b.focus();
  await page.keyboard.press("Enter");
  await page.waitForSelector("#chips .chip[data-chip='faixa']");
  assert.equal(await page.getAttribute("#legenda [data-faixa]:first-child", "aria-pressed"), "true");
  await page.keyboard.press("Space");
  await page.waitForSelector("#chips .chip[data-chip='faixa']", { state: "detached" });
  await ctx.close();
});

test("11.1 modo Mudanças: sem violações graves em todos os temas, operável por teclado e com marcas além da cor", async () => {
  const comDiario = await servir(FIXTURE.grafo, "teste", { diario: EVENTOS });
  try {
    const { page, ctx, erros } = await abrir(browser, comDiario, "");
    // teclado: o botão do cabeçalho liga o modo e o período é um select rotulado
    await page.focus("#btn-mudancas");
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => window.KGViewer.estado.mudancas && !window.KGViewer.estado.mudancas.carregando);
    assert.equal(await page.getAttribute("#btn-mudancas", "aria-pressed"), "true");
    assert.equal(await page.getAttribute("#mud-periodo", "aria-label"), "Período das mudanças");
    for (const t of ["grafite", "papel", "forja", "ultravioleta", "acido", "pergaminho", "algodao-doce", "maresia"]) {
      await page.evaluate((x) => window.KG.trocarTema(x), t);
      await esperar(page, 100);
      assert.deepEqual(await auditar(page), [], t);
    }
    // cada evento é um botão: foco por teclado e Enter focam o item
    await page.focus('#mudancas .evento-mud[data-id="conceito:hub-central"]');
    await page.keyboard.press("Enter");
    await page.waitForFunction(() => new URLSearchParams(location.hash.slice(1)).get("sel") === "conceito:hub-central");
    // a operação não depende só da cor: três formas de contorno distintas
    const formas = await page.evaluate(() => ["mud-criado", "mud-alterado", "mud-revalidado"].map((c) => {
      const n = window.KGViewer.estado.cy.nodes("." + c)[0];
      return n.id() === window.KGViewer.estado.cy.$(":selected").id() ? null : n.style("outline-style");
    }).filter(Boolean));
    assert.ok(new Set(formas).size === formas.length && formas.length >= 2, formas.join());
    assert.deepEqual(await page.$$eval("#mudancas .marca-mud", (m) => [...new Set(m.map((x) => getComputedStyle(x).borderTopStyle))].sort()), ["dashed", "dotted", "solid"]);
    assert.deepEqual(erros, []);
    await ctx.close();
  } finally { comDiario.fechar(); }
});
