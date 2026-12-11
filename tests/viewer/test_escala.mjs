// Escala e desempenho (spec: "Desempenho em grafos maiores").
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { join } from "node:path";
import { HASH_AGORA, SAIDA, servir, abrirNavegador, grafoSintetico, idsVisiveis, abrirSecao } from "./ajuda.mjs";

let browser;
before(async () => { browser = await abrirNavegador(); });
after(async () => { await browser?.close(); });

async function abrirGrande(grafo, timeout = 60000) {
  const srv = await servir(grafo);
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const page = await ctx.newPage();
  const erros = [];
  page.on("pageerror", (e) => erros.push(e.message));
  const t0 = Date.now();
  await page.goto(srv.url + "index.html#" + HASH_AGORA);
  await page.waitForSelector("body[data-pronto='1']", { timeout });
  return { srv, ctx, page, erros, carga: Date.now() - t0 };
}

test("5.1 3.000 nós e 10.000 arestas: interações locais ≤ 250 ms, filtro ≤ 1,5 s, impacto ≤ 500 ms", async () => {
  const { srv, ctx, page, erros, carga } = await abrirGrande(grafoSintetico(3000, 10000));
  assert.match(await page.textContent("#aviso"), /exibindo os 600 de maior grau/);
  assert.equal((await idsVisiveis(page)).length, 600);
  // direção preservada mesmo acima de 800 nós (haystack não desenhava setas)
  const setas = await page.evaluate(() => { const cy = window.KGViewer.estado.cy; return { n: cy.edges().length, sem: cy.edges().filter((e) => e.style("target-arrow-shape") === "none").length, curva: cy.edges()[0].style("curve-style") }; });
  assert.ok(setas.n > 100); assert.equal(setas.sem, 0); assert.equal(setas.curva, "straight");
  // redesign 4.2: acima de 800 nós o estilo não declara transições (mudanças instantâneas)
  const trans = await page.evaluate(() => ({ t: window.KGViewer.estado.transicoes, p: window.KGViewer.estado.cy.nodes()[0].style("transition-property") }));
  assert.equal(trans.t, false); assert.equal(trans.p, "none");
  // 1.4: sem sobreposição no grafo de 600 nós
  const sobrepostos = await page.evaluate(() => {
    const nos = window.KGViewer.estado.cy.nodes(":childless").map((n) => ({ x: n.position().x, y: n.position().y, r: n.width() / 2 }));
    let c = 0;
    for (let i = 0; i < nos.length; i++) for (let j = i + 1; j < nos.length; j++) if (Math.hypot(nos[i].x - nos[j].x, nos[i].y - nos[j].y) < nos[i].r + nos[j].r - 0.5) c++;
    return c;
  });
  assert.equal(sobrepostos, 0);
  // seleção e foco sem recriação
  const r = await page.evaluate(() => {
    const cy = window.KGViewer.estado.cy;
    window.KGViewer.marcarElementos();
    const rec = window.KGViewer.contagemRecriacoes;
    const alvo = cy.nodes().sort((a, b) => b.degree() - a.degree())[0].id();
    const t = performance.now();
    window.KG.selecionar(alvo, false);
    const ms = performance.now() - t;
    return { ms, rec: window.KGViewer.contagemRecriacoes - rec, marc: window.KGViewer.elementosMarcados(), alvo };
  });
  assert.ok(r.ms <= 250, `seleção lenta: ${r.ms} ms`);
  assert.equal(r.rec, 0);
  assert.equal(r.marc.marcados, r.marc.total);
  // impacto profundidade 3 sobre os dados completos
  const imp = await page.evaluate((alvo) => { const t = performance.now(); const res = window.KG.impacto(window.KGViewer.estado.idx, alvo, { prof: 3 }); return { ms: performance.now() - t, n: res.nos.size }; }, r.alvo);
  assert.ok(imp.ms <= 500, `impacto lento: ${imp.ms} ms`);
  await abrirSecao(page, "tags");
  const t2 = Date.now();
  await page.check('#f-tags input[value="grupo-3"]');
  await page.waitForFunction(() => location.hash.includes("tags=grupo-3"));
  const filtro = Date.now() - t2;
  assert.ok(filtro <= 1500, `filtro lento: ${filtro} ms`);
  await page.screenshot({ path: join(SAIDA, "escala.png") });
  console.log(`  3k: carga ${carga} ms, seleção ${r.ms.toFixed(1)} ms, impacto ${imp.ms.toFixed(1)} ms (${imp.n} nós), filtro ${filtro} ms`);
  assert.deepEqual(erros, []);
  await ctx.close(); srv.fechar();
});

