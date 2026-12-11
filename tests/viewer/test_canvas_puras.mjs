// Funções puras do leitor de canvases e tokens dos temas (spec conhecimento-canvas/leitor e destaques-semanticos).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { createRequire } from "node:module";
import { RAIZ } from "./ajuda.mjs";

const require = createRequire(import.meta.url);
const V = join(RAIZ, "knowledge", "viewer");
const C = require(join(V, "leitor", "composicao.js"));
const L = require(join(V, "leitor", "leitura.js"));
const S = require(join(V, "leitor", "semantica.js"));
const tema = require(join(V, "tema.js"));

test("composição: sem órfão, cabe na largura e 1 coluna em tela estreita", () => {
  assert.equal(C.colunas(4, 720, 220), 2);
  assert.equal(C.colunas(3, 720, 220), 3);
  assert.equal(C.colunas(4, 288, 220), 1);
  assert.equal(C.colunas(5, 1100, 220), 3);
  assert.equal(C.colunas(7, 1100, 220), 4);
  assert.equal(C.colunas(6, 1100, 220), 3);
  assert.equal(C.colunas(1, 1100, 220), 1);
  assert.equal(C.colunas(9, 2000, 220, 4), 3);
});

const DOC = { titulo: "T", descricao: "d", secoes: [{ id: "a", titulo: "A" }, { id: "b", titulo: "B", lead: "l" }, { id: "c", titulo: "C" }] };

test("leitura única: URL nova, legado convertido, documento, seção inválida e continuar", () => {
  // URL nova
  const r = L.resolver(DOC, { secao: "b", foco: "1" });
  assert.deepEqual([r.secao, r.indice, r.total, r.foco, r.indiceAberto, r.reescrever, r.continuar], ["b", 1, 3, true, false, null, null]);
  assert.equal(L.resolver(DOC, {}).foco, false, "padrão: documento contínuo");
  // legado na URL: reescrito na forma nova, preservando as demais chaves
  const g = L.resolver(DOC, { c: "x", perfil: "guiado", secao: "b", agora: "t" });
  assert.equal(g.foco, true);
  assert.equal(g.reescrever, "#c=x&secao=b&foco=1&agora=t");
  const v = L.resolver(DOC, { c: "x", perfil: "visao-geral" });
  assert.deepEqual([v.foco, v.indiceAberto, v.reescrever], [false, true, "#c=x"]);
  assert.deepEqual([L.resolver(DOC, { perfil: "explorar" }).foco, L.resolver(DOC, { perfil: "explorar" }).indiceAberto], [false, false]);
  assert.equal(L.resolver(DOC, { perfil: "xx" }).foco, false, "perfil desconhecido cai no padrão");
  // documento: foco novo e perfil legado; URL prevalece
  assert.equal(L.resolver({ ...DOC, apresentacao: { foco: true } }, {}).foco, true);
  assert.equal(L.resolver({ ...DOC, apresentacao: { perfil: "guiado" } }, {}).foco, true);
  assert.equal(L.resolver({ ...DOC, apresentacao: { perfil: "visao-geral" } }, {}).indiceAberto, true);
  assert.equal(L.resolver({ ...DOC, apresentacao: { foco: true } }, { foco: "0" }).foco, false);
  // seção inválida usa a primeira; continuar só sem secao na URL e se a lembrada não for a primeira
  assert.equal(L.resolver(DOC, { secao: "zz" }).secao, "a");
  assert.equal(L.resolver(DOC, {}, { ultima: "c" }).continuar, "c");
  assert.equal(L.resolver(DOC, { secao: "b" }, { ultima: "c" }).continuar, null);
  assert.equal(L.resolver(DOC, {}, { ultima: "a" }).continuar, null);
  assert.equal(L.resolver(DOC, {}, { ultima: "sumiu" }).continuar, null);
  // sem seções: sem foco nem índice
  const so = L.resolver({ titulo: "Só", blocos: [], apresentacao: { foco: true } }, { foco: "1" });
  assert.deepEqual([so.foco, so.temSecoes, so.total], [false, false, 1]);
  assert.deepEqual(L.vizinhas(DOC, "b"), { posicao: 2, total: 3, anterior: "a", proxima: "c" });
  assert.deepEqual(L.vizinhas({ titulo: "Só" }, "documento"), { posicao: 1, total: 1, anterior: null, proxima: null });
  // hash: escreve foco=1, nunca perfil
  assert.equal(L.montarHash({ c: "x", secao: "b", foco: true, perfil: "guiado" }), "#c=x&secao=b&foco=1");
  assert.equal(L.montarHash({ c: "x", foco: false }), "#c=x");
  assert.deepEqual(L.lerHash("#c=x&perfil=guiado&foco=1&lixo=1"), { c: "x", foco: "1", perfil: "guiado" });
});

