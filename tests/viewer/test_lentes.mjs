// Lentes de qualidade: seletor, cores por faixa, contorno de risco, legenda com filtro, painel e URL (visualizador-exploracao).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { servir, abrirNavegador, abrir, posicoes, mesmasPosicoes, idsVisiveis, tap, esperar } from "./ajuda.mjs";

const LENTES = ["tipo", "confianca", "idade", "procedencia", "autor", "cobertura"];
const AGORA = new Date("2026-01-10T00:00:00Z");
const dias = (d) => new Date(AGORA.getTime() - d * 86400000).toISOString().replace(/\.\d+Z$/, "Z");

/** Grafo com cada lente exercitada: idades de 2 a 200 dias, status variados, fontes, autores e um nó ilhado sem domínio. */
function grafo() {
  const no = (id, tipo, o = {}) => ({
    id: `${tipo}:${id}`, tipo, titulo: `Nó ${id}`, resumo: `Resumo ${id}.`, tags: [], dominio: o.dominio === undefined ? "d1" : o.dominio,
    fontes: o.fontes || [{ tipo: "codigo", repo: "r", caminho: "a.py", linhas: [1, 2], commit: "c", hash: "sha256:x" }],
    ...(o.origem ? { origem: o.origem } : {}), ...(o.apelidos ? { apelidos: o.apelidos } : {}),
    ciclo: { criadoEm: dias(300), validadoEm: dias(o.idade ?? 2), proximaRevisao: "2030-01-01T00:00:00Z", nivel: o.nivel ?? 1, sequenciaEstavel: 0, revisoes: 1,
      status: o.status || "ativo", historico: o.por ? [{ em: dias(o.idade ?? 2), por: o.por, nota: "x", resultado: "alterado" }] : [] },
  });
  const nos = [
    no("novo", "servico", { idade: 2, nivel: 4, por: "ana", apelidos: ["nv"] }),
    no("mes", "modulo", { idade: 20, nivel: 2, por: "ana" }),
    no("trimestre", "servico", { idade: 60, por: "bia", fontes: [{ tipo: "conversa", referencia: "x" }, { tipo: "doc", caminho: "d.md" }] }),
    no("velho", "conceito", { idade: 200, nivel: 0, fontes: [{ tipo: "pesquisa", referencia: "p" }] }),
    no("velho2", "conceito", { idade: 120, origem: { atualizadoPor: "caio" } }),
    no("suspeito", "servico", { status: "suspeito", idade: 5, por: "bia" }),
    no("suspeito2", "modulo", { status: "suspeito", idade: 9 }),
    no("ilhado", "conceito", { dominio: null, idade: 40, fontes: [] }),
  ];
  const ar = (o, d) => ({ id: `${o}|chama|${d}`, origem: o, destino: d, tipo: "chama", descricao: "x", proximidade: 0.6, fontes: [],
    ciclo: { criadoEm: dias(10), validadoEm: dias(1), proximaRevisao: "2030-01-01T00:00:00Z", nivel: 1, sequenciaEstavel: 0, revisoes: 0, status: "ativo", historico: [] } });
  const ids = nos.map((n) => n.id);
  const arestas = [ar(ids[0], ids[1]), ar(ids[1], ids[2]), ar(ids[2], ids[3]), ar(ids[3], ids[4]), ar(ids[4], ids[5]), ar(ids[5], ids[6]), ar(ids[0], ids[6])];
  return { versaoEsquema: 1, geradoEm: null, nos, arestas };
}

let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servir(grafo()); });
after(async () => { await browser?.close(); srv?.fechar(); });

