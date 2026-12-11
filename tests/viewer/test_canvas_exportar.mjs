// Exportação do canvas aberto (spec conhecimento-canvas/leitor): HTML, SVG, PNG e Markdown por escopo (documento, seção, bloco),
// "Exportar imagem" nos blocos visuais e impressão/PDF, no leitor avulso e no espaço do grafo.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { createRequire } from "node:module";
import { FIXTURE, FIX_CANVAS, abrirNavegador, abrir, abrirCanvas, auditarAxe, servirCanvas } from "./ajuda.mjs";

const ler = (n) => JSON.parse(readFileSync(join(FIX_CANVAS, n + ".json"), "utf8"));
const NUCLEO = ler("nucleo"), LEITURA = ler("leitura"), VISUAIS = ler("visuais"), GRAFICOS = ler("graficos");
const exportar = createRequire(import.meta.url)("../../knowledge/viewer/leitor/exportar.js");

const SEM_SECOES = { versao: 1, titulo: "Sem seções", blocos: [{ id: "unico", tipo: "markdown", texto: "Corpo único do documento." },
  { id: "tabela-unica", tipo: "tabela", titulo: "Dados", colunas: ["a", "b"], linhas: [["1", "2"]] }] };

/** Há `<` que abre uma tag fora de código? Barra invertida ímpar antes dele o escapa; par, não. */
function temHtml(md) {
  const fora = md.replace(/^(`{3,}|~{3,}).*?^\1[ \t]*$/gms, "").replace(/(?<!`)(`+)(?!`).+?(?<!`)\1(?!`)/gs, "");
  return [...fora.matchAll(/(\\*)<(?!https?:\/\/|mailto:)(?=[A-Za-z\/!?])/g)].some((m) => m[1].length % 2 === 0) || fora.includes("<!--");
}

let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servirCanvas(FIXTURE.grafo, [["nucleo", NUCLEO], ["leitura", LEITURA], ["visuais", VISUAIS], ["graficos", GRAFICOS],
  ["sem-secoes", SEM_SECOES], ["visuais-papel", { ...VISUAIS, titulo: "Visuais em papel", tema: "papel" }], ["graficos-papel", { ...GRAFICOS, titulo: "Gráficos em papel", tema: "papel" }]]); });
after(async () => { await browser?.close(); srv?.fechar(); });

/** Escolhe (opcionalmente) o escopo e o formato no menu do botão e devolve o arquivo baixado. */
async function baixar(page, alvo, botao, formato, escopo) {
  await alvo.locator(botao).click();
  if (escopo) await alvo.locator(`${botao}-menu [role=menuitemradio][data-escopo=${escopo}]`).click();
  const [dl] = await Promise.all([page.waitForEvent("download"), alvo.locator(`${botao}-menu [role=menuitem][data-formato=${formato}]`).click()]);
  const caminho = await dl.path();
  return { nome: dl.suggestedFilename(), texto: formato === "png" ? null : readFileSync(caminho, "utf8"), bytes: readFileSync(caminho) };
}

const larguraAltura = (b) => [b.readUInt32BE(16), b.readUInt32BE(20)];
const ASSINATURA_PNG = "89504e470d0a1a0a";

/** Cor do pixel (x, y) de um PNG e a cor de fundo do documento, para comparar com o tema. */
const corDoPng = (page, bytes, x, y) => page.evaluate(async ([b64, x, y]) => {
  const img = new Image();
  img.src = "data:image/png;base64," + b64;
  await img.decode();
  const c = document.createElement("canvas"); c.width = img.naturalWidth; c.height = img.naturalHeight;
  const g = c.getContext("2d"); g.drawImage(img, 0, 0);
  const [r, v, a, al] = g.getImageData(x, y, 1, 1).data;
  const fundo = getComputedStyle(document.documentElement).backgroundColor;
  return { pixel: `rgb(${r}, ${v}, ${a})`, alfa: al, fundo };
}, [bytes.toString("base64"), x, y]);

