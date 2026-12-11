// Diferenças entre revisões e comparação lado a lado (spec conhecimento-canvas/leitor).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, writeFileSync, mkdtempSync, mkdirSync, cpSync, rmSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { spawn, spawnSync } from "node:child_process";
import { createRequire } from "node:module";
import { FIXTURE, RAIZ, abrirNavegador, semRolagemHorizontal } from "./ajuda.mjs";

const require = createRequire(import.meta.url);
const DIF = require(join(RAIZ, "knowledge", "viewer", "leitor", "diferencas.js"));

const docBench = (sufixo, secoes) => ({
  versao: 1, titulo: `Benchmark ${sufixo}`, descricao: `Durações da suíte ${sufixo}.`,
  secoes: secoes.map((s) => ({ id: s.id, titulo: s.titulo,
    blocos: [{ id: "b-" + s.id, tipo: "markdown", texto: `Seção ${s.titulo} do ${sufixo}.` }] })),
});

test("alinhamento lado a lado: mesma seção por id, título igual sem id, e só em um dos lados", () => {
  const a = { titulo: "A", secoes: [{ id: "riscos", titulo: "Riscos" }, { id: "extras", titulo: "Só aqui" }] };
  const b = { titulo: "B", secoes: [{ id: "riscos", titulo: "Riscos" }, { id: "limites", titulo: "Só lá" }] };
  const pares = DIF.alinhar(a, b);
  assert.deepEqual(pares.map(([x, y]) => [x && x.id, y && y.id]),
    [["riscos", "riscos"], ["extras", null], [null, "limites"]]);
  const porTitulo = DIF.alinhar({ titulo: "A", secoes: [{ id: "x", titulo: "Mesma seção" }] },
    { titulo: "B", secoes: [{ id: "y", titulo: "Mesma seção" }] });
  assert.deepEqual(porTitulo.map(([x, y]) => [x && x.id, y && y.id]), [["x", "y"]]);
});

let browser;
before(async () => { browser = await abrirNavegador(); });
after(async () => { await browser?.close(); });

function servirWorkspace(grafo, docs) {
  const dir = mkdtempSync(join(tmpdir(), "kg-cmp-"));
  cpSync(join(RAIZ, "knowledge", "viewer"), join(dir, "knowledge", "viewer"), { recursive: true });
  mkdirSync(join(dir, "data", "teste", "canvas"), { recursive: true });
  cpSync(join(RAIZ, "knowledge", "schema.json"), join(dir, "data", "teste", "schema.json"));
  writeFileSync(join(dir, "data", "teste", "graph.json"), JSON.stringify(grafo));
  const env = { ...process.env, KG_REPO: dir, KG_PROJETO: "teste", KG_RAIZ: dir, KG_AGORA: "2026-11-20T00:00:00Z", KG_AGENTE: "teste" };
  const kgEntrada = (entrada, ...args) => {
    const r = spawnSync("python3", [join(RAIZ, "scripts", "kg.py"), ...args], { env, encoding: "utf8", input: entrada });
    if (r.status !== 0) throw new Error(`kg ${args.join(" ")}: ${r.stderr}`);
    return r.stdout;
  };
  for (const [id, d] of docs) kgEntrada(JSON.stringify(d), "canvas", "criar", "--id", id, "--de-json", "-");
  const porta = 18790 + Math.floor(Math.random() * 50);
  const proc = spawn("python3", [join(RAIZ, "scripts", "kg.py"), "servir", "--porta", String(porta), "--host", "127.0.0.1"],
    { env, stdio: ["ignore", "pipe", "inherit"] });
  return new Promise((ok) => { proc.stdout.once("data", () => ok({
    url: `http://127.0.0.1:${porta}/`, kgEntrada,
    fechar: () => { proc.kill(); rmSync(dir, { recursive: true, force: true }); },
  })); });
}

const GRAFO = JSON.parse(readFileSync(join(RAIZ, "tests", "fixtures", "kg_busca.json"), "utf8")).grafo;

