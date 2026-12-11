// Exportação do roteiro como WebM no navegador (spec conhecimento-canvas/exportacao-video).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { FIXTURE, FIX_CANVAS, abrirNavegador, abrirCanvas, servirCanvas } from "./ajuda.mjs";

const CORE = JSON.parse(readFileSync(join(FIX_CANVAS, "coreografia.json"), "utf8"));
// cena curta e linear (sem ramo) para a gravação completa não demorar
const CURTO = JSON.parse(JSON.stringify(CORE));
CURTO.titulo = "Pedido curto";
CURTO.roteiro.cenas[0].passos = CURTO.roteiro.cenas[0].passos.slice(0, 2);
CURTO.roteiro.cenas[0].passos[1].operacoes = CURTO.roteiro.cenas[0].passos[1].operacoes.filter((o) => o.op !== "ramificar");
let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servirCanvas(FIXTURE.grafo, [["core", CORE], ["curto", CURTO]]); });
after(async () => { await browser?.close(); srv?.fechar(); });

const pronto = (page) => page.waitForFunction(() => document.querySelector("#bloco-pedido .dg-svg") && document.getElementById("roteiro"));
const passo = (page) => page.$eval("#roteiro", (s) => s.dataset.passo);
const WEBM = Buffer.from([0x1a, 0x45, 0xdf, 0xa3]);

test("exporta a cena inteira: WebM válido, nome seguro, player restaurado", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=curto", { reducedMotion: "reduce" });
  await pronto(page);
  assert.equal(await page.$eval("[data-rt=video]", (b) => b.disabled), false);
  const [dl] = await Promise.all([page.waitForEvent("download", { timeout: 30000 }), page.click("[data-rt=video]")]);
  const caminho = await dl.path();
  assert.match(dl.suggestedFilename(), /^pedido-curto-[a-z0-9-]+\.webm$/);
  const dados = readFileSync(caminho);
  assert.ok(dados.length > 1000, "arquivo não vazio");
  assert.deepEqual(dados.subarray(0, 4), WEBM, "cabeçalho EBML/WebM");
  await page.waitForFunction(() => document.querySelector("[data-rt=video]").getAttribute("aria-label") === "Exportar vídeo");
  assert.equal(await passo(page), "", "player volta ao estado anterior (fora da reprodução)");
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("um quadro do vídeo tem o diagrama sobre o fundo do tema", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=curto", { reducedMotion: "reduce" });
  await pronto(page);
  const r = await page.evaluate(async () => {
    const svg = document.querySelector("#bloco-pedido .dg-svg");
    const wrap = svg.closest(".diagrama");
    const css = KGC.exportarVideo.montarCss([...document.styleSheets].flatMap((f) => [...f.cssRules]).filter((x) => x.selectorText)
      .map((x) => ({ seletor: x.selectorText, corpo: x.style.cssText })), (n) => getComputedStyle(wrap).getPropertyValue(n).trim());
    const q = await KGC.exportarVideo.quadroSvg(svg, css);
    const c = document.createElement("canvas"); c.width = 640; c.height = 360;
    const x = c.getContext("2d"); x.drawImage(q.img, 0, 0, 640, 360);
    const px = x.getImageData(0, 0, 640, 360).data;
    const cores = new Set(); for (let i = 0; i < px.length; i += 4 * 97) cores.add(px[i] + "," + px[i + 1] + "," + px[i + 2] + "," + px[i + 3]);
    return { cores: cores.size, temVar: css.includes("var(--") };
  });
  assert.equal(r.temVar, false, "variáveis CSS resolvidas");
  assert.ok(r.cores > 3, "o quadro tem conteúdo (caixas, texto, setas), não só fundo");
  await ctx.close();
});

test("parar no meio entrega vídeo parcial", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=core");
  await pronto(page);
  const espera = page.waitForEvent("download", { timeout: 30000 });
  await page.click("[data-rt=video]");
  await page.waitForTimeout(1500);
  assert.equal(await page.$eval("[data-rt=video]", (b) => b.getAttribute("aria-label")), "Parar gravação");
  await page.click("[data-rt=video]");
  const dl = await espera;
  assert.ok(readFileSync(await dl.path()).length > 500);
  await page.waitForFunction(() => document.querySelector("[data-rt=video]").getAttribute("aria-label") === "Exportar vídeo");
  assert.equal(await passo(page), "");
  await ctx.close();
});

test("sair do roteiro cancela sem download", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=core");
  await pronto(page);
  let baixou = false;
  page.on("download", () => { baixou = true; });
  await page.click("[data-rt=video]");
  await page.waitForTimeout(800);
  await page.click("[data-rt=sair]");
  await page.waitForFunction(() => document.querySelector("[data-rt=video]").getAttribute("aria-label") === "Exportar vídeo");
  await page.waitForTimeout(500);
  assert.equal(baixou, false);
  assert.equal(await page.$eval("[data-rt=video]", (b) => b.disabled), false, "permite nova gravação");
  await ctx.close();
});

test("falha do MediaRecorder: sem download e player utilizável", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=curto", { reducedMotion: "reduce",
    antes: () => { const orig = MediaRecorder.prototype.start; MediaRecorder.prototype.start = function () { throw new Error("falha simulada"); }; void orig; } });
  await pronto(page);
  let baixou = false;
  page.on("download", () => { baixou = true; });
  await page.click("[data-rt=video]");
  await page.waitForFunction(() => document.querySelector("[data-rt=video]").getAttribute("aria-label") === "Exportar vídeo");
  assert.equal(baixou, false);
  await page.click("[data-rt=avancar]");
  assert.notEqual(await passo(page), "", "player continua funcionando");
  await ctx.close();
});

test("sem suporte: botão desabilitado com explicação", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=curto", { antes: () => { delete window.MediaRecorder; } });
  await pronto(page);
  assert.equal(await page.$eval("[data-rt=video]", (b) => b.disabled), true);
  assert.match(await page.$eval("[data-rt=video-nota]", (n) => n.textContent), /indisponível.*MediaRecorder/);
  assert.deepEqual(erros, []);
  await ctx.close();
});