test("funções puras: nome de arquivo, largura, altura do PNG, bloco e rota do Markdown", () => {
  assert.equal(exportar.nomeArquivo("Carteira: saque com KYC", "html"), "carteira-saque-com-kyc.html");
  assert.equal(exportar.nomeArquivo("", "svg"), "canvas.svg");
  assert.throws(() => exportar.nomeArquivo("x", "pdf"));
  assert.equal(exportar.nomeArquivo("Carteira", "png", "Fluxo do saque"), "carteira-fluxo-do-saque.png");
  assert.equal(exportar.nomeArquivo("Carteira", "md", ""), "carteira.md");
  assert.deepEqual([exportar.larguraSvg(300), exportar.larguraSvg(900), exportar.larguraSvg(4000)], [720, 900, 1120]);
  assert.equal(exportar.larguraSvg(300, 480), 480);
  assert.deepEqual(Object.keys(exportar.FORMATOS), ["html", "svg", "png", "md"]);
  assert.equal(exportar.alturaPng(1000), 2000);
  assert.throws(() => exportar.alturaPng(8001), /16000.*seção/);
  assert.equal(exportar.alturaPng(8000), 16000, "o limite é inclusivo");
  assert.equal(exportar.acharBloco(NUCLEO, "perigo").tipo, "aviso");
  assert.equal(exportar.acharBloco(NUCLEO, "inexistente"), null);
  const aninhado = { secoes: [{ blocos: [{ id: "g", tipo: "grade", blocos: [{ id: "dentro", tipo: "metrica" }] }, { id: "a", tipo: "abas", abas: [{ blocos: [{ id: "na-aba" }] }] },
    { id: "s", tipo: "sanfona", itens: [{ blocos: [{ id: "na-sanfona" }] }] }] }] };
  for (const id of ["dentro", "na-aba", "na-sanfona"]) assert.equal(exportar.acharBloco(aninhado, id).id, id);
  assert.equal(exportar.urlMarkdown("meu-canvas", "documento", null, "http://x/"), "canvas/meu-canvas.md?base=http%3A%2F%2Fx%2F");
  assert.equal(exportar.urlMarkdown("meu-canvas", "secao", "fluxo", null), "canvas/meu-canvas.md?secao=fluxo");
});

