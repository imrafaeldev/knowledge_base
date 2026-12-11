// Testes de navegador do visualizador (knowledge/viewer).
// Uso: cd tests/viewer && npm install && npm test
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

const AQUI = dirname(fileURLToPath(import.meta.url));
const RAIZ = resolve(AQUI, "..", "..");
const FIXTURE = JSON.parse(readFileSync(join(RAIZ, "tests", "fixtures", "kg_busca.json"), "utf8"));
const SAIDA = join(AQUI, "saida");
mkdirSync(SAIDA, { recursive: true });

function portaLivre() {
  return new Promise((ok) => {
    const s = createServer().listen(0, "127.0.0.1", () => {
      const p = s.address().port;
      s.close(() => ok(p));
    });
  });
}

async function servir(grafo, projeto = "teste") {
  const dir = mkdtempSync(join(tmpdir(), "kg-viewer-"));
  mkdirSync(join(dir, "knowledge", "viewer"), { recursive: true });
  cpSync(join(RAIZ, "knowledge", "viewer"), join(dir, "knowledge", "viewer"), { recursive: true });
  mkdirSync(join(dir, "data", projeto), { recursive: true });
  cpSync(join(RAIZ, "knowledge", "schema.json"), join(dir, "data", projeto, "schema.json"));
  writeFileSync(join(dir, "data", projeto, "graph.json"), JSON.stringify(grafo));
  const porta = await portaLivre();
  const proc = spawn("python3", [join(RAIZ, "scripts", "kg.py"), "servir", "--porta", String(porta)], {
    env: { ...process.env, KG_REPO: dir, KG_PROJETO: projeto, KG_RAIZ: dir }, stdio: ["ignore", "pipe", "inherit"],
  });
  await new Promise((ok, falha) => {
    proc.stdout.once("data", ok);
    proc.once("exit", (c) => falha(new Error("servidor saiu com " + c)));
  });
  return { url: `http://127.0.0.1:${porta}/`, fechar: () => { proc.kill(); rmSync(dir, { recursive: true, force: true }); } };
}

function grafoSintetico(nNos, nArestas) {
  const tipos = ["servico", "modulo", "regra-negocio", "fluxo", "endpoint", "evento", "tabela", "conceito"];
  const rels = ["chama", "depende-de", "publica", "consome", "aplica-regra", "relacionado-a"];
  const ciclo = (i) => ({
    criadoEm: "2026-01-01T00:00:00Z", validadoEm: "2026-01-01T00:00:00Z",
    proximaRevisao: i % 7 === 0 ? "2025-12-01T00:00:00Z" : "2026-06-01T00:00:00Z",
    nivel: i % 6, sequenciaEstavel: 0, revisoes: 0, status: i % 53 === 0 ? "suspeito" : "ativo", historico: [],
  });
  const nos = [];
  for (let i = 0; i < nNos; i++) {
    const tipo = tipos[i % tipos.length];
    nos.push({ id: `${tipo}:item-${i}`, tipo, titulo: `Item ${i} ${tipo}`, resumo: `Resumo sintético ${i}.`,
      tags: [`grupo-${i % 25}`], fontes: [{ tipo: "conversa", referencia: "sintetico" }], ciclo: ciclo(i) });
  }
  const arestas = new Map();
  let s = 42;
  const rnd = () => { s = (s * 1103515245 + 12345) % 2147483648; return s / 2147483648; };
  while (arestas.size < nArestas) {
    // distribuição enviesada: alguns hubs com grau alto
    const a = Math.floor(Math.pow(rnd(), 2) * nNos);
    const b = Math.floor(rnd() * nNos);
    if (a === b) continue;
    const t = rels[(a + b) % rels.length];
    const id = `${nos[a].id}|${t}|${nos[b].id}`;
    if (!arestas.has(id)) {
      arestas.set(id, { id, origem: nos[a].id, destino: nos[b].id, tipo: t, descricao: `Relação ${a}-${b}.`,
        proximidade: Math.round(rnd() * 100) / 100, fontes: [], ciclo: ciclo(a + b) });
    }
  }
  return { versaoEsquema: 1, geradoEm: null, nos, arestas: [...arestas.values()] };
}

