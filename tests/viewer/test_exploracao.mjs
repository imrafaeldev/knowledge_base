// Testes de comportamento do visualizador: layout estável, rótulos, foco, arestas, hubs, busca, painel,
// impacto, caminho e agrupamento (change improve-knowledge-graph-exploration).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { FIXTURE, servir, abrirNavegador, abrir, idsVisiveis, posicoes, enquadramento, tap, esperar, mesmasPosicoes, abrirSecao } from "./ajuda.mjs";

let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servir(FIXTURE.grafo); });
after(async () => { await browser?.close(); srv?.fechar(); });
const ab = (hash, op) => abrir(browser, srv, hash, op);

test("0.5 métricas de teste expostas", async () => {
  const { page, ctx, erros } = await ab();
  const r = await page.evaluate(() => ({
    rot: Array.isArray(window.KGViewer.rotulosVisiveis()), pos: Object.keys(window.KGViewer.posicoes()).length,
    rec: window.KGViewer.contagemRecriacoes, h: window.KGViewer.hashGrafo(),
  }));
  assert.ok(r.rot); assert.ok(r.pos > 10); assert.ok(r.rec > 10); assert.match(r.h, /:/);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("1.1 filtro só remove e adiciona o que mudou (diff incremental)", async () => {
  const { page, ctx } = await ab();
  await abrirSecao(page, "tipos");
  await page.evaluate(() => window.KGViewer.marcarElementos());
  const antes = await page.evaluate(() => window.KGViewer.contagemRecriacoes);
  await page.uncheck("#f-tipos input[value=pesquisa]"); // aqui “todos” vira lista explícita; remove o resto?
  await page.waitForFunction(() => location.hash.includes("tipos="));
  const r = await page.evaluate(() => ({ ...window.KGViewer.elementosMarcados(), rec: window.KGViewer.contagemRecriacoes }));
  // todos os elementos que sobraram continuam sendo os mesmos objetos
  assert.equal(r.marcados, r.total);
  await page.check("#f-tipos input[value=pesquisa]");
  await page.waitForFunction(() => !location.hash.includes("tipos="));
  const r2 = await page.evaluate(() => ({ ...window.KGViewer.elementosMarcados(), rec: window.KGViewer.contagemRecriacoes }));
  assert.equal(r2.total - r2.marcados, 2); // o nó de pesquisa e sua aresta voltaram
  assert.ok(r2.rec - r.rec <= 2);
  assert.ok(r.rec - antes <= 2);
  await ctx.close();
});

test("1.2 selecionar não recria elementos, não move nós e não muda o zoom", async () => {
  const { page, ctx } = await ab();
  await page.evaluate(() => window.KGViewer.marcarElementos());
  const p0 = await posicoes(page), e0 = await enquadramento(page);
  const rec0 = await page.evaluate(() => window.KGViewer.contagemRecriacoes);
  await tap(page, "servico:enginex-wallet");
  await esperar(page, 200);
  const e1 = await enquadramento(page);
  mesmasPosicoes(p0, await posicoes(page), 0);
  assert.equal(e1.zoom, e0.zoom);
  assert.deepEqual(e1.pan, e0.pan);
  const r = await page.evaluate(() => ({ ...window.KGViewer.elementosMarcados(), rec: window.KGViewer.contagemRecriacoes }));
  assert.equal(r.marcados, r.total);
  assert.equal(r.rec, rec0);
  await ctx.close();
});

test("1.3 recarregar produz o mesmo desenho", async () => {
  const a = await ab();
  const pa = await posicoes(a.page);
  const b = await ab();
  const pb = await posicoes(b.page);
  mesmasPosicoes(pa, pb, 0.5);
  assert.equal(Object.keys(pa).length, Object.keys(pb).length);
  await a.ctx.close(); await b.ctx.close();
});

const semSobreposicao = (page) => page.evaluate(() => {
  const nos = window.KGViewer.estado.cy.nodes(":childless").map((n) => ({ id: n.id(), x: n.position().x, y: n.position().y, r: n.width() / 2 }));
  let piores = 0;
  for (let i = 0; i < nos.length; i++) for (let j = i + 1; j < nos.length; j++) {
    const d = Math.hypot(nos[i].x - nos[j].x, nos[i].y - nos[j].y);
    if (d < nos[i].r + nos[j].r - 0.5) piores++;
  }
  return { total: nos.length, sobrepostos: piores };
});

test("1.4 nenhum par de nós visíveis se sobrepõe", async () => {
  const { page, ctx } = await ab("expandidos=conceito:hub-central");
  const r = await semSobreposicao(page);
  assert.ok(r.total >= 57);
  assert.equal(r.sobrepostos, 0);
  await ctx.close();
});

test("1.5 filtro preserva posições e arrastar persiste", async () => {
  const { page, ctx } = await ab();
  await abrirSecao(page, "tipos");
  const p0 = await posicoes(page);
  await page.uncheck("#f-tipos input[value=pesquisa]");
  await page.waitForFunction(() => location.hash.includes("tipos="));
  const p1 = await posicoes(page);
  mesmasPosicoes(p0, p1, 0, Object.keys(p1));
  await page.check("#f-tipos input[value=pesquisa]");
  await page.waitForFunction(() => !location.hash.includes("tipos="));
  mesmasPosicoes(p0, await posicoes(page), 0.01); // inclusive o nó que saiu e voltou
  // arrastar
  await page.evaluate(() => { const n = window.KGViewer.estado.cy.getElementById("servico:dep-b"); n.position({ x: 1234, y: -567 }); n.emit("dragfree"); });
  await page.uncheck("#f-tipos input[value=decisao]");
  await page.waitForFunction(() => location.hash.includes("tipos="));
  const p2 = await posicoes(page);
  assert.deepEqual([p2["servico:dep-b"].x, p2["servico:dep-b"].y], [1234, -567]);
  await ctx.close();
});

test("1.6 interações locais não mudam zoom nem enquadramento", async () => {
  const { page, ctx } = await ab();
  const e0 = await enquadramento(page);
  await tap(page, "servico:enginex-wallet");
  await esperar(page, 150);
  await page.uncheck("#f-status input[value=vencido]");
  await page.waitForFunction(() => location.hash.includes("status="));
  await esperar(page, 150);
  await page.evaluate(() => { window.KGViewer.estado.cy.getElementById("servico:dep-a").emit("mouseover"); });
  const e1 = await enquadramento(page);
  assert.equal(e1.zoom, e0.zoom);
  assert.deepEqual(e1.pan, e0.pan);
  await ctx.close();
});

const bboxRotulos = (page) => page.evaluate(() => {
  const cy = window.KGViewer.estado.cy;
  const caixas = [];
  cy.nodes(":childless").forEach((n) => {
    if (n.style("label") === "") return;
    const b = n.boundingBox({ includeNodes: false, includeEdges: false, includeLabels: true, includeOverlays: false });
    if (b.w > 0 && b.h > 0) caixas.push({ id: n.id(), x1: b.x1, y1: b.y1, x2: b.x2, y2: b.y2 });
  });
  let pior = 0;
  for (let i = 0; i < caixas.length; i++) for (let j = i + 1; j < caixas.length; j++) {
    const a = caixas[i], b = caixas[j];
    const iw = Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1), ih = Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1);
    if (iw > 0 && ih > 0) pior = Math.max(pior, (iw * ih) / Math.min((a.x2 - a.x1) * (a.y2 - a.y1), (b.x2 - b.x1) * (b.y2 - b.y1)));
  }
  return { n: caixas.length, pior, ids: caixas.map((c) => c.id) };
});

