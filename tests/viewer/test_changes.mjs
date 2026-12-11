// Changes e specs (spec kg-dual-representation, "Visualização") e painel kg:config (spec kg-harness-configuration):
// navegação pela mesma revisão, diff, só leitura, painel local, temas, 390/1440 px e acessibilidade.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { RAIZ, SAIDA, abrirNavegador, auditarAxe, semRolagemHorizontal, servirCanvas } from "./ajuda.mjs";

const KG = join(RAIZ, "scripts", "kg.py");
const CAP = "saque/limite";
const NO = "servico:enginex-wallet";
const ciclo = { criadoEm: "2026-01-01T00:00:00Z", validadoEm: "2026-01-01T00:00:00Z", proximaRevisao: "2026-06-01T00:00:00Z",
  nivel: 1, sequenciaEstavel: 0, revisoes: 0, status: "ativo", historico: [] };
const no = (id, tipo, titulo) => ({ id, tipo, titulo, resumo: titulo + ".", tags: [], fontes: [{ tipo: "conversa", referencia: "x" }], ciclo });
const GRAFO = { versaoEsquema: 1, geradoEm: null,
  nos: [no(NO, "servico", "enginex-wallet"), no("servico:enginex-payment", "servico", "enginex-payment")],
  arestas: [{ id: `servico:enginex-payment|consome|${NO}`, origem: "servico:enginex-payment", destino: NO, tipo: "consome",
    descricao: "O pagamento consome a carteira.", proximidade: 0.8, fontes: [], ciclo }] };

const conteudo = (texto) => ({ enunciado: texto, nos: [NO], cenarios: [{ id: "acima", nome: "Acima do limite",
  passos: ["WHEN o saque passa do limite diário", "THEN o saque é recusado"] }] });
const contrato = (id, titulo, delta) => ({ id, titulo, objetivo: titulo + " com uma explicação suficientemente longa para quebrar linhas no celular.",
  escopo: ["serviço de saque"], naoObjetivos: ["limite mensal"], design: "Validar **antes** do débito.",
  decisoes: [{ id: "dec1", titulo: "Validar no serviço", texto: "A regra fica no domínio." }],
  deltas: [{ id: "d1", capacidade: CAP, requisito: "limite-diario", ...delta }],
  tarefas: [{ id: "1.1", titulo: "Validar o limite", escopo: ["src/saque"] }, { id: "1.2", titulo: "Registrar a recusa", depende: ["1.1"], escopo: ["src/log"] }] });
const classes = JSON.stringify({ "1.1": { nivel: "medio", justificativa: "convencional" }, "1.2": { nivel: "simples", justificativa: "local" } });

let browser, srv;
before(async () => {
  browser = await abrirNavegador();
  srv = await servirCanvas(GRAFO, []);
  const gravar = (nome, v) => { const p = join(srv.dir, nome); writeFileSync(p, typeof v === "string" ? v : JSON.stringify(v)); return p; };
  const cl = gravar("classes.json", classes);
  const base = contrato("limite-saque", "Limite diário de saque", { operacao: "adicionar", nome: "Limite diário", conteudo: conteudo("O sistema DEVE recusar saques acima do limite diário.") });
  srv.kg("change", "criar", "--de", gravar("a.json", base), "--classificacoes", cl);
  const seguir = (id, rev) => {
    srv.kg("change", "propor", id, "--revisao", rev);
    srv.kg("change", "aprovar", id, "--revisao", rev, "--aprovado-por", "Rafael", "--confirmacao", "aprovo");
    srv.kg("change", "iniciar", id, "--revisao", rev);
    for (const t of ["1.1", "1.2"]) srv.kg("change", "tarefa", id, t, "concluida", "--revisao", rev);
    srv.kg("change", "evidencia", id, "--revisao", rev, "--cenario", `${CAP}#limite-diario#acima`, "--ambiente", "local",
      "--tipo", "excecao", "--justificativa", "sem ambiente", "--aprovado-por", "Rafael", "--confirmacao", "aceito");
    srv.kg("change", "verificar", id, "--revisao", rev);
    srv.kg("change", "arquivar", id, "--revisao", rev);
  };
  seguir("limite-saque", "1");
  const mod = contrato("endurecer-limite", "Endurecer o limite", { operacao: "modificar", conteudo: conteudo("O sistema DEVE recusar e registrar o saque acima do limite.") });
  srv.kg("change", "criar", "--de", gravar("b.json", mod), "--classificacoes", cl);
  const mod2 = { ...mod, objetivo: "Objetivo da segunda revisão." };
  srv.kg("change", "revisar", "endurecer-limite", "--revisao", "1", "--de", gravar("c.json", mod2));
});
after(async () => { await browser?.close(); srv?.fechar(); });