test("impressão: os tokens de cor do @media print repetem exatamente os do Papel (sem divergir) e ficam na região de tokens", () => {
  const css = readFileSync(join(FIX_CANVAS, "..", "..", "..", "knowledge", "viewer", "canvas.css"), "utf8");
  const fim = css.indexOf("\n* {");
  const ler = (t) => [...t.matchAll(/(--[a-z0-9-]+):\s*([^;]+);/g)].map((m) => m[1] + ":" + m[2].trim()).sort();
  const papel = css.match(/:root\[data-tema="papel"\],[^{]*\{([^}]*)\}/)[1];
  const print = css.match(/@media print \{\s*(\[data-tema="grafite"\]:root[^{]*)\{([^}]*)\}/);
  assert.ok(print && print.index < fim, "bloco de tokens de impressão dentro da região de tokens");
  for (const t of ["grafite", "forja", "ultravioleta", "acido"]) assert.ok(print[1].includes(`[data-tema="${t}"]:root`), t);
  assert.deepEqual(ler(print[2]).filter((x) => !x.startsWith("--sombra")), ler(papel).filter((x) => !x.startsWith("--sombra")));
  assert.deepEqual(ler(print[2]), ler(papel));
});

test("HTML: documento inteiro, autocontido, sem controles nem scripts, no tema atual", async () => {
  // Foco ligado na 2ª seção: o arquivo ainda leva todas as seções
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=leitura&secao=mecanismo&foco=1");
  const { nome, texto } = await baixar(page, page, "#exportar", "html");
  assert.equal(nome, "por-que-o-saque-pendente-bloqueia.html");
  assert.match(texto, /^<!doctype html>/);
  const tema = await page.evaluate(() => document.documentElement.dataset.tema);
  assert.equal(tema, LEITURA.tema || "grafite");
  assert.ok(texto.includes(`<html lang="pt-BR" data-tema="${tema}">`), "tema atual do leitor");
  assert.doesNotMatch(texto, /<script|<link /i, "sem scripts nem folhas externas");
  const r = await page.evaluate((html) => {
    const d = new DOMParser().parseFromString(html, "text/html");
    return {
      titulo: d.title, h1: d.querySelector("h1").textContent,
      secoes: [...d.querySelectorAll(".secao")].map((s) => [s.dataset.secao, s.hidden]),
      controles: d.querySelectorAll(".indice, .foco-nav, .continuar, button, [role=toolbar]").length,
      internos: [...d.querySelectorAll("a[href]")].filter((a) => !/^https?:/.test(a.getAttribute("href"))).length,
      css: d.querySelector("style").textContent.length, rodape: d.querySelector(".exportado-rodape").textContent,
    };
  }, texto);
  assert.equal(r.titulo, LEITURA.titulo);
  assert.equal(r.h1, LEITURA.titulo);
  assert.deepEqual(r.secoes, LEITURA.secoes.map((s) => [s.id, false]));
  assert.equal(r.controles, 0);
  assert.equal(r.internos, 0, "links internos viram texto");
  assert.ok(r.css > 10000, "CSS do leitor embutido");
  assert.match(r.rodape, /canvas leitura · revisão \d+/);
  // o leitor fica como estava
  assert.equal(await page.$eval(".foco-botao", (b) => b.getAttribute("aria-pressed")), "true");
  assert.equal(await page.$eval("#exportar", (b) => b.getAttribute("aria-expanded")), "false");
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("HTML exportado abre sozinho, com abas expandidas e o mesmo tema", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo");
  const { texto } = await baixar(page, page, "#exportar", "html");
  const p2 = await ctx.newPage();
  const externas = [];
  p2.on("request", (r) => { if (!r.url().startsWith("data:") && r.url() !== "about:blank") externas.push(r.url()); });
  await p2.setContent(texto);
  const fundoOrig = await page.evaluate(() => getComputedStyle(document.documentElement).backgroundColor);
  const r = await p2.evaluate(() => ({
    fundo: getComputedStyle(document.documentElement).backgroundColor,
    paineisOcultos: document.querySelectorAll(".bloco-abas [hidden]").length,
    titulosAbas: document.querySelectorAll(".aba-titulo").length,
    diagramas: document.querySelectorAll(".dg-svg").length,
  }));
  assert.equal(r.fundo, fundoOrig);
  assert.equal(r.paineisOcultos, 0);
  assert.ok(r.titulosAbas >= 2);
  assert.ok(r.diagramas >= 1, "diagramas vão como SVG inline");
  assert.deepEqual(externas, []);
  await ctx.close();
});

test("SVG: XML válido, foreignObject do tamanho do documento e renderizável como imagem", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=nucleo");
  const { nome, texto } = await baixar(page, page, "#exportar", "svg");
  assert.equal(nome, "carteira-saque-com-kyc.svg");
  assert.match(texto, /^<\?xml/);
  const r = await page.evaluate(async (svg) => {
    const x = new DOMParser().parseFromString(svg, "image/svg+xml");
    const raiz = x.documentElement;
    const img = new Image();
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
    await img.decode();
    const c = document.createElement("canvas"); c.width = 400; c.height = 400;
    const g = c.getContext("2d"); g.drawImage(img, 0, 0);
    const px = g.getImageData(0, 0, 400, 400).data;
    const cores = new Set(); for (let i = 0; i < px.length; i += 4 * 53) cores.add(px.slice(i, i + 4).join(","));
    return {
      erro: !!x.querySelector("parsererror"), tag: raiz.tagName, largura: +raiz.getAttribute("width"), altura: +raiz.getAttribute("height"),
      fo: !!x.querySelector("foreignObject"), tema: x.querySelector("foreignObject > div").getAttribute("data-tema"),
      h1: x.querySelector("h1")?.textContent, cores: cores.size, nat: img.naturalWidth,
    };
  }, texto);
  assert.equal(r.erro, false);
  assert.equal(r.tag, "svg");
  assert.ok(r.fo);
  assert.equal(r.tema, "grafite");
  assert.equal(r.h1, NUCLEO.titulo);
  assert.ok(r.largura >= 720 && r.largura <= 1120, "largura " + r.largura);
  assert.ok(r.altura > 1000, "altura do documento inteiro: " + r.altura);
  assert.equal(r.nat, r.largura);
  assert.ok(r.cores > 3, "a imagem tem conteúdo, não só fundo");
  assert.equal(await page.$$eval("iframe", (x) => x.length), 0, "quadro de medição removido");
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("menu: teclado, Escape devolve o foco e clique fora fecha; sem violações de acessibilidade", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=leitura");
  await page.focus("#exportar");
  await page.keyboard.press("ArrowDown");
  const atual = () => page.evaluate(() => { const a = document.activeElement; return a.dataset.escopo || a.dataset.formato || a.dataset.acao; });
  const ordem = ["documento", "secao", "html", "svg", "png", "md", "imprimir"];
  assert.equal(await atual(), ordem[0]);
  for (const esperado of ordem.slice(1)) { await page.keyboard.press("ArrowDown"); assert.equal(await atual(), esperado); }
  await page.keyboard.press("ArrowDown");
  assert.equal(await atual(), "documento", "volta ao início");
  await page.keyboard.press("ArrowUp");
  assert.equal(await atual(), "imprimir", "e do início ao fim");
  // escolher o escopo não fecha o menu e marca só uma opção
  await page.click("#exportar-menu [data-escopo=secao]");
  assert.equal(await page.$eval("#exportar-menu", (m) => m.hidden), false);
  assert.deepEqual(await page.$$eval("#exportar-menu [role=menuitemradio]", (x) => x.map((r) => r.getAttribute("aria-checked"))), ["false", "true"]);
  await page.focus("#exportar-menu [data-escopo=secao]");
  assert.deepEqual(await auditarAxe(page, ".barra"), []);
  await page.keyboard.press("Escape");
  assert.equal(await page.$eval("#exportar-menu", (m) => m.hidden), true);
  assert.equal(await page.evaluate(() => document.activeElement.id), "exportar");
  await page.click("#exportar");
  assert.equal(await page.$eval("#exportar-menu", (m) => m.hidden), false);
  await page.mouse.click(10, 500);
  assert.equal(await page.$eval("#exportar-menu", (m) => m.hidden), true);
  await ctx.close();
});

test("espaço do grafo: o botão da barra do canvas exporta o canvas encaixado", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "c=nucleo");
  await page.waitForSelector("#leitor:not([hidden]) #leitor-quadro");
  await page.frameLocator("#leitor-quadro").locator("body[data-pronto='1']").waitFor();
  assert.equal(await page.getAttribute("#leitor-exportar", "aria-label"), "Exportar o canvas (HTML, SVG, PNG, Markdown ou PDF)");
  const h = await baixar(page, page, "#leitor-exportar", "html");
  assert.equal(h.nome, "carteira-saque-com-kyc.html");
  assert.match(h.texto, /<h1 id="titulo-doc">Carteira: saque com KYC<\/h1>/);
  assert.doesNotMatch(h.texto, /<html[^>]*class="[^"]*embutido/);
  const s = await baixar(page, page, "#leitor-exportar", "svg");
  assert.equal(s.nome, "carteira-saque-com-kyc.svg");
  const m = s.texto.match(/<svg[^>]* width="(\d+)"/);
  assert.ok(m && +m[1] >= 720, "SVG não herda a largura estreita do painel");
  assert.deepEqual(erros, []);
  await ctx.close();
});