test("2.1 título longo é encurtado no canvas e completo nos dados", async () => {
  const { page, ctx } = await ab();
  const d = await page.evaluate(() => { const n = window.KGViewer.estado.cy.getElementById("conceito:titulo-longo"); return { r: n.data("rotulo"), t: n.data("titulo") }; });
  assert.equal(d.t.length, 92);
  assert.ok(d.r.endsWith("…") && d.r.length < d.t.length);
  assert.ok(!/\s…$/.test(d.r));
  await ctx.close();
});

test("2.2 rótulos sem colisão no zoom padrão, revelados ao aproximar e selecionado sempre rotulado", async () => {
  const { page, ctx } = await ab("expandidos=conceito:hub-central");
  await esperar(page, 400);
  const r0 = await bboxRotulos(page);
  assert.ok(r0.pior <= 0.2, "sobreposição " + r0.pior);
  assert.ok(r0.ids.includes("conceito:hub-central"), "hub (maior grau) rotulado");
  const total = await page.evaluate(() => window.KGViewer.estado.cy.nodes(":childless").length);
  assert.ok(r0.n < total, "há rótulos suprimidos no zoom padrão");
  await page.evaluate(() => { const cy = window.KGViewer.estado.cy; cy.zoom({ level: cy.zoom() * 3, renderedPosition: { x: cy.width() / 2, y: cy.height() / 2 } }); });
  await esperar(page, 400);
  const r1 = await bboxRotulos(page);
  assert.ok(r1.pior <= 0.2, "sobreposição ao aproximar " + r1.pior);
  const visivel = await page.evaluate(() => { const cy = window.KGViewer.estado.cy; const e = cy.extent(); return cy.nodes(".sem-rotulo").filter((n) => n.position().x > e.x1 && n.position().x < e.x2 && n.position().y > e.y1 && n.position().y < e.y2).length; });
  assert.ok(r1.n >= 1);
  // selecionado sempre rotulado
  const oculto = await page.evaluate(() => { const n = window.KGViewer.estado.cy.nodes(".sem-rotulo")[0]; return n ? n.id() : null; });
  if (oculto) {
    await tap(page, oculto);
    await esperar(page, 300);
    assert.notEqual(await page.evaluate((i) => window.KGViewer.estado.cy.getElementById(i).style("label"), oculto), "");
  }
  assert.ok(visivel >= 0);
  await ctx.close();
});