async function abrir(caminho, viewport) {
  const ctx = await browser.newContext({ viewport: viewport || { width: 1440, height: 900 } });
  const page = await ctx.newPage();
  const erros = [], externas = [], falhas = [], metodos = new Set();
  page.on("pageerror", (e) => erros.push(e.message));
  page.on("console", (m) => { if (m.type() === "error") erros.push(m.text()); });
  page.on("request", (r) => { metodos.add(r.method()); if (!r.url().startsWith(srv.url) && !r.url().startsWith("data:")) externas.push(r.url()); });
  page.on("response", (r) => { if (r.status() >= 400) falhas.push(`${r.status()} ${r.url()}`); });
  await page.goto(srv.url + caminho);
  await page.waitForSelector("body[data-pronto='1']");
  return { page, ctx, erros, externas, falhas, metodos };
}
const pronto = (page, seletor) => page.waitForFunction((s) => document.body.dataset.pronto === "1" && document.querySelector(s), seletor);

test("lista de Changes com estado, progresso, apresentação e filtro", async () => {
  const { page, ctx, erros, externas, falhas, metodos } = await abrir("changes.html");
  assert.equal(await page.locator(".ch-cartao").count(), 2);
  const textos = await page.locator(".ch-cartao").allTextContents();
  assert.ok(textos.some((t) => t.includes("arquivada") && t.includes("2/2 tarefas")), textos.join(" | "));
  assert.ok(textos.some((t) => t.includes("canvas desatualizado")), textos.join(" | "));
  await page.selectOption("#ch-filtro", "arquivada");
  assert.equal(await page.locator(".ch-cartao").count(), 1);
  assert.deepEqual(await auditarAxe(page), []);
  await page.screenshot({ path: join(SAIDA, "changes-lista-1440.png"), fullPage: true });
  assert.deepEqual([erros, externas, falhas, [...metodos]], [[], [], [], ["GET"]]);
  await ctx.close();
});

test("prévia de Change mantém a listagem e restaura a seleção ao voltar do detalhe", async () => {
  for (const width of [1440, 390]) {
    const { page, ctx } = await abrir("changes.html#estado=arquivada", { width, height: 844 });
    const linha = page.locator('[data-change="limite-saque"] a');
    const previa = page.getByRole("complementary", { name: "Prévia da Change" });
    assert.equal(await page.locator(".ch-abas a[aria-current='page']").textContent(), "Changes");
    await linha.press("Enter");
    assert.equal(await linha.getAttribute("aria-expanded"), "true");
    assert.equal(await linha.isVisible(), width === 1440);
    const titulo = previa.getByRole("heading", { name: "Limite diário de saque", exact: true });
    assert.ok(await titulo.evaluate((e) => e === document.activeElement));
    assert.match(await previa.textContent(), /2\/2 tarefas/);
    assert.ok(await semRolagemHorizontal(page));
    assert.deepEqual(await auditarAxe(page), []);
    await previa.getByRole("link", { name: "Abrir Change completa" }).click();
    await pronto(page, "#conteudo");
    await page.goBack();
    await titulo.waitFor();
    assert.equal(await page.locator("#ch-filtro").inputValue(), "arquivada");
    await previa.getByRole("button", { name: "Fechar prévia" }).click();
    assert.ok(await linha.evaluate((e) => e === document.activeElement));
    assert.equal(await linha.getAttribute("aria-expanded"), "false");
    await ctx.close();
  }
});

test("detalhe mostra delta, cenários, decisões, tarefas, impacto e conformidade da mesma revisão", async () => {
  const { page, ctx, erros, falhas, metodos } = await abrir("changes.html#m=limite-saque");
  const texto = await page.locator("main").textContent();
  assert.match(await page.locator(".comparacao > *").first().textContent(), /Não existe na especificação vigente/,
    "requisito adicionado não tem 'antes', mesmo depois de arquivado");
  const ficha = await page.locator(".ch-ficha > div").evaluateAll((ds) => ds.map((d) => d.querySelector("dt").textContent));
  assert.deepEqual(ficha, ["Estado", "Revisão", "Progresso", "Apresentação", "Aprovação", "Verificação", "Conflitos"]);
  for (const parte of ["Antes", "Depois", "Cenário: Acima do limite", "Validar no serviço", "convencional", "arquivada",
    "Rafael, revisão 1", "enginex-payment", "não verificado (exceção aprovada)", "Auditoria"]) {
    assert.ok(texto.includes(parte), "falta: " + parte);
  }
  assert.ok(await page.locator("#conteudo svg").count() >= 1, "fluxo das tarefas desenhado");
  assert.equal(await page.locator("main button:has-text('Aprovar'), main input[type=text], main textarea").count(), 0, "só leitura");
  await page.locator(".ch-indice button", { hasText: "Decisões" }).click();
  await page.waitForFunction(() => location.hash.includes("secao=decisoes"));
  assert.equal(await page.evaluate(() => document.activeElement.id), "t-secao-decisoes");
  await page.locator(".ch-auditoria summary").click();
  assert.deepEqual(await auditarAxe(page), []);
  await page.screenshot({ path: join(SAIDA, "changes-detalhe-1440.png"), fullPage: true });
  assert.deepEqual([erros, falhas, [...metodos]], [[], [], ["GET"]]);
  await ctx.close();
});