// ---------------------------------------------------------------------------------------------------- escopo, PNG e Markdown

test("PNG de uma seção: arquivo com o nome da seção, escala 2, fundo do tema e sem controles (tema escuro)", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=nucleo&secao=fluxo");
  const { nome, bytes } = await baixar(page, page, "#exportar", "png", "secao");
  assert.equal(nome, "carteira-saque-com-kyc-fluxo.png");
  assert.equal(bytes.subarray(0, 8).toString("hex"), ASSINATURA_PNG);
  const [w, h] = larguraAltura(bytes);
  const larguraTela = await page.$eval("#secao-fluxo", (e) => e.getBoundingClientRect().width);
  assert.equal(w, exportar.larguraSvg(larguraTela, 480) * exportar.PNG_ESCALA, "escala 2×");
  assert.ok(h > 400 && h <= exportar.PNG_ALTURA_MAX);
  const c = await corDoPng(page, bytes, 3, 3);
  assert.equal(c.alfa, 255);
  assert.equal(c.pixel, c.fundo, "fundo do tema grafite");
  assert.notEqual(c.pixel, "rgb(255, 255, 255)");
  // o mesmo escopo em SVG mostra só a seção, sem os controles do leitor
  const svg = (await baixar(page, page, "#exportar", "svg", "secao")).texto;
  assert.equal(svg.match(/<h2[^>]*>([^<]*)</)[1], "Fluxo");
  const r = await page.evaluate((x) => {
    const d = new DOMParser().parseFromString(x, "image/svg+xml");
    return { h2: [...d.querySelectorAll("h2")].map((e) => e.textContent), controles: d.querySelectorAll(".indice, .foco-nav, .continuar, button, [role=toolbar], .bloco-exportar").length };
  }, svg);
  assert.deepEqual(r.h2, ["Fluxo"]);
  assert.equal(r.controles, 0);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("PNG de uma seção no tema claro (Papel) usa o fundo claro do tema; seção atual segue a leitura", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=leitura&secao=mecanismo");
  const { nome, bytes } = await baixar(page, page, "#exportar", "png", "secao");
  assert.equal(nome, "por-que-o-saque-pendente-bloqueia-o-mecanismo.png");
  const c = await corDoPng(page, bytes, 3, 3);
  assert.equal(c.pixel, c.fundo);
  assert.equal(await page.evaluate(() => document.documentElement.dataset.tema), "papel");
  // o escopo escolhido fica marcado no menu até a pessoa trocá-lo
  const doc = await baixar(page, page, "#exportar", "png", "documento");
  assert.equal(doc.nome, "por-que-o-saque-pendente-bloqueia.png");
  assert.ok(larguraAltura(doc.bytes)[1] > larguraAltura(bytes)[1], "o documento é mais alto que uma seção");
  await ctx.close();
});

