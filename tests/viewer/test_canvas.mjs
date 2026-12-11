// Leitor de canvases (spec conhecimento-canvas/leitor e destaques-semanticos; visualizador: rotas e inspector).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FIXTURE, FIX_CANVAS, abrirNavegador, abrir, abrirCanvas, auditarAxe, semRolagemHorizontal, servirCanvas, tap } from "./ajuda.mjs";

const NUCLEO = JSON.parse(readFileSync(join(FIX_CANVAS, "nucleo.json"), "utf8"));
const LEITURA = JSON.parse(readFileSync(join(FIX_CANVAS, "leitura.json"), "utf8"));
const BRUTO = { id: "futuro", versao: 1, titulo: "Bloco do futuro", revisao: 1, atualizadoEm: "2026-01-01T00:00:00Z", atualizadoPor: "x",
  criadoPor: "x", historico: [], blocos: [{ id: "v", tipo: "holograma" }, { id: "ok", tipo: "markdown", texto: "Texto que continua." }] };

let browser, srv;
before(async () => {
  browser = await abrirNavegador();
  srv = await servirCanvas(FIXTURE.grafo, [["nucleo", NUCLEO], ["leitura", LEITURA]], { brutos: { futuro: BRUTO } });
});
after(async () => { await browser?.close(); srv?.fechar(); });

test("leitor: todos os blocos do núcleo, Markdown sanitizado e sem rede externa", async () => {
  const { page, ctx, externas, metodos, erros, falhas } = await abrirCanvas(browser, srv, "c=nucleo");
  for (const tipo of ["markdown", "cabecalho", "destaque", "aviso", "lista", "checklist", "tabela", "codigo", "metrica", "cartoes",
    "etapas", "comparacao", "abas", "sanfona", "arvore", "grade", "grafo"]) {
    assert.ok(await page.$(".bloco-" + tipo), "bloco ausente: " + tipo);
  }
  assert.equal(await page.$$eval("#conteudo script, #conteudo img, #conteudo [onerror]", (x) => x.length), 0);
  assert.equal(await page.textContent("h1"), "Carteira: saque com KYC");
  assert.match(await page.textContent("#bloco-trecho"), /<b>não<\/b>/, "código é texto inerte");
  assert.equal(await page.$$eval("#bloco-trecho .linha", (x) => x.length), 6);
  assert.deepEqual([externas, erros, falhas], [[], [], []]);
  assert.ok(metodos.every((m) => m === "GET"));
  await ctx.close();
});

test("leitor: bloco desconhecido vira aviso e o resto aparece; canvas inexistente volta à galeria", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=futuro");
  assert.match(await page.textContent("#bloco-v"), /bloco não suportado: holograma/);
  assert.match(await page.textContent("#bloco-ok"), /Texto que continua/);
  await page.goto(srv.url + "canvas.html?avulso=1#c=nao-existe");
  await page.waitForSelector("text=Canvas não encontrado");
  await page.click("main a[data-galeria]");
  await page.waitForSelector(".lista-canvas .cartao-canvas");
  await ctx.close();
});

test("composição: 4 cartões em 2 colunas, 1 coluna e sem rolagem horizontal em 320 px", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo", { viewport: { width: 900, height: 900 } });
  await page.waitForFunction(() => document.querySelector("#bloco-cartoes-partes .grade-compor").dataset.cols);
  assert.equal(await page.$eval("#bloco-cartoes-partes .grade-compor", (e) => e.dataset.cols), "2");
  assert.equal(await page.$eval("#bloco-metricas .grade-compor", (e) => e.dataset.cols), "3");
  await page.setViewportSize({ width: 320, height: 800 });
  await page.waitForFunction(() => document.querySelector("#bloco-cartoes-partes .grade-compor").dataset.cols === "1");
  assert.ok(await semRolagemHorizontal(page));
  await ctx.close();
});