const dadoNo = (page, id, campo) => page.evaluate(([i, c]) => window.KGViewer.estado.cy.getElementById(i).data(c), [id, campo]);
const classesNo = (page, id) => page.evaluate((i) => window.KGViewer.estado.cy.getElementById(i).classes(), id);
const hash = (page) => page.evaluate(() => location.hash.slice(1));
const parametros = async (page) => Object.fromEntries(new URLSearchParams(await hash(page)));
const abrirLegenda = (page) => page.evaluate(() => { document.querySelector('[data-sec="legenda"]').open = true; });
const faixasLegenda = (page) => page.evaluate(() => [...document.querySelectorAll("#legenda [data-faixa]")].map((b) => ({ id: b.dataset.faixa, n: +b.querySelector("small").textContent, ativa: b.getAttribute("aria-pressed") === "true", risco: !!b.querySelector(".risco") })));

test("2.1 o seletor oferece as seis lentes e o padrão é tipo", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "");
  assert.deepEqual(await page.$$eval("#f-lente option", (o) => o.map((x) => x.value)), LENTES);
  assert.equal(await page.inputValue("#f-lente"), "tipo");
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.nodes()[0].hasClass("risco-lente")), false);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("2.1 trocar de lente não altera posições, nós visíveis, filtros, seleção nem dados", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "");
  await tap(page, "servico:novo");
  await esperar(page, 300);
  const antes = { pos: await posicoes(page), ids: await idsVisiveis(page), sel: (await parametros(page)).sel,
    dados: await page.evaluate(() => JSON.stringify(window.KGViewer.estado.grafo)) };
  const semLente = async () => { const p = await parametros(page); delete p.lente; delete p.faixa; return p; };
  const filtrosAntes = await semLente();
  for (const l of [...LENTES.slice(1), "tipo"]) {
    await page.selectOption("#f-lente", l);
    await esperar(page, 150);
    mesmasPosicoes(antes.pos, await posicoes(page));
    assert.deepEqual(await idsVisiveis(page), antes.ids, l);
    assert.deepEqual(await semLente(), filtrosAntes, l);
    assert.equal((await parametros(page)).sel, antes.sel, l);
    assert.equal(await page.evaluate(() => JSON.stringify(window.KGViewer.estado.grafo)), antes.dados, l);
  }
  assert.equal((await parametros(page)).lente, undefined, "voltar a tipo limpa a URL");
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("2.1 lente idade: cor pela faixa de dias, contorno nos de mais de 90 dias e posições iguais", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  const antes = await posicoes(page);
  await page.selectOption("#f-lente", "idade");
  await esperar(page, 150);
  mesmasPosicoes(antes, await posicoes(page));
  const faixa = (id) => dadoNo(page, id, "faixa");
  assert.equal(await faixa("servico:novo"), "0-7");
  assert.equal(await faixa("modulo:mes"), "8-30");
  assert.equal(await faixa("servico:trimestre"), "31-90");
  assert.equal(await faixa("conceito:velho"), "90+");
  assert.equal(await faixa("conceito:velho2"), "90+");
  for (const id of ["conceito:velho", "conceito:velho2"]) assert.ok((await classesNo(page, id)).includes("risco-lente"), id + " com contorno");
  for (const id of ["servico:novo", "modulo:mes", "servico:trimestre"]) assert.ok(!(await classesNo(page, id)).includes("risco-lente"), id + " sem contorno");
  const cores = await page.evaluate(() => Object.fromEntries(["servico:novo", "modulo:mes", "servico:trimestre", "conceito:velho"].map((i) => [i, window.KGViewer.estado.cy.getElementById(i).data("cor")])));
  assert.equal(new Set(Object.values(cores)).size, 4, "uma cor por faixa");
  // o contorno é duplo e o status continua na borda
  const estilo = await page.evaluate(() => { const n = window.KGViewer.estado.cy.getElementById("conceito:velho"); return { o: n.style("outline-style"), b: n.style("border-color"), st: n.data("borda") }; });
  assert.equal(estilo.o, "double");
  assert.ok(estilo.b && estilo.st);
  // a marca de risco também vai no ícone (sinal além da cor e do contorno)
  assert.notEqual(await dadoNo(page, "conceito:velho", "img"), await page.evaluate(() => window.KG.imagemNo("conceito", window.KGViewer.estado.cy.getElementById("conceito:velho").data("imgCor"), null, null, window.KG.TEMA.sup[0], null, null)));
  await ctx.close();
});

