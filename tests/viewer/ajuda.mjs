// Helpers compartilhados pelos testes de navegador do visualizador.
import { spawn } from "node:child_process";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";

export const AQUI = dirname(fileURLToPath(import.meta.url));
export const RAIZ = resolve(AQUI, "..", "..");
export const SAIDA = join(AQUI, "saida");
mkdirSync(SAIDA, { recursive: true });
export const FIXTURE = JSON.parse(readFileSync(join(RAIZ, "tests", "fixtures", "kg_exploracao.json"), "utf8"));
export const HASH_AGORA = "agora=" + encodeURIComponent(FIXTURE.agora);

export function portaLivre() {
  return new Promise((ok) => {
    const s = createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => ok(p)); });
  });
}

export async function servir(grafo, projeto = "teste", extra = {}) {
  const dir = mkdtempSync(join(tmpdir(), "kg-viewer-"));
  mkdirSync(join(dir, "knowledge", "viewer"), { recursive: true });
  cpSync(join(RAIZ, "knowledge", "viewer"), join(dir, "knowledge", "viewer"), { recursive: true });
  mkdirSync(join(dir, "data", projeto), { recursive: true });
  cpSync(join(RAIZ, "knowledge", "schema.json"), join(dir, "data", projeto, "schema.json"));
  writeFileSync(join(dir, "data", projeto, "graph.json"), JSON.stringify(grafo));
  // diário de mudanças pronto: { "AAAA-MM": [evento, ...] } vira data/<projeto>/diario/AAAA-MM.jsonl
  if (extra.diario) {
    mkdirSync(join(dir, "data", projeto, "diario"), { recursive: true });
    for (const [mes, eventos] of Object.entries(extra.diario)) {
      writeFileSync(join(dir, "data", projeto, "diario", mes + ".jsonl"), eventos.map((e) => JSON.stringify(e)).join("\n") + "\n");
    }
  }
  const porta = await portaLivre();
  const proc = spawn("python3", [join(RAIZ, "scripts", "kg.py"), "servir", "--porta", String(porta)], {
    env: { ...process.env, KG_REPO: dir, KG_PROJETO: projeto, KG_RAIZ: dir, ...(extra.agora ? { KG_AGORA: extra.agora } : {}) },
    stdio: ["ignore", "pipe", "inherit"],
  });
  await new Promise((ok, falha) => { proc.stdout.once("data", ok); proc.once("exit", (c) => falha(new Error("servidor saiu com " + c))); });
  return { url: `http://127.0.0.1:${porta}/`, dir, fechar: () => { proc.kill(); rmSync(dir, { recursive: true, force: true }); } };
}