test("revisão desatualizada avisa; histórico e diff navegam entre revisões", async () => {
  const { page, ctx, erros, falhas } = await abrir("changes.html#m=endurecer-limite");
  assert.match(await page.locator(".ch-aviso").textContent(), /desatualizado/);
  assert.ok((await page.locator("main").textContent()).includes("Objetivo da segunda revisão."));
  await page.selectOption("#ch-comparar", "1");
  await pronto(page, ".ch-diff");
  const diff = await page.locator(".ch-diff").textContent();
  assert.ok(diff.includes("revisão 1 → 2") && diff.includes("objetivo"), diff);
  await page.screenshot({ path: join(SAIDA, "changes-diff-1440.png"), fullPage: false });
  assert.deepEqual(await auditarAxe(page), []);
  await page.selectOption("#ch-revisao", "1");
  await page.waitForFunction(() => document.body.dataset.pronto === "1" && /Revisão 1 \(histórica\)/.test(document.querySelector(".ch-aviso")?.textContent || ""));
  const antiga = await page.locator("#conteudo").textContent();
  assert.ok(!antiga.includes("Objetivo da segunda revisão."), "conteúdo é o da revisão escolhida");
  assert.deepEqual([erros, falhas], [[], []]);
  await ctx.close();
});

test("specs vigentes e Change inexistente", async () => {
  const { page, ctx } = await abrir("changes.html#specs");
  await page.locator(".ch-cartao a", { hasText: CAP }).click();
  await pronto(page, ".ch-requisito");
  assert.ok((await page.locator("main").textContent()).includes("recusar saques acima do limite diário"));
  assert.deepEqual(await auditarAxe(page), []);
  await page.evaluate(() => { location.hash = "#m=nao-existe"; });
  await page.waitForFunction(() => document.querySelector("main h1")?.textContent === "Change não encontrada");
  await ctx.close();
});

test("celular (390 px) sem rolagem horizontal, em claro e escuro", async () => {
  for (const [hash, nome] of [["", "lista"], ["#m=limite-saque", "detalhe"], ["#m=endurecer-limite&comparar=1-2", "diff"]]) {
    const { page, ctx, erros } = await abrir("changes.html" + hash, { width: 390, height: 844 });
    assert.ok(await semRolagemHorizontal(page), nome);
    await page.screenshot({ path: join(SAIDA, `changes-${nome}-390.png`), fullPage: false });
    await page.locator("#ch-tema").click();
    await page.locator('.tema-cartao[data-tema="papel"]').click();
    await page.locator(".tema-fechar").click();
    assert.equal(await page.evaluate(() => document.documentElement.dataset.tema), "papel");
    assert.deepEqual(await auditarAxe(page), [], "papel: " + nome);
    await page.screenshot({ path: join(SAIDA, `changes-${nome}-390-papel.png`), fullPage: false });
    assert.deepEqual(erros, []);
    await ctx.close();
  }
});

test("o grafo mostra o atalho para Changes", async () => {
  const { page, ctx } = await abrir("index.html");
  await page.waitForSelector("header #link-changes");
  assert.equal(await page.locator("#link-changes").getAttribute("href"), "changes.html");
  await ctx.close();
});

test("no celular, Tarefas e Changes ficam na barra inferior", async () => {
  const { page, ctx } = await abrir("index.html", { width: 390, height: 844 });
  await page.waitForSelector("#nav-movel #nav-changes");
  assert.equal(await page.locator("#nav-changes").getAttribute("href"), "changes.html");
  assert.ok(await page.locator('#nav-movel a[href="tarefa.html"]').isVisible());
  assert.equal(await page.locator("header .link-tarefas:visible").count(), 0);
  assert.ok(await semRolagemHorizontal(page));
  assert.deepEqual(await auditarAxe(page), []);
  await ctx.close();
});