test("leitura única: índice com atual e lidas, ir pelo índice e documento sem seções", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo&secao=fluxo");
  assert.equal(await page.$("[data-perfil]"), null, "sem seletor de modos");
  assert.equal(await page.textContent(".indice-pos"), "2 de 3");
  assert.equal(await page.textContent(".indice-atual"), "Fluxo");
  assert.equal(await page.getAttribute(".foco-botao", "aria-pressed"), "false");
  await page.click(".indice-botao");
  assert.equal(await page.getAttribute(".indice-botao", "aria-expanded"), "true");
  const itens = await page.$$eval(".indice-lista [data-ir]", (x) => x.map((b) => [b.dataset.ir, b.getAttribute("aria-current"), b.querySelector(".indice-lida").textContent]));
  assert.deepEqual(itens.map((x) => x[0]), ["visao", "fluxo", "detalhes"]);
  assert.equal(itens[1][1], "true");
  assert.equal(itens[1][2], "lendo");
  assert.match(await page.textContent(".indice-lista [data-ir=visao]"), /Quem decide se um saque pode acontecer\?/);
  await page.click(".indice-lista [data-ir=detalhes]");
  assert.equal(await page.$eval("#indice-lista", (l) => l.hidden), true, "escolher recolhe");
  await page.waitForFunction(() => location.hash.includes("secao=detalhes"));
  assert.equal(await page.textContent(".indice-atual"), "Detalhes");
  await page.waitForFunction(() => Math.abs(document.getElementById("secao-detalhes").getBoundingClientRect().top) < 200, null, { timeout: 3000 });
  // Escape recolhe o índice e devolve o foco ao botão
  await page.click(".indice-botao");
  await page.keyboard.press("Escape");
  assert.equal(await page.$eval("#indice-lista", (l) => l.hidden), true);
  assert.equal(await page.evaluate(() => document.activeElement.classList.contains("indice-botao")), true);
  // documento sem seções: sem índice nem Foco
  await page.goto(srv.url + "canvas.html?avulso=1#c=futuro");
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.$(".indice"), null);
  assert.equal(await page.$(".foco-botao"), null);
  await ctx.close();
});

test("Foco: liga na seção lida, setas, desliga no mesmo lugar e preserva o estado dos blocos", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo&secao=detalhes");
  const hist = await page.evaluate(() => history.length);
  // estado interativo que precisa sobreviver: uma aba escolhida na seção Detalhes
  await page.click("#bloco-abas [role=tab]:nth-child(2)");
  await page.click(".foco-botao");
  assert.equal(await page.getAttribute(".foco-botao", "aria-pressed"), "true");
  assert.deepEqual(await page.$$eval("#conteudo .secao", (x) => x.filter((s) => !s.hidden).map((s) => s.dataset.secao)), ["detalhes"]);
  assert.equal(await page.$eval(".abertura", (a) => a.hidden), true, "abertura só com a primeira seção");
  assert.equal(await page.textContent(".foco-nav .pos"), "3 de 3");
  await page.waitForFunction(() => location.hash.includes("foco=1"));
  await page.keyboard.press("ArrowLeft");
  await page.waitForFunction(() => location.hash.includes("secao=fluxo"));
  assert.equal(await page.evaluate(() => document.activeElement.id), "t-secao-fluxo");
  await page.click(".foco-nav [data-guia=proxima]");
  await page.waitForFunction(() => location.hash.includes("secao=detalhes"));
  await page.click(".foco-botao");
  await page.waitForFunction(() => !location.hash.includes("foco=1"));
  assert.equal(await page.$$eval("#conteudo .secao", (x) => x.filter((s) => s.hidden).length), 0);
  assert.ok(await page.$eval("#secao-detalhes", (e) => Math.abs(e.getBoundingClientRect().top) < 200), "desligar mantém o lugar");
  assert.ok(await page.evaluate(() => window.scrollY) > 300, "não voltou ao topo");
  assert.equal(await page.$eval("#bloco-abas [role=tab]:nth-child(2)", (t) => t.getAttribute("aria-selected")), "true", "blocos não foram recriados");
  assert.equal(await page.evaluate(() => history.length), hist, "nenhuma entrada nova no histórico");
  const doc = JSON.parse(srv.kg("canvas", "mostrar", "nucleo", "--json"));
  assert.equal(doc.revisao, 1, "a leitura não altera o documento");
  await ctx.close();
});

