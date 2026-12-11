// Testes de comportamento de P1 e P2: busca contextual, painel, impacto, caminho, agrupamento, sidebar,
// chips, legenda, painéis redimensionáveis, controles, URL e garantias (somente leitura, offline).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { FIXTURE, servir, abrirNavegador, abrir, idsVisiveis, posicoes, enquadramento, tap, esperar, mesmasPosicoes } from "./ajuda.mjs";

let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servir(FIXTURE.grafo); });
after(async () => { await browser?.close(); srv?.fechar(); });
const ab = (hash, op) => abrir(browser, srv, hash, op);
const cyEval = (page, fn, arg) => page.evaluate(fn, arg);

test("6.1 busca contextual: destaca, navega com Enter e mostra i de N", async () => {
  const { page, ctx } = await ab();
  await page.fill("#q", "wallet");
  await page.waitForSelector("#resultados li[data-id]");
  const hits = await cyEval(page, () => window.KGViewer.estado.cy.nodes(".busca-hit").length);
  assert.ok(hits >= 3);
  await page.press("#q", "Enter");
  await page.press("#q", "Enter");
  const r = await cyEval(page, () => ({ c: document.querySelector("#busca-contador").textContent, sel: window.KGViewer.estado.cy.$(":selected").map((n) => n.id()), res: window.KGViewer.estado.busca.res.map((x) => x.id) }));
  assert.match(r.c, /^2 de \d+$/);
  assert.deepEqual(r.sel, [r.res[1]]);
  await page.press("#q", "Shift+Enter");
  assert.match(await page.textContent("#busca-contador"), /^1 de /);
  await page.press("#q", "Escape");
  assert.equal(await cyEval(page, () => window.KGViewer.estado.cy.nodes(".busca-hit").length), 0);
  assert.equal(await page.inputValue("#q"), "");
  await ctx.close();
});

test("6.2 resultado oculto pelos filtros é marcado e trazido à visão sem mexer nos filtros", async () => {
  const { page, ctx } = await ab("tipos=servico");
  await page.fill("#q", "wallet debited");
  await page.waitForSelector("#resultados li[data-id='evento:wallet-debited']");
  assert.match(await page.textContent("#resultados li[data-id='evento:wallet-debited']"), /oculto pelos filtros/);
  await page.press("#q", "Enter");
  await page.waitForFunction(() => window.KGViewer.estado.cy.getElementById("evento:wallet-debited").selected());
  assert.equal(await page.isChecked("#f-tipos input[value=evento]"), false);
  assert.ok((await page.evaluate(() => location.hash)).includes("tipos=servico"));
  await ctx.close();
});

test("7.1 7.2 7.3 painel: relações agrupadas, dois saltos, ações e seção recolhida lembrada", async () => {
  const { page, ctx } = await ab("sel=servico:enginex-wallet");
  const t = await page.textContent("#detalhes");
  assert.match(t, /Relações de saída \(\d+\)/); assert.match(t, /publica \(1\)/); assert.match(t, /Relações de entrada \(\d+\)/);
  assert.match(t, /obsoleto/); // relação obsoleta com selo
  assert.match(await page.textContent("#detalhes details[data-sec=dois-saltos] summary"), /A dois saltos \(\d+\)/);
  await page.click("#detalhes [role=tab][data-aba=relacoes]"); // redesign 7.1: relações ficam na aba "Relações"
  const dois = await page.locator("#detalhes details[data-sec=dois-saltos] .rel").count();
  assert.ok(dois >= 1 && dois <= 10);
  const alvo = await page.getAttribute("#detalhes details[data-sec=dois-saltos] .rel", "data-ir");
  await page.click("#detalhes details[data-sec=dois-saltos] .rel");
  await page.waitForFunction((id) => window.KGViewer.estado.cy.getElementById(id).selected(), alvo);
  for (const b of ["focar", "impacto", "dependencias", "caminho", "copiar-id"]) assert.equal(await page.locator(`#detalhes [data-acao=${b}]`).count(), 1);
  // seção recolhida persiste ao trocar de nó (o ciclo de vida fica na aba "Visão geral")
  await page.click("#detalhes [role=tab][data-aba=geral]");
  await page.click("#detalhes details[data-sec=ciclo] summary");
  await esperar(page, 150); // o evento toggle é assíncrono
  await tap(page, "servico:enginex-bonus");
  await page.waitForFunction(() => document.querySelector("#detalhes h3")?.textContent === "enginex-bonus");
  assert.equal(await page.getAttribute("#detalhes details[data-sec=ciclo]", "open"), null);
  await ctx.close();

  // sem localStorage o painel continua funcionando
  const r = await ab("sel=servico:enginex-wallet", { antes: () => { Object.defineProperty(window, "localStorage", { get() { throw new Error("bloqueado"); } }); } });
  await r.page.click("#detalhes details[data-sec=ciclo] summary");
  await esperar(r.page, 150);
  await tap(r.page, "servico:enginex-bonus");
  await r.page.waitForFunction(() => document.querySelector("#detalhes h3")?.textContent === "enginex-bonus");
  assert.deepEqual(r.erros, []);
  await r.ctx.close();
});