// ---------------------------------------------------------------- painel kg:config

async function painel() {
  const dir = mkdtempSync(join(tmpdir(), "kg-painel-"));
  const bin = join(dir, "bin"), home = join(dir, "home"), projeto = join(dir, "projeto");
  for (const d of [bin, join(home, ".codex"), projeto]) mkdirSync(d, { recursive: true });
  writeFileSync(join(dir, "oc.json"), JSON.stringify({ data: [
    { id: "m-grande", providerID: "prov-a", variants: [{ id: "low" }, { id: "high" }] },
    { id: "m-pequeno", providerID: "prov-b", variants: [{ id: "low" }] }] }));
  for (const [nome, versao] of [["claude", "9.1.0"], ["codex", "codex-cli 9.2.0"], ["opencode", "opencode v9.3.0"]]) {
    writeFileSync(join(bin, nome), `#!/bin/sh\nif [ "$1" = "api" ]; then cat "${join(dir, "oc.json")}"; else echo "${versao}"; fi\n`);
    chmodSync(join(bin, nome), 0o755);
  }
  writeFileSync(join(home, ".codex", "models_cache.json"), JSON.stringify({ models: [
    { slug: "gpt-teste", supported_reasoning_levels: [{ effort: "low" }, { effort: "high" }] },
    { slug: "gpt-mini", supported_reasoning_levels: [{ effort: "low" }] }] }));
  const env = { ...process.env, HOME: home, KG_CONFIG_DIR: join(dir, "config"), PATH: `${bin}:${process.env.PATH}`, KG_PROJETO: "teste" };
  delete env.CODEX_HOME; delete env.XDG_CONFIG_HOME; delete env.DISPLAY; delete env.WAYLAND_DISPLAY; delete env.BROWSER;
  const r = spawnSync("python3", [KG, "config", "abrir", "--sem-navegador", "--diretorio", projeto, "--json"], { env, encoding: "utf8" });
  if (r.status !== 0) throw new Error(r.stderr);
  const aberto = JSON.parse(r.stdout);
  const pid = JSON.parse(readFileSync(join(dir, "config", "painel.json"), "utf8")).pid;
  return { url: aberto.url, dir, projeto, fechar: () => { try { process.kill(pid); } catch (e) { /* já saiu */ } rmSync(dir, { recursive: true, force: true }); } };
}

async function abrirPainel(p, viewport, esquema) {
  // bypassCSP só para o teste injetar o axe; a CSP do painel é conferida em test_kg_harness.py
  const ctx = await browser.newContext({ viewport: viewport || { width: 1440, height: 900 }, colorScheme: esquema || "dark", bypassCSP: true });
  const page = await ctx.newPage();
  const erros = [], externas = [], urls = [];
  const origem = new URL(p.url).origin;
  page.on("pageerror", (e) => erros.push(e.message));
  page.on("request", (r) => { urls.push(r.url()); if (!r.url().startsWith(origem) && !r.url().startsWith("data:")) externas.push(r.url()); });
  await page.goto(p.url);
  await page.waitForSelector("body[data-pronto='1']");
  return { page, ctx, erros, externas, urls };
}
const status = (page, padrao) => page.waitForFunction((s) => new RegExp(s).test(document.querySelector("#cf-status").textContent), padrao);

test("painel: cinco papéis, validação, preview com diff, aplicar e reverter", async () => {
  const p = await painel();
  try {
    const { page, ctx, erros, externas, urls } = await abrirPainel(p);
    assert.ok(!page.url().includes("#t="), "o token sai da barra de endereço");
    await page.locator("#cf-aba-claude").click();
    assert.equal(await page.locator("fieldset.cf-papel").count(), 5);
    for (const papel of ["simples", "medio", "alto", "complexo", "orquestrador"]) {
      await page.selectOption(`#cf-${papel}-provedor`, "anthropic");
      await page.fill(`#cf-${papel}-modelo`, "sonnet");
      await page.locator(`#cf-${papel}-modelo`).press("Tab");
      await page.selectOption(`#cf-${papel}-esforco`, "medium");
    }
    assert.ok(await page.locator("#cf-preview").isDisabled(), "preview só depois de salvar");
    await page.locator("#cf-validar").click();
    await status(page, "Combinações suportadas");
    await page.locator("#cf-salvar").click();
    await status(page, "Perfil salvo");
    await page.selectOption("#cf-escopo", "projeto");
    await page.locator("#cf-preview").click();
    await status(page, "Preview pronto");
    assert.equal(await page.locator(".cf-arquivo").count(), 11, "cinco agentes e seis comandos");
    await page.locator(".cf-arquivo summary").first().click();
    assert.ok(!existsSync(join(p.projeto, ".claude")), "preview não escreve");
    assert.deepEqual(await auditarAxe(page), []);
    await page.screenshot({ path: join(SAIDA, "config-preview-1440.png"), fullPage: true });
    await page.locator("#cf-aplicar").click();
    await status(page, "Aplicado: 11 arquivo");
    assert.ok(readFileSync(join(p.projeto, ".claude", "agents", "kg-medio.md"), "utf8").includes("effort: medium"));
    await page.locator("#cf-reverter").click();
    await status(page, "Revertido");
    assert.ok(!existsSync(join(p.projeto, ".claude", "agents", "kg-medio.md")));
    assert.ok(urls.every((u) => !u.includes("#t=") || u === p.url), "o token não vai em requisições");
    assert.deepEqual([erros, externas], [[], []]);
    await ctx.close();
  } finally { p.fechar(); }
});