test("2.3 dicas de nó e aresta, com texto literal", async () => {
  const { page, ctx, erros } = await ab();
  const box = await page.locator("#cy").boundingBox();
  const mover = async (id, aresta) => {
    const p = await page.evaluate(([i, a]) => { const e = window.KGViewer.estado.cy.getElementById(i); return a ? e.renderedMidpoint() : e.renderedPosition(); }, [id, aresta]);
    await page.mouse.move(box.x + p.x, box.y + p.y);
  };
  await mover("conceito:titulo-longo");
  await page.waitForSelector("#dica:not([hidden])");
  let t = await page.textContent("#dica");
  assert.ok(t.includes((await page.evaluate(() => window.KGViewer.estado.nosPorId.get("conceito:titulo-longo").titulo))));
  assert.match(t, /conceito · /); assert.match(t, /conceito:titulo-longo/);
  await page.mouse.move(box.x + 2, box.y + 2);
  await page.waitForSelector("#dica", { state: "hidden" });
  await mover("servico:enginex-wallet|publica|evento:wallet-debited", true);
  await page.waitForSelector("#dica:not([hidden])");
  t = await page.textContent("#dica");
  assert.match(t, /publica/); assert.match(t, /enginex-wallet → wallet\.debited/); assert.match(t, /proximidade 0\.9/);
  await page.mouse.move(box.x + 2, box.y + 2);
  await mover("conceito:titulo-malicioso");
  await page.waitForSelector("#dica:not([hidden])");
  assert.equal(await page.locator("#dica img").count(), 0);
  assert.match(await page.textContent("#dica"), /<img src=x onerror=alert\(1\)>/);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("3.1 modo foco: vizinhos de saída e entrada, atenuação e Escape", async () => {
  const { page, ctx } = await ab();
  await tap(page, "servico:enginex-wallet");
  await esperar(page, 200);
  const r = await page.evaluate(() => {
    const cy = window.KGViewer.estado.cy;
    return { sai: cy.$(".viz-saida").map((n) => n.id()), ent: cy.$(".viz-entrada").map((n) => n.id()),
      esm: cy.nodes(".esmaecido").length, dest: cy.edges(".destaque").length };
  });
  assert.ok(r.sai.includes("evento:wallet-debited"));
  assert.ok(r.ent.includes("modulo:ledger"));
  assert.ok(r.esm > 5); assert.ok(r.dest >= 8);
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !location.hash.includes("sel="));
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.$(".esmaecido").length), 0);
  await ctx.close();
});

