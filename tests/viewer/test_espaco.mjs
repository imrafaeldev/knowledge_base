// Espaço único: grafo e canvases conectados (spec conhecimento-canvas/espaco-de-trabalho).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FIXTURE, FIX_CANVAS, abrirNavegador, abrir, auditarAxe, servirCanvas, posicoes, mesmasPosicoes, tap } from "./ajuda.mjs";

const ler = (n) => JSON.parse(readFileSync(join(FIX_CANVAS, n + ".json"), "utf8"));

let browser, srv, vazio;
before(async () => {
  browser = await abrirNavegador();
  srv = await servirCanvas(FIXTURE.grafo, [["nucleo", ler("nucleo")], ["leitura", ler("leitura")]]);
  vazio = await servirCanvas(FIXTURE.grafo, []);
});
after(async () => { await browser?.close(); srv?.fechar(); vazio?.fechar(); });

const quadro = (page) => page.frameLocator("#leitor-quadro");
const leitorPronto = async (page) => {
  await page.waitForSelector("#leitor:not([hidden]) #leitor-quadro");
  await quadro(page).locator("body[data-pronto='1']").waitFor();
};

test("abrir pela URL encaixa o canvas ao lado do grafo, no modo e na seção pedidos", async () => {
  const { page, ctx, erros, externas, metodos } = await abrir(browser, srv, "c=nucleo&secao=fluxo&foco=1");
  await leitorPronto(page);
  assert.equal(await page.$eval("#tab-canvas", (b) => b.getAttribute("aria-selected")), "true");
  assert.equal(await page.textContent("#leitor-titulo"), "Carteira: saque com KYC");
  assert.equal(await quadro(page).locator("#conteudo .foco-nav .pos").textContent(), "2 de 3");
  assert.equal(await quadro(page).locator(".foco-botao").getAttribute("aria-pressed"), "true");
  assert.equal(await quadro(page).locator(".barra .marca").isVisible(), false, "embutido sem cabeçalho próprio");
  const largura = await page.$eval("#painel", (p) => p.getBoundingClientRect().width);
  assert.ok(largura >= 420 && largura <= 960, "largura de leitura: " + largura);
  // navegar dentro do canvas atualiza a URL do espaço (seção e Foco)
  await quadro(page).locator(".foco-nav [data-guia=proxima]").click();
  await page.waitForFunction(() => location.hash.includes("secao=detalhes") && location.hash.includes("c=nucleo") && location.hash.includes("foco=1"));
  await quadro(page).locator(".foco-botao").click();
  await page.waitForFunction(() => !location.hash.includes("foco=1") && location.hash.includes("secao=detalhes"));
  assert.deepEqual([erros, externas], [[], []]);
  assert.ok(metodos.every((m) => m === "GET"));
  await ctx.close();
});

test("link antigo do espaço com perfil=guiado abre com Foco e a URL passa a ter foco=1", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=nucleo&perfil=guiado&secao=fluxo");
  await leitorPronto(page);
  assert.equal(await quadro(page).locator(".foco-botao").getAttribute("aria-pressed"), "true");
  const h = await page.evaluate(() => location.hash);
  assert.ok(h.includes("foco=1") && !h.includes("perfil") && h.includes("secao=fluxo"), h);
  await ctx.close();
});

test("fechar devolve o inspector sem mover nós e limpa a URL", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=nucleo");
  await leitorPronto(page);
  const antes = await posicoes(page);
  await page.click("#leitor-fechar");
  assert.ok(await page.$eval("#leitor", (l) => l.hidden));
  assert.ok(await page.$eval("#abas-painel", (l) => l.hidden));
  assert.ok(!(await page.evaluate(() => location.hash)).includes("c="));
  assert.ok(!(await page.evaluate(() => location.hash)).includes("foco="));
  const largura = await page.$eval("#painel", (p) => p.getBoundingClientRect().width);
  assert.ok(Math.abs(largura - 380) < 2, "largura do inspector: " + largura);
  mesmasPosicoes(antes, await posicoes(page));
  await ctx.close();
});

test("o grafo destaca os nós citados e traz à visão o oculto pelo filtro", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=nucleo");
  await leitorPronto(page);
  const cls = await page.evaluate(() => {
    const cy = window.KGViewer.estado.cy;
    return Object.fromEntries(["servico:enginex-wallet", "endpoint:legado", "servico:dep-a"].map((id) => {
      const n = cy.getElementById(id);
      return [id, n.length ? n.classes().filter((c) => ["canvas-no", "forcado"].includes(c)).sort().join(",") : "ausente"];
    }));
  });
  assert.equal(cls["servico:enginex-wallet"], "canvas-no");
  assert.equal(cls["endpoint:legado"], "canvas-no,forcado", "obsoleto citado é trazido à visão");
  assert.equal(cls["servico:dep-a"], "");
  assert.match(await page.textContent("#legenda"), /citado pelo canvas aberto/);
  assert.ok(!(await page.evaluate(() => location.hash)).includes("status="), "filtros não mudam");
  await page.click("#leitor-fechar");
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.nodes(".canvas-no").length), 0);
  await ctx.close();
});

