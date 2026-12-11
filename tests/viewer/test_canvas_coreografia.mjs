// Roteiros coreografados no navegador: ocultar/revelar com fade, enquadramento, comentários, pausa, velocidade,
// saltos, ramos, saída, telas estreitas e movimento reduzido (spec conhecimento-canvas/narrativas).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FIXTURE, FIX_CANVAS, abrirNavegador, abrirCanvas, auditarAxe, semRolagemHorizontal, servirCanvas } from "./ajuda.mjs";

const CORE = JSON.parse(readFileSync(join(FIX_CANVAS, "coreografia.json"), "utf8"));
// variante com um fade de 5000 ms no primeiro passo, maior que o intervalo de leitura
const LENTO = JSON.parse(JSON.stringify(CORE));
LENTO.titulo = "Pedido lento";
LENTO.roteiro.cenas[0].passos[0].operacoes[0].duracao_ms = 5000;
let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servirCanvas(FIXTURE.grafo, [["core", CORE], ["lento", LENTO]]); });
after(async () => { await browser?.close(); srv?.fechar(); });

const pronto = (page) => page.waitForFunction(() => document.querySelector("#bloco-pedido .dg-svg") && document.getElementById("roteiro"));
const passo = (page) => page.$eval("#roteiro", (s) => s.dataset.passo);

/** Retrato do diagrama: visibilidade, acessibilidade e foco de cada elemento, comentários e câmera. */
const retrato = (page) => page.evaluate(() => {
  const svg = document.querySelector("#bloco-pedido .dg-svg");
  const nos = [...svg.querySelectorAll(".dg-no")].map((g) => [g.dataset.no, g.classList.contains("rt-escondido"),
    getComputedStyle(g).visibility, g.getAttribute("aria-hidden"), g.getAttribute("tabindex")]);
  const arestas = [...svg.querySelectorAll("path.dg-aresta")].map((p) => [p.dataset.aresta, p.classList.contains("rt-escondido")]);
  const comentarios = [...svg.querySelectorAll(".rt-comentario")].map((g) => [g.dataset.comentario, [...g.querySelectorAll("text")].map((t) => t.textContent).join(" ")]);
  return { nos, arestas, comentarios, viewBox: svg.getAttribute("viewBox"), notas: [...document.querySelectorAll(".rt-notas li")].map((l) => l.textContent) };
});
const no = (r, id) => r.nos.find((x) => x[0] === id);
const aresta = (r, id) => r.arestas.find((x) => x[0] === id)[1];
const viewBoxCheio = (page) => page.evaluate(() => { const w = document.querySelector("#bloco-pedido").querySelector(".diagrama")._diagrama; return `0 0 ${w.layout.largura} ${w.layout.altura}`; });

