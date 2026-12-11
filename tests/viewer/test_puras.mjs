// Testes das funções puras de exploração e agrupamento (sem navegador).
import { test } from "node:test";
import assert from "node:assert/strict";
import { createRequire } from "node:module";
const require = createRequire(import.meta.url);
const E = require("../../knowledge/viewer/exploracao.js");
const G = require("../../knowledge/viewer/grupos.js");
const B = require("../../knowledge/viewer/busca.js");

const ciclo = (status = "ativo") => ({ status, proximaRevisao: "2030-01-01T00:00:00Z", nivel: 0 });
const no = (id, extra = {}) => ({ id, tipo: id.split(":")[0], titulo: id, resumo: "", tags: [], fontes: [], ciclo: ciclo(), ...extra });
const ar = (o, t, d, p = 0.5, st = "ativo") => ({ id: `${o}|${t}|${d}`, origem: o, destino: d, tipo: t, descricao: "x", proximidade: p, ciclo: ciclo(st) });
const grafo = (nos, arestas) => ({ nos: nos.map((n) => (typeof n === "string" ? no(n) : n)), arestas });

test("8.1 impacto: diretos e transitivos", () => {
  const g = grafo(["servico:a", "servico:b", "servico:c"], [ar("servico:a", "depende-de", "servico:b"), ar("servico:c", "chama", "servico:a")]);
  const r = E.impacto(E.indice(g), "servico:b", { sentido: "impactados" });
  assert.equal(r.nos.get("servico:a").prof, 1);
  assert.equal(r.nos.get("servico:c").prof, 2);
  assert.deepEqual(E.cadeiaAteRaiz(r, "servico:c"), ["servico:c", "servico:a", "servico:b"]);
  assert.equal(r.truncado, false);
});

test("8.1 impacto: sentido inverso (dependências)", () => {
  const g = grafo(["servico:a", "servico:b", "servico:c"], [ar("servico:a", "depende-de", "servico:b"), ar("servico:c", "chama", "servico:a")]);
  const r = E.impacto(E.indice(g), "servico:c", { sentido: "dependencias" });
  assert.equal(r.nos.get("servico:a").prof, 1);
  assert.equal(r.nos.get("servico:b").prof, 2);
});

test("8.1 impacto: relações contextuais fora por padrão e incluíveis", () => {
  const g = grafo(["servico:b", "servico:d"], [ar("servico:b", "relacionado-a", "servico:d")]);
  const idx = E.indice(g);
  assert.equal(E.impacto(idx, "servico:b", {}).nos.size, 0);
  const inc = E.impacto(idx, "servico:b", { tipos: [...E.tiposPadraoImpacto(), "relacionado-a"] });
  assert.ok(inc.nos.has("servico:d"));
});

test("8.1 impacto: ciclo sem repetir nós e truncamento por profundidade", () => {
  const ids = ["servico:n0", "servico:n1", "servico:n2", "servico:n3", "servico:n4"];
  const arestas = ids.map((id, i) => ar(ids[(i + 1) % 5], "depende-de", id)); // n(i+1) depende de n(i): ciclo
  const r = E.impacto(E.indice(grafo(ids, arestas)), "servico:n0", { prof: 2 });
  assert.equal(r.nos.size, 2);
  assert.equal(r.truncado, true);
  const completo = E.impacto(E.indice(grafo(ids, arestas)), "servico:n0", { prof: 6 });
  assert.equal(completo.nos.size, 4);
  assert.equal(completo.truncado, false);
  assert.ok(!completo.nos.has("servico:n0"));
});

test("8.1 impacto ignora obsoletos", () => {
  const g = grafo(["servico:a", "servico:b"], [ar("servico:a", "depende-de", "servico:b", 0.5, "obsoleto")]);
  assert.equal(E.impacto(E.indice(g), "servico:b", {}).nos.size, 0);
  assert.equal(E.impacto(E.indice(g), "servico:b", { incluirObsoletos: true }).nos.size, 1);
});

test("9.1 caminho direcionado, contra a mão e inexistente", () => {
  const g = grafo(["servico:w", "evento:e", "servico:x", "servico:y", "servico:z"],
    [ar("servico:w", "publica", "evento:e"), ar("servico:y", "chama", "servico:x")]);
  const idx = E.indice(g);
  const c1 = E.caminho(idx, "servico:w", "evento:e");
  assert.equal(c1.tipo, "direcionado");
  assert.deepEqual(c1.nos, ["servico:w", "evento:e"]);
  const c2 = E.caminho(idx, "servico:x", "servico:y");
  assert.equal(c2.tipo, "nao-direcionado");
  assert.equal(c2.passos[0].contramao, true);
  const c3 = E.caminho(idx, "servico:w", "servico:z");
  assert.equal(c3.tipo, null);
  assert.deepEqual(c3.nos, []);
});