test("8.2 impacto: classes, lista por profundidade, truncamento e URL compartilhável", async () => {
  const { page, ctx } = await ab("sel=servico:dep-a");
  await page.click("#detalhes [data-acao=impacto]");
  await page.waitForFunction(() => location.hash.includes("modo=impacto"));
  const r = await cyEval(page, () => { const cy = window.KGViewer.estado.cy; return { d: cy.$(".impacto-direto").map((n) => n.id()).sort(), t: cy.$(".impacto-transitivo").map((n) => n.id()), esm: cy.nodes(".esmaecido").length }; });
  assert.deepEqual(r.d, ["servico:dep-c", "servico:dep-d"]);
  assert.deepEqual(r.t, ["servico:dep-b"]);
  assert.ok(r.esm > 5);
  const m = await page.textContent("#modo");
  assert.match(m, /Diretos \(2\)/); assert.match(m, /Transitivos \(1\)/);
  assert.match(m, /dep-b → dep-c → dep-a/); // caminho que justifica a inclusão
  assert.match(await page.textContent("#legenda"), /impacto direto/);
  assert.match(await page.textContent("#legenda"), /impacto transitivo/);
  await page.fill("#m-prof", "1");
  await page.dispatchEvent("#m-prof", "change");
  await page.waitForFunction(() => location.hash.includes("prof=1"));
  assert.match(await page.textContent("#modo"), /truncado/);
  const url = page.url();
  const p2 = await ctx.newPage();
  await p2.goto(url);
  await p2.waitForSelector("body[data-pronto='1']");
  assert.match(await p2.textContent("#modo"), /Diretos \(2\)/);
  assert.equal(await p2.inputValue("#m-prof"), "1");
  // dependências (sentido inverso) pela ação do painel
  await page.click("#m-sair");
  await page.waitForFunction(() => !location.hash.includes("modo="));
  assert.equal(await cyEval(page, () => window.KGViewer.estado.cy.$(".impacto-direto").length), 0);
  await tap(page, "servico:dep-d");
  await page.click("#detalhes [data-acao=dependencias]");
  await page.waitForFunction(() => location.hash.includes("sentido=dependencias"));
  assert.match(await page.textContent("#modo"), /Dependências de dep-d/);
  await ctx.close();
});