test("diff de revisões no leitor: marcas com ARIA, dois temas e celular", async () => {
  const srv = await servirWorkspace(GRAFO, [["bench", docBench("wallet", [{ id: "riscos", titulo: "Riscos" }])]]);
  try {
    srv.kgEntrada(JSON.stringify({ titulo: "Benchmark wallet v2" }), "canvas", "atualizar", "bench",
                 "--revisao", "1", "--de-json", "-");
    for (const [tema, largura] of [["grafite", 1280], ["papel", 390]]) {
      const ctx = await browser.newContext({ viewport: { width: largura, height: 900 } });
      const page = await ctx.newPage();
      const erros = [];
      page.on("pageerror", (e) => erros.push(e.message));
      await page.goto(`${srv.url}teste/canvas.html?avulso=1#c=bench&diff=1-2`);
      await page.waitForSelector("body[data-pronto='1']");
      await page.evaluate((t) => { document.documentElement.dataset.tema = t; }, tema);
      assert.ok(await page.$(".diff"), "painel de diferenças");
      assert.match(await page.textContent(".diff"), /O que mudou de r1 para r2/);
      assert.match(await page.textContent(".diff"), /Campos de topo:.*titulo/s);
      assert.ok(await page.$(".diff [aria-label]"), "marcas com ARIA (não só cor)");
      assert.deepEqual(erros, []);
      await ctx.close();
    }
  } finally { srv.fechar(); }
});

test("comparação lado a lado: colunas alinhadas, rolagem sincronizada, abas no celular", async () => {
  const srv = await servirWorkspace(GRAFO, [
    ["bench-wallet", docBench("wallet", [{ id: "riscos", titulo: "Riscos" }, { id: "so-wallet", titulo: "Só wallet" }])],
    ["bench-payment", docBench("payment", [{ id: "riscos", titulo: "Riscos" }, { id: "so-payment", titulo: "Só payment" }])],
  ]);
  try {
  // desktop
  {
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 900 } });
    const page = await ctx.newPage();
    const erros = [];
    page.on("pageerror", (e) => erros.push(e.message));
    await page.goto(`${srv.url}teste/canvas.html?avulso=1#comparar=bench-wallet,bench-payment`);
    await page.waitForSelector("body[data-pronto='1']");
    await page.evaluate(() => { document.documentElement.dataset.tema = "grafite"; });
    assert.equal(await page.$$eval(".cmp-col", (x) => x.length), 2, "duas colunas");
    assert.match(await page.textContent(".cmp-esq"), /Só wallet/);
    assert.match(await page.textContent(".cmp-dir"), /Só payment/);
    assert.equal(await page.$$eval(".cmp-so:not(.outro)", (x) => x.length), 2, "seções exclusivas marcadas");
    assert.ok((await page.textContent(".cmp-esq")).includes("Riscos"), "seção comum alinhada nos dois lados");
    // rolagem sincronizada (conteúdo do fixture é curto: encolhe a coluna para haver o que rolar)
    await page.evaluate(() => {
      document.querySelectorAll(".cmp-col").forEach((x) => { x.style.maxHeight = "110px"; });
      document.querySelector(".cmp-esq").scrollTop = 90;
    });
    await page.waitForTimeout(80);
    const dir = await page.$eval(".cmp-dir", (x) => x.scrollTop);
    assert.ok(dir >= 80, "coluna direita acompanhou a rolagem");
    assert.deepEqual(erros, []);
    await ctx.close();
  }
  // celular: abas
  {
    const ctx = await browser.newContext({ viewport: { width: 390, height: 844 } });
    const page = await ctx.newPage();
    await page.goto(`${srv.url}teste/canvas.html?avulso=1#comparar=bench-wallet,bench-payment`);
    await page.waitForSelector("body[data-pronto='1']");
    await page.evaluate(() => { document.documentElement.dataset.tema = "papel"; });
    await page.evaluate(() => { document.documentElement.classList.add("compacto"); });
    assert.ok(await page.$(".cmp-abas"), "abas no modo compacto");
    assert.equal(await page.$$eval(".cmp-col.oculta", (x) => x.length), 1, "uma coluna oculta por aba ativa");
    await page.click(".cmp-abas button:nth-child(2)");
    assert.equal(await page.$$eval(".cmp-col.oculta", (x) => x.length), 1);
    assert.ok((await page.textContent(".cmp-dir")).includes("Só payment"), "segunda aba mostra o outro canvas");
    assert.equal(await semRolagemHorizontal(page), true, "sem rolagem horizontal no celular");
    await ctx.close();
  }
  } finally { srv.fechar(); }
});