test("13.2 10.000 nós e 30.000 arestas: carrega em ≤ 20 s e continua operável", async () => {
  const { srv, ctx, page, erros, carga } = await abrirGrande(grafoSintetico(10000, 30000), 90000);
  assert.ok(carga <= 20000, `carga lenta: ${carga} ms`);
  assert.equal(await page.isVisible("#aviso"), true);
  const alvo = await page.evaluate(() => window.KGViewer.estado.cy.nodes().sort((a, b) => b.degree() - a.degree())[0].id());
  const imp = await page.evaluate((a) => { const t = performance.now(); const r = window.KG.impacto(window.KGViewer.estado.idx, a, { prof: 3 }); return { ms: performance.now() - t, n: r.nos.size }; }, alvo);
  assert.ok(imp.ms <= 500, `impacto lento: ${imp.ms} ms`);
  // 11.2: contagem facetada em uma passada
  const fac = await page.evaluate(() => { const f = window.KG.lerFiltros(); const t = performance.now(); const c = window.KG.contagens(f); return { ms: performance.now() - t, tipos: Object.keys(c.tipos).length }; });
  assert.ok(fac.ms <= 50, `contagem facetada lenta: ${fac.ms} ms`);
  assert.ok(fac.tipos >= 5);
  const t1 = Date.now();
  await page.fill("#q", "item 9999");
  await page.waitForSelector("#resultados li[data-id='conceito:item-9999']", { timeout: 15000 });
  await page.press("#q", "Enter");
  await page.waitForFunction(() => window.KGViewer.estado.cy.getElementById("conceito:item-9999").selected(), null, { timeout: 15000 });
  const busca = Date.now() - t1;
  await abrirSecao(page, "tags");
  const t2 = Date.now();
  await page.check('#f-tags input[value="grupo-3"]');
  await page.waitForFunction(() => location.hash.includes("tags=grupo-3"), null, { timeout: 15000 });
  const filtro = Date.now() - t2;
  assert.ok(busca <= 5000 && filtro <= 5000);
  console.log(`  10k: carga ${carga} ms, busca+foco ${busca} ms, filtro ${filtro} ms, impacto ${imp.ms.toFixed(1)} ms (${imp.n} nós), facetas ${fac.ms.toFixed(1)} ms`);
  assert.deepEqual(erros, []);
  await ctx.close(); srv.fechar();
});

test("redesign 8.2, 9.1 e 11.2: palette, minimapa, fundo, hover e pan no grafo de 3.000 nós", async () => {
  const { medirPan } = await import("./medir_pan.mjs");
  const { srv, ctx, page, erros } = await abrirGrande(grafoSintetico(3000, 10000));
  await page.waitForTimeout(300);
  // pan contínuo de 2 s: p95 do tempo de quadro e média do redesenho do fundo e do minimapa
  const pan = await medirPan(page, 2000);
  const m = await page.evaluate(() => window.KGViewer.metricas());
  assert.ok(pan.p95 <= 50, `pan p95 ${pan.p95} ms`);
  assert.ok(m.fundoMs <= 4, `fundo ${m.fundoMs} ms`);
  assert.ok(m.minimapaMs <= 8, `minimapa ${m.minimapaMs} ms`);
  // palette: abrir ≤ 100 ms e cada tecla ≤ 50 ms
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.waitForSelector("#palette[open]");
  const abertura = await page.evaluate(() => window.KGViewer.estado.paletteAberturaMs);
  assert.ok(abertura <= 100, `palette abriu em ${abertura} ms`);
  const tempos = [];
  for (const c of "item9") {
    await page.keyboard.type(c);
    tempos.push(await page.evaluate(() => { const r = window.KGViewer.metricas(); return r.paletteMs; }));
  }
  const ultimo = await page.evaluate(() => window.KG.movimento.metricas().paletteMs);
  assert.ok(Math.max(...tempos, ultimo) <= 50, `palette por tecla: ${tempos.join(", ")} ms`);
  await page.keyboard.press("Escape");
  // hover card
  const id = await page.evaluate(() => { const cy = window.KGViewer.estado.cy; const n = cy.nodes().sort((a, b) => b.degree() - a.degree())[0]; cy.zoom(1.5); cy.center(n); return n.id(); });
  await page.waitForTimeout(200);
  const box = await page.locator("#cy").boundingBox();
  const p = await page.evaluate((i) => window.KGViewer.estado.cy.getElementById(i).renderedPosition(), id);
  await page.mouse.move(box.x + p.x, box.y + p.y);
  await page.waitForSelector("#dica:not([hidden])");
  const hover = (await page.evaluate(() => window.KGViewer.metricas())).hoverMs;
  assert.ok(hover <= 16, `hover ${hover} ms`);
  console.log(`  3k redesign: pan p95 ${pan.p95.toFixed(1)} ms, fundo ${m.fundoMs} ms, minimapa ${m.minimapaMs} ms, palette abre ${abertura.toFixed(1)} ms e ${Math.max(...tempos).toFixed(1)} ms por tecla, hover ${hover} ms`);
  assert.deepEqual(erros, []);
  await ctx.close(); srv.fechar();
});