test("HTML de uma seção: só a seção atual, aberta", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo&secao=detalhes&foco=1");
  const { nome, texto } = await baixar(page, page, "#exportar", "html", "secao");
  assert.equal(nome, "carteira-saque-com-kyc-detalhes.html");
  const r = await page.evaluate((h) => {
    const d = new DOMParser().parseFromString(h, "text/html");
    return { secoes: [...d.querySelectorAll(".secao")].map((x) => [x.dataset.secao, x.hidden]), titulo: d.title, h1: !!d.querySelector("h1") };
  }, texto);
  assert.deepEqual(r.secoes, [["detalhes", false]], "só a seção atual, aberta");
  assert.match(r.titulo, /Detalhes/);
  await ctx.close();
});

test("documento sem seções: o escopo secao cai no documento inteiro, em HTML e em Markdown", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=sem-secoes");
  assert.equal(await page.$(".indice"), null, "sem índice nem seções");
  const h = await baixar(page, page, "#exportar", "html", "secao");
  assert.equal(h.nome, "sem-secoes.html", "sem sufixo de seção");
  assert.match(h.texto, /<h1[^>]*>Sem seções<\/h1>/);
  assert.match(h.texto, /Corpo único do documento/);
  assert.match(h.texto, /id="bloco-tabela-unica"/);
  const md = await baixar(page, page, "#exportar", "md", "secao");
  assert.equal(md.nome, "sem-secoes.md");
  assert.equal(md.texto, srv.kg("canvas", "exportar", "sem-secoes", "--base-url", srv.url));
  assert.ok(md.texto.includes("Corpo único do documento") && md.texto.startsWith("# Sem seções\n"));
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("Markdown do documento e da seção são iguais ao de `kg canvas exportar`", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=nucleo&secao=fluxo");
  const doc = await baixar(page, page, "#exportar", "md");
  assert.equal(doc.nome, "carteira-saque-com-kyc.md");
  assert.equal(doc.texto, srv.kg("canvas", "exportar", "nucleo", "--formato", "md", "--base-url", srv.url));
  assert.ok(doc.texto.startsWith("# Carteira: saque com KYC\n"));
  const sec = await baixar(page, page, "#exportar", "md", "secao");
  assert.equal(sec.nome, "carteira-saque-com-kyc-fluxo.md");
  assert.equal(sec.texto, srv.kg("canvas", "exportar", "nucleo", "--secao", "fluxo", "--base-url", srv.url));
  assert.ok(sec.texto.startsWith("## Fluxo\n"));
  assert.equal(temHtml(doc.texto), false, "sem HTML (o < de uma tag vem escapado)");
  assert.equal(temHtml("a \\<b>x"), false);
  assert.equal(temHtml("a \\\\<b>x"), true, "barra par não escapa");
  assert.equal(temHtml("x ``` <img> `` y"), true, "crases de comprimentos diferentes não abrem código");
  assert.match(doc.texto, /\\<script>/);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("falha de exportação é anunciada e a leitura continua", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=nucleo");
  await page.evaluate(() => window.KGC.exportar.executar("md", "bloco", { bloco: "tab" }));
  await page.waitForFunction(() => /Falha ao exportar: .*Markdown/.test(document.getElementById("anuncio").textContent));
  await page.evaluate(() => window.KGC.exportar.executar("png", "bloco", { bloco: "nao-existe" }));
  await page.waitForFunction(() => /Falha ao exportar: bloco não encontrado/.test(document.getElementById("anuncio").textContent));
  assert.equal(await page.$eval("h1", (h) => h.textContent), NUCLEO.titulo);
  assert.deepEqual(erros, []);
  await ctx.close();
});

// ---------------------------------------------------------------------------------------------------- imagem de um bloco

test("Exportar imagem: diagramas, padrões visuais, gráficos e recortes do grafo têm a ação; os demais blocos não", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=visuais");
  const comAcao = await page.$$eval(".bloco-exportar", (x) => x.map((e) => e.parentElement.dataset.bloco));
  const visuais = await page.$$eval(".bloco-visual, .bloco-diagrama, .bloco-grafo", (x) => x.map((e) => e.dataset.bloco));
  assert.deepEqual(comAcao, visuais);
  assert.ok(visuais.length >= 14, "12 padrões, diagramas e recorte");
  assert.equal(await page.$$eval(".bloco-markdown .bloco-exportar, .bloco-tabela .bloco-exportar", (x) => x.length), 0);
  assert.equal(await page.getAttribute("#exportar-bloco-fluxo-saque", "aria-label"), "Exportar imagem: Saque passo a passo");
  assert.deepEqual(await page.$$eval("#exportar-bloco-fluxo-saque-menu [role=menuitem]", (x) => x.map((i) => i.dataset.formato)), ["png", "svg"]);
  const g = await abrirCanvas(browser, srv, "c=graficos");
  assert.ok((await g.page.$$eval(".bloco-visual .bloco-exportar", (x) => x.length)) >= 6, "os seis gráficos");
  const n = await abrirCanvas(browser, srv, "c=nucleo");
  assert.equal(await n.page.$$eval("#bloco-recorte .bloco-exportar", (x) => x.length), 1, "recorte do grafo");
  await g.ctx.close(); await n.ctx.close(); await ctx.close();
});