test("9.2 caminho: direcionado, contra a mão, sem caminho e nó oculto pelos filtros", async () => {
  let r = await ab("modo=caminho&de=servico:enginex-wallet&para=evento:wallet-debited");
  let m = await r.page.textContent("#modo");
  assert.match(m, /enginex-wallet → publica → wallet\.debited/);
  assert.equal(await cyEval(r.page, () => window.KGViewer.estado.cy.nodes(".caminho").length), 2);
  assert.ok((await cyEval(r.page, () => window.KGViewer.estado.cy.nodes(".esmaecido").length)) > 5);
  await r.ctx.close();

  r = await ab("modo=caminho&de=servico:contra-b&para=servico:contra-a");
  m = await r.page.textContent("#modo");
  assert.match(m, /Não há caminho direcionado/); assert.match(m, /sentido contrário/);
  assert.equal(await cyEval(r.page, () => window.KGViewer.estado.cy.edges(".contramao").length), 1);
  await r.ctx.close();

  r = await ab("modo=caminho&de=servico:enginex-wallet&para=servico:isolado-x");
  assert.ok(await r.page.isVisible("#m-sem-caminho"));
  assert.equal(await cyEval(r.page, () => window.KGViewer.estado.cy.$(".caminho").length), 0);
  await r.ctx.close();

  // nó intermediário oculto pelo filtro é trazido à visão
  r = await ab("tipos=servico&modo=caminho&de=servico:enginex-wallet&para=pesquisa:kafka-docs");
  const c = await cyEval(r.page, () => { const cy = window.KGViewer.estado.cy; const n = cy.getElementById("decisao:usar-kafka"); return { tem: n.length, caminho: n.hasClass("caminho"), forcado: n.hasClass("forcado") }; });
  assert.deepEqual(c, { tem: 1, caminho: true, forcado: true });
  await r.ctx.close();

  // escolher o destino pela busca do painel
  r = await ab("sel=servico:enginex-wallet");
  await r.page.click("#detalhes [data-acao=caminho]");
  await r.page.fill("#m-para", "wallet debited");
  await r.page.click("#m-para-res li[data-id='evento:wallet-debited']");
  await r.page.waitForFunction(() => location.hash.includes("para=evento%3Awallet-debited"));
  assert.match(await r.page.textContent("#modo"), /publica/);
  await r.ctx.close();
});