test("ativar um nó no canvas foca o grafo sem sair do canvas", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=nucleo&secao=visao");
  await leitorPronto(page);
  await quadro(page).locator("#bloco-cartoes-partes a[data-no='regra-negocio:saque-exige-kyc']").click();
  await page.waitForFunction(() => location.hash.includes("sel=regra-negocio%3Asaque-exige-kyc"));
  assert.ok((await page.evaluate(() => location.hash)).includes("c=nucleo"));
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.$(":selected").id()), "regra-negocio:saque-exige-kyc");
  assert.equal(await page.$eval("#leitor", (l) => l.hidden), false);
  await page.waitForFunction(() => /selecionado no grafo/.test(document.getElementById("anuncio").textContent));
  // o inspector foi atualizado em segundo plano
  await page.click("#tab-inspector");
  assert.match(await page.textContent("#detalhes h3"), /Saque exige KYC/);
  await ctx.close();
});

test("nós com canvas: selo no desenho, contagem na dica e lista no topo do inspector", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  const selos = await page.evaluate(() => {
    const cy = window.KGViewer.estado.cy;
    const temDoc = (id) => decodeURIComponent(cy.getElementById(id).data("img")).includes('cx="40" cy="40"');
    return [temDoc("servico:enginex-wallet"), temDoc("servico:dep-a")];
  });
  assert.deepEqual(selos, [true, false]);
  // dica (cartão de hover): mesmo gesto do teste 6.2 — centraliza o nó e move o mouse até ele
  await page.waitForFunction(() => !window.KGViewer.estado.cy.animated());
  const pos = await page.evaluate(() => {
    const cy = window.KGViewer.estado.cy;
    const n = cy.getElementById("servico:enginex-wallet");
    cy.center(n);
    return n.renderedPosition();
  });
  const box = await page.locator("#cy").boundingBox();
  await page.mouse.move(box.x + pos.x, box.y + pos.y);
  await page.waitForSelector("#dica:not([hidden])");
  assert.match(await page.textContent("#dica"), /explicado em 2 canvases/);
  await page.mouse.move(2, 2);
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#detalhes [data-abrir-canvas]");
  assert.match(await page.textContent("#detalhes .canvases-no h4"), /Explicado em 2 canvases/);
  await page.click("#detalhes [data-abrir-canvas=leitura]");
  await leitorPronto(page);
  assert.equal(await page.textContent("#leitor-titulo"), "Por que o saque pendente bloqueia");
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.$(":selected").id()), "servico:enginex-wallet");
  await ctx.close();
});

test("barra lateral e paleta acham canvases e os abrem encaixados", async () => {
  const { page, ctx } = await abrir(browser, srv, "");
  assert.equal(await page.$eval("#sec-canvases", (d) => d.hidden), false);
  assert.equal(await page.$$eval("#canvases-lista [data-abrir-canvas]", (x) => x.length), 2);
  await page.fill("#canvases-q", "pendente");
  assert.deepEqual(await page.$$eval("#canvases-lista [data-abrir-canvas]", (x) => x.map((b) => b.dataset.abrirCanvas)), ["leitura"]);
  await page.click("#canvases-lista [data-abrir-canvas=leitura]");
  await leitorPronto(page);
  assert.equal(await page.$eval("#canvases-lista [data-abrir-canvas=leitura]", (b) => b.getAttribute("aria-current")), "true");
  // tema: embutido segue o tema do grafo (grafite) mesmo com o documento em papel, inclusive quando o grafo troca
  assert.equal(await quadro(page).locator("html").getAttribute("data-tema"), "grafite");
  await page.evaluate(() => window.KG.trocarTema("maresia"));
  assert.equal(await quadro(page).locator("html").getAttribute("data-tema"), "maresia");
  assert.equal(await quadro(page).locator("#alternar-tema").isVisible(), false);
  await page.evaluate(() => window.KG.trocarTema("grafite"));
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("kyc");
  await page.waitForSelector("#palette li.secao");
  const secoes = await page.$$eval("#palette li.secao", (x) => x.map((l) => l.textContent));
  assert.ok(secoes.includes("Nós") && secoes.includes("Canvases"), secoes.join());
  const i = await page.$$eval("#palette [role=option]", (x) => x.findIndex((l) => /Carteira: saque com KYC/.test(l.textContent)));
  assert.ok(i >= 0);
  await page.click(`#palette #pal-${i}`);
  await page.waitForFunction(() => location.hash.includes("c=nucleo"));
  await leitorPronto(page);
  assert.equal(await page.textContent("#leitor-titulo"), "Carteira: saque com KYC");
  await ctx.close();
});