test("posição na URL ao rolar, progresso de lidas e continuar de onde parou", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo");
  const hist = await page.evaluate(() => history.length);
  await page.evaluate(() => document.getElementById("secao-fluxo").scrollIntoView({ block: "start" }));
  await page.waitForFunction(() => location.hash.includes("secao=fluxo"));
  assert.equal(await page.textContent(".indice-atual"), "Fluxo");
  await page.waitForTimeout(2300); // "lida" = atual por 2 s (ou com o fim visível)
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  await page.waitForFunction(() => location.hash.includes("secao=detalhes"));
  await page.waitForTimeout(2300);
  assert.equal(await page.evaluate(() => history.length), hist, "rolar não cria histórico");
  await page.click(".indice-botao");
  const lidas = await page.$$eval(".indice-lista .lida", (x) => x.map((b) => b.dataset.ir));
  assert.ok(lidas.includes("fluxo") && lidas.includes("detalhes"), "lidas: " + lidas);
  assert.match(await page.textContent(".indice-lista [data-ir=fluxo] .indice-lida"), /lida/);
  const prog = await page.$eval(".indice-progresso", (e) => +e.getAttribute("aria-valuenow"));
  assert.ok(prog >= 2);
  // reabrir sem seção oferece continuar
  await page.goto(srv.url + "canvas.html?avulso=1#c=nucleo&agora=" + encodeURIComponent(srv.agora));
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  await page.waitForSelector(".continuar:not([hidden])");
  assert.equal(await page.textContent(".continuar"), "Continuar em Detalhes");
  await page.click(".continuar");
  assert.equal(await page.$eval(".continuar", (b) => b.hidden), true);
  await page.waitForFunction(() => location.hash.includes("secao=detalhes"));
  await ctx.close();
});

test("legado: perfil na URL e na DSL convertidos; a URL é reescrita sem histórico", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo&perfil=guiado&secao=fluxo");
  assert.equal(await page.getAttribute(".foco-botao", "aria-pressed"), "true");
  assert.deepEqual(await page.$$eval("#conteudo .secao", (x) => x.filter((s) => !s.hidden).map((s) => s.dataset.secao)), ["fluxo"]);
  const h = await page.evaluate(() => location.hash);
  assert.ok(h.includes("foco=1") && !h.includes("perfil"), h);
  await page.goto(srv.url + "canvas.html?avulso=1#c=nucleo&perfil=visao-geral");
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.getAttribute(".indice-botao", "aria-expanded"), "true", "visão geral abre o índice");
  assert.equal(await page.getAttribute(".foco-botao", "aria-pressed"), "false");
  await page.goto(srv.url + "canvas.html?avulso=1#c=nucleo&perfil=explorar");
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.getAttribute(".indice-botao", "aria-expanded"), "false");
  // documento com apresentacao.perfil legado (gravado com aviso)
  const legado = { ...NUCLEO, titulo: "Legado guiado", apresentacao: { perfil: "guiado" } };
  const out = JSON.parse(srv.kgEntrada(JSON.stringify(legado), "canvas", "criar", "--id", "legado", "--de-json", "-", "--json"));
  assert.ok(out.avisos.some((a) => a.caminho === "apresentacao.perfil"));
  await page.goto(srv.url + "canvas.html?avulso=1#c=legado");
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.getAttribute(".foco-botao", "aria-pressed"), "true");
  srv.kg("canvas", "remover", "legado", "--revisao", "1");
  await ctx.close();
});

test("temas: preferência do documento, escolha no seletor lembrada por canvas", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=leitura");
  assert.equal(await page.$eval("html", (h) => h.dataset.tema), "papel");
  await page.click("#alternar-tema");
  assert.equal(await page.$$eval("#seletor-tema .tema-cartao", (x) => x.length), 8);
  assert.equal(await page.getAttribute('#seletor-tema [data-tema="papel"]', "aria-pressed"), "true");
  // o cartão se pinta com o tema que representa, não com o tema ativo
  const fundo = (sel) => page.$eval(sel, (e) => getComputedStyle(e).backgroundColor);
  assert.notEqual(await fundo('#seletor-tema [data-tema="forja"]'), await fundo('#seletor-tema [data-tema="papel"]'));
  await page.click('#seletor-tema [data-tema="forja"]');
  assert.equal(await page.$eval("html", (h) => h.dataset.tema), "forja");
  assert.equal(await page.getAttribute('#seletor-tema [data-tema="forja"]', "aria-pressed"), "true");
  await page.keyboard.press("Escape");
  assert.equal(await page.$eval("#seletor-tema", (d) => d.open), false);
  assert.equal(await page.textContent("#alternar-tema"), "Tema: Forja");
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.$eval("html", (h) => h.dataset.tema), "forja");
  await ctx.close();
});

