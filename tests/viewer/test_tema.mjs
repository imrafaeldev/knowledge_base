// Temas do visualizador: os oito temas, contraste dos tokens (WCAG 2.1) e cores só via tokens.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { createRequire } from "node:module";
import { RAIZ } from "./ajuda.mjs";

const require = createRequire(import.meta.url);
const VIEWER = join(RAIZ, "knowledge", "viewer");
const tema = require(join(VIEWER, "tema.js"));
const css = readFileSync(join(VIEWER, "app.css"), "utf8");

const { TEMAS } = require(join(VIEWER, "temas.js"));

// os blocos de tokens ficam no topo de app.css, até a primeira regra comum
const FIM_TOKENS = css.indexOf("\n* {");
const ler = (s) => Object.fromEntries([...s.matchAll(/(--[a-z0-9-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));

/** Tokens por tema: grafite é o bloco da raiz; os demais redefinem todas as cores. */
function temas() {
  const topo = css.slice(0, FIM_TOKENS);
  const out = { grafite: ler(topo.slice(topo.indexOf(":root, :root [data-tema=\"grafite\"] {"), topo.indexOf("\n}") + 2)) };
  for (const m of topo.matchAll(/:root\[data-tema="([a-z-]+)"\],[^{]*\{([^}]*)\}/g)) out[m[1]] = ler(m[2]);
  return out;
}

test("temas: app.css e canvas.css definem os mesmos oito temas de temas.js, cada um com todas as cores", () => {
  const t = temas();
  const ids = TEMAS.map((x) => x.id).sort();
  assert.deepEqual(Object.keys(t).sort(), ids);
  const eCor = (v) => /^#[0-9a-f]{6}([0-9a-f]{2})?$/.test(v);
  const cores = Object.keys(t.grafite).filter((k) => eCor(t.grafite[k])).sort();
  assert.ok(cores.length > 60);
  for (const id of ids) assert.deepEqual(Object.keys(t[id]).filter((k) => eCor(t[id][k])).sort(), cores, id);
  const leitor = readFileSync(join(VIEWER, "canvas.css"), "utf8");
  assert.deepEqual([...leitor.matchAll(/:root\[data-tema="([a-z-]+)"\],/g)].map((m) => m[1]).sort(), ids);
});

test("2.2 contraste dos tokens em todos os temas: texto ≥ 4,5:1, anéis e foco ≥ 3:1, grade ≤ 1,3:1", () => {
  const falhas = [];
  for (const [nome, t] of Object.entries(temas())) {
    for (const [frente, fundo, min, max] of tema.PARES_CONTRASTE) {
      assert.ok(t[frente], nome + ": token ausente: " + frente);
      assert.ok(t[fundo], nome + ": token ausente: " + fundo);
      const c = tema.contraste(t[frente], t[fundo]);
      if (c < min || (max != null && c > max)) falhas.push(`${nome}: ${frente} sobre ${fundo}: ${c.toFixed(2)} (mín ${min}${max ? ", máx " + max : ""})`);
    }
  }
  assert.deepEqual(falhas, []);
});

test("2.2 contraste: função de referência confere com valores conhecidos", () => {
  assert.equal(tema.contraste("#ffffff", "#000000").toFixed(1), "21.0");
  assert.equal(tema.contraste("#777777", "#777777"), 1);
  assert.ok(Math.abs(tema.contraste("#767676", "#ffffff") - 4.54) < 0.01);
});

const COR_LITERAL = /#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\(/;
const NOMEADAS = /:\s*(?:[^;]*\s)?(white|black|red|blue|green|gray|grey|yellow|orange|purple|pink)\b/i;

test("2.2 sem cor fora dos tokens: app.css e temas.css só referenciam tokens fora dos blocos de tema", () => {
  const fora = (css.slice(FIM_TOKENS) + readFileSync(join(VIEWER, "temas.css"), "utf8")).replace(/\/\*[\s\S]*?\*\//g, "");
  const ruins = fora.split("\n").filter((l) => COR_LITERAL.test(l) || NOMEADAS.test(l));
  assert.deepEqual(ruins, []);
});

test("2.2 sem cor fora dos tokens: só tema.js tem literais de cor entre os scripts", () => {
  const ruins = [];
  for (const f of readdirSync(VIEWER).filter((x) => x.endsWith(".js") && x !== "tema.js")) {
    readFileSync(join(VIEWER, f), "utf8").split("\n").forEach((l, i) => {
      const semComentario = l.replace(/\/\/.*$/, "");
      if (COR_LITERAL.test(semComentario)) ruins.push(`${f}:${i + 1}: ${l.trim()}`);
    });
  }
  const html = readFileSync(join(VIEWER, "index.html"), "utf8");
  html.split("\n").forEach((l, i) => { if (COR_LITERAL.test(l)) ruins.push(`index.html:${i + 1}: ${l.trim()}`); });
  assert.deepEqual(ruins, []);
});

test("3.1 cada tipo tem forma e ícone próprios (combinação única)", () => {
  const combos = tema.TIPOS.map((t) => tema.FORMA_TIPO[t] + "|" + tema.ICONE_TIPO[t]);
  assert.equal(new Set(combos).size, tema.TIPOS.length);
  assert.equal(new Set(tema.TIPOS.map((t) => tema.FORMA_TIPO[t])).size, tema.TIPOS.length, "formas distintas (identificável sem cor)");
  const schema = JSON.parse(readFileSync(join(RAIZ, "knowledge", "schema.json"), "utf8"));
  for (const t of schema.tiposNo) assert.ok(tema.FORMA_TIPO[t] && tema.ICONE_TIPO[t], "tipo sem forma/ícone: " + t);
});

const LENTES_JS = require(join(VIEWER, "lentes.js"));

test("lentes: cinco cores de escala por tema, com contraste ≥ 3:1 com o fundo e todas as cores de cada lente distinguíveis entre si", () => {
  const falhas = [];
  const ctx = { agora: new Date(), autores: ["a", "b", "c", "d", "e", "f", "g"] };
  for (const [nome, t] of Object.entries(temas())) {
    const T = {
      lente: [1, 2, 3, 4, 5].map((i) => t["--lente-" + i]), status: Object.fromEntries(["ativo", "vencido", "suspeito", "obsoleto"].map((s) => [s, t["--st-" + s]])),
      dom: [1, 2, 3, 4, 5, 6, 7, 8].map((i) => t["--dom-" + i]), domNenhum: t["--dom-nenhum"], texto3: t["--texto-3"], tipo: {},
    };
    assert.ok(T.lente.every(Boolean), nome + ": faltam tokens --lente-1..5");
    for (const c of T.lente) for (const fundo of ["--sup-0", "--sup-2"]) {
      const r = tema.contraste(c, t[fundo]);
      if (r < 3) falhas.push(`${nome}: ${c} sobre ${fundo}: ${r.toFixed(2)}`);
    }
    // mesma mistura do preenchimento do nó com lente (42% da cor sobre --sup-2, render.js)
    for (const lente of LENTES_JS.IDS.filter((l) => l !== "tipo")) {
      const faixas = LENTES_JS.faixasDe(lente, ctx, []).map((f) => ({ id: f.id, cor: tema.misturar(t["--sup-2"], LENTES_JS.corDaChave(f.cor, T), 0.42) }));
      for (let i = 0; i < faixas.length; i++) for (let j = i + 1; j < faixas.length; j++) {
        const [a, b] = [tema.rgb(faixas[i].cor), tema.rgb(faixas[j].cor)];
        const d = Math.hypot(...a.map((v, k) => v - b[k]));
        if (d < 12) falhas.push(`${nome}/${lente}: ${faixas[i].id} e ${faixas[j].id} quase iguais (distância ${d.toFixed(0)})`);
      }
    }
  }
  assert.deepEqual(falhas, []);
});