test("9.1 caminho: empate decidido por proximidade e depois por id, de forma estável", () => {
  const ids = ["servico:s", "servico:a", "servico:b", "servico:t"];
  const arestas = [ar("servico:s", "chama", "servico:a", 0.2), ar("servico:a", "chama", "servico:t", 0.2),
    ar("servico:s", "chama", "servico:b", 0.9), ar("servico:b", "chama", "servico:t", 0.9)];
  const c = E.caminho(E.indice(grafo(ids, arestas)), "servico:s", "servico:t");
  assert.deepEqual(c.nos, ["servico:s", "servico:b", "servico:t"]);
  const igual = [ar("servico:s", "chama", "servico:a", 0.5), ar("servico:a", "chama", "servico:t", 0.5),
    ar("servico:s", "chama", "servico:b", 0.5), ar("servico:b", "chama", "servico:t", 0.5)];
  for (let i = 0; i < 3; i++) {
    assert.deepEqual(E.caminho(E.indice(grafo(ids, igual.slice().reverse())), "servico:s", "servico:t").nos,
      ["servico:s", "servico:a", "servico:t"]);
  }
});

test("7.2 vizinhos a dois saltos excluem diretos e limitam a 10", () => {
  const ids = ["servico:r", "servico:v"];
  const arestas = [ar("servico:r", "chama", "servico:v", 1)];
  for (let i = 0; i < 14; i++) { ids.push(`servico:f${String(i).padStart(2, "0")}`); arestas.push(ar("servico:v", "chama", ids[ids.length - 1], 0.5)); }
  const r = E.vizinhos2saltos(E.indice(grafo(ids, arestas)), "servico:r", 10);
  assert.equal(r.length, 10);
  assert.ok(r.every((x) => x.via === "servico:v" && x.id !== "servico:r" && x.id !== "servico:v"));
});

test("10.1 grupos por repo, tag e tipo", () => {
  const n1 = no("servico:a", { fontes: [{ repo: "enginex-wallet" }, { repo: "enginex-wallet" }, { repo: "enginex-bonus" }], tags: ["x", "y"] });
  const n2 = no("conceito:b", { fontes: [{ repo: "enginex-bonus" }, { repo: "enginex-api" }], tags: ["y"] });
  const n3 = no("conceito:c", { fontes: [{ tipo: "conversa" }] });
  const nosPorId = new Map([n1, n2, n3].map((n) => [n.id, n]));
  const freqTags = G.frequenciaTags([n1, n2, n3]);
  const ids = ["servico:a", "conceito:b", "conceito:c"];
  const repo = G.atribuirGrupo("repo", ids, { nosPorId });
  assert.equal(repo.get("servico:a").chave, "enginex-wallet");
  assert.equal(repo.get("conceito:b").chave, "enginex-api"); // empate: ordem alfabética
  assert.equal(repo.get("conceito:c").chave, "workspace");
  const tag = G.atribuirGrupo("tag", ids, { nosPorId, freqTags });
  assert.equal(tag.get("servico:a").chave, "y");
  assert.equal(tag.get("conceito:c").chave, "sem-tag");
  assert.equal(G.atribuirGrupo("tipo", ids, { nosPorId }).get("servico:a").chave, "servico");
});

test("10.1 comunidades determinísticas", () => {
  const ids = [], arestas = [];
  for (const c of ["a", "b"]) for (let i = 0; i < 5; i++) ids.push(`servico:${c}${i}`);
  for (const c of ["a", "b"]) for (let i = 0; i < 5; i++) for (let j = i + 1; j < 5; j++) arestas.push(ar(`servico:${c}${i}`, "chama", `servico:${c}${j}`, 0.9));
  arestas.push(ar("servico:a0", "chama", "servico:b0", 0.3));
  ids.push("servico:solto");
  const r1 = G.comunidades(ids, arestas);
  const r2 = G.comunidades(ids.slice().reverse(), arestas.slice().reverse());
  assert.deepEqual([...r1].sort(), [...r2].sort());
  assert.equal(new Set([...r1.values()]).size, 3); // duas comunidades + isolados
  assert.equal(r1.get("servico:a1"), r1.get("servico:a4"));
  assert.notEqual(r1.get("servico:a1"), r1.get("servico:b1"));
  assert.equal(r1.get("servico:solto"), "__isolados");
});

