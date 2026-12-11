// Regressão visual do visualizador. Baselines em tests/viewer/baseline/*.png.
// Gerar/atualizar: UPDATE_BASELINE=1 npm run test:visual   (depende das fontes da máquina; por isso roda à parte).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { PNG } from "pngjs";
import pixelmatch from "pixelmatch";
import { AQUI, SAIDA, FIXTURE, servir, abrirNavegador, abrir, tap, esperar } from "./ajuda.mjs";

const BASE = join(AQUI, "baseline");
mkdirSync(BASE, { recursive: true });
const TOLERANCIA = 0.005; // fração máxima de pixels divergentes
let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servir(FIXTURE.grafo); });
after(async () => { await browser?.close(); srv?.fechar(); });

async function capturar(page, nome) {
  await esperar(page, 600);
  const png = await page.locator("#cy").screenshot({ animations: "disabled" });
  const atual = join(SAIDA, nome + ".atual.png");
  writeFileSync(atual, png);
  const base = join(BASE, nome + ".png");
  if (process.env.UPDATE_BASELINE === "1" || !existsSync(base)) { writeFileSync(base, png); return { gerada: true }; }
  const a = PNG.sync.read(readFileSync(base)), b = PNG.sync.read(png);
  assert.equal(`${a.width}x${a.height}`, `${b.width}x${b.height}`, "tamanho do screenshot mudou");
  const diff = new PNG({ width: a.width, height: a.height });
  const n = pixelmatch(a.data, b.data, diff.data, a.width, a.height, { threshold: 0.1 });
  writeFileSync(join(SAIDA, nome + ".diff.png"), PNG.sync.write(diff));
  return { fracao: n / (a.width * a.height) };
}

const opcoes = { teste: true, deviceScaleFactor: 1, viewport: { width: 1440, height: 900 } };

test("5.2 visual: fixture no zoom padrão", async () => {
  const { page, ctx } = await abrir(browser, srv, "", opcoes);
  const r = await capturar(page, "padrao");
  if (!r.gerada) assert.ok(r.fracao <= TOLERANCIA, `divergência visual ${(r.fracao * 100).toFixed(2)}%`);
  await ctx.close();
});

test("5.2 visual: modo foco no nó selecionado", async () => {
  const { page, ctx } = await abrir(browser, srv, "", opcoes);
  await tap(page, "servico:enginex-wallet");
  const r = await capturar(page, "foco");
  if (!r.gerada) assert.ok(r.fracao <= TOLERANCIA, `divergência visual ${(r.fracao * 100).toFixed(2)}%`);
  await ctx.close();
});

test("5.2 visual: agrupamento por repo", async () => {
  const { page, ctx } = await abrir(browser, srv, "grupo=repo", opcoes);
  const r = await capturar(page, "agrupado");
  if (!r.gerada) assert.ok(r.fracao <= TOLERANCIA, `divergência visual ${(r.fracao * 100).toFixed(2)}%`);
  await ctx.close();
});

test("redesign 5.3 visual: cor por domínio com regiões e grade", async () => {
  const { page, ctx } = await abrir(browser, srv, "cor=dominio&camadas=regioes,grade", opcoes);
  const r = await capturar(page, "regioes");
  if (!r.gerada) assert.ok(r.fracao <= TOLERANCIA, `divergência visual ${(r.fracao * 100).toFixed(2)}%`);
  await ctx.close();
});

test("redesign 9.3 visual: caminho destacado", async () => {
  const { page, ctx } = await abrir(browser, srv, "modo=caminho&de=servico:dep-b&para=regra-negocio:saque-exige-kyc&sel=servico:dep-b", opcoes);
  const r = await capturar(page, "caminho");
  if (!r.gerada) assert.ok(r.fracao <= TOLERANCIA, `divergência visual ${(r.fracao * 100).toFixed(2)}%`);
  await ctx.close();
});

test("redesign 9.3 visual: palette aberta", async () => {
  const { page, ctx } = await abrir(browser, srv, "", opcoes);
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("wallet");
  const r = await capturar(page, "palette");
  if (!r.gerada) assert.ok(r.fracao <= TOLERANCIA, `divergência visual ${(r.fracao * 100).toFixed(2)}%`);
  await ctx.close();
});