let browser;
let srv;
const HASH_AGORA = "agora=" + encodeURIComponent(FIXTURE.agora);

before(async () => {
  browser = await chromium.launch();
  srv = await servir(FIXTURE.grafo);
});
after(async () => {
  await browser?.close();
  srv?.fechar();
});

async function abrir(hash = "", opcoes = {}) {
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, ...opcoes });
  const page = await ctx.newPage();
  const externas = [];
  const erros = [];
  page.on("request", (r) => { if (!r.url().startsWith(srv.url) && !r.url().startsWith("data:")) externas.push(r.url()); });
  page.on("pageerror", (e) => erros.push(e.message));
  await page.goto(srv.url + "index.html#" + [HASH_AGORA, hash].filter(Boolean).join("&"));
  await page.waitForSelector("body[data-pronto='1']");
  return { page, ctx, externas, erros };
}

const idsVisiveis = (page) => page.evaluate(() => window.KGViewer.estado.cy.nodes().map((n) => n.id()).sort());

test("7.1 nenhuma requisição externa e sem erros de JS", async () => {
  const { ctx, externas, erros } = await abrir();
  assert.deepEqual(externas, []);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("7.3 renderiza com obsoleto oculto, legenda e estilos por status", async () => {
  const { page, ctx } = await abrir();
  const ids = await idsVisiveis(page);
  assert.equal(ids.length, 7);
  assert.ok(!ids.includes("endpoint:post-wallet-withdraw-v1"));
  const estilo = await page.evaluate(() => {
    const cy = window.KGViewer.estado.cy;
    const b = (id) => cy.getElementById(id).style("border-color");
    return {
      suspeito: b("regra-negocio:rollover-so-apostas-liquidadas"),
      vencido: b("regra-negocio:saque-exige-kyc-aprovado"),
      ativo: b("servico:enginex-payment"),
      tracejado: cy.getElementById("regra-negocio:rollover-so-apostas-liquidadas").style("border-style"),
      largN5: parseFloat(cy.getElementById("conceito:operacao-de-credito").style("border-width")),
      largN0: parseFloat(cy.getElementById("servico:enginex-payment").style("border-width")),
    };
  });
  // as cores vêm dos tokens do tema (redesign D2); o que se verifica é que cada status tem a sua
  const st = await page.evaluate(() => window.KGViewer.tema().status);
  const rgb = (h) => "rgb(" + [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).join(",") + ")";
  assert.equal(estilo.suspeito, rgb(st.suspeito));
  assert.equal(estilo.vencido, rgb(st.vencido));
  assert.equal(estilo.ativo, rgb(st.ativo));
  assert.equal(new Set([estilo.suspeito, estilo.vencido, estilo.ativo]).size, 3);
  assert.equal(estilo.tracejado, "dashed");
  assert.ok(estilo.largN5 > estilo.largN0);
  assert.match(await page.textContent("#legenda"), /suspeito/);
  await page.screenshot({ path: join(SAIDA, "fixture.png") });
  await ctx.close();
});

test("7.4 paridade da busca JS com a CLI (fixture compartilhada)", async () => {
  const { page, ctx } = await abrir();
  const resultados = await page.evaluate(({ fx }) =>
    fx.consultas.map((q) => {
      const r = window.KGBusca.buscarTudo(fx.grafo, q.termos, { canvases: fx.canvases, sinonimos: fx.sinonimos,
        agora: new Date(fx.agora), ...(q.filtros || {}) });
      return {
        esperado: r.resultados.map((x) => x.id), pontuacoes: r.resultados.map((x) => x.pontuacao),
        trechos: r.resultados.map((x) => x.trecho),
        secoes: r.resultados.map((x) => (x.natureza === "canvas" ? x.secoes.map((s) => [s.id, s.trecho]) : null)),
        termosAusentes: r.termosAusentes, parcial: r.parcial, total: r.total,
      };
    }), { fx: FIXTURE });
  FIXTURE.consultas.forEach((q, i) => {
    for (const k of Object.keys(resultados[i])) assert.deepEqual(resultados[i][k], q[k], `${q.termos} ${JSON.stringify(q.filtros || {})}: ${k}`);
  });
  await ctx.close();
});

test("7.4 busca na tela foca o nó e destaca a vizinhança", async () => {
  const { page, ctx } = await abrir();
  await page.fill("#q", "rollover");
  await page.waitForSelector("#resultados li[data-id]");
  await page.click("#resultados li[data-id]");
  await page.waitForFunction(() => location.hash.includes("sel=regra-negocio"));
  const r = await page.evaluate(() => {
    const cy = window.KGViewer.estado.cy;
    return {
      selecionado: cy.$(":selected").map((n) => n.id()),
      esmaecidos: cy.nodes(".esmaecido").length,
      vizinhoAceso: !cy.getElementById("servico:enginex-bonus").hasClass("esmaecido"),
    };
  });
  assert.deepEqual(r.selecionado, ["regra-negocio:rollover-so-apostas-liquidadas"]);
  assert.equal(r.esmaecidos, 5);
  assert.ok(r.vizinhoAceso);
  assert.match(await page.textContent("#painel h3"), /Rollover/);
  await page.fill("#q", "saque");
  await page.waitForSelector("#resultados li[data-id='regra-negocio:saque-exige-kyc-aprovado']");
  await ctx.close();
});

test("7.4 busca na tela mostra trecho destacado e leva a ver todos os resultados", async () => {
  const { page, ctx } = await abrir();
  await page.fill("#q", "saque");
  await page.waitForSelector("#resultados li[data-id]");
  assert.equal(await page.$eval("#resultados li[data-id] small mark", (m) => m.textContent.toLowerCase()), "saque");
  assert.match(await page.textContent("#resultados li.ver-todos"), /Ver todos os resultados/);
  await page.click("#resultados li.ver-todos");
  await page.waitForURL(/busca\.html\?q=saque/);
  await ctx.close();
});

test("apelidos aparecem no inspector", async () => {
  const { page, ctx } = await abrir("sel=servico%3Aenginex-wallet");
  await page.waitForSelector("#detalhes .insp-cab");
  assert.equal(await page.textContent("#detalhes .meta.apelidos .apelido"), "Carteira digital");
  await ctx.close();
});

test("7.5 filtros combináveis refletidos na URL e reaplicados ao abrir", async () => {
  const { page, ctx } = await abrir("status=vencido,suspeito&tipos=regra-negocio");
  assert.deepEqual(await idsVisiveis(page), [
    "regra-negocio:rollover-so-apostas-liquidadas", "regra-negocio:saque-exige-kyc-aprovado"]);
  assert.equal(await page.isChecked("#f-status input[value=ativo]"), false);
  assert.equal(await page.isChecked("#f-tipos input[value=servico]"), false);
  // interação: desmarca suspeito → URL e visão mudam
  await page.uncheck("#f-status input[value=suspeito]");
  await page.waitForFunction(() => !location.hash.includes("suspeito"));
  assert.deepEqual(await idsVisiveis(page), ["regra-negocio:saque-exige-kyc-aprovado"]);
  const url = page.url();
  const p2 = await ctx.newPage();
  await p2.goto(url);
  await p2.waitForSelector("body[data-pronto='1']");
  assert.deepEqual(await idsVisiveis(p2), ["regra-negocio:saque-exige-kyc-aprovado"]);
  await ctx.close();

  const r = await abrir("repos=enginex-payment");
  assert.deepEqual(await idsVisiveis(r.page), ["servico:enginex-payment"]);
  await r.ctx.close();

  // vence em até 0 dias: só o que já passou da próxima revisão (na fixture, a regra de saque)
  const v = await abrir("vence=0");
  assert.deepEqual(await idsVisiveis(v.page), ["regra-negocio:saque-exige-kyc-aprovado"]);
  const v30 = await abrir("vence=30");
  assert.equal((await idsVisiveis(v30.page)).length, 7);
  await v30.ctx.close();
  await v.ctx.close();

  const n = await abrir("nivelMin=3&prox=0.5");
  assert.deepEqual(await idsVisiveis(n.page), ["conceito:operacao-de-credito", "servico:enginex-wallet"]);
  assert.equal(await n.page.evaluate(() => window.KGViewer.estado.cy.edges().length), 0); // a aresta entre eles tem 0.3
  await n.ctx.close();
});

test("7.6 painel de detalhes navega pelas relações e copia o comando de revalidação", async () => {
  const { page, ctx } = await abrir("sel=servico:enginex-wallet", { permissions: ["clipboard-read", "clipboard-write"] });
  assert.equal(await page.textContent("#painel h3"), "enginex-wallet");
  assert.match(await page.textContent("#painel"), /Relações de saída \(3\)/); // inclui a obsoleta, com selo
  await page.click("#painel .rel[data-ir='evento:wallet-debited']");
  await page.waitForFunction(() => location.hash.includes("sel=evento"));
  assert.equal(await page.textContent("#painel h3"), "wallet.debited");
  const sel = await page.evaluate(() => window.KGViewer.estado.cy.$(":selected").map((n) => n.id()));
  assert.deepEqual(sel, ["evento:wallet-debited"]);

  await page.click("#painel .rel[data-ir='servico:enginex-wallet']");
  await page.click("#painel .rel[data-ir='regra-negocio:saque-exige-kyc-aprovado']");
  await page.waitForSelector("#painel .comando.alerta");
  assert.equal(await page.textContent("#painel .md code"), "Validar"); // Markdown renderizado
  await page.click("#copiar");
  await page.waitForFunction(() => document.querySelector("#copiar").textContent === "Copiado!");
  const copiado = await page.evaluate(() => navigator.clipboard.readText());
  assert.equal(copiado, "kg revalidar 'regra-negocio:saque-exige-kyc-aprovado' --resultado inalterado --nota \"...\"");

  // nó oculto pelos filtros é trazido ao selecionar pela relação
  await page.evaluate(() => { location.hash = "agora=2026-01-10T00%3A00%3A00Z&tipos=servico&sel=servico:enginex-payment"; });
  await page.waitForFunction(() => window.KGViewer.estado.cy.nodes().length === 3);
  await page.click("#painel .rel[data-ir='servico:enginex-wallet']");
  await page.click("#painel .rel[data-ir='evento:wallet-debited']");
  await page.waitForFunction(() => window.KGViewer.estado.cy.getElementById("evento:wallet-debited").selected());

  const limpo = await page.evaluate(() => DOMPurify.sanitize(marked.parse("<img src=x onerror=alert(1)> **ok**")));
  assert.ok(!limpo.includes("onerror"));
  await ctx.close();
});

test("7.7 escala: 3.000 nós e 10.000 arestas continuam interativos", async () => {
  const grande = await servir(grafoSintetico(3000, 10000));
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
  const page = await ctx.newPage();
  const t0 = Date.now();
  await page.goto(grande.url + "index.html#" + HASH_AGORA);
  await page.waitForSelector("body[data-pronto='1']", { timeout: 60000 });
  const carga = Date.now() - t0;
  assert.equal(await page.isVisible("#aviso"), true);
  assert.match(await page.textContent("#aviso"), /exibindo os 600 de maior grau/);
  assert.equal((await idsVisiveis(page)).length, 600);

  const t1 = Date.now();
  await page.fill("#q", "item 2999");
  await page.waitForSelector("#resultados li[data-id='conceito:item-2999']");
  await page.click("#resultados li[data-id='conceito:item-2999']");
  await page.waitForFunction(() => window.KGViewer.estado.cy.getElementById("conceito:item-2999").selected());
  const foco = Date.now() - t1;

  // a seção de tags começa recolhida
  await page.evaluate(() => { document.querySelector('#filtros details[data-sec="tags"]').open = true; });
  const t2 = Date.now();
  await page.check("#f-tags input[value=\"grupo-3\"]");
  await page.waitForFunction(() => location.hash.includes("tags=grupo-3"));
  const filtro = Date.now() - t2;
  await page.screenshot({ path: join(SAIDA, "escala.png") });
  console.log(`  escala: carga ${carga} ms, busca+foco ${foco} ms, filtro ${filtro} ms`);
  assert.ok(carga < 20000, `carga lenta: ${carga} ms`);
  assert.ok(foco < 5000, `foco lento: ${foco} ms`);
  assert.ok(filtro < 5000, `filtro lento: ${filtro} ms`);
  await ctx.close();
  grande.fechar();
});

// ---------------------------------------------------------------- fontes com trecho e estado (abrir-fonte-de-verdade)

const ARQUIVO_DEMO = ["package demo", "", "// valida o saque", "func Validar() bool { return true }", "// fim"];

/** Hash de bloco igual ao do kg: linhas com espaços normalizados, sha256. */
function hashBloco(linhas) {
  return "sha256:" + createHash("sha256")
    .update(linhas.map((l) => l.split(/\s+/).filter(Boolean).join(" ")).join("\n")).digest("hex");
}

async function servirFontes(grafo) {
  const dir = mkdtempSync(join(tmpdir(), "kg-fontes-"));
  mkdirSync(join(dir, "knowledge", "viewer"), { recursive: true });
  cpSync(join(RAIZ, "knowledge", "viewer"), join(dir, "knowledge", "viewer"), { recursive: true });
  mkdirSync(join(dir, "data", "teste"), { recursive: true });
  cpSync(join(RAIZ, "knowledge", "schema.json"), join(dir, "data", "teste", "schema.json"));
  writeFileSync(join(dir, "data", "teste", "graph.json"), JSON.stringify(grafo));
  mkdirSync(join(dir, "enginex-projects", "demo"), { recursive: true });
  writeFileSync(join(dir, "enginex-projects", "demo", "service.go"), ARQUIVO_DEMO.join("\n") + "\n");
  const porta = await portaLivre();
  const proc = spawn("python3", [join(RAIZ, "scripts", "kg.py"), "servir", "--porta", String(porta), "--host", "127.0.0.1"],
    { env: { ...process.env, KG_REPO: dir, KG_PROJETO: "teste", KG_RAIZ: dir }, stdio: ["ignore", "pipe", "inherit"] });
  await new Promise((ok, falha) => { proc.stdout.once("data", ok); proc.once("exit", (c) => falha(new Error("servidor saiu com " + c))); });
  return { url: `http://127.0.0.1:${porta}/`, fechar: () => { proc.kill(); rmSync(dir, { recursive: true, force: true }); } };
}

function grafoFontes() {
  const hash = hashBloco(ARQUIVO_DEMO.slice(2, 4));
  const ciclo = { criadoEm: "2026-01-01T00:00:00Z", validadoEm: "2026-01-01T00:00:00Z", proximaRevisao: "2026-06-01T00:00:00Z",
    nivel: 0, sequenciaEstavel: 0, revisoes: 0, status: "ativo", historico: [] };
  const no = (id, fontes) => ({ id, tipo: "servico", titulo: id.split(":")[1], resumo: "Fonte de teste.",
    tags: [], fontes, ciclo });
  return { versaoEsquema: 1, geradoEm: null, nos: [
    no("servico:demo", [{ tipo: "codigo", repo: "demo", caminho: "service.go", linhas: [3, 4], hash }]),
    no("servico:mudou", [{ tipo: "codigo", repo: "demo", caminho: "service.go", linhas: [3, 4], hash: "sha256:" + "0".repeat(64) }]),
    no("servico:sumido", [{ tipo: "codigo", repo: "sumido", caminho: "x.go", linhas: [1, 1], hash: "sha256:" + "1".repeat(64) }]),
    no("servico:refs", [{ tipo: "conversa", referencia: "reunião de terça" },
                        { tipo: "pesquisa", url: "https://exemplo.com/doc" }]),
  ], arestas: [] };
}

test("fontes: trecho e estado ao expandir, sem carregar antes (desktop e celular)", async () => {
  const srvF = await servirFontes(grafoFontes());
  try {
    for (const [nome, viewport, movel] of [["desktop", { width: 1440, height: 900 }, false],
                                           ["celular", { width: 390, height: 844 }, true]]) {
      const ctx = await browser.newContext({ viewport });
      const page = await ctx.newPage();
      const pedidos = [];
      page.on("request", (r) => { if (r.url().includes("fonte.json")) pedidos.push(r.url()); });
      await page.goto(srvF.url + "index.html#sel=servico%3Ademo");
      await page.waitForSelector("#detalhes .insp-cab", { state: "attached" });
      if (movel) {
        await page.click("#nav-movel [data-folha=painel]");
        await page.waitForSelector("#detalhes .insp-cab");
      }
      if (movel) await page.click("#nav-movel [data-folha=painel]");
      if (!(await page.$eval("#detalhes details[data-sec=fontes]", (d) => d.open))) {
        await page.click("#detalhes details[data-sec=fontes] summary");
      }
      // lazy: nada foi pedido antes de expandir
      assert.deepEqual(pedidos, [], nome + ": sem pedido antes de expandir");
      await page.click("#detalhes button.fonta-botao");
      await page.waitForSelector("#detalhes .fonta-trecho");
      assert.match(await page.textContent("#detalhes .fonta-detalhe .selo"), /confere/, nome);
      assert.deepEqual(await page.$$eval("#detalhes .fonta-trecho tr", (xs) => xs.map((x) => x.querySelector("pre").textContent)),
        ARQUIVO_DEMO, nome + ": trecho com contexto e numeração");
      assert.equal(await page.$$eval("#detalhes .fonta-trecho tr.citada", (xs) => xs.length), 2, nome + ": linhas citadas destacadas");
      assert.match(await page.getAttribute("#detalhes .fonta-detalhe a", "href"), /^vscode:\/\/file\/.+service\.go:3$/, nome);
      // ocultar e reexpandir não pede de novo (carregado uma vez)
      await page.click("#detalhes button.fonta-botao");
      assert.equal(await page.$eval("#detalhes .fonta-corpo", (c) => c.hidden), true);
      await page.click("#detalhes button.fonta-botao");
      assert.equal(pedidos.length, 1, nome + ": um pedido só");
      await ctx.close();
    }
  } finally {
    srvF.fechar();
  }
});

test("fontes: alterada, indisponível e não locais", async () => {
  const srvF = await servirFontes(grafoFontes());
  try {
    const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } });
    const page = await ctx.newPage();
    const expandir = async (sel) => {
      await page.goto(srvF.url + "index.html#sel=" + encodeURIComponent(sel));
      await page.waitForSelector("#detalhes .insp-cab");
      if (!(await page.$eval("#detalhes details[data-sec=fontes]", (d) => d.open))) {
        await page.click("#detalhes details[data-sec=fontes] summary");
      }
    };
    await expandir("servico:mudou");
    await page.click("#detalhes button.fonta-botao");
    await page.waitForSelector("#detalhes .fonta-detalhe .selo.alterada");
    assert.match(await page.textContent("#detalhes .fonta-detalhe .selo"), /alterada/);
    await expandir("servico:sumido");
    await page.click("#detalhes button.fonta-botao");
    await page.waitForSelector("#detalhes .fonta-detalhe .selo.indisponivel");
    assert.equal(await page.$("#detalhes .fonta-trecho"), null, "sem trecho quando o repositório não existe");
    assert.equal(await page.$("#detalhes .fonta-detalhe a"), null, "sem links quando o repositório não existe");
    // pesquisa e conversa: só a referência, sem botão
    await expandir("servico:refs");
    assert.equal(await page.$("#detalhes button.fonta-botao"), null);
    assert.match(await page.textContent("#detalhes details[data-sec=fontes]"), /reunião de terça/);
    assert.match(await page.getAttribute("#detalhes details[data-sec=fontes] a[href^=http]", "href"), /^https:\/\/exemplo\.com\/doc$/);
    await ctx.close();
  } finally {
    srvF.fechar();
  }
});