test("coreografia: ocultar, comentar, enquadrar, saltar, ramo e saída reconstroem o mesmo estado (movimento reduzido)", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=core", { reducedMotion: "reduce" });
  await pronto(page);
  const completo = await viewBoxCheio(page);
  let r = await retrato(page);
  assert.ok(r.nos.every((x) => !x[1]) && r.comentarios.length === 0, "fora da reprodução, diagrama completo");

  await page.click("[data-rt=avancar]");
  assert.equal(await passo(page), "q1");
  r = await retrato(page);
  assert.deepEqual(no(r, "legado"), ["legado", true, "hidden", "true", "-1"], "oculto da tela, da interação e da acessibilidade");
  assert.deepEqual(no(r, "cli"), ["cli", false, "visible", null, "0"], "sem `revelar` progressivo, o resto segue visível");
  assert.equal(aresta(r, "sinc"), true, "extremidade oculta suprime a aresta");
  assert.deepEqual(r.comentarios, [["c-api", "Ponto de entrada <script>alert(1)</script>"]], "texto inerte");
  assert.equal(await page.$$eval("#bloco-pedido script, .rt-notas script", (x) => x.length), 0);
  assert.deepEqual(r.notas, ["API de pedidos: Ponto de entrada <script>alert(1)</script>"]);
  assert.equal(r.viewBox, completo);
  assert.equal(await page.evaluate(() => document.getAnimations().length), 0, "movimento reduzido: estado final imediato");

  await page.click("[data-rt=avancar]");
  assert.equal(await page.evaluate(() => document.getAnimations().length), 0, "nem câmera nem fade animam");
  r = await retrato(page);
  assert.notEqual(r.viewBox, completo, "q2 enquadra api e fila");
  assert.equal(aresta(r, "cli->api"), true);
  const dentro = await page.evaluate(() => {
    const s = document.querySelector("#bloco-pedido .dg-svg").getBoundingClientRect();
    return ["api", "fila"].map((id) => { const b = document.querySelector(`#bloco-pedido .dg-no[data-no=${id}]`).getBoundingClientRect();
      return b.left >= s.left - 1 && b.right <= s.right + 1 && b.top >= s.top - 1 && b.bottom <= s.bottom + 1; });
  });
  assert.deepEqual(dentro, [true, true], "alvos enquadrados inteiros na vista");
  const ampliado = await page.$eval("#bloco-pedido .dg-no[data-no=api]", (g) => g.getBoundingClientRect().width);

  // q3 escolhe ramo; pelo ramo do pagamento (q5)
  await page.click("[data-rt=avancar]");
  r = await retrato(page);
  assert.deepEqual(r.comentarios.map((c) => c[0]), ["c-fila"], "c-api removido, c-fila adicionado");
  await page.click(".rt-opcoes [data-opcao=q5]");
  const viaRamo = await retrato(page);
  assert.equal(no(viaRamo, "fila")[1], true);
  assert.deepEqual(viaRamo.comentarios.map((c) => c[0]), ["c-pag"], "comentário de alvo oculto (c-fila) fica guardado, sem aparecer");
  assert.deepEqual(viaRamo.notas, ["Pagamento: Cobrança assíncrona."]);

  // pular direto para q5 a partir do início dá o mesmo estado
  await page.click("[data-rt=reiniciar]");
  await page.click(".rt-passos [data-passo=q5]");
  assert.deepEqual(await retrato(page), viaRamo, "pular direto = chegar pela reprodução");

  // o outro ramo (q4): api oculta, enquadramento em fila+estoque e comentário numa aresta
  await page.click(".rt-passos [data-passo=q4]");
  r = await retrato(page);
  assert.equal(no(r, "api")[1], true);
  assert.equal(aresta(r, "api->fila"), true);
  assert.deepEqual(r.comentarios.map((c) => c[0]), ["c-fila", "c-est"]);

  // q6 volta ao todo: api e legado voltam; cli->api segue oculta por intenção própria
  await page.click(".rt-passos [data-passo=q6]");
  r = await retrato(page);
  const inteiro = await page.evaluate(() => {
    const s = document.querySelector("#bloco-pedido .dg-svg"), sr = s.getBoundingClientRect();
    return sr.width <= s.parentElement.clientWidth + 1 && [...s.querySelectorAll(".dg-no:not(.rt-escondido)")].every((g) => {
      const b = g.getBoundingClientRect(); return b.left >= sr.left - 1 && b.right <= sr.right + 1 && b.top >= sr.top - 1 && b.bottom <= sr.bottom + 1; });
  });
  assert.ok(inteiro, "enquadrar-tudo: o diagrama inteiro cabe na região");
  assert.deepEqual([no(r, "api")[1], no(r, "legado")[1], aresta(r, "sinc"), aresta(r, "cli->api")], [false, false, false, true]);
  assert.deepEqual(r.comentarios.map((c) => c[0]), ["c-pag"]);

  // voltar reconstrói o predecessor (q5), inclusive a câmera
  await page.click("[data-rt=voltar]");
  assert.equal(await passo(page), "q5");
  assert.deepEqual(await retrato(page), viaRamo);

  // sair restaura o diagrama completo
  await page.click("[data-rt=sair]");
  r = await retrato(page);
  assert.ok(r.nos.every((x) => !x[1] && x[2] === "visible" && x[4] === "0"));
  assert.ok(r.arestas.every((x) => !x[1]));
  assert.deepEqual([r.comentarios, r.notas, r.viewBox], [[], [], completo]);
  assert.ok((await page.$eval("#bloco-pedido .dg-no[data-no=api]", (g) => g.getBoundingClientRect().width)) < ampliado);

  // versão estática: comentários e mudanças em texto
  const texto = await page.textContent(".rt-texto");
  for (const t of ["sai de cena: Integração legada", "comentário em API de pedidos: “Ponto de entrada <script>alert(1)</script>”",
    "aproxima: API de pedidos, Fila de eventos", "volta à visão completa", "sai o comentário em API de pedidos"]) assert.ok(texto.includes(t), t);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("coreografia: fade e câmera animam, pausa congela, velocidade escala e trocar de passo finaliza", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=core", { reducedMotion: "no-preference" });
  await pronto(page);
  const completo = await viewBoxCheio(page);
  const anims = (sel) => page.$eval(sel, (g) => g.getAnimations().map((a) => [a.playState, a.playbackRate]));

  // tocar inicia q1 com fade de saída do legado: durante o fade ele segue visível; pausar congela
  await page.click("[data-rt=tocar]");
  assert.equal(await passo(page), "q1");
  assert.equal(await page.$eval("#bloco-pedido .dg-no[data-no=legado]", (g) => getComputedStyle(g).visibility), "visible", "visível durante o fade");
  await page.click("[data-rt=tocar]"); // pausa
  assert.deepEqual(await anims("#bloco-pedido .dg-no[data-no=legado]"), [["paused", 1]]);
  const t0 = await page.$eval("#bloco-pedido .dg-no[data-no=legado]", async (g) => { const a = g.getAnimations()[0]; await a.ready; return a.currentTime; });
  await page.waitForTimeout(500);
  assert.equal(await page.$eval("#bloco-pedido .dg-no[data-no=legado]", (g) => g.getAnimations()[0].currentTime), t0, "pausa congela");
  assert.equal(await passo(page), "q1", "pausado não avança");

  // avançar finaliza o fade pendente no estado do passo e anima a câmera de q2
  await page.evaluate(() => { const v = document.querySelector("[data-rt=velocidade]"); v.value = "0.5"; v.dispatchEvent(new Event("change")); });
  await page.click("[data-rt=avancar]");
  assert.deepEqual(await anims("#bloco-pedido .dg-no[data-no=legado]"), []);
  assert.equal(await page.$eval("#bloco-pedido .dg-no[data-no=legado]", (g) => getComputedStyle(g).visibility), "hidden");
  // c-api entrou com fade em q1 e já terminou; câmera de 600 ms a 0,5× leva ~1200 ms
  await page.waitForTimeout(250);
  const meio = await page.$eval("#bloco-pedido .dg-svg", (s) => s.getAttribute("viewBox"));
  assert.notEqual(meio, completo, "câmera em movimento");
  await page.waitForTimeout(1400);
  const final = await page.$eval("#bloco-pedido .dg-svg", (s) => s.getAttribute("viewBox"));
  assert.notEqual(final, meio, "câmera chegou ao enquadramento");

  // q3: c-api sai com fade de 500 ms (a 0,5×); trocar de passo no meio finaliza e remove
  await page.click("[data-rt=avancar]");
  assert.deepEqual(await anims("#bloco-pedido .rt-comentario[data-comentario=c-api]"), [["running", 0.5]], "velocidade escala o fade");
  assert.equal(await page.$eval("#bloco-pedido .dg-svg", (s) => s.getAttribute("viewBox")), final, "q3 mantém o enquadramento");
  await page.click(".rt-opcoes [data-opcao=q5]");
  await page.waitForTimeout(50);
  assert.equal(await page.$$eval("#bloco-pedido .rt-comentario[data-comentario=c-api]", (x) => x.length), 0);
  // q5: fila sai com fade de 2000 ms; sair no meio restaura tudo sem quadro obsoleto
  assert.equal((await anims("#bloco-pedido .dg-no[data-no=fila]")).length, 1);
  await page.click("[data-rt=sair]");
  await page.waitForTimeout(50);
  const fim = await page.evaluate(() => [...document.querySelectorAll("#bloco-pedido .dg-no, #bloco-pedido .dg-aresta, #bloco-pedido .rt-comentario")]
    .filter((x) => x.getAnimations().length || x.classList.contains("rt-escondido") || x.classList.contains("rt-comentario")).length);
  assert.equal(fim, 0);
  assert.equal(await page.$eval("#bloco-pedido .dg-svg", (s) => s.getAttribute("viewBox")), completo);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("coreografia: reprodução automática espera a transição mais longa do passo, sem encurtar o intervalo", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=lento", { reducedMotion: "no-preference" });
  await pronto(page);
  await page.evaluate(() => { const v = document.querySelector("[data-rt=velocidade]"); v.value = "2"; v.dispatchEvent(new Event("change")); });
  await page.click("[data-rt=tocar]");
  const ini = Date.now();
  // a 2×: intervalo normal 1300 ms; o fade de 5000 ms leva 2500 ms
  await page.waitForTimeout(1900);
  assert.equal(await passo(page), "q1", "não avança antes do fim do fade");
  await page.waitForFunction(() => document.getElementById("roteiro").dataset.passo === "q2", null, { timeout: 4000 });
  assert.ok(Date.now() - ini >= 2400);
  // q2 (câmera de 600 ms) volta ao intervalo de leitura: 1300 ms a 2×
  const t2 = Date.now();
  await page.waitForFunction(() => document.getElementById("roteiro").dataset.passo === "q3", null, { timeout: 4000 });
  assert.ok(Date.now() - t2 >= 1200);
  await page.click("[data-rt=tocar]");
  await ctx.close();
});

test("coreografia: enquadramento se adapta a 320 px, ao zoom de 200% e ao redimensionar; acessível", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=core", { reducedMotion: "reduce" });
  await pronto(page);
  await page.click(".rt-passos [data-passo=q2]");
  const cabe = (ids = ["api", "fila"]) => page.evaluate((ids) => {
    const s = document.querySelector("#bloco-pedido .dg-svg"), reg = s.parentElement;
    const sr = s.getBoundingClientRect();
    const alvos = ids.map((id) => document.querySelector(`#bloco-pedido .dg-no[data-no=${id}]`).getBoundingClientRect());
    return { cabeNaRegiao: sr.width <= reg.clientWidth + 1,
      alvosVisiveis: alvos.every((b) => b.left >= sr.left - 1 && b.right <= sr.right + 1 && b.top >= sr.top - 1 && b.bottom <= sr.bottom + 1) };
  }, ids);
  assert.deepEqual(await cabe(), { cabeNaRegiao: true, alvosVisiveis: true });
  for (const largura of [640, 320]) { // 640 px de CSS = 1280 px com zoom de 200%
    await page.setViewportSize({ width: largura, height: 800 });
    await page.waitForTimeout(400);
    assert.deepEqual(await cabe(), { cabeNaRegiao: true, alvosVisiveis: true }, `${largura}px`);
    assert.ok(await semRolagemHorizontal(page), `${largura}px sem rolagem horizontal`);
  }
  await page.click(".rt-passos [data-passo=q4]");
  assert.deepEqual(await auditarAxe(page), []);
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.waitForTimeout(400);
  assert.deepEqual(await cabe(["fila", "est"]), { cabeNaRegiao: true, alvosVisiveis: true }, "q4 de volta a 1280px");
  // controles pelo teclado continuam disponíveis
  await page.focus("[data-rt=voltar]");
  await page.keyboard.press("Enter");
  assert.equal(await passo(page), "q3");
  await ctx.close();
});