test("destaques: frase mais longa, nada dentro de código, links ou palavras; legenda e desligar", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=leitura");
  const marcas = await page.$$eval("#conteudo mark.sem", (x) => x.map((m) => [m.textContent, m.dataset.papel]));
  assert.ok(marcas.some(([t, p]) => t === "saque pendente" && p === "risco"));
  assert.ok(marcas.some(([t, p]) => t === "validação do KYC" && p === "mecanismo"));
  assert.ok(marcas.some(([t, p]) => t === "ErrKYCPendente" && p === "evidencia"));
  assert.ok(marcas.some(([t, p]) => t === "o ledger fica íntegro" && p === "conclusao"));
  assert.ok(!marcas.some(([t]) => /kycStatus/i.test(t)));
  assert.equal(await page.$$eval("#conteudo code mark, #conteudo pre mark, #conteudo a mark", (x) => x.length), 0);
  assert.equal(await page.$eval("#bloco-p1", (e) => e.textContent.trim()), LEITURA.secoes[0].blocos[0].texto);
  assert.equal(await page.$$eval(".legenda-sem mark", (x) => x.length), 5);
  await page.click("#alternar-destaques");
  assert.ok(await page.$eval("body", (b) => b.classList.contains("sem-destaques")));
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.$eval("#alternar-destaques", (b) => b.getAttribute("aria-pressed")), "false");
  await ctx.close();
});

test("checklist local, histórico e só GET", async () => {
  const { page, ctx, metodos } = await abrirCanvas(browser, srv, "c=nucleo");
  await page.check("#bloco-revisao input[data-item=testes]");
  assert.match(await page.textContent("#bloco-revisao .progresso"), /1 de 2/);
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.ok(await page.isChecked("#bloco-revisao input[data-item=testes]"));
  assert.match(await page.textContent("#historico summary"), /1 revisões/);
  assert.ok(metodos.every((m) => m === "GET"));
  await ctx.close();
});

test("recorte do grafo: status vivo, ausentes e links para o grafo", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=nucleo");
  const selos = await page.$$eval("#bloco-recorte a[data-no]", (x) => Object.fromEntries(x.map((a) =>
    [a.dataset.no, (a.querySelector(".selo") || {}).textContent || "ativo"])));
  assert.equal(selos["regra-negocio:saque-exige-kyc"], "vencido");
  assert.equal(selos["endpoint:legado"], "obsoleto");
  assert.equal(selos["servico:enginex-wallet"], "ativo");
  assert.equal(await page.$eval("#bloco-recorte a[data-no='servico:enginex-wallet']", (a) => a.getAttribute("href")),
    "index.html#sel=servico%3Aenginex-wallet");
  await ctx.close();
});

test("galeria: busca sem acento, filtro por nó e tag na URL", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "");
  assert.equal(await page.$$eval(".cartao-canvas", (x) => x.length), 3);
  await page.fill("#busca-canvas", "pendente");
  assert.deepEqual(await page.$$eval(".cartao-canvas", (x) => x.map((a) => a.dataset.canvas)), ["leitura"]);
  await page.goto(srv.url + "canvas.html?avulso=1#no=regra-negocio:saque-exige-kyc");
  await page.waitForSelector("body[data-pronto='1']");
  assert.deepEqual(await page.$$eval(".cartao-canvas", (x) => x.map((a) => a.dataset.canvas)), ["nucleo"]);
  await page.click(".chips .chip");
  assert.equal(await page.$$eval(".cartao-canvas", (x) => x.length), 3);
  assert.ok(!(await page.evaluate(() => location.hash)).includes("no="));
  await page.goto(srv.url + "canvas.html?avulso=1#tag=kyc");
  await page.waitForSelector("body[data-pronto='1']");
  assert.deepEqual(await page.$$eval(".cartao-canvas", (x) => x.map((a) => a.dataset.canvas)), ["nucleo"]);
  await page.click(".cartao-canvas");
  await page.waitForSelector("#titulo-doc");
  await page.goBack();
  await page.waitForSelector(".lista-canvas");
  await ctx.close();
});

test("atualização ao vivo preserva Foco e seção; desatualizado mostra o aviso", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "c=leitura&foco=1&secao=mecanismo");
  srv.kgEntrada(JSON.stringify({ descricao: "Nova descrição." }), "canvas", "atualizar", "leitura", "--revisao", "1", "--de-json", "-");
  await page.waitForFunction(() => document.body.dataset.revisao === "2", null, { timeout: 8000 });
  assert.equal(await page.textContent(".doc-topo .descricao"), "Nova descrição.");
  assert.equal(await page.textContent(".foco-nav .pos"), "2 de 3");
  assert.equal(await page.getAttribute(".foco-botao", "aria-pressed"), "true", "Foco preservado");
  // nó vinculado muda → verificar marca desatualizado
  srv.kg("atualizar-no", "servico:enginex-wallet", "--resumo", "Resumo novo da carteira.");
  srv.kg("canvas", "verificar");
  await page.waitForSelector("#aviso-desatualizado", { timeout: 8000 });
  assert.match(await page.textContent("#aviso-desatualizado"), /nó alterado: servico:enginex-wallet/);
  assert.match(await page.textContent("#aviso-desatualizado code"), /kg canvas atualizar leitura --revisao 2 --revisar/);
  srv.kg("canvas", "atualizar", "leitura", "--revisao", "2", "--revisar");
  await ctx.close();
});