test("2.1 lente autor: nó sem autor registrado fica em desconhecido", async () => {
  const { page, ctx } = await abrir(browser, srv, "lente=autor");
  assert.equal(await dadoNo(page, "modulo:suspeito2", "faixa"), "desconhecido");
  assert.equal(await dadoNo(page, "servico:novo", "faixa"), "autor:ana");
  assert.equal(await dadoNo(page, "conceito:velho2", "faixa"), "autor:caio", "origem tem precedência");
  await tap(page, "modulo:suspeito2");
  await page.waitForSelector("#valor-lente");
  assert.match(await page.textContent("#valor-lente"), /Lente Autor:.*autor não registrado.*desconhecido/);
  await ctx.close();
});

test("2.1 lentes confiança, procedência e cobertura atribuem as faixas esperadas, com risco só onde a spec pede", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  const lerFaixas = async (lente) => {
    await page.selectOption("#f-lente", lente);
    await esperar(page, 100);
    return page.evaluate(() => Object.fromEntries(window.KGViewer.estado.cy.nodes(":childless").map((n) => [n.id(), [n.data("faixa"), n.hasClass("risco-lente")]])));
  };
  const c = await lerFaixas("confianca");
  assert.deepEqual(c["servico:novo"], ["consolidado", false]);
  assert.deepEqual(c["modulo:mes"], ["ativo", false]);
  assert.deepEqual(c["conceito:velho"], ["sem-revisao", false]);
  assert.deepEqual(c["servico:suspeito"], ["suspeito", true]);
  const p = await lerFaixas("procedencia");
  assert.deepEqual(p["servico:novo"], ["alta", false]);
  assert.deepEqual(p["servico:trimestre"], ["media", false]);
  assert.deepEqual(p["conceito:velho"], ["nenhuma", false]);
  assert.deepEqual(p["conceito:ilhado"], ["sem-fontes", false]);
  const k = await lerFaixas("cobertura");
  assert.deepEqual(k["conceito:ilhado"], ["ilhado", true]);
  assert.deepEqual(k["servico:novo"], ["sem-canvas", false]);
  await ctx.close();
});

test("2.2 a legenda descreve a lente com contagens por faixa e marca as de risco", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  await page.selectOption("#f-lente", "idade");
  await page.waitForSelector("#legenda [data-faixa]");
  assert.equal(await page.evaluate(() => document.querySelector('[data-sec="legenda"]').open), true, "legenda abre com a lente");
  assert.match(await page.textContent("#legenda h3"), /Lente Idade/);
  const f = await faixasLegenda(page);
  const n = (id) => f.find((x) => x.id === id).n;
  assert.equal(n("0-7"), 2); // novo (2 dias) e suspeito (5 dias); suspeito2 tem 9
  assert.equal(n("8-30"), 2);
  assert.equal(n("31-90"), 2);
  assert.equal(n("90+"), 2);
  assert.deepEqual(f.filter((x) => x.risco).map((x) => x.id), ["90+", "sem-data"]);
  assert.equal(await page.locator("#legenda h3", { hasText: "Tipos de nó" }).count(), 0, "a legenda de tipos dá lugar à da lente");
  await page.selectOption("#f-lente", "tipo");
  await esperar(page, 100);
  assert.equal(await page.locator("#legenda h3", { hasText: "Tipos de nó" }).count(), 1);
  await ctx.close();
});