test("10.3 agregação preserva direção e não inventa relações", () => {
  const arestas = [ar("servico:a1", "chama", "servico:b1"), ar("servico:b2", "publica", "servico:a2"), ar("servico:a1", "chama", "servico:a2"), ar("servico:a1", "chama", "servico:c1")];
  const grupoDe = new Map([["servico:a1", "G:a"], ["servico:a2", "G:a"], ["servico:b1", "G:b"], ["servico:b2", "G:b"], ["servico:c1", "G:c"]]);
  const r = G.agregar(arestas, grupoDe, new Set(["G:a", "G:b"]));
  assert.equal(r.agregadas.length, 3);
  const ab = r.agregadas.find((e) => e.origem === "G:a" && e.destino === "G:b");
  const ba = r.agregadas.find((e) => e.origem === "G:b" && e.destino === "G:a");
  assert.ok(ab && ba);
  assert.deepEqual(ab.reais, ["servico:a1|chama|servico:b1"]);
  assert.ok(r.agregadas.some((e) => e.origem === "G:a" && e.destino === "servico:c1"));
  assert.equal(r.reais.length, 0); // a→a interna some; nenhuma outra aresta real permanece
  const sem = G.agregar([], grupoDe, new Set(["G:a"]));
  assert.equal(sem.agregadas.length, 0);
});

test("layout agrupado: forças locais determinísticas, compactas e centradas", () => {
  const ids = Array.from({ length: 26 }, (_, i) => "conceito:n" + String(i).padStart(2, "0"));
  // um hub com 12 folhas, uma corrente de 6 e 7 nós isolados
  const arestas = [];
  for (let i = 1; i <= 12; i++) arestas.push(ar(ids[0], "parte-de", ids[i]));
  for (let i = 13; i < 18; i++) arestas.push(ar(ids[i], "parte-de", ids[i + 1]));
  const a = G.forcasLocais(ids, arestas, { distancia: 80 });
  const b = G.forcasLocais(ids.slice().reverse(), arestas, { distancia: 80 });
  assert.deepEqual([...a].sort(), [...b].sort(), "mesma entrada (em outra ordem) → mesmas posições");
  const ps = [...a.values()];
  const cx = ps.reduce((s, p) => s + p.x, 0) / ps.length, cy = ps.reduce((s, p) => s + p.y, 0) / ps.length;
  assert.ok(Math.abs(cx) < 1e-6 && Math.abs(cy) < 1e-6, "centrado na origem");
  const raio = Math.max(...ps.map((p) => Math.hypot(p.x, p.y)));
  // compacto: componentes desconexos não são expulsos para longe (antes: ~1.700 px de raio com 26 nós)
  assert.ok(raio < 80 * Math.sqrt(ids.length), "raio " + raio);
  // o hub fica perto do centro
  assert.ok(Math.hypot(a.get(ids[0]).x, a.get(ids[0]).y) < raio / 2);
  assert.deepEqual(G.forcasLocais(["x"], []).get("x"), { x: 0, y: 0 });
  assert.equal(G.forcasLocais([], []).size, 0);
});

test("layout agrupado: empacotamento sem sobreposição e na proporção da tela", () => {
  const caixas = [["a", 600, 600], ["b", 400, 380], ["c", 380, 400], ["d", 120, 100], ["e", 90, 90], ["f", 300, 200], ["g", 200, 160]]
    .map(([id, w, h]) => ({ id, w, h }));
  const folga = 60;
  const lugar = G.empacotar(caixas, { folga, proporcao: 1.6 });
  assert.equal(lugar.size, caixas.length);
  const ret = caixas.map((c) => ({ ...c, ...lugar.get(c.id) }));
  for (let i = 0; i < ret.length; i++) for (let j = i + 1; j < ret.length; j++) {
    const p = ret[i], q = ret[j];
    const separados = p.x + p.w + folga <= q.x + 1e-6 || q.x + q.w + folga <= p.x + 1e-6 || p.y + p.h + folga <= q.y + 1e-6 || q.y + q.h + folga <= p.y + 1e-6;
    assert.ok(separados, `${p.id} e ${q.id} se sobrepõem`);
  }
  const w = Math.max(...ret.map((r) => r.x + r.w)) - Math.min(...ret.map((r) => r.x));
  const h = Math.max(...ret.map((r) => r.y + r.h)) - Math.min(...ret.map((r) => r.y));
  assert.ok(w / h > 0.9 && w / h < 3, "proporção " + (w / h).toFixed(2));
  assert.deepEqual(G.empacotar(caixas, { folga, proporcao: 1.6 }), lugar, "determinístico");
});