test("10.2 10.3 10.4 agrupamento por repo: grupos, recolher, agregadas rastreáveis e dados intactos", async () => {
  const { page, ctx, erros } = await ab();
  const h0 = await cyEval(page, () => window.KGViewer.hashGrafo());
  const arestasReais0 = await cyEval(page, () => window.KGViewer.estado.cy.edges().length);
  await page.selectOption("#f-grupo", "repo");
  await page.waitForFunction(() => location.hash.includes("grupo=repo"));
  const g = await cyEval(page, () => { const cy = window.KGViewer.estado.cy; return { pais: cy.nodes(":parent").map((n) => n.id()).sort(), rot: cy.nodes(":parent").map((n) => n.data("rotulo")), paiWallet: cy.getElementById("servico:enginex-wallet").parent().id() }; });
  assert.ok(g.pais.includes("__grupo__:repo:enginex-wallet"));
  assert.equal(g.paiWallet, "__grupo__:repo:enginex-wallet");
  assert.ok(g.rot.some((r) => /^enginex-wallet \(\d+\)$/.test(r)));
  assert.equal(await cyEval(page, () => window.KGViewer.estado.cy.edges().length), arestasReais0);
  // recolher o grupo
  await tap(page, "__grupo__:repo:enginex-wallet");
  await page.click("#detalhes [data-acao=grupo]");
  await page.waitForFunction(() => location.hash.includes("gcol="));
  const c = await cyEval(page, () => {
    const cy = window.KGViewer.estado.cy; const E = window.KGViewer.estado;
    const agg = cy.edges(".agregada").map((e) => ({ id: e.id(), s: e.data("source"), t: e.data("target"), reais: e.data("reais") }));
    const ok = agg.every((a) => a.reais.length > 0 && a.reais.every((rid) => { const r = E.grafo.arestas.find((x) => x.id === rid); return r && [r.origem, r.destino].some((x) => (E.membrosGrupo.get(a.s) || [a.s]).includes(x)) && [r.origem, r.destino].some((x) => (E.membrosGrupo.get(a.t) || [a.t]).includes(x)); }));
    return { agg: agg.length, ok, sintetico: cy.getElementById("__grupo__:repo:enginex-wallet").hasClass("grupo-colapsado"), wallet: cy.getElementById("servico:enginex-wallet").length };
  });
  assert.ok(c.agg > 0 && c.ok && c.sintetico); assert.equal(c.wallet, 0);
  // inspecionar agregada
  const aggId = await cyEval(page, () => window.KGViewer.estado.cy.edges(".agregada")[0].id());
  await tap(page, aggId);
  await page.waitForFunction(() => /relações agregadas/.test(document.querySelector("#detalhes").textContent));
  assert.ok((await page.locator("#detalhes [data-ir]").count()) >= 1);
  // busca não devolve elementos sintéticos
  await page.fill("#q", "enginex wallet");
  await page.waitForSelector("#resultados li[data-id]");
  assert.equal(await page.locator("#resultados li[data-id^='__']").count(), 0);
  // voltar: dados intactos e mesmas arestas reais
  await page.selectOption("#f-grupo", "nenhum");
  await page.waitForFunction(() => !location.hash.includes("grupo="));
  assert.equal(await cyEval(page, () => window.KGViewer.hashGrafo()), h0);
  assert.equal(await cyEval(page, () => window.KGViewer.estado.cy.edges(".agregada").length), 0);
  assert.equal(await cyEval(page, () => window.KGViewer.estado.cy.edges().length), arestasReais0);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("10.2 comunidades e tags são determinísticas e sem relação inventada", async () => {
  const a = await ab("grupo=comunidade");
  const ga = await cyEval(a.page, () => window.KGViewer.estado.cy.nodes(":childless").map((n) => n.id() + "@" + (n.parent().length ? n.parent().id() : "")).sort());
  const b = await ab("grupo=comunidade");
  assert.deepEqual(ga, await cyEval(b.page, () => window.KGViewer.estado.cy.nodes(":childless").map((n) => n.id() + "@" + (n.parent().length ? n.parent().id() : "")).sort()));
  assert.ok(new Set(ga.map((x) => x.split("@")[1])).size >= 3);
  // dois grupos colapsados sem aresta real entre si: nenhuma agregada
  const col = await cyEval(a.page, () => { const ps = window.KGViewer.estado.cy.nodes(":parent").map((n) => n.id()); return ps; });
  await a.page.evaluate((g) => { location.hash = location.hash + "&gcol=" + g.join(","); }, col);
  await a.page.waitForFunction(() => window.KGViewer.estado.cy.nodes(".grupo-colapsado").length > 2);
  const falsas = await cyEval(a.page, () => { const E = window.KGViewer.estado; const cy = E.cy; return cy.edges(".agregada").filter((e) => !(e.data("reais") || []).length).length; });
  assert.equal(falsas, 0);
  await a.ctx.close(); await b.ctx.close();
  const t = await ab("grupo=tag");
  assert.ok((await cyEval(t.page, () => window.KGViewer.estado.cy.nodes(":parent").length)) >= 3);
  await t.ctx.close();
});

test("11.1 11.2 sidebar: todos/nenhum, contagem facetada e filtro de opções", async () => {
  const { page, ctx } = await ab("repos=enginex-wallet");
  assert.equal((await page.textContent("[data-facet='tipos:evento']")).trim(), "1");
  assert.equal((await page.textContent("[data-facet='tipos:tabela']")).trim(), "1");
  assert.equal((await page.textContent("[data-facet='tipos:servico']")).trim(), "2"); // wallet e wallet-v2
  // facetas secundárias começam recolhidas; abrir pelo cabeçalho fica lembrado
  assert.equal(await page.getAttribute("#filtros details[data-sec=rel]", "open"), null);
  await page.click("#filtros details[data-sec=rel] summary");
  await page.click("[data-nenhum=f-rel]");
  await page.waitForFunction(() => location.hash.includes("rel=-"));
  assert.equal(await cyEval(page, () => window.KGViewer.estado.cy.edges().length), 0);
  await page.click("[data-todos=f-rel]");
  await page.waitForFunction(() => !location.hash.includes("rel="));
  assert.ok((await cyEval(page, () => window.KGViewer.estado.cy.edges().length)) > 0);
  await page.click("#filtros details[data-sec=tags] summary");
  await page.fill("[data-alvo=f-tags]", "carte");
  assert.equal(await page.locator("#f-tags label:not([hidden])").count(), 1);
  // estado das seções lembrado: tags fechada de novo, relação continua aberta
  await page.click("#filtros details[data-sec=tags] summary");
  await esperar(page, 150);
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.getAttribute("#filtros details[data-sec=tags]", "open"), null);
  assert.notEqual(await page.getAttribute("#filtros details[data-sec=rel]", "open"), null);
  await ctx.close();
});

test("11.3 chips de filtros ativos: remover e limpar tudo", async () => {
  const { page, ctx } = await ab("tipos=regra-negocio&status=vencido,suspeito&prox=0.2");
  assert.equal(await page.locator("#chips [data-chip]").count(), 3);
  assert.match(await page.textContent("#chips"), /status: vencido, suspeito/);
  const antes = await posicoes(page);
  await page.click("#chips [data-chip=tipos]");
  await page.waitForFunction(() => !location.hash.includes("tipos="));
  assert.ok((await page.evaluate(() => location.hash)).includes("status=vencido"));
  assert.equal(await page.locator("#chips [data-chip]").count(), 2);
  await page.click("#limpar-tudo");
  await page.waitForFunction(() => !location.hash.includes("status="));
  assert.equal(await page.locator("#chips .chip").count(), 0);
  const hash = await page.evaluate(() => location.hash);
  assert.equal(hash.replace("#", ""), "agora=" + encodeURIComponent(FIXTURE.agora));
  const depois = await posicoes(page);
  mesmasPosicoes(antes, depois, 0.01, Object.keys(antes).filter((k) => depois[k]));
  await ctx.close();
});

test("12.1 legenda dinâmica reflete a visão", async () => {
  const { page, ctx } = await ab("tipos=servico");
  const l = await page.textContent("#legenda");
  assert.match(l, /servico/); assert.ok(!/regra-negocio/.test(l));
  assert.match(l, /suspeito/);
  await tap(page, "servico:enginex-wallet");
  await page.waitForFunction(() => /vizinho de saída/.test(document.querySelector("#legenda").textContent));
  assert.match(await page.textContent("#legenda"), /vizinho de entrada/);
  assert.match(await page.textContent("#legenda"), /selecionado/);
  await ctx.close();
});

test("12.2 painéis recolhem e redimensionam sem mover nós; preferência lembrada", async () => {
  const { page, ctx } = await ab();
  const p0 = await posicoes(page);
  const c0 = await cyEval(page, () => { const cy = window.KGViewer.estado.cy; const e = cy.extent(); return { cx: (e.x1 + e.x2) / 2, cy: (e.y1 + e.y2) / 2, w: cy.width(), z: cy.zoom() }; });
  await page.click("#btn-filtros");
  await esperar(page, 300);
  const c1 = await cyEval(page, () => { const cy = window.KGViewer.estado.cy; const e = cy.extent(); return { cx: (e.x1 + e.x2) / 2, cy: (e.y1 + e.y2) / 2, w: cy.width(), z: cy.zoom() }; });
  assert.ok(c1.w > c0.w + 150);
  assert.ok(Math.abs(c1.cx - c0.cx) < 1.5 && Math.abs(c1.cy - c0.cy) < 1.5, "centro preservado");
  assert.equal(c1.z, c0.z);
  mesmasPosicoes(p0, await posicoes(page), 0);
  await page.click("#btn-filtros");
  // redimensionar o painel de detalhes arrastando a alça
  const alca = await page.locator("#alca-painel").boundingBox();
  await page.mouse.move(alca.x + 3, alca.y + 100);
  await page.mouse.down();
  await page.mouse.move(alca.x - 57, alca.y + 100, { steps: 4 });
  await page.mouse.up();
  const largura = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--lp").trim());
  assert.ok(parseInt(largura, 10) >= 430 && parseInt(largura, 10) <= 445, "largura " + largura);
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--lp").trim()), largura);
  await page.keyboard.press("]");
  await esperar(page, 200);
  assert.equal(await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue("--lp").trim()), "0px");
  await ctx.close();
});