test("2.2 clicar numa faixa filtra os nós dela, aparece entre os filtros ativos e a URL registra lente e faixa", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "");
  await page.selectOption("#f-lente", "confianca");
  await page.waitForSelector("#legenda [data-faixa='suspeito']");
  await page.click("#legenda [data-faixa='suspeito']");
  await esperar(page, 200);
  assert.deepEqual(await idsVisiveis(page), ["modulo:suspeito2", "servico:suspeito"]);
  assert.deepEqual(await page.$$eval("#chips .chip[data-chip]", (c) => c.map((x) => x.textContent.replace(/\s+/g, " ").trim())), ["lente confiança: suspeito ✕"]);
  const p = await parametros(page);
  assert.equal(p.lente, "confianca");
  assert.equal(p.faixa, "suspeito");
  assert.equal(await page.getAttribute("#legenda [data-faixa='suspeito']", "aria-pressed"), "true");
  assert.equal(await page.evaluate(() => document.activeElement.dataset.faixa), "suspeito", "o foco continua na faixa");
  assert.equal(await page.isVisible("#limpar"), true);
  // limpeza rápida pelo chip: a lente fica, o filtro sai
  await page.click("#chips [data-chip='faixa']");
  await esperar(page, 200);
  assert.equal((await idsVisiveis(page)).length, 8);
  const q = await parametros(page);
  assert.equal(q.lente, "confianca");
  assert.equal(q.faixa, undefined);
  // clicar de novo na faixa alterna; "Limpar tudo" também tira o filtro
  await page.click("#legenda [data-faixa='vencido']");
  await esperar(page, 150);
  assert.deepEqual(await idsVisiveis(page), []);
  await page.click("#limpar-tudo");
  await esperar(page, 200);
  assert.equal((await idsVisiveis(page)).length, 8);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("2.2 o filtro de faixa combina com os demais filtros e as contagens são facetadas", async () => {
  const { page, ctx } = await abrir(browser, srv, "lente=idade&faixa=90%2B");
  assert.deepEqual(await idsVisiveis(page), ["conceito:velho", "conceito:velho2"]);
  await page.selectOption("#f-lente", "idade"); // mesma lente: nada muda
  await page.evaluate(() => window.KG.reescrever((x) => { x.tipos = ["conceito"]; }));
  await page.evaluate(() => window.KG.renderizar(false));
  await esperar(page, 150);
  const f = await faixasLegenda(page);
  assert.equal(f.find((x) => x.id === "31-90").n, 1, "só o conceito ilhado entra nos 31–90 com o filtro de tipo");
  assert.equal(f.find((x) => x.id === "90+").n, 2);
  assert.deepEqual(await idsVisiveis(page), ["conceito:velho", "conceito:velho2"]);
  await ctx.close();
});

test("2.2 o painel de detalhes mostra o valor da lente para o nó selecionado e acompanha a troca de lente", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  await tap(page, "conceito:velho");
  await page.waitForSelector("#detalhes h3");
  await page.selectOption("#f-lente", "idade");
  await page.waitForSelector("#valor-lente[data-lente='idade']");
  assert.match(await page.textContent("#valor-lente"), /validado há 200 dias.*mais de 90 dias, faixa de risco/);
  await page.selectOption("#f-lente", "procedencia");
  await page.waitForSelector("#valor-lente[data-lente='procedencia']");
  assert.match(await page.textContent("#valor-lente"), /0 de 1 fonte verificáveis \(0%\)/);
  await page.selectOption("#f-lente", "confianca");
  await page.waitForSelector("#valor-lente[data-lente='confianca']");
  assert.match(await page.textContent("#valor-lente"), /ativo, nível 0 de consolidação/);
  await page.selectOption("#f-lente", "cobertura");
  await page.waitForSelector("#valor-lente[data-lente='cobertura']");
  assert.match(await page.textContent("#valor-lente"), /sem canvas, sem apelidos/);
  assert.equal((await parametros(page)).sel, "conceito:velho");
  await ctx.close();
});