test("largura de leitura redimensionável e lembrada; abas pelo teclado", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=nucleo");
  await leitorPronto(page);
  const l0 = await page.$eval("#painel", (p) => p.getBoundingClientRect().width);
  await page.focus("#alca-painel");
  await page.keyboard.press("ArrowLeft");
  await page.keyboard.press("ArrowLeft");
  const l1 = await page.$eval("#painel", (p) => p.getBoundingClientRect().width);
  assert.ok(l1 > l0 + 30, `${l0} → ${l1}`);
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  await leitorPronto(page);
  assert.ok(Math.abs(await page.$eval("#painel", (p) => p.getBoundingClientRect().width) - l1) < 2);
  await page.focus("#tab-canvas");
  await page.keyboard.press("ArrowLeft");
  assert.equal(await page.$eval("#tab-inspector", (b) => b.getAttribute("aria-selected")), "true");
  assert.ok(Math.abs(await page.$eval("#painel", (p) => p.getBoundingClientRect().width) - 380) < 2, "inspector volta à largura própria");
  await ctx.close();
});

test("link antigo de canvas.html leva ao espaço único; avulso continua disponível", async () => {
  const ctx = await browser.newContext();
  const page = await ctx.newPage();
  await page.goto(srv.url + "canvas.html#c=nucleo&perfil=guiado");
  await page.waitForURL(/index\.html#c=nucleo&foco=1/);
  await page.waitForSelector("body[data-pronto='1']");
  await leitorPronto(page);
  await page.goto(srv.url + "canvas.html#no=servico:enginex-wallet");
  await page.waitForURL(/index\.html#sel=servico/);
  await page.goto(srv.url + "canvas.html?avulso=1#c=nucleo");
  await page.waitForSelector("body[data-pronto='1']");
  assert.match(await page.textContent(".barra .marca"), /Grafo de conhecimento/);
  assert.equal(await page.getAttribute("#voltar-espaco", "href"), "index.html#c=nucleo");
  await ctx.close();
});

test("acessibilidade do espaço com canvas aberto", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=nucleo");
  await leitorPronto(page);
  assert.deepEqual(await auditarAxe(page), []);
  await ctx.close();
});

test("projeto sem canvases: visualizador idêntico ao anterior", async () => {
  const { page, ctx } = await abrir(browser, vazio, "");
  assert.ok(await page.$eval("#sec-canvases", (d) => d.hidden));
  assert.ok(await page.$eval("#abas-painel", (d) => d.hidden));
  assert.ok(await page.$eval("#leitor", (d) => d.hidden));
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#detalhes h3");
  assert.equal(await page.$("#detalhes .canvases-no"), null);
  assert.doesNotMatch(await page.textContent("#legenda"), /canvas/);
  const docs = await page.evaluate(() => window.KGViewer.estado.cy.nodes().filter((n) => decodeURIComponent(n.data("img") || "").includes('cx="40" cy="40"')).length);
  assert.equal(docs, 0);
  await ctx.close();
});

test("paleta acha canvas pelo conteúdo de uma seção, abre nessa seção e oferece ver todos os resultados", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "");
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("armadilha");
  await page.waitForSelector("#palette [role=option]");
  const textos = await page.$$eval("#palette [role=option]", (x) => x.map((l) => l.textContent));
  const i = textos.findIndex((t) => /Carteira: saque com KYC/.test(t));
  assert.ok(i >= 0, textos.join(" | "));
  assert.match(textos[i], /§ Fluxo/);
  assert.equal(await page.$eval(`#pal-${i} mark`, (m) => m.textContent), "Armadilha");
  assert.ok(textos.some((t) => t.includes("Ver todos os resultados para “armadilha”")), textos.join(" | "));
  await page.click(`#palette #pal-${i}`);
  await page.waitForFunction(() => location.hash.includes("c=nucleo") && location.hash.includes("secao=fluxo"));
  await leitorPronto(page);
  // ver todos leva à página de busca com a consulta
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("kyc");
  await page.waitForSelector("#palette [role=option]");
  const j = await page.$$eval("#palette [role=option]", (x) => x.findIndex((l) => /Ver todos os resultados para “kyc”/.test(l.textContent)));
  assert.ok(j >= 0);
  await page.click(`#palette #pal-${j}`);
  await page.waitForURL(/busca\.html\?q=kyc/);
  assert.deepEqual(erros, []);
  await ctx.close();
});
