// Padrões visuais, diagramas e narrativas no navegador (spec conhecimento-canvas/padroes-visuais e narrativas).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FIXTURE, FIX_CANVAS, abrirNavegador, abrirCanvas, auditarAxe, semRolagemHorizontal, servirCanvas } from "./ajuda.mjs";

const VIS = JSON.parse(readFileSync(join(FIX_CANVAS, "visuais.json"), "utf8"));
const PADROES = ["anatomia", "matriz", "maquina-estados", "vista-explodida", "sequencia", "causa-efeito", "espectro", "antes-depois",
  "arvore-decisao", "fluxo-dados", "codigo-anotado", "linha-tempo"];

let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servirCanvas(FIXTURE.grafo, [["vis", VIS]]); });
after(async () => { await browser?.close(); srv?.fechar(); });

const pronto = (page) => page.waitForFunction(() => document.querySelectorAll(".dg-svg").length >= 7 && document.getElementById("roteiro"));
const posicoes = (page, bloco) => page.$$eval(`#bloco-${bloco} .dg-no`, (x) => x.map((g) => [g.dataset.no, g.getAttribute("transform")]));

test("os 12 padrões renderizam com procedência em texto, sem rede externa nem erros", async () => {
  const { page, ctx, externas, erros, falhas } = await abrirCanvas(browser, srv, "c=vis");
  await pronto(page);
  for (const p of PADROES) assert.ok(await page.$(".v-" + p), "padrão ausente: " + p);
  const selos = await page.$$eval(".selo-proc", (x) => [...new Set(x.map((s) => s.textContent))].sort());
  assert.deepEqual(selos, ["hipotético", "inferido", "verificado"]);
  assert.match(await page.textContent("#bloco-v-causa .dg-lista"), /hipotético/);
  assert.equal(await page.$eval("#bloco-v-causa .dg-aresta.proc-hipotetico", (p) => getComputedStyle(p).strokeDasharray !== "none"), true);
  assert.match(await page.textContent("#bloco-v-matriz table"), /não declarada/);
  assert.deepEqual([externas, erros, falhas], [[], [], []]);
  await ctx.close();
});

test("diagrama: layout determinístico, sem sobreposição e vertical em tela estreita", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=vis");
  await pronto(page);
  const a = await posicoes(page, "fluxo-saque");
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  await pronto(page);
  assert.deepEqual(await posicoes(page, "fluxo-saque"), a);
  const sobrepostos = await page.$$eval(".dg-svg", (svgs) => svgs.flatMap((s) => {
    const r = [...s.querySelectorAll(".dg-no")].map((g) => g.getBoundingClientRect());
    const out = [];
    for (let i = 0; i < r.length; i++) for (let j = i + 1; j < r.length; j++) {
      if (r[i].left < r[j].right - 1 && r[j].left < r[i].right - 1 && r[i].top < r[j].bottom - 1 && r[j].top < r[i].bottom - 1) out.push(s.parentNode.parentNode.dataset.diagrama);
    }
    return out;
  }));
  assert.deepEqual(sobrepostos, []);
  assert.equal(await page.$eval("#bloco-fluxo-saque .diagrama", (w) => w._diagrama.direcao), "LR");
  await page.setViewportSize({ width: 360, height: 800 });
  await page.waitForFunction(() => document.querySelector("#bloco-fluxo-saque .diagrama")._diagrama.direcao === "TB");
  await page.waitForTimeout(200);
  assert.ok(await semRolagemHorizontal(page));
  await ctx.close();
});

test("interações: teclado seleciona e anuncia, conexões destacadas, Escape limpa, zoom não muda a fonte", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=vis");
  await pronto(page);
  await page.focus("#bloco-fluxo-saque .dg-no[data-no=svc]");
  await page.keyboard.press("Enter");
  assert.match(await page.textContent("#bloco-fluxo-saque .dg-info"), /enginex-wallet — 4 conexões/);
  await page.waitForFunction(() => /enginex-wallet: 4 conexões/.test(document.getElementById("anuncio").textContent));
  assert.equal(await page.$$eval("#bloco-fluxo-saque .dg-aresta.conectada", (x) => x.length), 4);
  assert.ok(await page.$eval("#bloco-fluxo-saque .dg-no[data-no=cli]", (g) => g.classList.contains("atenuada")));
  assert.match(await page.$eval("#bloco-fluxo-saque .dg-info a", (a) => a.getAttribute("href")), /index\.html#sel=servico%3Aenginex-wallet/);
  await page.keyboard.press("Escape");
  assert.equal(await page.$$eval("#bloco-fluxo-saque .atenuada", (x) => x.length), 0);
  const antes = await page.$eval("#bloco-fluxo-saque .dg-svg", (s) => +s.getAttribute("width"));
  await page.click("#bloco-fluxo-saque [aria-label=Aproximar]");
  assert.ok(await page.$eval("#bloco-fluxo-saque .dg-svg", (s) => +s.getAttribute("width")) > antes);
  assert.equal(await page.$eval("#bloco-fluxo-saque .dg-texto", (t) => getComputedStyle(t).fontSize), "14px");
  await ctx.close();
});

test("código anotado liga notas e linhas nos dois sentidos", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=vis");
  await page.click("#bloco-v-codigo li[data-anot=an1] button");
  assert.deepEqual(await page.$$eval("#bloco-v-codigo .linha.marcada", (x) => x.map((l) => +l.dataset.linha)), [2, 3, 4]);
  await page.click("#bloco-v-codigo .linha[data-linha='5']");
  assert.deepEqual(await page.$$eval("#bloco-v-codigo .linha.marcada", (x) => x.map((l) => +l.dataset.linha)), [5]);
  assert.ok(await page.$eval("#bloco-v-codigo li[data-anot=an2]", (li) => li.classList.contains("ativa")));
  await ctx.close();
});