test("2.3 abrir uma URL com lente=cobertura mostra a lente ativa e a legenda correspondente", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "lente=cobertura");
  assert.equal(await page.inputValue("#f-lente"), "cobertura");
  assert.equal(await page.isVisible("#legenda [data-faixa='ilhado']"), true, "legenda já visível");
  assert.match(await page.textContent("#legenda h3"), /Lente Cobertura/);
  assert.equal(await dadoNo(page, "conceito:ilhado", "faixa"), "ilhado");
  assert.ok((await classesNo(page, "conceito:ilhado")).includes("risco-lente"));
  assert.equal(await page.isHidden("#linha-cor"), true, "a cor dos nós é a da lente");
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("2.3 abrir com lente e faixa já aplica o filtro; lente inválida cai em tipo e faixa sem lente é ignorada", async () => {
  let r = await abrir(browser, srv, "lente=confianca&faixa=suspeito");
  assert.deepEqual(await idsVisiveis(r.page), ["modulo:suspeito2", "servico:suspeito"]);
  assert.equal(await r.page.getAttribute("#legenda [data-faixa='suspeito']", "aria-pressed"), "true");
  await r.ctx.close();
  r = await abrir(browser, srv, "lente=nada&faixa=suspeito");
  assert.equal(await r.page.inputValue("#f-lente"), "tipo");
  assert.equal((await idsVisiveis(r.page)).length, 8);
  await r.ctx.close();
  r = await abrir(browser, srv, "faixa=suspeito");
  assert.equal((await idsVisiveis(r.page)).length, 8);
  await r.ctx.close();
});

test("2.1 as cores seguem o tema: trocar de tema mantém a lente e repinta as faixas com os tokens do novo tema", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "lente=idade");
  const cor = () => dadoNo(page, "conceito:velho", "corRisco");
  const grafite = await cor();
  const esperado = (t) => page.evaluate(() => window.KG.TEMA.lente[3]);
  assert.equal(grafite, await esperado());
  await page.evaluate(() => window.KG.trocarTema("papel"));
  await esperar(page, 150);
  const papel = await cor();
  assert.notEqual(papel, grafite);
  assert.equal(papel, await esperado());
  assert.equal(await page.inputValue("#f-lente"), "idade");
  assert.equal((await parametros(page)).lente, "idade");
  const botao = await page.$eval("#legenda [data-faixa='90+'] .amostra", (e) => getComputedStyle(e).backgroundColor);
  assert.ok(botao.startsWith("rgb"));
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("2.2 a paleta tem um comando por lente", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  await page.evaluate(() => window.KG.comandos.executar("lente-cobertura"));
  await esperar(page, 100);
  assert.equal(await page.inputValue("#f-lente"), "cobertura");
  await ctx.close();
});

test("2.1 trocar de lente pela interface atualiza dica e o rádio de cor, nos dois sentidos (seletor, paleta e URL)", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  assert.equal(await page.isVisible("#linha-cor"), true);
  await page.selectOption("#f-lente", "idade");
  assert.equal(await page.isHidden("#linha-cor"), true);
  assert.match(await page.textContent("#dica-lente"), /Dias desde a última validação/);
  await page.selectOption("#f-lente", "tipo");
  assert.equal(await page.isVisible("#linha-cor"), true);
  assert.match(await page.textContent("#dica-lente"), /padrão/);
  await page.evaluate(() => window.KG.comandos.executar("lente-autor"));
  assert.equal(await page.isHidden("#linha-cor"), true);
  assert.match(await page.textContent("#dica-lente"), /agente/);
  await ctx.close();
  const r = await abrir(browser, srv, "lente=idade");
  assert.equal(await r.page.isHidden("#linha-cor"), true);
  await r.page.selectOption("#f-lente", "tipo");
  assert.equal(await r.page.isVisible("#linha-cor"), true);
  assert.match(await r.page.textContent("#dica-lente"), /padrão/);
  await r.ctx.close();
});