test("acessibilidade: galeria e canvas nos dois temas, 320 px e zoom 200%", async () => {
  const { page, ctx } = await abrirCanvas(browser, srv, "");
  assert.deepEqual(await auditarAxe(page), [], "galeria");
  for (const id of ["nucleo", "leitura"]) {
    for (const t of ["grafite", "papel"]) {
      await page.goto(srv.url + "canvas.html?avulso=1#c=" + id);
      await page.waitForSelector("body[data-pronto='1']");
      await page.evaluate((x) => { document.documentElement.dataset.tema = x; }, t);
      assert.deepEqual(await auditarAxe(page), [], `${id} ${t}`);
    }
  }
  // índice expandido também passa nos dois temas
  await page.goto(srv.url + "canvas.html?avulso=1#c=nucleo&secao=fluxo");
  await page.waitForSelector("body[data-pronto='1']");
  await page.click(".indice-botao");
  for (const t of ["grafite", "papel"]) {
    await page.evaluate((x) => { document.documentElement.dataset.tema = x; }, t);
    assert.deepEqual(await auditarAxe(page), [], "índice aberto " + t);
  }
  await page.setViewportSize({ width: 320, height: 800 });
  assert.ok(await semRolagemHorizontal(page), "320 px");
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.evaluate(() => { document.body.style.zoom = "2"; });
  await page.waitForTimeout(100);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth * 1.02), "zoom 200%");
  await ctx.close();
});

test("visualizador do grafo: inspector lista os canvases do nó e a paleta leva à lista de canvases", async () => {
  const s = { url: srv.url };
  const { page, ctx, metodos } = await abrir(browser, s, "");
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#detalhes [data-sec=canvases]");
  const ids = await page.$$eval("#detalhes [data-abrir-canvas]", (x) => x.map((b) => b.dataset.abrirCanvas));
  assert.deepEqual(ids.sort(), ["leitura", "nucleo"]);
  await tap(page, "servico:dep-a");
  await page.waitForSelector("#detalhes h3");
  assert.equal(await page.$("#detalhes [data-sec=canvases]"), null, "nó sem canvas: inspector como antes");
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("> abrir canvases");
  await page.waitForSelector("#palette [role=option]");
  assert.match(await page.textContent("#palette [role=option]"), /Abrir canvases/);
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => document.activeElement && document.activeElement.id === "canvases-q");
  assert.ok(await page.$eval("#sec-canvases", (d) => d.open && !d.hidden));
  assert.ok(metodos.every((m) => m === "GET"));
  await ctx.close();
});

test("leitor: selo 'apoio suspeito' lista os nós explicados sob suspeita, sem mudar o estado do canvas", async () => {
  // sem nada suspeito: nenhum selo
  const limpo = await abrirCanvas(browser, srv, "c=nucleo");
  assert.equal(await limpo.page.$("#apoio-suspeito"), null);
  await limpo.ctx.close();
  // o wallet ficou suspeito por propagação da regra
  const grafo = structuredClone(FIXTURE.grafo);
  const wallet = grafo.nos.find((n) => n.id === "servico:enginex-wallet");
  Object.assign(wallet.ciclo, { status: "suspeito", statusAntesSuspeita: "ativo", suspeitoPor: [{ id: "regra-negocio:saque-exige-kyc", causa: "revalidado alterado", em: "2026-01-05T00:00:00Z" }],
    divergencias: ["dependencia: regra-negocio:saque-exige-kyc"] });
  const s2 = await servirCanvas(grafo, [["nucleo", NUCLEO]]);
  try {
    const { page, ctx, erros } = await abrirCanvas(browser, s2, "c=nucleo");
    await page.waitForSelector(".doc-topo #apoio-suspeito");
    assert.equal(await page.textContent("#apoio-suspeito summary .selo"), "apoio suspeito");
    assert.match(await page.textContent("#apoio-suspeito summary"), /1 nó explicado está sob suspeita/);
    await page.click("#apoio-suspeito summary");
    const itens = await page.$$eval("#apoio-suspeito > ul > li", (x) => x.map((li) => [li.dataset.no, li.querySelector(".divergencias").textContent]));
    assert.deepEqual(itens, [["servico:enginex-wallet", "dependencia: regra-negocio:saque-exige-kyc"]]);
    assert.ok(await page.$("#apoio-suspeito a.no-link[data-no='servico:enginex-wallet']"));
    assert.equal(await page.textContent(".doc-topo .meta .selo"), "atual", "o estado do canvas não muda");
    assert.equal(await page.$("#aviso-desatualizado"), null);
    // o índice servido (galeria, canvas_listar) traz o mesmo apoio suspeito
    const indice = await page.evaluate(async () => (await fetch("canvas/indice.json")).json());
    const nucleo = indice.find((r) => r.id === "nucleo");
    assert.deepEqual(nucleo.apoioSuspeito.map((x) => x.id), ["servico:enginex-wallet"]);
    assert.equal(nucleo.estado, "atual");
    assert.deepEqual(await auditarAxe(page, ".doc-topo"), []);
    assert.deepEqual(erros, []);
    await ctx.close();
  } finally {
    s2.fechar();
  }
});