test("busca: corpus sintético de 2.000 nós e 200 canvases responde em menos de 300 ms", () => {
  // tamanhos ~1,5× a média real do enginex (nó ~530 caracteres, canvas ~5.500), como o teste Python
  const palavras = ("wallet saldo saque deposito kafka evento ledger pix bonus aposta jogador operador "
    + "transacao notificacao reserva limite fluxo regra consulta relatorio").split(" ");
  const texto = (i, passo, n) => Array.from({ length: n }, (_, k) => palavras[(i * passo + k) % palavras.length]).join(" ");
  const nos = [], arestas = [], canvases = [];
  for (let i = 0; i < 2000; i++) {
    const t = texto(i, 7, 40);
    nos.push(no(`conceito:n${i}`, { titulo: `Nó ${i} ${palavras[i % palavras.length]}`, resumo: t.slice(0, 250),
      tags: [palavras[i % 5]], detalhes: t + t }));
    if (i) arestas.push({ ...ar(`conceito:n${i}`, "depende-de", `conceito:n${i >> 1}`), descricao: t.slice(0, 120) });
  }
  for (let i = 0; i < 200; i++) {
    const t = texto(i, 3, 220);
    canvases.push({ id: `c${i}`, titulo: `Canvas ${i}`, descricao: t.slice(0, 200), tags: [], estado: "atual", nos: [], texto: t,
      secoes: [0, 1, 2, 3].map((j) => ({ id: `s${j}`, titulo: `Seção ${j}`, texto: t })) });
  }
  const g = { nos, arestas };
  const inicio = performance.now();
  const r = B.buscarTudo(g, "wallet saldo", { canvases });
  const ms = performance.now() - inicio;
  assert.ok(r.total > 0);
  assert.ok(ms < 300, `${ms.toFixed(0)} ms`);
});

test("busca: radical, distância e trechos em segmentos", () => {
  assert.equal(B.radical("notificacoes"), "notificacao");
  assert.equal(B.radical("tokens"), "token");
  assert.equal(B.radical("mais"), "mais");
  assert.equal(B.distancia("walet", "wallet", 1), 1);
  assert.equal(B.distancia("abc", "xyz", 1), 2);
  const segs = B.segmentosTrecho("Saque só é permitido com KYC <b>aprovado</b>.", new Set(["saque", "b"]));
  assert.deepEqual(segs, [{ t: "Saque", m: true }, { t: " só é permitido com KYC <", m: false }, { t: "b", m: true },
    { t: ">aprovado</", m: false }, { t: "b", m: true }, { t: ">.", m: false }]);
  assert.equal(B.textoTrecho(segs), "«Saque» só é permitido com KYC <«b»>aprovado</«b»>.");
});

// ---------------------------------------------------------------- lentes de qualidade (lentes.js)

const L = require("../../knowledge/viewer/lentes.js");
const AGORA = new Date("2026-01-10T00:00:00Z");
const noL = (id, extra = {}, ciclo = {}) => no(id, { ciclo: { status: "ativo", proximaRevisao: "2030-01-01T00:00:00Z", nivel: 0, validadoEm: "2026-01-09T00:00:00Z", ...ciclo }, ...extra });
const ctxL = (nos, extra = {}) => L.criarContexto(nos, { agora: AGORA, statusEfetivo: B.statusEfetivo, grau: new Map(nos.map((n) => [n.id, 1])), ...extra });
const fx = (n, lente, ctx) => L.faixa(n, lente, ctx || ctxL([n]));

test("lentes: seis lentes, tipo como padrão e id desconhecido cai no padrão", () => {
  assert.deepEqual(L.IDS, ["tipo", "confianca", "idade", "procedencia", "autor", "cobertura"]);
  assert.equal(L.PADRAO, "tipo");
  assert.equal(L.conhecida("xyz"), "tipo");
  assert.equal(L.conhecida("idade"), "idade");
  assert.equal(fx(noL("servico:a"), "tipo").id, "servico");
});