export function grafoSintetico(nNos, nArestas) {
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
  let s = 42; // mulberry32: o LCG com doubles perdia precisão e entrava em ciclo em grafos grandes
  const rnd = () => { s = (s + 0x6D2B79F5) >>> 0; let t = s; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  while (arestas.size < nArestas) {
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

export async function abrirNavegador() { return chromium.launch(); }

/** Abre a página com o hash dado (o `agora` da fixture é acrescentado). */
export async function abrir(browser, srv, hash = "", opcoes = {}) {
  const { teste, viewport, antes, ...ctxOpcoes } = opcoes;
  const ctx = await browser.newContext({ viewport: viewport || { width: 1440, height: 900 }, ...ctxOpcoes });
  if (antes) await ctx.addInitScript(antes);
  const page = await ctx.newPage();
  const externas = [], metodos = [], erros = [];
  page.on("request", (r) => {
    if (!r.url().startsWith(srv.url) && !r.url().startsWith("data:")) externas.push(r.url());
    metodos.push(r.method());
  });
  page.on("pageerror", (e) => erros.push(e.message));
  page.on("dialog", (d) => { erros.push("dialog: " + d.message()); d.dismiss(); });
  await page.goto(srv.url + "index.html" + (teste ? "?teste=1" : "") + "#" + [HASH_AGORA, hash].filter(Boolean).join("&"));
  await page.waitForSelector("body[data-pronto='1']");
  return { page, ctx, externas, erros, metodos };
}

export const idsVisiveis = (page) => page.evaluate(() => window.KGViewer.estado.cy.nodes().map((n) => n.id()).sort());
export const posicoes = (page) => page.evaluate(() => window.KGViewer.posicoes());
export const enquadramento = (page) => page.evaluate(() => { const cy = window.KGViewer.estado.cy; return { zoom: cy.zoom(), pan: cy.pan() }; });
export const tap = (page, id) => page.evaluate((i) => { window.KGViewer.estado.cy.getElementById(i).emit("tap"); }, id);
export const esperar = (page, ms) => page.waitForTimeout(ms);

export function mesmasPosicoes(a, b, tol = 0.5, ids) {
  const chaves = ids || Object.keys(a);
  for (const k of chaves) {
    if (!b[k]) throw new Error("posição ausente: " + k);
    if (Math.abs(a[k].x - b[k].x) > tol || Math.abs(a[k].y - b[k].y) > tol) {
      throw new Error(`posição de ${k} mudou: ${JSON.stringify(a[k])} → ${JSON.stringify(b[k])}`);
    }
  }
}

// ---------------------------------------------------------------- canvases

export const FIX_CANVAS = join(RAIZ, "tests", "fixtures", "canvas");
export const AXE = join(AQUI, "node_modules", "axe-core", "axe.min.js");

/** Sobe `kg servir` com o grafo dado e cria os canvases pela CLI (metadados reais do kg). */
export async function servirCanvas(grafo, docs = [], { agora = "2026-01-10T00:00:00Z", brutos = {} } = {}) {
  const { spawnSync } = await import("node:child_process");
  const dir = mkdtempSync(join(tmpdir(), "kg-canvas-"));
  mkdirSync(join(dir, "knowledge"), { recursive: true });
  cpSync(join(RAIZ, "knowledge", "viewer"), join(dir, "knowledge", "viewer"), { recursive: true });
  mkdirSync(join(dir, "data", "teste", "canvas"), { recursive: true });
  cpSync(join(RAIZ, "knowledge", "schema.json"), join(dir, "data", "teste", "schema.json"));
  writeFileSync(join(dir, "data", "teste", "graph.json"), JSON.stringify(grafo));
  const env = { ...process.env, KG_REPO: dir, KG_PROJETO: "teste", KG_RAIZ: dir, KG_AGORA: agora, KG_AGENTE: "teste" };
  const kg = (...args) => {
    const r = spawnSync("python3", [join(RAIZ, "scripts", "kg.py"), ...args], { env, encoding: "utf8", input: args.includes("-") ? args.entrada : undefined });
    if (r.status !== 0) throw new Error(`kg ${args.join(" ")}: ${r.stderr}`);
    return r.stdout;
  };
  const kgEntrada = (entrada, ...args) => {
    const r = spawnSync("python3", [join(RAIZ, "scripts", "kg.py"), ...args], { env, encoding: "utf8", input: entrada });
    if (r.status !== 0) throw new Error(`kg ${args.join(" ")}: ${r.stderr}`);
    return r.stdout;
  };
  for (const [id, d] of docs) kgEntrada(JSON.stringify(d), "canvas", "criar", "--id", id, "--de-json", "-");
  for (const [id, d] of Object.entries(brutos)) writeFileSync(join(dir, "data", "teste", "canvas", id + ".json"), JSON.stringify(d));
  const porta = await portaLivre();
  const proc = spawn("python3", [join(RAIZ, "scripts", "kg.py"), "servir", "--porta", String(porta), "--host", "127.0.0.1"],
    { env, stdio: ["ignore", "pipe", "inherit"] });
  await new Promise((ok, falha) => { proc.stdout.once("data", ok); proc.once("exit", (c) => falha(new Error("servidor saiu com " + c))); });
  return { url: `http://127.0.0.1:${porta}/`, dir, kg, kgEntrada, agora,
    fechar: () => { proc.kill(); rmSync(dir, { recursive: true, force: true }); } };
}

/** Abre canvas.html com o hash dado; registra requisições externas, métodos e erros. */
export async function abrirCanvas(browser, srv, hash = "", opcoes = {}) {
  const { viewport, antes, ...ctxOpcoes } = opcoes;
  const ctx = await browser.newContext({ viewport: viewport || { width: 1280, height: 900 }, ...ctxOpcoes });
  if (antes) await ctx.addInitScript(antes);
  const page = await ctx.newPage();
  const externas = [], metodos = [], erros = [], falhas = [];
  page.on("request", (r) => { if (!r.url().startsWith(srv.url) && !r.url().startsWith("data:")) externas.push(r.url()); metodos.push(r.method()); });
  page.on("response", (r) => { if (r.status() >= 400) falhas.push(r.status() + " " + r.url()); });
  page.on("pageerror", (e) => erros.push(e.message));
  page.on("dialog", (d) => { erros.push("dialog: " + d.message()); d.dismiss(); });
  await page.goto(srv.url + "canvas.html?avulso=1#" + [hash, "agora=" + encodeURIComponent(srv.agora)].filter(Boolean).join("&"));
  await page.waitForSelector("body[data-pronto='1']");
  return { page, ctx, externas, metodos, erros, falhas };
}

export async function auditarAxe(page, contexto) {
  await page.addScriptTag({ path: AXE });
  return page.evaluate(async (c) => {
    const res = await window.axe.run(c || document, { runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] } });
    return res.violations.filter((v) => v.impact === "serious" || v.impact === "critical")
      .map((v) => `${v.id} (${v.impact}): ${v.nodes.slice(0, 3).map((n) => n.target.join(" ")).join(" | ")}`);
  }, contexto || null);
}

export const semRolagemHorizontal = (page) => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1);

/** Abre uma seção da barra lateral (as facetas secundárias começam recolhidas). */
export async function abrirSecao(page, sec) {
  await page.evaluate((s) => { const d = document.querySelector(`#filtros details[data-sec="${s}"]`); if (d && !d.open) d.open = true; }, sec);
}