test("12.3 controles de navegação e atalhos", async () => {
  const { page, ctx } = await ab("tipos=servico&sel=servico:enginex-wallet");
  await esperar(page, 500); // termina a animação de centralização inicial
  const p0 = await posicoes(page);
  await page.click("#z-ajustar");
  const dentro = await cyEval(page, () => { const cy = window.KGViewer.estado.cy; return cy.nodes().every((n) => { const p = n.renderedPosition(); return p.x >= 0 && p.y >= 0 && p.x <= cy.width() && p.y <= cy.height(); }); });
  assert.ok(dentro);
  mesmasPosicoes(p0, await posicoes(page), 0);
  const z0 = (await enquadramento(page)).zoom;
  await page.click("#z-menos");
  const z1 = (await enquadramento(page)).zoom;
  assert.ok(z1 < z0 - 1e-6, "afastar");
  await page.click("#z-mais");
  assert.ok((await enquadramento(page)).zoom > z1 + 1e-6, "aproximar");
  await page.fill("#q", "a+");
  assert.equal(await page.inputValue("#q"), "a+");
  const z2 = (await enquadramento(page)).zoom;
  await page.evaluate(() => document.activeElement.blur());
  await page.keyboard.press("-");
  assert.ok((await enquadramento(page)).zoom < z2 - 1e-6, "atalho fora de campo de texto");
  assert.equal(await page.getAttribute("#z-reset", "aria-label"), "Redefinir a visão");
  // redefinir: encerra impacto/seleção/busca, mantém filtros e posições
  await page.click("#detalhes [data-acao=impacto]");
  await page.waitForFunction(() => location.hash.includes("modo=impacto"));
  await page.click("#z-reset");
  await page.waitForFunction(() => !location.hash.includes("modo=") && !location.hash.includes("sel="));
  assert.ok((await page.evaluate(() => location.hash)).includes("tipos=servico"));
  assert.equal(await cyEval(page, () => window.KGViewer.estado.cy.$(".impacto-direto, .esmaecido").length), 0);
  mesmasPosicoes(p0, await posicoes(page), 0, Object.keys(p0).filter((k) => true));
  await ctx.close();
});