test("destaques: frase mais longa, limites de palavra, acentos e índices do texto original", () => {
  const p = S.preparar([{ texto: "saque", papel: "conceito" }, { texto: "saque pendente", papel: "risco" },
    { texto: "kyc", papel: "conceito" }, { texto: "Validação", papel: "mecanismo" }, { texto: "x", papel: "risco" }]);
  assert.equal(p.length, 4);
  const t = "Um saque pendente bloqueia; kycStatus e KYC. VALIDACAO feita.";
  const a = S.encontrar(t, p);
  assert.deepEqual(a.map((x) => [t.slice(x.inicio, x.fim), x.papel]),
    [["saque pendente", "risco"], ["KYC", "conceito"], ["VALIDACAO", "mecanismo"]]);
  const u = "Ação: validação.";
  assert.deepEqual(S.encontrar(u, S.preparar([{ texto: "validacao", papel: "conceito" }])).map((x) => u.slice(x.inicio, x.fim)), ["validação"]);
  assert.deepEqual(S.encontrar("", p), []);
});

test("temas: cores só nos blocos de tokens e contraste AA em todos os temas", () => {
  const css = readFileSync(join(V, "canvas.css"), "utf8");
  const fim = css.indexOf("\n* {");
  const tokens = css.slice(0, fim), resto = css.slice(fim);
  assert.doesNotMatch(resto.replace(/\/\*[\s\S]*?\*\//g, ""), /#[0-9a-fA-F]{3,8}\b|rgba?\(/, "cor literal fora dos tokens");
  const ler = (s) => Object.fromEntries([...s.matchAll(/(--[a-z0-9-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
  // um bloco por tema: `:root[data-tema="x"], :root [data-tema="x"] { … }`; os demais herdam do grafite o que não redefinem
  const temas = Object.fromEntries([...tokens.matchAll(/:root\[data-tema="([a-z-]+)"\],[^{]*\{([^}]*)\}/g)].map((m) => [m[1], ler(m[2])]));
  assert.deepEqual(Object.keys(temas), ["grafite", "papel", "forja", "ultravioleta", "acido", "pergaminho", "algodao-doce", "maresia"]);
  const cores = Object.keys(temas.papel);
  for (const n of Object.keys(temas)) {
    assert.deepEqual(Object.keys(temas[n]).filter((k) => /^--(sup|borda|texto|acento|foco|st|ok|info|atencao|perigo|papel|proc|cod|tipo|sombra)/.test(k)),
      cores, n + ": redefine todos os tokens de cor");
    temas[n] = { ...temas.grafite, ...temas[n] };
  }
  const pares = [["--texto", "--sup-0"], ["--texto", "--sup-1"], ["--texto-2", "--sup-1"], ["--texto-3", "--sup-1"], ["--texto-3", "--sup-2"],
    ["--acento", "--sup-1"], ["--acento", "--sup-0"], ["--texto", "--acento-fundo"], ["--st-vencido", "--sup-1"], ["--st-suspeito", "--sup-1"],
    ["--texto", "--atencao-fundo"], ["--texto", "--perigo-fundo"], ["--texto", "--ok-fundo"], ["--texto", "--info-fundo"],
    ["--texto-2", "--atencao-fundo"], ["--atencao", "--sup-0"], ["--ok", "--sup-1"], ["--perigo", "--sup-1"],
    ["--texto", "--papel-fundo-risco"], ["--texto", "--papel-fundo-conceito"], ["--texto", "--papel-fundo-conclusao"],
    ["--cod-comentario", "--sup-1"], ["--cod-chave", "--sup-1"], ["--cod-texto", "--sup-1"], ["--cod-numero", "--sup-1"],
    ["--proc-hipotetico", "--sup-1"], ["--proc-inferido", "--sup-1"], ["--proc-verificado", "--sup-1"], ["--tipo-servico", "--sup-1"]];
  const falhas = [];
  for (const [nome, t] of Object.entries(temas)) {
    for (const [f, b] of pares) {
      const c = tema.contraste(t[f], t[b]);
      if (!(c >= 4.5)) falhas.push(`${nome}: ${f} sobre ${b} = ${c.toFixed(2)}`);
    }
  }
  assert.deepEqual(falhas, []);
});

const LY = require(join(V, "leitor", "layout.js"));
const RE = require(join(V, "leitor", "roteiro-estado.js"));
const VIS = JSON.parse(readFileSync(join(RAIZ, "tests", "fixtures", "canvas", "visuais.json"), "utf8"));

test("layout: determinístico, sem sobreposição, ciclos e autoligação, LR e TB, grupos", () => {
  const nos = Array.from({ length: 14 }, (_, i) => ({ id: "n" + i, largura: 80 + (i % 4) * 30, altura: 38 + (i % 3) * 18, grupo: "g" + (i % 3) }));
  const arestas = [];
  for (let i = 0; i < 14; i++) arestas.push({ de: "n" + i, para: "n" + ((i * 3 + 1) % 14) }, { de: "n" + i, para: "n" + ((i + 5) % 14) });
  arestas.push({ de: "n2", para: "n2" });
  for (const direcao of ["LR", "TB"]) for (const distribuicao of ["camadas", "grupos"]) {
    const a = LY.layout({ nos, arestas, direcao, distribuicao });
    assert.deepEqual(LY.sobrepostos(a.posicoes), [], `${direcao} ${distribuicao}`);
    assert.equal(JSON.stringify(a), JSON.stringify(LY.layout({ nos, arestas, direcao, distribuicao })));
    assert.equal(a.arestas.length, arestas.length);
    for (const p of Object.values(a.posicoes)) assert.ok(p.x >= 0 && p.y >= 0 && p.x + p.largura <= a.largura && p.y + p.altura <= a.altura);
  }
  const lin = LY.layout({ nos: nos.slice(0, 3), arestas: [{ de: "n0", para: "n1" }, { de: "n1", para: "n2" }], direcao: "LR" });
  assert.deepEqual(lin.camadas, [["n0"], ["n1"], ["n2"]]);
  assert.ok(lin.posicoes.n0.x < lin.posicoes.n1.x && lin.posicoes.n1.x < lin.posicoes.n2.x);
  const g = LY.layout({ nos, arestas, distribuicao: "grupos" });
  assert.deepEqual(g.faixas.map((f) => f.grupo), ["g0", "g1", "g2"]);
});

test("rótulos de aresta: saem de cima dos nós e uns dos outros, dentro do desenho e de forma determinística", () => {
  // vertical estreito (celular): um nó largo bem no meio da aresta de cima e três arestas paralelas e curtas
  const nos = [{ id: "a", largura: 120, altura: 40 }, { id: "b", largura: 120, altura: 40 }, { id: "c", largura: 120, altura: 40 },
    { id: "d", largura: 120, altura: 40 }, { id: "x", largura: 200, altura: 40 }];
  const arestas = [{ de: "a", para: "b" }, { de: "a", para: "c" }, { de: "a", para: "d" }, { de: "x", para: "x" }, { de: "b", para: "x" }];
  const L = LY.layout({ nos, arestas, direcao: "TB", espacoCamada: 56 });
  const larg = [110, 110, 110, 150, 110];
  const pos = LY.posicionarRotulos(L, larg, { direcao: "TB" });
  assert.equal(JSON.stringify(pos), JSON.stringify(LY.posicionarRotulos(L, larg, { direcao: "TB" })));
  const ret = pos.map((p, k) => ({ x1: p.x - larg[k] / 2, x2: p.x + larg[k] / 2, y1: p.y - 10, y2: p.y + 10 }));
  const cobre = (a, b) => Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1) > 0 && Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1) > 0;
  const caixas = Object.values(L.posicoes).map((p) => ({ x1: p.x, x2: p.x + p.largura, y1: p.y, y2: p.y + p.altura }));
  for (const r of ret) {
    assert.ok(!caixas.some((c) => cobre(r, c)), "rótulo sobre nó: " + JSON.stringify(r));
    assert.ok(r.x1 >= 0 && r.x2 <= L.largura && r.y1 >= 0 && r.y2 <= L.altura, "dentro do desenho: " + JSON.stringify(r));
  }
  for (let i = 0; i < ret.length; i++) for (let j = i + 1; j < ret.length; j++) assert.ok(!cobre(ret[i], ret[j]), `rótulos ${i} e ${j} se cobrem`);
  // aresta sem rótulo fica sem posição
  assert.equal(LY.posicionarRotulos(L, [null, 110, null, null, null], { direcao: "TB" })[0], null);
});

test("layout com rótulos: vãos cabem o rótulo, arcos e laços contornam os nós e ficam no desenho", () => {
  const bez = (r, t) => {
    const u = 1 - t;
    const f = (k) => u * u * u * r.inicio[k] + 3 * u * u * t * r.c1[k] + 3 * u * t * t * r.c2[k] + t * t * t * r.fim[k];
    return { x: f("x"), y: f("y") };
  };
  const dentro = (p, c) => p.x > c.x + 1 && p.x < c.x + c.largura - 1 && p.y > c.y + 1 && p.y < c.y + c.altura - 1;
  // máquina de estados em linha: vizinhas, uma longa para frente, retornos e um laço, todas com rótulo
  const nos = ["a", "b", "c", "d"].map((id) => ({ id, largura: 120, altura: 44 }));
  const arestas = [{ de: "a", para: "b" }, { de: "b", para: "c" }, { de: "c", para: "d" }, { de: "a", para: "c" },
    { de: "d", para: "a" }, { de: "c", para: "b" }, { de: "b", para: "b" }];
  const rot = { largura: 190, altura: 35 };
  for (const direcao of ["LR", "TB"]) {
    const L = LY.layout({ nos, arestas, direcao, rotulos: arestas.map(() => rot) });
    assert.deepEqual(LY.sobrepostos(L.posicoes), [], direcao);
    // o vão entre camadas vizinhas cabe o rótulo inteiro (no eixo principal), com folga
    for (const v of L.vaos) assert.ok(v >= (direcao === "LR" ? rot.largura : rot.altura) + 20, `${direcao}: vão ${v}`);
    assert.deepEqual(L.arestas.map((r) => r.tipo), ["vizinha", "vizinha", "vizinha", "arco", "arco", "arco", "laco"]);
    // arcos não atravessam nós (nem os das pontas, fora das extremidades)
    const caixas = Object.values(L.posicoes);
    L.arestas.forEach((r, k) => {
      if (r.tipo !== "arco") return;
      for (let i = 1; i < 20; i++) {
        const p = bez(r, i / 20);
        assert.ok(!caixas.some((c) => dentro(p, c)), `${direcao}: aresta ${k} cruza um nó em ${JSON.stringify(p)}`);
        assert.ok(p.x >= 0 && p.y >= 0 && p.x <= L.largura && p.y <= L.altura, `${direcao}: aresta ${k} sai do desenho`);
      }
    });
    // laço e rótulos dentro do desenho e fora de cima dos nós
    for (const [, x, y] of L.arestas[6].d.match(/-?[\d.]+ -?[\d.]+/g).map((s) => [s, ...s.split(" ").map(Number)])) {
      assert.ok(x >= 0 && y >= 0, `${direcao}: laço fora do desenho`);
    }
    const pos = LY.posicionarRotulos(L, arestas.map(() => rot), { direcao });
    const ret = pos.map((p) => ({ x1: p.x - rot.largura / 2, x2: p.x + rot.largura / 2, y1: p.y - rot.altura / 2, y2: p.y + rot.altura / 2 }));
    const cobre = (a, b) => Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1) > 0 && Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1) > 0;
    for (const [k, r] of ret.entries()) {
      assert.ok(!caixas.some((c) => cobre(r, { x1: c.x, x2: c.x + c.largura, y1: c.y, y2: c.y + c.altura })), `${direcao}: rótulo ${k} sobre nó`);
    }
    for (let i = 0; i < ret.length; i++) for (let j = i + 1; j < ret.length; j++) assert.ok(!cobre(ret[i], ret[j]), `rótulos ${i} e ${j} se cobrem`);
  }
  // sem rótulos, o layout continua o de antes: todos os vãos medem espacoCamada
  assert.deepEqual(LY.layout({ nos, arestas, espacoCamada: 64 }).vaos, [64, 64, 64]);
});

test("roteiro: caminho segue os ramos e qualquer passo é reconstruído do zero", () => {
  const cena = VIS.roteiro.cenas[0];
  assert.deepEqual(RE.caminho(cena, 4), [0, 1, 2, 4]);
  assert.deepEqual(RE.caminho(cena, 3), [0, 1, 2, 3]);
  assert.equal(RE.proximo(cena, 0), 1);
  assert.equal(RE.proximo(cena, 2), null, "escolha pendente");
  assert.equal(RE.proximo(cena, 3), null, "fim do ramo");
  const s4 = RE.estadoNoPasso(VIS.roteiro, 0, 4);
  assert.ok(!s4.revelados.has("fluxo-saque:no:led"), "ramo não percorrido não revela");
  assert.equal(s4.estados.get("fluxo-saque:no:svc"), "erro");
  assert.equal(s4.anterior, 2);
  const s2 = RE.estadoNoPasso(VIS.roteiro, 0, 2);
  assert.deepEqual(s2.opcoes.map((o) => o.passo), ["p4", "p5"]);
  assert.ok(s2.foco.has("fluxo-saque:aresta:svc->kyc"));
  assert.equal(s2.explicacoes[0].procedencia, "inferido");
  assert.equal(RE.estadoNoPasso(VIS.roteiro, 0, 1).transferencias.length, 1);
  assert.deepEqual(RE.indicePasso(VIS.roteiro, "p5"), { cena: 0, passo: 4 });
});

const CORE = JSON.parse(readFileSync(join(RAIZ, "tests", "fixtures", "canvas", "coreografia.json"), "utf8"));
const NOS_CORE = CORE.blocos[1].nos.map((n) => n.id);
const ARESTAS_CORE = CORE.blocos[1].arestas.map((a) => ({ ...a, id: a.id || `${a.de}->${a.para}` }));
const vis = (st) => RE.visibilidadeDiagrama(st, "pedido", NOS_CORE, ARESTAS_CORE);

test("coreografia: visibilidade explícita, arestas suprimidas pelas extremidades e regra legada", () => {
  const s1 = RE.estadoNoPasso(CORE.roteiro, 0, 0);
  let v = vis(s1);
  assert.equal(v.nos.get("legado"), "escondido");
  assert.equal(v.arestas.get("sinc"), "escondido", "extremidade oculta suprime a aresta");
  assert.equal(v.nos.get("cli"), "visivel", "sem `revelar` na cena, nada é esmaecido");
  assert.deepEqual([...s1.transicoes.values()].map((t) => [t.alvo.no, t.visivel, t.duracao]), [["legado", false, 300]]);
  assert.equal(s1.duracaoMaxima, 400, "comentário com fade padrão");
  // q4 (ramo): api oculta; cli->api explicitamente oculta; comentário c-api já removido
  const s4 = RE.estadoNoPasso(CORE.roteiro, 0, 3);
  v = vis(s4);
  assert.equal(v.nos.get("api"), "escondido");
  assert.equal(v.arestas.get("api->fila"), "escondido");
  assert.deepEqual([...s4.comentarios.keys()], ["c-fila", "c-est"]);
  assert.deepEqual(s4.camera.get("pedido").alvos.map((a) => a.no), ["fila", "est"]);
  assert.equal(s4.animacaoCamera.get("pedido"), RE.CAMERA_PADRAO_MS);
  // q6: revelar a api não revive a aresta cli->api ocultada explicitamente
  const s6 = RE.estadoNoPasso(CORE.roteiro, 0, 5);
  assert.deepEqual(s6.caminho, [0, 1, 2, 4, 5]);
  v = vis(s6);
  assert.equal(v.nos.get("api"), "visivel");
  assert.equal(v.nos.get("fila"), "escondido", "ocultada no ramo q5 e não revelada");
  assert.equal(v.arestas.get("cli->api"), "escondido");
  assert.equal(v.arestas.get("api->fila"), "escondido", "suprimida pela fila");
  assert.equal(v.nos.get("est"), "visivel", "revelar que só desfaz ocultar não esmaece o resto");
  assert.equal(v.arestas.get("sinc"), "visivel", "aresta volta quando as duas extremidades voltam");
  assert.deepEqual(s6.camera.get("pedido"), { tudo: true }, "enquadrar-tudo ajusta o diagrama inteiro à tela");
  assert.deepEqual([...s6.comentarios.keys()], ["c-pag"]);
  assert.deepEqual(s6.comentariosSaindo, [], "remoção sem fade não anima");
  // revelação progressiva legada continua valendo quando há `revelar` de verdade na cena
  const prog = { cenas: [{ id: "x", passos: [{ id: "a", explicacao: "a", operacoes: [
    { op: "revelar", alvo: { bloco: "pedido", no: "cli" } }, { op: "ocultar", alvo: { bloco: "pedido", no: "api" } }] }] }] };
  const vp = vis(RE.estadoNoPasso(prog, 0, 0));
  assert.deepEqual([vp.nos.get("cli"), vp.nos.get("api"), vp.nos.get("est"), vp.arestas.get("cli->api")],
    ["visivel", "escondido", "esmaecido", "escondido"]);
  // fora do roteiro tudo aparece
  assert.ok([...vis(null).nos.values(), ...vis(null).arestas.values()].every((x) => x === "visivel"));
});

test("coreografia: navegação direta = caminho de predecessores; transições só do passo atual", () => {
  const s3 = RE.estadoNoPasso(CORE.roteiro, 0, 2);
  assert.deepEqual(s3.camera.get("pedido"), RE.estadoNoPasso(CORE.roteiro, 0, 1).camera.get("pedido"), "sem operação de câmera o quadro não muda");
  assert.deepEqual(s3.camera.get("pedido").comentarios.map((c) => c.id), ["c-api"], "comentários vivos no passo do enquadramento");
  assert.deepEqual(s3.comentariosSaindo.map((c) => [c.id, c.saida]), [["c-api", 500]]);
  assert.equal(s3.transicoes.size, 0);
  assert.equal(s3.comentarios.get("c-fila").entrada, 0, "sem fade, entrada instantânea");
  const s5 = RE.estadoNoPasso(CORE.roteiro, 0, 4);
  assert.equal(s5.duracaoMaxima, 2000);
  assert.equal(s5.animacaoCamera.get("pedido"), 1200);
  assert.equal(s5.comentarios.get("c-pag").entrada, 400);
  const s6 = RE.estadoNoPasso(CORE.roteiro, 0, 5);
  assert.equal(s6.comentarios.get("c-pag").entrada, 0, "comentário de passo anterior não reanima");
  assert.equal(s6.transicoes.get("pedido:no:legado").duracao, 0, "revelar sem transição é instantâneo");
  // determinismo: reconstruir do zero dá o mesmo resultado
  const serial = (st) => JSON.stringify([...vis(st).nos], null) + JSON.stringify([...st.comentarios.keys()]) + JSON.stringify([...st.camera]);
  assert.equal(serial(RE.estadoNoPasso(CORE.roteiro, 0, 3)), serial(RE.estadoNoPasso(CORE.roteiro, 0, 3)));
  // conflito no mesmo passo: a última operação vence
  const r = { cenas: [{ id: "x", passos: [{ id: "a", explicacao: "a", operacoes: [
    { op: "ocultar", alvo: { bloco: "pedido", no: "cli" }, transicao: "fade" },
    { op: "revelar", alvo: { bloco: "pedido", no: "cli" } },
    { op: "enquadrar", alvos: [{ bloco: "pedido", no: "cli" }] }, { op: "enquadrar-tudo", bloco: "pedido", duracao_ms: 0 }] }] }] };
  const sc = RE.estadoNoPasso(r, 0, 0);
  assert.equal(RE.visibilidadeDiagrama(sc, "pedido", NOS_CORE, ARESTAS_CORE).nos.get("cli"), "visivel");
  assert.deepEqual(sc.transicoes.get("pedido:no:cli"), { alvo: { bloco: "pedido", no: "cli" }, visivel: true, duracao: 0 });
  assert.deepEqual(sc.camera.get("pedido"), { tudo: true }, "a última operação de câmera vence");
  assert.equal(sc.animacaoCamera.get("pedido"), 0);
  // roteiro legado: estado idêntico ao de antes (sem visibilidade explícita além das revelações)
  const legado = RE.estadoNoPasso(VIS.roteiro, 0, 4);
  assert.ok([...legado.visibilidade.values()].every((x) => x === true));
  assert.equal(legado.duracaoMaxima, 0);
});

test("exportar vídeo: mime, nome de arquivo, ajuste sem distorção e CSS autocontido", () => {
  const V2 = require(join(V, "leitor", "exportar-video.js"));
  assert.equal(V2.escolherMime(null), null);
  assert.equal(V2.escolherMime({ isTypeSupported: () => false }), null);
  assert.equal(V2.escolherMime({ isTypeSupported: (m) => m === "video/webm" }), "video/webm");
  assert.equal(V2.escolherMime({ isTypeSupported: () => true }), "video/webm;codecs=vp9");
  assert.equal(V2.nomeArquivo("Pedido: ação/rápida?", "Cena 1"), "pedido-acao-rapida-cena-1.webm");
  assert.equal(V2.nomeArquivo("../../etc", ""), "etc.webm");
  assert.equal(V2.nomeArquivo("", null), "roteiro.webm");
  assert.ok(!V2.nomeArquivo("a".repeat(500), "b").includes("/") && V2.nomeArquivo("a".repeat(500), "b").length < 140);
  const a = V2.ajustarEm(400, 100, 1280, 720);
  assert.equal(a.escala, 3.2);
  assert.deepEqual([a.largura, a.altura, a.x, a.y], [1280, 320, 0, 200]);
  const b = V2.ajustarEm(100, 400, 1280, 720);
  assert.deepEqual([b.largura, b.altura, b.y], [180, 720, 0]);
  assert.equal(V2.ajustarEm(0, 0, 1280, 720).largura, 1280);
  const css = V2.montarCss([
    { seletor: ".dg-caixa", corpo: "fill: var(--sup-2); stroke: var(--x, #123);" },
    { seletor: "button", corpo: "color: red;" },
    { seletor: ".rt-comentario rect", corpo: "fill: var(--nao-existe);" },
  ], (n) => (n === "--sup-2" ? "#222" : ""));
  assert.equal(css, ".dg-caixa { fill: #222; stroke: #123; }\n.rt-comentario rect { fill: inherit; }");
});