test("PNG de um diagrama: só o bloco, com título, no tema atual e no estado inicial", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=visuais");
  // estado da tela fora do inicial: um nó selecionado (atenua os outros)
  await page.click("#bloco-fluxo-saque .dg-no");
  assert.ok(await page.$("#bloco-fluxo-saque .dg-no.selecionado"));
  // e com um passo do roteiro aplicado (nós ainda ocultos, estado "ativo" no serviço)
  await page.waitForSelector("#roteiro");
  await page.click("[data-rt=avancar]");
  await page.click("[data-rt=avancar]");
  assert.ok(await page.$("#bloco-fluxo-saque .dg-no.rt-oculto"), "a tela está no meio do roteiro");
  assert.ok(await page.$("#bloco-fluxo-saque .dg-no[data-estado=ativo]"));
  const png = await baixar(page, page, "#exportar-bloco-fluxo-saque", "png");
  assert.equal(png.nome, "catalogo-visual-do-saque-saque-passo-a-passo.png");
  assert.equal(png.bytes.subarray(0, 8).toString("hex"), ASSINATURA_PNG);
  const [w, h] = larguraAltura(png.bytes);
  assert.ok(w >= 480 * 2 && h > 200, `${w}x${h}`);
  const cor = await corDoPng(page, png.bytes, 3, 3);
  assert.equal(cor.pixel, cor.fundo);
  const svg = (await baixar(page, page, "#exportar-bloco-fluxo-saque", "svg")).texto;
  assert.equal(svg.match(/<svg[^>]* height="(\d+)"/)[1] * 2, h, "mesma altura do PNG");
  const r = await page.evaluate((x) => {
    const d = new DOMParser().parseFromString(x, "image/svg+xml");
    return {
      blocos: [...d.querySelectorAll(".bloco")].map((b) => b.dataset.bloco), titulo: d.querySelector(".titulo-bloco")?.textContent,
      secoes: d.querySelectorAll(".secao").length, diagrama: d.querySelectorAll(".dg-svg .dg-no").length,
      selecionados: d.querySelectorAll(".selecionado, .atenuada").length, ocultos: d.querySelectorAll(".rt-oculto").length,
      estados: [...d.querySelectorAll(".dg-no")].filter((n) => n.getAttribute("data-estado")).length, nos: d.querySelectorAll(".dg-no").length, controles: d.querySelectorAll("button, [role=toolbar], .bloco-exportar").length,
      aria: d.documentElement.getAttribute("aria-label"),
    };
  }, svg);
  assert.deepEqual(r.blocos, ["fluxo-saque"]);
  assert.equal(r.titulo, "Saque passo a passo");
  assert.equal(r.secoes, 0);
  assert.ok(r.diagrama >= 4);
  assert.equal(r.selecionados, 0, "estado inicial, sem seleção");
  assert.equal(r.ocultos, 0, "estado inicial: nenhum nó oculto pelo roteiro");
  assert.equal(r.estados, 0, "estado inicial: nenhum estado de roteiro aplicado");
  assert.ok(r.nos >= 6, "todos os nós do diagrama");
  assert.equal(r.controles, 0);
  assert.match(r.aria, /Saque passo a passo/);
  assert.ok(await page.$("#bloco-fluxo-saque .dg-no.selecionado"), "a leitura continua como estava");
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("PNG de um gráfico (tema escuro) e de gráfico e padrão visual (tema claro), com título, legenda e dados", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=graficos");
  const barras = await baixar(page, page, "#exportar-bloco-g-barras", "png");
  assert.equal(barras.nome, "graficos-do-saque-latencia-por-mes.png");
  const [w, h] = larguraAltura(barras.bytes);
  assert.ok(w >= 960 && h > 300);
  const svg = (await baixar(page, page, "#exportar-bloco-g-barras", "svg")).texto;
  assert.match(svg, /Latência por mês/);
  assert.match(svg, /<table/, "a tabela de dados acompanha o gráfico");
  const escuro = await corDoPng(page, barras.bytes, 3, 3);
  assert.equal(escuro.pixel, escuro.fundo);
  await ctx.close();
  const claro = async (canvas, bloco, nome, texto) => {
    const t = await abrirCanvas(browser, srv, "c=" + canvas);
    assert.equal(await t.page.evaluate(() => document.documentElement.dataset.tema), "papel");
    const png = await baixar(t.page, t.page, "#exportar-bloco-" + bloco, "png");
    assert.equal(png.nome, nome);
    const cor = await corDoPng(t.page, png.bytes, 3, 3);
    assert.equal(cor.pixel, cor.fundo);
    assert.ok(cor.pixel.match(/\d+/g).every((c) => +c > 200), "fundo claro: " + cor.pixel);
    const svg = (await baixar(t.page, t.page, "#exportar-bloco-" + bloco, "svg")).texto;
    assert.match(svg, texto);
    assert.match(svg, /data-tema="papel"/);
    await t.ctx.close();
  };
  await claro("graficos-papel", "g-pizza", "graficos-em-papel-tempo-por-etapa.png", /Tempo por etapa/);
  await claro("visuais-papel", "v-matriz", "visuais-em-papel-v-matriz.png", /Posições conceituais/);
});