const estadoDiagrama = (page) => page.$$eval("#bloco-fluxo-saque .dg-no", (x) => x.map((g) =>
  [g.dataset.no, g.classList.contains("rt-oculto"), g.dataset.estado || ""]));

test("roteiro: avançar, pular direto reconstrói o mesmo estado, ramos e saída", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=vis", { reducedMotion: "reduce" });
  await pronto(page);
  assert.equal(await page.$$eval("#bloco-fluxo-saque .rt-oculto", (x) => x.length), 0, "fora da reprodução, completo");
  await page.click("[data-rt=avancar]");
  assert.equal(await page.$eval("#roteiro", (s) => s.dataset.passo), "p1");
  assert.match(await page.textContent(".rt-pos"), /Passo 1 de 5: O cliente pede o saque/);
  for (let i = 0; i < 3; i++) await page.click("[data-rt=avancar]");
  assert.equal(await page.$eval("#roteiro", (s) => s.dataset.passo), "p3");
  assert.deepEqual(await page.$$eval(".rt-opcoes button", (x) => x.map((b) => b.dataset.opcao)), ["p4", "p5"]);
  await page.click(".rt-opcoes [data-opcao=p5]");
  const viaRamo = await estadoDiagrama(page);
  assert.deepEqual(viaRamo.find((x) => x[0] === "svc"), ["svc", false, "erro"]);
  assert.ok(viaRamo.find((x) => x[0] === "led")[1], "ledger não aparece no ramo de erro");
  await page.click("[data-rt=reiniciar]");
  await page.click(".rt-passos [data-passo=p5]");
  assert.deepEqual(await estadoDiagrama(page), viaRamo, "pular direto = chegar pela reprodução");
  await page.click("[data-rt=voltar]");
  assert.equal(await page.$eval("#roteiro", (s) => s.dataset.passo), "p3");
  // movimento reduzido: o marcador da transferência já está no fim, no mesmo quadro
  await page.click(".rt-passos [data-passo=p1]");
  const marcador = await page.evaluate(() => {
    const m = document.querySelector("#bloco-fluxo-saque .rt-marcador");
    const p = document.querySelector("#bloco-fluxo-saque .dg-aresta.rt-transfere");
    const fim = p.getPointAtLength(p.getTotalLength());
    return [Math.round(+m.getAttribute("cx")), Math.round(fim.x)];
  });
  assert.equal(marcador[0], marcador[1]);
  await page.click("[data-rt=sair]");
  assert.equal(await page.$$eval("#bloco-fluxo-saque .rt-oculto", (x) => x.length), 0);
  assert.match(await page.textContent(".rt-texto"), /Pendente: o saque é recusado/);
  await ctx.close();
});

test("roteiro: tocar e pausar pelo teclado", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=vis", { reducedMotion: "reduce" });
  await pronto(page);
  await page.evaluate(() => { const v = document.querySelector("[data-rt=velocidade]"); v.value = "2"; v.dispatchEvent(new Event("change")); });
  await page.focus("[data-rt=tocar]");
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => document.getElementById("roteiro").dataset.passo === "p2", null, { timeout: 5000 });
  await page.keyboard.press("Enter");
  assert.equal(await page.$eval("[data-rt=tocar]", (b) => b.getAttribute("aria-label")), "Tocar");
  const parado = await page.$eval("#roteiro", (s) => s.dataset.passo);
  await page.waitForTimeout(1600);
  assert.equal(await page.$eval("#roteiro", (s) => s.dataset.passo), parado);
  await ctx.close();
});

test("Foco não recria os diagramas: seleção e passo do roteiro sobrevivem a ligar e desligar", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=vis&secao=narrativa", { reducedMotion: "reduce" });
  await pronto(page);
  await page.focus("#bloco-fluxo-saque .dg-no[data-no=svc]");
  await page.keyboard.press("Enter");
  await page.click(".rt-passos [data-passo=p3]");
  const svg = await page.$eval("#bloco-fluxo-saque .dg-svg", (e) => { e.dataset.marca = "original"; return true; });
  await page.click(".foco-botao");
  assert.deepEqual(await page.$$eval("#conteudo .secao", (x) => x.filter((s) => !s.hidden).map((s) => s.dataset.secao)), ["narrativa"]);
  await page.click(".foco-botao");
  assert.equal(await page.$eval("#bloco-fluxo-saque .dg-svg", (e) => e.dataset.marca), "original", "mesmo SVG, não recriado");
  assert.ok(await page.$eval("#bloco-fluxo-saque .dg-no[data-no=svc]", (g) => g.classList.contains("selecionado")));
  assert.equal(await page.$eval("#roteiro", (s) => s.dataset.passo), "p3");
  assert.ok(svg);
  await ctx.close();
});

test("acessibilidade dos visuais em todos os temas e em 320 px", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=vis");
  await pronto(page);
  for (const t of ["grafite", "papel", "forja", "ultravioleta", "acido", "pergaminho", "algodao-doce", "maresia"]) {
    await page.evaluate((x) => { document.documentElement.dataset.tema = x; }, t);
    assert.deepEqual(await auditarAxe(page), [], t);
  }
  await page.setViewportSize({ width: 320, height: 800 });
  await page.waitForTimeout(400);
  assert.ok(await semRolagemHorizontal(page));
  await ctx.close();
});