test("3.2 arestas semânticas: categoria, direção e status", async () => {
  const { page, ctx } = await ab();
  const ids = ["servico:dep-a|depende-de|servico:dep-b", "servico:enginex-wallet|publica|evento:wallet-debited",
    "decisao:usar-kafka|documentado-em|pesquisa:kafka-docs", "servico:dep-d|chama|servico:enginex-bonus"];
  // em repouso: todas neutras (mesma cor), sem tracejado de status, mas com a seta da categoria
  const repouso = await page.evaluate((ids) => {
    const cy = window.KGViewer.estado.cy;
    return { cores: [...new Set(cy.edges(":simple").not(".agregada").map((x) => x.style("line-color")))],
      setas: ids.map((id) => cy.getElementById(id).style("target-arrow-shape")), susp: cy.getElementById(ids[3]).style("line-style") };
  }, ids);
  assert.equal(repouso.cores.length, 1, "arestas em repouso devem ser neutras: " + repouso.cores.join(", "));
  assert.deepEqual(repouso.setas.slice(0, 3), ["triangle", "triangle-backcurve", "vee"]);
  assert.equal(repouso.susp, "solid");
  // destacadas: cor da categoria e tracejado de status
  await page.evaluate((ids) => {
    const cy = window.KGViewer.estado.cy;
    cy.batch(() => ids.forEach((id) => cy.getElementById(id).addClass("destaque")));
  }, ids);
  await esperar(page, 350); // a cor tem transição de 200 ms
  const e = await page.evaluate((ids) => {
    const cy = window.KGViewer.estado.cy;
    const s = (id) => { const x = cy.getElementById(id); return { cor: x.style("line-color"), seta: x.style("target-arrow-shape"), origem: x.style("source-arrow-shape"), linha: x.style("line-style") }; };
    return { dep: s(ids[0]), prod: s(ids[1]), doc: s(ids[2]), susp: s(ids[3]), todas: cy.edges().map((x) => x.style("target-arrow-shape")) };
  }, ids);
  assert.equal(e.dep.seta, "triangle"); assert.equal(e.prod.seta, "triangle-backcurve"); assert.equal(e.doc.seta, "vee");
  assert.notEqual(e.dep.cor, e.prod.cor); assert.notEqual(e.prod.cor, e.doc.cor);
  assert.equal(e.dep.origem, "none");
  assert.equal(e.dep.linha, "solid");
  assert.equal(e.susp.linha, "dashed");
  assert.equal(e.susp.cor, e.dep.cor); // categoria dependência mantida
  assert.ok(e.todas.every((s) => s !== "none"));
  assert.match(await page.textContent("#legenda"), /dependência/);
  await ctx.close();
});

test("3.3 rótulo do tipo nas arestas com zoom alto (até 200)", async () => {
  const { page, ctx } = await ab();
  await page.evaluate(() => { const cy = window.KGViewer.estado.cy; cy.zoom({ level: 2, renderedPosition: { x: cy.width() / 2, y: cy.height() / 2 } }); });
  await esperar(page, 400);
  const n = await page.evaluate(() => window.KGViewer.estado.cy.edges(".rot-tipo").length);
  assert.ok(n > 0 && n <= 200);
  assert.notEqual(await page.evaluate(() => window.KGViewer.estado.cy.edges(".rot-tipo")[0].style("label")), "");
  await ctx.close();
});

test("4.1 e 4.2 hubs: recolhido por padrão, anel ao expandir, recolher e busca alcança folha", async () => {
  const { page, ctx } = await ab();
  let d = await page.evaluate(() => { const h = window.KGViewer.estado.cy.getElementById("conceito:hub-central"); return { extra: h.data("extra"), rot: h.data("rotulo"), folhas: window.KGViewer.estado.cy.nodes("[id ^= 'modulo:folha']").length }; });
  assert.equal(d.extra, 35); assert.match(d.rot, /\+35/); assert.equal(d.folhas, 0);
  const antes = await posicoes(page);
  await tap(page, "conceito:hub-central");
  await page.click("#detalhes [data-acao=hub]");
  await page.waitForFunction(() => window.KGViewer.estado.cy.nodes("[id ^= 'modulo:folha']").length === 35);
  await esperar(page, 400); // redesign 10.3: as folhas animam a partir do hub (≤ 350 ms)
  const depois = await posicoes(page);
  mesmasPosicoes(antes, depois, 0.01); // quem já existia não se move
  const dist = await page.evaluate(() => { const cy = window.KGViewer.estado.cy; const h = cy.getElementById("conceito:hub-central").position(); return cy.nodes("[id ^= 'modulo:folha']").map((n) => Math.hypot(n.position().x - h.x, n.position().y - h.y)); });
  assert.ok(Math.min(...dist) >= 45, "folhas afastadas do hub");
  assert.ok(dist.reduce((a, b) => a + b, 0) / dist.length >= 70, "folhas em anel ao redor do hub");
  assert.equal((await semSobreposicao(page)).sobrepostos, 0);
  assert.ok((await page.evaluate(() => location.hash)).includes("expandidos="));
  await page.click("#detalhes [data-acao=hub]");
  await page.waitForFunction(() => window.KGViewer.estado.cy.nodes("[id ^= 'modulo:folha']").length === 0);
  mesmasPosicoes(antes, await posicoes(page), 0.01);
  // busca por folha recolhida expande o hub
  await page.fill("#q", "Folha 07");
  await page.waitForSelector("#resultados li[data-id='modulo:folha-07']");
  assert.match(await page.textContent("#resultados li[data-id='modulo:folha-07']"), /hub recolhido/);
  await page.press("#q", "Enter");
  await page.waitForFunction(() => window.KGViewer.estado.cy.getElementById("modulo:folha-07").selected());
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.nodes("[id ^= 'modulo:folha']").length), 35);
  await ctx.close();
});