test("1.6 busca e painéis também não alteram o zoom (exceto a centralização pedida)", async () => {
  const { page, ctx } = await ab();
  await page.click("#btn-painel");
  await esperar(page, 200);
  const z = (await enquadramento(page)).zoom;
  await page.fill("#q", "wallet");
  await page.waitForSelector("#resultados li[data-id]");
  assert.equal((await enquadramento(page)).zoom, z); // só destacar não muda o zoom
  await ctx.close();
});

test("13.1 URLs: compartilhar impacto, URL antiga e parâmetros inválidos", async () => {
  let r = await ab("modo=impacto&sel=servico:dep-a&prof=2&grupo=repo");
  assert.equal(await r.page.inputValue("#m-prof"), "2");
  assert.equal(await r.page.inputValue("#f-grupo"), "repo");
  assert.ok((await cyEval(r.page, () => window.KGViewer.estado.cy.$(".impacto-direto").length)) === 2);
  await r.ctx.close();
  r = await ab("status=vencido,suspeito&tipos=regra-negocio&sel=regra-negocio:saque-exige-kyc");
  assert.deepEqual(await idsVisiveis(r.page), ["regra-negocio:saque-exige-kyc"]);
  assert.equal(await r.page.textContent("#detalhes h3"), "Saque exige KYC aprovado");
  await r.ctx.close();
  r = await ab("grupo=inexistente&modo=caminho&de=naoexiste&para=tambem&modo=impacto&sel=nada&prof=99&recolhidos=x,y");
  assert.equal(await r.page.inputValue("#f-grupo"), "nenhum");
  assert.equal(await r.page.locator("#modo").innerHTML(), "");
  assert.deepEqual(r.erros, []);
  await r.ctx.close();
});

test("13.3 sem rede externa nem escrita: sequência completa de exploração", async () => {
  const { page, ctx, externas, metodos, erros } = await ab();
  const antes = await page.evaluate(() => fetch("graph.json", { cache: "no-store" }).then((r) => r.text()));
  await tap(page, "servico:enginex-wallet");
  await page.selectOption("#f-grupo", "repo");
  await page.waitForFunction(() => location.hash.includes("grupo=repo"));
  await page.selectOption("#f-grupo", "nenhum");
  await page.waitForFunction(() => !location.hash.includes("grupo="));
  await page.click("#detalhes [data-acao=impacto]");
  await page.waitForFunction(() => location.hash.includes("modo=impacto"));
  await page.click("#m-sair");
  await page.click("#detalhes [data-acao=caminho]");
  await page.fill("#m-para", "wallet debited");
  await page.click("#m-para-res li[data-id='evento:wallet-debited']");
  await page.fill("#q", "bonus");
  await page.press("#q", "Enter");
  await esperar(page, 200);
  const depois = await page.evaluate(() => fetch("graph.json", { cache: "no-store" }).then((r) => r.text()));
  assert.equal(antes, depois);
  assert.deepEqual(externas, []);
  assert.ok(metodos.every((m) => m === "GET"), "só GET: " + [...new Set(metodos)]);
  assert.deepEqual(erros, []);
  await ctx.close();
});