test("painel: incompatibilidade é explicada, não grava e perfis ficam isolados; teclado nas abas", async () => {
  const p = await painel();
  try {
    const { page, ctx, erros } = await abrirPainel(p);
    await page.locator("#cf-aba-codex").focus();
    await page.keyboard.press("ArrowRight");
    assert.equal(await page.evaluate(() => document.activeElement.id), "cf-aba-claude");
    await page.keyboard.press("End");
    assert.equal(await page.locator("#cf-aba-opencode").getAttribute("aria-selected"), "true");
    await page.selectOption("#cf-simples-provedor", "prov-b");
    await page.selectOption("#cf-simples-modelo", "m-pequeno");
    await page.selectOption("#cf-simples-esforco", "low");
    await page.selectOption("#cf-alto-provedor", "prov-a");
    await page.selectOption("#cf-alto-modelo", "m-grande");
    await page.selectOption("#cf-alto-esforco", "high");
    await page.locator("#cf-salvar").click();
    await status(page, "Perfil salvo");
    // Codex: modelo à mão não existe (catálogo), e um perfil salvo deixa de ser suportado se o catálogo muda
    await page.locator("#cf-aba-codex").click();
    assert.equal(await page.locator("#cf-medio-modelo").evaluate((e) => e.tagName), "SELECT");
    await page.selectOption("#cf-medio-provedor", "openai");
    await page.selectOption("#cf-medio-modelo", "gpt-teste");
    await page.selectOption("#cf-medio-esforco", "high");
    writeFileSync(join(p.dir, "home", ".codex", "models_cache.json"), JSON.stringify({ models: [{ slug: "gpt-teste", supported_reasoning_levels: [{ effort: "low" }] }] }));
    await page.locator("#cf-atualizar").click();
    await status(page, "Catálogos atualizados");
    await page.locator("#cf-salvar").click();
    await status(page, "não aceita o esforço");
    assert.equal(await page.locator("#cf-medio-esforco").getAttribute("aria-invalid"), "true");
    assert.ok((await page.locator(".cf-erro").textContent()).includes("high"));
    const salvo = JSON.parse(readFileSync(join(p.dir, "config", "harness.json"), "utf8"));
    assert.deepEqual(Object.keys(salvo.perfis), ["opencode"], "nada do Codex foi gravado");
    assert.deepEqual(await auditarAxe(page), []);
    await page.screenshot({ path: join(SAIDA, "config-erro-1440.png"), fullPage: true });
    assert.deepEqual(erros, []);
    await ctx.close();
  } finally { p.fechar(); }
});

test("painel no celular, claro e escuro; sem token não carrega", async () => {
  const p = await painel();
  try {
    for (const esquema of ["dark", "light"]) {
      const { page, ctx, erros } = await abrirPainel(p, { width: 390, height: 844 }, esquema);
      await page.selectOption("#cf-simples-provedor", "openai");
      assert.ok(await semRolagemHorizontal(page));
      assert.deepEqual(await auditarAxe(page), [], esquema);
      await page.screenshot({ path: join(SAIDA, `config-390-${esquema}.png`), fullPage: false });
      assert.deepEqual(erros, []);
      await ctx.close();
    }
    const ctx = await browser.newContext();
    const page = await ctx.newPage();
    await page.goto(p.url.split("#")[0]);
    await status(page, "Sessão sem token");
    assert.equal(await page.locator("#cf-painel").isVisible(), false);
    await ctx.close();
  } finally { p.fechar(); }
});
