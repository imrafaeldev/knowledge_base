// Movimento: animações curtas que terminam sozinhas e redução de movimento (sistema e preferência do usuário).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { FIXTURE, servir, abrirNavegador, abrir, tap, esperar } from "./ajuda.mjs";

let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servir(FIXTURE.grafo); });
after(async () => { await browser?.close(); srv?.fechar(); });
const ab = (hash, op) => abrir(browser, srv, hash, op);
const ev = (page, fn, arg) => page.evaluate(fn, arg);

test("4.1 repouso sem animação: depois de 1 s nada anima e nenhum quadro está agendado", async () => {
  const { page, ctx } = await ab();
  await tap(page, "servico:enginex-wallet");
  await ev(page, () => { window.KG.selecionar("servico:dep-a", true); });
  const durante = await ev(page, () => window.KGViewer.animacoesAtivas());
  assert.ok(durante > 0, "deveria haver pulso ou câmera em andamento logo após a seleção");
  await esperar(page, 1000);
  assert.deepEqual(await ev(page, () => ({ a: window.KGViewer.animacoesAtivas(), q: window.KGViewer.quadrosPendentes(), cam: window.KGViewer.estado.cy.animated() })),
    { a: 0, q: 0, cam: false });
  await ctx.close();
});

test("4.1 movimento reduzido pelo sistema: câmera chega no mesmo quadro e nada anima", async () => {
  const { page, ctx } = await ab("", { reducedMotion: "reduce" });
  assert.equal(await ev(page, () => document.body.classList.contains("movimento-reduzido")), true);
  assert.equal(await ev(page, () => window.KGViewer.estado.transicoes), false);
  const r = await ev(page, () => {
    const cy = window.KGViewer.estado.cy;
    cy.zoom(0.5);
    window.KG.selecionar("servico:dep-d", true);
    const n = cy.getElementById("servico:dep-d").renderedPosition();
    return { animando: cy.animated(), ativas: window.KGViewer.animacoesAtivas(), zoom: cy.zoom(), dx: Math.abs(n.x - cy.width() / 2), dy: Math.abs(n.y - cy.height() / 2) };
  });
  assert.equal(r.animando, false);
  assert.equal(r.ativas, 0);
  assert.ok(r.zoom >= 1.1);
  assert.ok(r.dx < 1 && r.dy < 1, "câmera não centralizou de imediato");
  const transicao = await ev(page, () => getComputedStyle(document.querySelector("#filtros button")).transitionDuration);
  assert.match(transicao, /^0s/);
  await ctx.close();
});

test("4.1 preferência do usuário prevalece sobre o sistema e fica lembrada", async () => {
  const { page, ctx } = await ab();
  assert.equal(await ev(page, () => document.body.classList.contains("movimento-reduzido")), false);
  await page.click("#c-movimento");
  assert.equal(await ev(page, () => document.body.classList.contains("movimento-reduzido")), true);
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.isChecked("#c-movimento"), true);
  assert.equal(await ev(page, () => window.KGViewer.estado.transicoes), false);
  const r = await ev(page, () => { const cy = window.KGViewer.estado.cy; window.KG.selecionar("servico:dep-d", true); return cy.animated(); });
  assert.equal(r, false);
  await ctx.close();
});