test("HTML de um bloco é suportado (o bloco renderizado de novo, sem controles); Markdown por bloco é recusado", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo");
  const r = await page.evaluate(async () => {
    const html = await window.KGC.exportar.montarHtml("html", { escopo: "bloco", bloco: "tab", parte: "tab" });
    const d = new DOMParser().parseFromString(html, "text/html");
    let md = null;
    try { await window.KGC.exportar.baixar("md", { escopo: "bloco", bloco: "tab" }); } catch (e) { md = e.message; }
    return { blocos: [...d.querySelectorAll(".bloco")].map((b) => b.dataset.bloco), tabela: !!d.querySelector("table"), rodape: !!d.querySelector(".exportado-rodape"), md };
  });
  assert.deepEqual(r.blocos, ["tab"]);
  assert.ok(r.tabela);
  assert.equal(r.rodape, false);
  assert.match(r.md, /Markdown não é gerado por bloco/);
  await ctx.close();
});

// ---------------------------------------------------------------------------------------------------- impressão e PDF

test("Imprimir / PDF: tema escuro vira claro, seções abertas uma por página, sem controles e com URLs visíveis", async () => {
  const { page, ctx, erros } = await abrirCanvas(browser, srv, "c=nucleo&secao=fluxo&foco=1");
  // na tela: escuro e só a seção atual
  assert.equal(await page.evaluate(() => document.documentElement.dataset.tema), "grafite");
  const tela = await page.evaluate(() => ({ fundo: getComputedStyle(document.body).backgroundColor,
    ocultas: [...document.querySelectorAll(".secao")].filter((s) => getComputedStyle(s).display === "none").length }));
  assert.equal(tela.ocultas, 2);
  assert.notEqual(tela.fundo, "rgb(246, 244, 239)");
  await page.evaluate(() => {
    const a = document.createElement("a"); a.href = "https://exemplo.com/fonte"; a.textContent = "fonte externa"; a.id = "link-teste";
    document.querySelector("#conteudo .secao.atual").append(a);
    const f = document.createElement("a"); f.href = "https://exemplo.com/fonte-do-rodape"; f.textContent = "https://exemplo.com/fonte-do-rodape"; f.id = "link-fonte";
    document.querySelector("#fontes").append(f);
  });
  await page.emulateMedia({ media: "print" });
  const r = await page.evaluate(() => {
    const cs = (e) => getComputedStyle(e);
    const secoes = [...document.querySelectorAll(".secao")];
    return {
      fundo: cs(document.body).backgroundColor, texto: cs(document.body).color, esquema: cs(document.documentElement).colorScheme,
      secoes: secoes.map((s) => [cs(s).display, cs(s).breakBefore]),
      escondidos: [".barra", ".indice", ".foco-nav", ".continuar", ".secao-fim", ".bloco-exportar", ".dg-barra", "[role=tablist]"]
        .map((q) => [q, [...document.querySelectorAll(q)].filter((e) => cs(e).display !== "none").length]).filter(([, n]) => n),
      paineisAbas: [...document.querySelectorAll("[role=tabpanel]")].map((p) => cs(p).display),
      tituloAba: getComputedStyle(document.querySelector("[role=tabpanel]"), "::before").content,
      link: getComputedStyle(document.getElementById("link-teste"), "::after").content,
      linkFonte: getComputedStyle(document.getElementById("link-fonte"), "::after").content,
      historico: cs(document.getElementById("historico")).display, fontes: cs(document.querySelector(".sobre")).display,
    };
  });
  assert.equal(r.fundo, "rgb(246, 244, 239)", "fundo claro do Papel");
  assert.equal(r.esquema, "light");
  assert.notEqual(r.texto, "rgb(255, 255, 255)");
  assert.deepEqual(r.secoes.map((s) => s[0]), ["block", "block", "block"], "todas as seções, na ordem");
  assert.deepEqual(r.secoes.map((s) => s[1]), ["page", "page", "page"], "quebra de página antes de cada seção (o nucleo tem blocos de abertura antes da primeira)");
  assert.deepEqual(r.escondidos, [], "sem controles");
  assert.ok(r.paineisAbas.length >= 2 && r.paineisAbas.every((d) => d === "block"), "painéis de abas visíveis");
  assert.match(r.tituloAba, /\S/, "cada painel de aba leva o título da aba");
  assert.match(r.link, /https:\/\/exemplo\.com\/fonte/, "URL visível");
  assert.equal(r.linkFonte, "none", "a URL da fonte já é o texto do link: não se repete entre parênteses");
  assert.equal(r.historico, "none");
  assert.equal(r.fontes, "grid");
  // antes de imprimir as sanfonas e as fontes abrem; depois voltam como estavam
  const estado = () => page.evaluate(() => ({ fontes: document.getElementById("fontes").open, sanfonas: [...document.querySelectorAll(".sanfona")].map((d) => d.open) }));
  const antes = await estado();
  await page.evaluate(() => window.dispatchEvent(new Event("beforeprint")));
  const durante = await estado();
  assert.equal(durante.fontes, true);
  assert.ok(durante.sanfonas.every(Boolean));
  await page.evaluate(() => window.dispatchEvent(new Event("afterprint")));
  assert.deepEqual(await estado(), antes);
  await page.emulateMedia({ media: "screen" });
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("Imprimir / PDF: tema claro permanece, e a ação do menu abre o diálogo de impressão", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=leitura");
  await page.evaluate(() => { window.__impressoes = 0; window.print = () => { window.__impressoes++; }; });
  await page.click("#exportar");
  await page.click("#exportar-menu [data-acao=imprimir]");
  assert.equal(await page.evaluate(() => window.__impressoes), 1);
  assert.equal(await page.$eval("#exportar-menu", (m) => m.hidden), true);
  await page.emulateMedia({ media: "print" });
  assert.equal(await page.evaluate(() => getComputedStyle(document.body).backgroundColor), "rgb(246, 244, 239)", "Papel já é claro");
  assert.deepEqual(await page.$$eval(".secao", (x) => x.map((s) => getComputedStyle(s).breakBefore)), ["auto", "page", "page"], "sem abertura, a primeira seção não quebra");
  await ctx.close();
});

test("espaço do grafo: PNG, Markdown da seção atual e impressão pelo botão da barra", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "c=nucleo&secao=fluxo");
  await page.waitForSelector("#leitor:not([hidden]) #leitor-quadro");
  const quadro = page.frameLocator("#leitor-quadro");
  await quadro.locator("body[data-pronto='1']").waitFor();
  const md = await baixar(page, page, "#leitor-exportar", "md", "secao");
  assert.equal(md.nome, "carteira-saque-com-kyc-fluxo.md");
  assert.equal(md.texto, srv.kg("canvas", "exportar", "nucleo", "--secao", "fluxo", "--base-url", srv.url));
  const png = await baixar(page, page, "#leitor-exportar", "png");
  assert.equal(png.bytes.subarray(0, 8).toString("hex"), ASSINATURA_PNG);
  await page.evaluate(() => { const w = document.getElementById("leitor-quadro").contentWindow; w.__impressoes = 0; w.print = () => { w.__impressoes++; }; });
  await page.click("#leitor-exportar");
  await page.click("#leitor-exportar-menu [data-acao=imprimir]");
  assert.equal(await page.evaluate(() => document.getElementById("leitor-quadro").contentWindow.__impressoes), 1, "imprime o canvas, não o espaço");
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("recorte do grafo no leitor não mostra relações obsoletas, como o Markdown", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo");
  const rel = await page.$$eval("#bloco-recorte .grafo-rel li, #bloco-recorte .dg-lista li", (x) => x.map((l) => l.textContent));
  assert.ok(rel.some((t) => /POST \/v1\/withdraw: expoe/.test(t)), "relação ativa presente: " + rel.join(" | "));
  assert.ok(!rel.some((t) => /GET \/legado: expoe/.test(t)), "relação obsoleta fora: " + rel.join(" | "));
  const md = srv.kg("canvas", "exportar", "nucleo");
  assert.doesNotMatch(md, /expoe → GET \/legado/);
  assert.match(md, /expoe → POST \/v1\/withdraw/);
  await ctx.close();
});