test("2.2 cobertura: a cor segue a lacuna mais grave, mas contagem e filtro valem por lacuna", async () => {
  const { page, ctx } = await abrir(browser, srv, "lente=cobertura");
  const f = await faixasLegenda(page);
  const n = (id) => f.find((x) => x.id === id).n;
  assert.equal(n("sem-apelidos"), 7, "todos menos o único com apelidos, mesmo os coloridos por outra lacuna");
  assert.equal(n("sem-canvas"), 8);
  assert.equal(n("sem-dominio"), 1);
  assert.equal(n("ilhado"), 1);
  assert.equal(n("completo"), 0);
  assert.match(await page.textContent("#legenda"), /lacuna mais grave/);
  // o nó ilhado também não tem domínio, canvas nem apelidos: a cor é da mais grave (ilhado), mas ele conta em todas
  assert.equal(await dadoNo(page, "conceito:ilhado", "faixa"), "ilhado");
  await page.click("#legenda [data-faixa='sem-apelidos']");
  await esperar(page, 200);
  const ids = await idsVisiveis(page);
  assert.equal(ids.length, 7);
  assert.ok(ids.includes("conceito:ilhado") && !ids.includes("servico:novo"));
  await ctx.close();
});

test("2.3 faixa que não existe na lente é descartada na abertura e ao trocar o hash", async () => {
  const { page, ctx } = await abrir(browser, srv, "lente=idade&faixa=nao-existe");
  assert.equal((await parametros(page)).faixa, undefined);
  assert.equal((await idsVisiveis(page)).length, 8);
  await page.evaluate(() => { location.hash = location.hash.replace("lente=idade", "lente=confianca") + "&faixa=90%2B"; });
  await esperar(page, 300);
  const p = await parametros(page);
  assert.equal(p.lente, "confianca");
  assert.equal(p.faixa, undefined);
  assert.equal((await idsVisiveis(page)).length, 8);
  await ctx.close();
});

test("2.2 sem lente ativa o inspector não mostra a linha da lente e a paleta oferece 'Alternar cor'; com lente é o contrário", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  await tap(page, "servico:novo");
  await page.waitForSelector("#detalhes h3");
  assert.equal(await page.locator("#valor-lente").count(), 0);
  const disp = () => page.evaluate(() => { const c = window.KG.comandos.lista.find((x) => x.id === "cor"); return c.disponivel ? c.disponivel(window.KG.comandos.contexto()) : true; });
  assert.equal(await disp(), true);
  await page.selectOption("#f-lente", "idade");
  assert.equal(await disp(), false);
  assert.equal(await page.locator("#valor-lente").count(), 1);
  await ctx.close();
});

test("2.1 o risco continua visível em nó selecionado: halo na cor da faixa, além da marca no ícone", async () => {
  const { page, ctx } = await abrir(browser, srv, "lente=idade");
  await tap(page, "conceito:velho");
  await esperar(page, 300);
  const e = await page.evaluate(() => { const n = window.KGViewer.estado.cy.getElementById("conceito:velho"); return { sel: n.selected(), u: n.style("underlay-color"), c: n.data("corRisco") }; });
  assert.equal(e.sel, true);
  const rgb = (h) => `rgb(${[1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).join(",")})`;
  assert.equal(e.u.replace(/\s/g, ""), rgb(e.c));
  await ctx.close();
});

test("2.2 a amostra da legenda usa o preenchimento do nó (mesma mistura sobre a superfície)", async () => {
  const { page, ctx } = await abrir(browser, srv, "lente=idade");
  const r = await page.evaluate(() => {
    const cor = window.KG.TEMA.lente[0];
    const esperado = window.KG.misturar(window.KG.TEMA.sup[2], cor, 0.42);
    const bg = getComputedStyle(document.querySelector("#legenda [data-faixa='0-7'] .amostra")).backgroundColor;
    const nos = window.KGViewer.estado.cy.nodes().filter((n) => n.data("faixa") === "0-7");
    return { bg, esperado, fill: nos[0].data("cor") };
  });
  const rgb = (h) => `rgb(${[1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).join(", ")})`;
  assert.equal(r.bg, rgb(r.esperado));
  assert.equal(r.fill, r.esperado);
  await ctx.close();
});