test("lentes: idade em faixas 0–7, 8–30, 31–90 e mais de 90 dias, só a última com risco", () => {
  const caso = (dias) => fx(noL("servico:a", {}, { validadoEm: new Date(AGORA.getTime() - dias * 86400000).toISOString() }), "idade");
  assert.deepEqual([0, 7, 8, 30, 31, 90, 91, 400].map((d) => caso(d).id), ["0-7", "0-7", "8-30", "8-30", "31-90", "31-90", "90+", "90+"]);
  assert.deepEqual([0, 7, 8, 30, 31, 90, 91].map((d) => caso(d).risco), [false, false, false, false, false, false, true]);
  assert.equal(caso(41).valor, "validado há 41 dias");
  assert.equal(caso(1).valor, "validado há 1 dia");
  assert.equal(caso(0).valor, "validado hoje");
  const semData = fx(noL("servico:b", {}, { validadoEm: undefined }), "idade");
  assert.equal(semData.id, "sem-data");
  assert.ok(semData.risco);
});

test("lentes: confiança combina status efetivo e nível de consolidação", () => {
  const f = (ciclo) => fx(noL("servico:a", {}, ciclo), "confianca").id;
  assert.equal(f({ nivel: 4 }), "consolidado");
  assert.equal(f({ nivel: 3 }), "consolidado");
  assert.equal(f({ nivel: 2 }), "ativo");
  assert.equal(f({ nivel: 0 }), "sem-revisao");
  assert.equal(f({ status: "suspeito", nivel: 4 }), "suspeito");
  assert.equal(f({ status: "obsoleto" }), "obsoleto");
  assert.equal(f({ proximaRevisao: "2025-12-01T00:00:00Z", nivel: 4 }), "vencido", "vencido pela data, mesmo com status ativo");
  const riscos = ["consolidado", "ativo", "sem-revisao", "vencido", "suspeito", "obsoleto"].map((id) => L.faixasDe("confianca", ctxL([])).find((x) => x.id === id).risco);
  assert.deepEqual(riscos, [false, false, false, true, true, false]);
});

test("lentes: procedência é a proporção de fontes codigo/doc entre as fontes do nó", () => {
  const f = (tipos) => fx(noL("servico:a", { fontes: tipos.map((t) => ({ tipo: t })) }), "procedencia");
  assert.equal(f(["codigo", "doc", "codigo", "doc"]).id, "alta");
  assert.equal(f(["codigo", "doc", "conversa", "pesquisa"]).id, "media");
  assert.equal(f(["codigo", "conversa", "pesquisa"]).id, "baixa");
  assert.equal(f(["conversa", "pesquisa"]).id, "nenhuma");
  assert.equal(f([]).id, "sem-fontes");
  assert.equal(f(["codigo", "doc", "conversa"]).valor, "2 de 3 fontes verificáveis (67%)");
});

test("lentes: autor usa origem, depois o último `por` do histórico, senão desconhecido", () => {
  const hist = (...por) => por.map((p, i) => ({ em: `2026-01-0${i + 1}T00:00:00Z`, por: p, nota: "x" }));
  assert.equal(L.autorDe(noL("servico:a", { origem: { atualizadoPor: "ana", criadoPor: "bia" } })), "ana");
  assert.equal(L.autorDe(noL("servico:a", { origem: { criadoPor: "bia" } })), "bia");
  assert.equal(L.autorDe(noL("servico:a", {}, { historico: hist("a", "b") })), "b");
  assert.equal(L.autorDe(noL("servico:a", {}, { historico: [{ em: "2026-01-05T00:00:00Z", por: "novo" }, { em: "2026-01-01T00:00:00Z", por: "velho" }] })), "novo", "ordena por data, não por posição");
  const sem = noL("servico:a");
  assert.equal(fx(sem, "autor").id, "desconhecido");
  assert.equal(fx(sem, "autor").valor, "autor não registrado");
});

