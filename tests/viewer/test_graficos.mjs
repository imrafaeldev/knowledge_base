// Gráficos estatísticos: funções puras, leitura no canvas e inspector do grafo.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { createRequire } from "node:module";
import { FIXTURE, FIX_CANVAS, RAIZ, abrirNavegador, abrirCanvas, abrir, servir, servirCanvas, auditarAxe, semRolagemHorizontal } from "./ajuda.mjs";

const require = createRequire(import.meta.url);
const G = require(join(RAIZ, "knowledge", "viewer", "graficos.js"));
const GRAF = JSON.parse(readFileSync(join(FIX_CANVAS, "graficos.json"), "utf8"));
const TIPOS = ["barras", "linhas", "area", "pizza", "dispersao", "histograma"];

test("funções puras: escala redonda, percentuais e histograma cobrem todos os valores", () => {
  const e = G.escalaBonita(0, 97, 4);
  assert.ok(e.min <= 0 && e.max >= 97 && e.max - e.min >= 97);
  assert.ok(e.passo > 0);
  const p = G.percentuais([1, 1, 2]);
  assert.deepEqual(p.map((x) => Math.round(x * 100)), [25, 25, 50]);
  assert.ok(Math.abs(p.reduce((a, b) => a + b, 0) - 1) < 1e-9);
  assert.deepEqual(G.percentuais([0, 0]), [0, 0]);
  const h = G.histograma([1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 5);
  assert.equal(h.length, 5);
  assert.equal(h.reduce((s, f) => s + f.quantidade, 0), 10);
  assert.equal(h.at(-1).quantidade, 2, "o máximo entra na última faixa");
  assert.deepEqual(G.histograma([5], 4), [{ inicio: 5, fim: 5, quantidade: 1 }]);
  assert.match(G.fmt(1234.5), /1\.234,5/);
});

let browser, srvCanvas, srvGrafo;
before(async () => {
  browser = await abrirNavegador();
  srvCanvas = await servirCanvas(FIXTURE.grafo, [["graf", GRAF]]);
  const grafo = structuredClone(FIXTURE.grafo);
  grafo.nos.find((n) => n.id === "servico:enginex-wallet").ciclo.historico = [
    { em: "2026-02-01T00:00:00Z", resultado: "inalterado", por: "teste" },
    { em: "2026-03-01T00:00:00Z", resultado: "alterado", por: "teste" },
  ];
  srvGrafo = await servir(grafo);
});
after(async () => { await browser?.close(); srvCanvas?.fechar(); srvGrafo?.fechar(); });

test("canvas: os seis gráficos renderizam com resumo acessível, legenda e tabela", async () => {
  const { page, ctx, externas, erros, falhas } = await abrirCanvas(browser, srvCanvas, "c=graf");
  for (const tipo of TIPOS) assert.ok(await page.$(`.grafico-${tipo} svg`), "gráfico ausente: " + tipo);
  assert.equal(await page.$$eval(".grafico", (x) => x.length), 6);
  assert.equal(await page.$$eval(".grafico svg[role=img][aria-label]", (x) => x.length), 6);
  assert.equal(await page.$$eval(".grafico .g-dados table", (x) => x.length), 6);
  assert.equal(await page.$$eval("#bloco-g-barras .g-barra", (x) => x.length), 8);
  assert.equal(await page.$$eval("#bloco-g-dispersao .g-ponto", (x) => x.length), 4);
  assert.equal(await page.$$eval("#bloco-g-histograma .g-barra", (x) => x.length), 6);
  assert.match(await page.textContent("#bloco-g-barras .g-dados"), /p95/);
  assert.match(await page.textContent("#bloco-g-pizza .g-legenda"), /Validação/);
  assert.match(await page.$eval("#bloco-g-linhas .g-linha", (l) => l.getAttribute("d")), /^M /);
  assert.deepEqual([externas, erros, falhas], [[], [], []]);
  await ctx.close();
});

test("canvas: acessibilidade nos oito temas e 320 px sem rolagem horizontal da página", async () => {
  const { page, ctx } = await abrirCanvas(browser, srvCanvas, "c=graf");
  for (const t of ["grafite", "papel", "forja", "ultravioleta", "acido", "pergaminho", "algodao-doce", "maresia"]) {
    await page.evaluate((x) => { document.documentElement.dataset.tema = x; }, t);
    assert.deepEqual(await auditarAxe(page), [], t);
  }
  await page.setViewportSize({ width: 320, height: 800 });
  await page.waitForTimeout(300);
  assert.ok(await semRolagemHorizontal(page));
  await ctx.close();
});

test("inspector: relações, vizinhança e revisões viram gráficos do nó", async () => {
  const { page, ctx } = await abrir(browser, srvGrafo, "sel=servico:enginex-wallet");
  await page.waitForSelector("#graficos-no .grafico-barras");
  assert.ok(await page.$("#painel-geral .grafico-pizza"));
  assert.ok(await page.$("#painel-geral .grafico-linhas"));
  assert.match(await page.textContent("#graficos-no .grafico-barras .g-dados"), /aplica-regra|publica|consome/);
  assert.match(await page.textContent("#graficos-no .grafico-pizza .g-legenda"), /servico/);
  assert.match(await page.textContent("#graficos-no .grafico-linhas .g-dados"), /2026-02-01/);
  assert.match(await page.textContent("#detalhes details[data-sec=graficos] summary"), /Gráficos/);
  assert.deepEqual(await auditarAxe(page, "#detalhes"), []);
  await ctx.close();
});


// ------------------------------------------------------------------ gráficos de medições (spec "Gráfico alimentado por medições")

const FX_MED = JSON.parse(readFileSync(join(RAIZ, "tests", "fixtures", "kg_medicoes.json"), "utf8"));
const DOC_MED = {
  versao: 1, titulo: "Benchmark vivo", nos: ["servico:enginex-wallet"],
  secoes: [{ id: "series", titulo: "Séries", blocos: [
    { id: "m-barras", tipo: "visual", padrao: "barras", medicoes: { metrica: "duracao-suite", agrupar: "alvo" } },
    { id: "m-linhas", tipo: "visual", padrao: "linhas", medicoes: { metrica: "duracao-suite" } },
    { id: "m-vazio", tipo: "visual", padrao: "area", medicoes: { metrica: "duracao-suite", ambiente: ["producao"] } },
  ] }],
};

test("medições: paridade Python × JS pela fixture compartilhada", () => {
  const M = require(join(RAIZ, "knowledge", "viewer", "medicoes.js"));
  for (const caso of FX_MED.casos) {
    assert.deepEqual(M.resolver(caso.consulta, { bruto: FX_MED.grafo }, FX_MED.schema), caso.esperado, caso.nome);
  }
});

test("medições: gráfico vivo no leitor, fonte por ponto, vazio explicado, dois temas e celular", async () => {
  const srv = await servirCanvas(FX_MED.grafo, []);
  try {
    srv.kg("metricas", "adicionar", "duracao-suite", "--nome", "Duração da suíte", "--unidade", "s", "--sentido", "menor-melhor");
    srv.kgEntrada(JSON.stringify(DOC_MED), "canvas", "criar", "--id", "bench-vivo", "--de-json", "-");
    for (const [tema, largura] of [["grafite", 1280], ["papel", 390]]) {
      const { page, ctx, externas, erros, falhas } = await abrirCanvas(browser, srv, "c=bench-vivo",
        { viewport: { width: largura, height: 900 } });
      try {
        await page.evaluate((t) => { document.documentElement.dataset.tema = t; }, tema);
        assert.ok(await page.$(`#bloco-m-barras .v-medicoes .grafico-barras svg`), "barras ausentes");
        assert.equal(await page.$$eval("#bloco-m-barras .g-barra", (x) => x.length), 2, "uma barra por alvo");
        assert.match(await page.textContent("#bloco-m-barras .g-unidade"), /s/);
        assert.equal(await page.$$eval("#bloco-m-linhas .g-marca", (x) => x.length), 5, "pontos das duas séries");
        // wallet contínua (1 linha); payment só tem pontos isolados (buraco no meio): segmentos de 1 ponto não ligam
        assert.equal(await page.$$eval("#bloco-m-linhas .g-linha", (x) => x.length), 1, "buraco interrompe a linha");
        // procedência e fonte por ponto (o details "Medições e fontes", fora do figure do motor)
        const detalhe = "#bloco-m-linhas .v-medicoes > .g-dados";
        assert.match(await page.textContent(detalhe), /Medições e fontes/);
        assert.match(await page.textContent(detalhe), /conversa:bench-2/);
        assert.equal(await page.$$eval(detalhe + " tbody tr", (x) => x.length), 5, "pontos com fonte");
        const vazio = await page.textContent("#bloco-m-vazio .vazio");
        assert.match(vazio, /não devolveu medições/);
        assert.match(vazio, /ambiente=producao/);
        assert.deepEqual([externas, erros, falhas], [[], [], []]);
      } finally { await ctx.close(); }
    }
    // medição nova aparece sem editar o canvas: o gráfico lê o grafo atual
    srv.kg("medir", "pesquisa:benchmark", "--metrica", "duracao-suite", "--valor", "280", "--em", "2026-11-21",
           "--ambiente", "ci", "--fonte", "conversa:bench-6", "--alvo", "servico:enginex-wallet");
    {
      const { page, ctx, externas, erros, falhas } = await abrirCanvas(browser, srv, "c=bench-vivo");
      try {
        assert.equal(await page.$$eval("#bloco-m-linhas .g-marca", (x) => x.length), 6, "medição nova no gráfico");
        assert.match(await page.textContent("#bloco-m-barras .g-dados"), /280/);
        assert.deepEqual([externas, erros, falhas], [[], [], []]);
      } finally { await ctx.close(); }
    }
  } finally { srv.fechar(); }
});