test("fontes do canvas: trecho e estado ao expandir; avulso fica em texto (spec 'Fontes do canvas')", async () => {
  const { createHash } = await import("node:crypto");
  const { mkdirSync, writeFileSync } = await import("node:fs");
  const LINHAS = ["package demo", "", "// valida o saque", "func Validar() bool { return true }", "// fim"];
  const hash = "sha256:" + createHash("sha256")
    .update(LINHAS.slice(2, 4).map((l) => l.split(/\s+/).filter(Boolean).join(" ")).join("\n")).digest("hex");
  const doc = { id: "com-fontes", versao: 1, titulo: "Canvas com fontes", revisao: 1,
    atualizadoEm: "2026-01-01T00:00:00Z", atualizadoPor: "teste", criadoPor: "teste", historico: [],
    fontes: [{ tipo: "codigo", repo: "demo", caminho: "service.go", linhas: [3, 4], hash }],
    secoes: [{ id: "visao", titulo: "Visão", blocos: [{ id: "b", tipo: "markdown", texto: "Explicação." }] }] };
  const srvF = await servirCanvas(FIXTURE.grafo, [], { brutos: { "com-fontes": doc } });
  try {
    mkdirSync(join(srvF.dir, "enginex-projects", "demo"), { recursive: true });
    writeFileSync(join(srvF.dir, "enginex-projects", "demo", "service.go"), LINHAS.join("\n") + "\n");
    const ctx = await browser.newContext({ viewport: { width: 1280, height: 900 } });
    const page = await ctx.newPage();
    const falhas = [];
    page.on("response", (r) => { if (r.status() >= 400) falhas.push(r.status() + " " + r.url()); });
    // o leitor expandido vive embutido no espaço único (index.html)
    await page.goto(srvF.url + "index.html");
    await page.waitForSelector("body[data-pronto='1']");
    await page.evaluate(() => window.KG.espaco.abrir("com-fontes"));
    await page.waitForSelector("#leitor iframe");
    const f = page.frames().find((x) => x.url().includes("embutido"));
    await f.waitForSelector("#fontes");
    if (!(await f.$eval("#fontes", (d) => d.open))) await f.click("#fontes summary");
    await f.click("#fontes button.fonta-botao");
    await f.waitForSelector("#fontes .fonta-trecho");
    assert.match(await f.textContent("#fontes .fonta-detalhe .selo"), /confere/);
    assert.deepEqual(await f.$$eval("#fontes .fonta-trecho tr", (xs) => xs.map((x) => x.querySelector("pre").textContent)), LINHAS);
    assert.match(await f.getAttribute("#fontes .fonta-detalhe a", "href"), /^vscode:\/\/file\/.+service\.go:3$/);
    assert.deepEqual(falhas, []);
    // avulso (arquivo exportado): a fonte fica como texto, sem expansão
    await page.goto(srvF.url + "canvas.html?avulso=1#c=com-fontes");
    await page.waitForSelector("#fontes");
    if (!(await page.$eval("#fontes", (d) => d.open))) await page.click("#fontes summary");
    assert.equal(await page.$("#fontes button.fonta-botao"), null);
    assert.match(await page.textContent("#fontes"), /demo:service\.go:3-4/);
    await ctx.close();
  } finally {
    srvF.fechar();
  }
});