test("lentes: autor limita a 7 cores próprias e agrupa o resto em outros", () => {
  const nos = [];
  for (let i = 0; i < 10; i++) for (let k = 0; k <= 10 - i; k++) nos.push(noL(`servico:n-${i}-${k}`, { origem: { atualizadoPor: "ag" + i } }));
  const ctx = ctxL(nos);
  assert.equal(L.MAX_AUTORES, 7);
  assert.equal(ctx.autores.length, L.MAX_AUTORES);
  assert.deepEqual(ctx.autores.slice(0, 2), ["ag0", "ag1"], "ranking por frequência");
  assert.equal(fx(nos[0], "autor", ctx).id, "autor:ag0");
  assert.equal(fx(nos[nos.length - 1], "autor", ctx).id, "outros");
  const faixas = L.faixasDe("autor", ctx);
  assert.equal(faixas.length, L.MAX_AUTORES + 2);
  assert.deepEqual(faixas.slice(-2).map((x) => x.id), ["outros", "desconhecido"]);
});

test("lentes: cobertura aponta ilhado, sem domínio, sem canvas e sem apelidos, nessa ordem de gravidade", () => {
  const completo = noL("servico:a", { dominio: "d", apelidos: ["x"] });
  const nos = [completo];
  const com = (extra, grau = 1, canvas = true) => {
    const n = noL("servico:b", extra);
    return fx(n, "cobertura", ctxL(nos, { grau: new Map([[n.id, grau]]), canvasesPorNo: canvas ? new Map([[n.id, [{}]]]) : new Map() }));
  };
  assert.equal(com({ dominio: "d", apelidos: ["x"] }).id, "completo");
  assert.equal(com({ dominio: "d", apelidos: ["x"] }).valor, "sem lacunas");
  assert.equal(com({ dominio: "d" }).id, "sem-apelidos");
  assert.equal(com({ dominio: "d", apelidos: ["x"] }, 1, false).id, "sem-canvas");
  assert.equal(com({ apelidos: ["x"] }).id, "sem-dominio");
  assert.equal(com({ dominio: "d", apelidos: ["x"] }, 0).id, "ilhado");
  assert.equal(com({}, 0, false).valor, "ilhado, sem domínio, sem canvas, sem apelidos");
  assert.deepEqual(L.faixasDe("cobertura", ctxL([])).filter((x) => x.risco).map((x) => x.id), ["ilhado", "sem-dominio"]);
});

test("lentes: toda faixa devolvida existe na lista da lente, com ordem única e chave de cor resolvível", () => {
  const T = { lente: ["#1", "#2", "#3", "#4", "#5"], status: { ativo: "a", vencido: "v", suspeito: "s", obsoleto: "o" }, dom: ["d0", "d1", "d2", "d3", "d4", "d5", "d6", "d7"], domNenhum: "dn", tipo: { servico: "ts", outro: "to" }, texto3: "t3" };
  const nos = [noL("servico:a", { origem: { atualizadoPor: "x" }, fontes: [{ tipo: "doc" }] }), noL("servico:b")];
  const ctx = ctxL(nos);
  for (const lente of L.IDS) {
    const lista = L.faixasDe(lente, ctx, nos);
    assert.equal(new Set(lista.map((x) => x.ordem)).size, lista.length, lente + ": ordem única");
    for (const n of nos) {
      const x = L.faixa(n, lente, ctx);
      assert.ok(lista.some((y) => y.id === x.id), `${lente}: faixa ${x.id} fora da lista`);
      assert.ok(L.corDaChave(x.cor, T), `${lente}: cor de ${x.id}`);
    }
  }
  assert.equal(L.corDaChave("lente:2", T), "#3");
  assert.equal(L.corDaChave("status:vencido", T), "v");
  assert.equal(L.corDaChave("sem-dominio", T), "dn");
  assert.throws(() => L.faixa(nos[0], "inexistente", ctx));
});

test("lentes: cobertura pertence a todas as lacunas do nó (ids), embora a cor siga a mais grave", () => {
  const n = noL("servico:dois", { dominio: "d" }); // sem canvas e sem apelidos
  const x = fx(n, "cobertura", ctxL([n]));
  assert.equal(x.id, "sem-canvas");
  assert.deepEqual(x.ids, ["sem-canvas", "sem-apelidos"]);
  assert.deepEqual(fx(noL("servico:ok", { dominio: "d", apelidos: ["a"] }), "cobertura", ctxL([], { canvasesPorNo: new Map([["servico:ok", [{}]]]) })).ids, ["completo"]);
  assert.deepEqual(fx(noL("servico:a"), "idade").ids, ["0-7"]);
  assert.ok(L.notaDe("cobertura").includes("lacuna mais grave"));
  assert.equal(L.notaDe("idade"), "");
});
