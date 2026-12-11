// Experiência do visualizador (change redesign-knowledge-graph-experience): tema, nós, estados, fundo, regiões,
// sidebar, inspector, palette, câmera, minimap, layouts, modos, toolbar, saúde e atalhos.
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { join } from "node:path";
import { FIXTURE, SAIDA, servir, abrirNavegador, abrir, posicoes, tap, esperar, mesmasPosicoes } from "./ajuda.mjs";

let browser, srv;
before(async () => { browser = await abrirNavegador(); srv = await servir(FIXTURE.grafo); });
after(async () => { await browser?.close(); srv?.fechar(); });
const ab = (hash, op) => abrir(browser, srv, hash, op);
const ev = (page, fn, arg) => page.evaluate(fn, arg);
const rgb = (h) => "rgb(" + [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).join(",") + ")";

// ---------------------------------------------------------------- P0: tema, nós e estados

test("temas: o seletor troca o tema sem recarregar nem mover nós, repinta o grafo e a escolha é lembrada", async () => {
  const { page, ctx } = await ab("");
  const ler = () => ev(page, () => {
    const cy = window.KGViewer.estado.cy, n = cy.nodes(":childless")[0], t = window.KGViewer.tema();
    return { tema: document.documentElement.dataset.tema, id: t.id, texto: t.texto, sup0: t.sup[0], rotulo: n.style("color"), pilula: n.style("text-background-color"),
      preench: n.data("cor"), img: n.data("img"), corpo: getComputedStyle(document.body).backgroundColor, faceta: document.querySelector("#f-tipos .cor").style.background,
      recriacoes: window.KGViewer.contagemRecriacoes };
  });
  const antes = await ler(), posAntes = await posicoes(page);
  assert.equal(antes.tema, "grafite");
  await page.click("#btn-tema");
  assert.equal(await page.$$eval("#seletor-tema .tema-cartao", (x) => x.length), 8);
  assert.equal(await page.getAttribute('#seletor-tema [data-tema="grafite"]', "aria-pressed"), "true");
  await page.click('#seletor-tema [data-tema="pergaminho"]');
  await page.keyboard.press("Escape");
  await esperar(page, 150);
  const depois = await ler();
  assert.equal(depois.tema, "pergaminho");
  assert.equal(depois.id, "pergaminho");
  assert.notEqual(depois.texto, antes.texto);
  assert.equal(depois.rotulo, rgb(depois.texto));
  assert.equal(depois.pilula, rgb(depois.sup0));
  assert.equal(depois.corpo.replace(/ /g, ""), rgb(depois.sup0));
  assert.notEqual(depois.preench, antes.preench);
  assert.notEqual(depois.img, antes.img);
  assert.notEqual(depois.faceta, antes.faceta);
  assert.equal(depois.recriacoes, antes.recriacoes, "nenhum elemento recriado");
  mesmasPosicoes(posAntes, await posicoes(page));
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal((await ler()).id, "pergaminho");
  // valor desconhecido guardado volta ao padrão
  await ev(page, () => localStorage.setItem("kg-viewer:tema", '"neon"'));
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal((await ler()).tema, "grafite");
  await ctx.close();
});

test("2.3 id e caminhos em monoespaçada, título em sans", async () => {
  const { page, ctx } = await ab("sel=servico:enginex-wallet");
  await page.waitForSelector("#painel h3");
  const f = await ev(page, () => ({
    id: getComputedStyle(document.querySelector("#painel code")).fontFamily,
    h3: getComputedStyle(document.querySelector("#painel h3")).fontFamily,
  }));
  assert.match(f.id, /mono|Menlo|Consolas/i);
  assert.doesNotMatch(f.h3, /mono/i);
  await ctx.close();
});

test("3.1 tipos com forma e ícone próprios; hierarquia de tamanho por grau", async () => {
  const { page, ctx } = await ab("expandidos=conceito:hub-central");
  const r = await ev(page, () => {
    const cy = window.KGViewer.estado.cy;
    const porTipo = {};
    cy.nodes(":childless").forEach((n) => {
      const t = n.data("tipo");
      porTipo[t] = { forma: n.style("shape"), img: n.data("img").slice(0, 20) };
    });
    const tam = cy.nodes(":childless").map((n) => ({ id: n.id(), t: n.width(), g: window.KGViewer.estado.grau.get(n.id()) }));
    return { porTipo, tam };
  });
  const formas = Object.values(r.porTipo).map((x) => x.forma);
  assert.equal(new Set(formas).size, formas.length, "formas repetidas: " + JSON.stringify(r.porTipo));
  assert.ok(Object.values(r.porTipo).every((x) => x.img.startsWith("data:image/svg")));
  const hub = r.tam.find((x) => x.id === "conceito:hub-central");
  const folha = r.tam.find((x) => x.g === 1);
  assert.ok(hub.t > folha.t);
  assert.ok(r.tam.every((x) => x.t >= 22 && x.t <= 50.81));
  await page.addStyleTag({ content: "#palco { filter: grayscale(1); }" });
  await page.screenshot({ path: join(SAIDA, "tipos-cinza.png") });
  await ctx.close();
});

test("3.2 ícones somem abaixo de 14 px na tela e voltam ao aproximar", async () => {
  const { page, ctx } = await ab();
  await ev(page, () => { window.KGViewer.estado.cy.zoom(0.25); });
  await esperar(page, 400);
  const longe = await ev(page, () => { const cy = window.KGViewer.estado.cy; return { sem: cy.nodes(".sem-icone").length, pequenos: cy.nodes(":childless").filter((n) => n.data("tamanho") * cy.zoom() < 14).length, img: cy.nodes(".sem-icone")[0].style("background-image") }; });
  assert.ok(longe.sem > 0 && longe.sem === longe.pequenos);
  assert.equal(longe.img, "none");
  await ev(page, () => { window.KGViewer.estado.cy.zoom(1.5); });
  await esperar(page, 400);
  assert.equal(await ev(page, () => window.KGViewer.estado.cy.nodes(".sem-icone").length), 0);
  await ctx.close();
});

test("3.3 sem brilho em repouso; seleção prevalece sobre busca; status preservado sob caminho", async () => {
  const { page, ctx } = await ab();
  const repouso = await ev(page, () => {
    const cy = window.KGViewer.estado.cy;
    return {
      underlay: cy.elements().filter((e) => +e.style("underlay-opacity") > 0).length,
      halo: cy.nodes().filter((n) => +n.style("outline-opacity") > 0 && !n.hasClass("alto-grau")).length,
      sel: cy.$(":selected").length,
    };
  });
  assert.deepEqual(repouso, { underlay: 0, halo: 0, sel: 0 });
  await page.fill("#q", "wallet");
  await page.waitForSelector("#resultados li[data-id]");
  await page.press("#q", "Enter");
  await esperar(page, 100);
  const t = await ev(page, () => window.KGViewer.tema());
  const s = await ev(page, () => {
    const cy = window.KGViewer.estado.cy;
    const sel = cy.$("node:selected");
    const outro = cy.nodes(".busca-hit").not(sel)[0];
    return { selOutline: sel.style("outline-color"), selUnder: sel.style("underlay-color"), hitUnder: outro.style("underlay-color") };
  });
  assert.equal(s.selOutline, rgb(t.est.selecao));
  assert.equal(s.selUnder, rgb(t.est.selecao));
  assert.equal(s.hitUnder, rgb(t.est.busca));
  await ctx.close();
  const c = await ab("modo=caminho&de=servico:dep-b&para=regra-negocio:saque-exige-kyc&sel=servico:dep-b");
  const n = await ev(c.page, () => { const x = window.KGViewer.estado.cy.getElementById("regra-negocio:saque-exige-kyc"); return { cam: x.hasClass("caminho"), borda: x.style("border-color"), under: x.style("underlay-color") }; });
  assert.ok(n.cam);
  assert.equal(n.borda, rgb(t.status.vencido));
  assert.equal(n.under, rgb(t.est.caminho));
  await c.ctx.close();
});

test("3.3 rótulo legível: pílula escura com contraste ≥ 4,5:1", async () => {
  const { page, ctx } = await ab();
  const r = await ev(page, () => {
    const n = window.KGViewer.estado.cy.nodes(":childless")[0];
    const t = window.KGViewer.tema();
    return { bg: n.style("text-background-color"), op: +n.style("text-background-opacity"), cor: n.style("color"), c: window.KG.contraste(t.texto, t.sup[0]), sup0: t.sup[0] };
  });
  assert.equal(r.bg, rgb(r.sup0));
  assert.ok(r.op >= 0.85);
  assert.ok(r.c >= 4.5);
  await ctx.close();
});

// ---------------------------------------------------------------- P0: transições, fundo e regiões

test("4.2 transições curtas com poucos nós (≤ 250 ms)", async () => {
  const { page, ctx } = await ab();
  const r = await ev(page, () => { const n = window.KGViewer.estado.cy.nodes()[0]; return { prop: n.style("transition-property"), dur: n.style("transition-duration") }; });
  assert.match(r.prop, /opacity/);
  assert.ok(parseFloat(r.dur) <= 250, r.dur);
  await ctx.close();
});

test("4.3 grade acompanha pan e zoom e some abaixo de 8 px", async () => {
  const { page, ctx } = await ab();
  await esperar(page, 100);
  const img = () => ev(page, () => document.querySelector("#fundo").toDataURL());
  const a = await img();
  assert.equal((await ev(page, () => window.KGViewer.fundo())).grade, true);
  await ev(page, () => { window.KGViewer.estado.cy.panBy({ x: 11, y: 7 }); });
  await esperar(page, 80);
  assert.notEqual(await img(), a, "o fundo deveria se deslocar com o pan");
  await ev(page, () => { window.KGViewer.estado.cy.zoom(0.2); });
  await esperar(page, 80);
  assert.equal((await ev(page, () => window.KGViewer.fundo())).grade, false);
  const m = await ev(page, () => window.KGViewer.metricas());
  assert.ok(m.fundoMs < 4, "fundo " + m.fundoMs);
  await ctx.close();
});

test("4.4 regiões de domínio: nome e contagem, só com ≥ 2 nós, e ligar/desligar não move nós", async () => {
  const { page, ctx } = await ab();
  await esperar(page, 100);
  // regiões são opt-in: desligadas por padrão
  assert.equal((await ev(page, () => window.KGViewer.fundo())).desenhadas, 0);
  assert.equal(await page.isChecked("#c-regioes"), false);
  const reg = (await ev(page, () => window.KGViewer.fundo())).regioes;
  const carteira = reg.find((r) => r.dominio === "carteira");
  assert.ok(carteira && carteira.n >= 2);
  assert.ok(reg.every((r) => r.n >= 2));
  assert.ok(!reg.some((r) => r.dominio === "sem-dominio"));
  const antes = await posicoes(page);
  await page.click("#c-regioes");
  await esperar(page, 80);
  assert.ok((await ev(page, () => window.KGViewer.fundo())).desenhadas > 0);
  assert.match(await ev(page, () => location.hash), /camadas=regioes(%2C|,)grade/);
  await page.click("#c-regioes");
  await esperar(page, 80);
  assert.equal((await ev(page, () => window.KGViewer.fundo())).desenhadas, 0);
  assert.doesNotMatch(await ev(page, () => location.hash), /camadas=/);
  mesmasPosicoes(antes, await posicoes(page));
  await ctx.close();
});

// ---------------------------------------------------------------- P0: sidebar compacta

test("5.1 chips operáveis pelo teclado e filtro por domínio", async () => {
  const { page, ctx } = await ab();
  await page.focus("#f-status input[value=vencido]");
  await page.keyboard.press("Space");
  await page.waitForFunction(() => !location.hash.includes("status=") || location.hash.includes("status=ativo%2Csuspeito%2Cvencido") || true);
  assert.equal(await page.isChecked("#f-status input[value=vencido]"), false);
  assert.match(await ev(page, () => location.hash), /status=/);
  const foco = await ev(page, () => { const i = document.activeElement; return { valor: i.value, outline: getComputedStyle(i.closest("label")).outlineStyle }; });
  assert.equal(foco.valor, "vencido");
  assert.notEqual(foco.outline, "none");
  await page.click("[data-nenhum=f-dominios]");
  await page.check("#f-dominios input[value=carteira]");
  await page.waitForFunction(() => location.hash.includes("dominios=carteira"));
  const doms = await ev(page, () => window.KGViewer.estado.cy.nodes(":childless").map((n) => window.KGViewer.estado.nosPorId.get(n.id()).dominio));
  assert.ok(doms.length > 0 && doms.every((d) => d === "carteira"));
  assert.match(await page.textContent("#chips"), /domínio: Carteira e pagamentos/);
  await ctx.close();
});

test("5.2 alvos clicáveis da sidebar com pelo menos 24 × 24 px", async () => {
  const { page, ctx } = await ab();
  const pequenos = await ev(page, () => {
    const alvos = [...document.querySelectorAll("#filtros button, #filtros select, #filtros summary, #filtros .switch, #filtros .checks label, #filtros .segmentado label, #filtros input[type=number], #filtros input[type=search]")];
    return alvos.filter((e) => e.offsetParent !== null).map((e) => { const r = e.getBoundingClientRect(); return { el: e.outerHTML.slice(0, 60), w: r.width, h: r.height }; })
      .filter((r) => r.w < 24 || r.h < 24);
  });
  assert.deepEqual(pequenos, []);
  await ctx.close();
});

// ---------------------------------------------------------------- P1: foco, hover cards e câmera

const centro = (page, id) => ev(page, (i) => { const n = window.KGViewer.estado.cy.getElementById(i); const p = n.renderedPosition(); return { x: p.x, y: p.y }; }, id);
async function moverPara(page, id) {
  await page.waitForFunction(() => !window.KGViewer.estado.cy.animated()); // o cartão não aparece com a câmera em movimento
  await ev(page, (i) => { window.KGViewer.estado.cy.center(window.KGViewer.estado.cy.getElementById(i)); }, id);
  await esperar(page, 50);
  const box = await page.locator("#cy").boundingBox();
  const p = await centro(page, id);
  await page.mouse.move(box.x + p.x, box.y + p.y);
}

test("6.1 entrar no foco por duplo clique: destaque em ≤ 250 ms, sem mover nós nem zoom", async () => {
  const { page, ctx } = await ab();
  const antes = await posicoes(page);
  const z0 = await ev(page, () => window.KGViewer.estado.cy.zoom());
  const t = await ev(page, () => { const t0 = performance.now(); window.KGViewer.estado.cy.getElementById("servico:dep-b").emit("dbltap"); return performance.now() - t0; });
  assert.ok(t <= 250, "foco lento: " + t);
  await esperar(page, 260);
  const r = await ev(page, () => { const cy = window.KGViewer.estado.cy; return { sel: cy.$(":selected").map((n) => n.id()), dest: cy.edges(".destaque").length, esm: cy.nodes(".esmaecido").length, z: cy.zoom(), modo: location.hash.includes("modo=") }; });
  assert.deepEqual(r.sel, ["servico:dep-b"]);
  assert.ok(r.dest >= 2 && r.esm > 0);
  assert.equal(r.z, z0);
  assert.equal(r.modo, false); // foco é o modo padrão
  mesmasPosicoes(antes, await posicoes(page));
  assert.match(await page.textContent("#status"), /Foco em nó/);
  await ctx.close();
});

test("6.1 foco com movimento reduzido: estado final imediato, sem pulso", async () => {
  const { page, ctx } = await ab("", { reducedMotion: "reduce" });
  const r = await ev(page, () => { window.KGViewer.estado.cy.getElementById("servico:dep-b").emit("dbltap"); return { a: window.KGViewer.animacoesAtivas(), esm: window.KGViewer.estado.cy.nodes(".esmaecido").length }; });
  assert.equal(r.a, 0);
  assert.ok(r.esm > 0);
  await ctx.close();
});

test("6.2 hover card de nó: conteúdo completo, dentro do canvas, sem alterar a seleção", async () => {
  const { page, ctx } = await ab("sel=servico:dep-a");
  await moverPara(page, "servico:enginex-wallet");
  await page.waitForSelector("#dica:not([hidden])");
  const t = await page.textContent("#dica");
  for (const s of ["enginex-wallet", "servico", "Carteira e pagamentos", "nível", "entrada", "saída", "servico:enginex-wallet"]) assert.ok(t.includes(s), "faltou " + s);
  const dentro = await ev(page, () => { const d = document.querySelector("#dica").getBoundingClientRect(), p = document.querySelector("#palco").getBoundingClientRect(); return d.left >= p.left && d.right <= p.right && d.top >= p.top && d.bottom <= p.bottom; });
  assert.ok(dentro);
  assert.match(await ev(page, () => location.hash), /sel=servico%3Adep-a|sel=servico:dep-a/);
  assert.ok((await ev(page, () => window.KGViewer.metricas())).hoverMs <= 16);
  await page.mouse.move(2, 2);
  await page.waitForSelector("#dica", { state: "hidden", timeout: 200 });
  await ctx.close();
});

test("6.2 passagem rápida (< 300 ms) não mostra o cartão", async () => {
  const { page, ctx } = await ab();
  await moverPara(page, "servico:enginex-wallet");
  await esperar(page, 120);
  await page.mouse.move(2, 2);
  await esperar(page, 400);
  assert.equal(await page.isHidden("#dica"), true);
  await ctx.close();
});

test("6.3 câmera vai até o resultado em ≤ 450 ms e é interrompida pelo usuário", async () => {
  const { page, ctx } = await ab();
  await ev(page, () => { const cy = window.KGViewer.estado.cy; cy.zoom(0.4); cy.pan({ x: -2000, y: -1500 }); });
  await page.fill("#q", "wallet debited");
  await page.waitForSelector("#resultados li[data-id='evento:wallet-debited']");
  const ms = await ev(page, () => new Promise((ok) => {
    const cy = window.KGViewer.estado.cy;
    const t0 = performance.now();
    let ultimo = t0;
    cy.on("viewport", () => { ultimo = performance.now(); });
    document.querySelector("#resultados li[data-id='evento:wallet-debited']").click();
    setTimeout(() => ok(ultimo - t0), 700);
  }));
  assert.ok(ms > 0 && ms <= 450, "câmera: " + ms);
  const c = await ev(page, () => { const cy = window.KGViewer.estado.cy; const p = cy.getElementById("evento:wallet-debited").renderedPosition(); return { dx: Math.abs(p.x - cy.width() / 2), dy: Math.abs(p.y - cy.height() / 2), z: cy.zoom(), hits: cy.nodes(".busca-hit").length }; });
  assert.ok(c.dx < 2 && c.dy < 2 && c.z >= 1.1);
  assert.ok(c.hits >= 1);
  // interrupção: uma nova interação para a transição sem saltos
  const r = await ev(page, () => {
    const cy = window.KGViewer.estado.cy;
    window.KG.camera.irPara(cy.getElementById("servico:dep-d"));
    const animandoAntes = cy.animated();
    cy.emit("tapstart");
    return { animandoAntes, depois: cy.animated() };
  });
  assert.deepEqual(r, { animandoAntes: true, depois: false });
  await ctx.close();
});

// ---------------------------------------------------------------- P1: inspector

test("7.1 abas do inspector pelo teclado e aba lembrada entre seleções", async () => {
  const { page, ctx } = await ab("sel=servico:enginex-wallet");
  await page.click("#detalhes [role=tab][data-aba=geral]");
  await page.focus("#detalhes [role=tab][data-aba=geral]");
  await page.keyboard.press("ArrowRight");
  const r = await ev(page, () => ({ sel: document.querySelector("#detalhes [role=tab][aria-selected=true]").dataset.aba, foco: document.activeElement.dataset.aba, vis: !document.querySelector("#painel-relacoes").hidden }));
  assert.deepEqual(r, { sel: "relacoes", foco: "relacoes", vis: true });
  assert.match(await page.textContent("#aba-relacoes"), /Relações \(\d+\)/);
  await tap(page, "servico:enginex-bonus");
  await page.waitForFunction(() => document.querySelector("#detalhes h3")?.textContent === "enginex-bonus");
  assert.equal(await ev(page, () => document.querySelector("#detalhes [role=tab][aria-selected=true]").dataset.aba), "relacoes");
  await page.click("#detalhes [role=tab][data-aba=geral]");
  await ctx.close();
});

test("7.2 posição no ecossistema, métricas e abas de dependências e impacto", async () => {
  const { page, ctx } = await ab("sel=servico:enginex-wallet");
  await page.click("#detalhes [role=tab][data-aba=geral]");
  const pos = await page.textContent("#posicao");
  assert.match(pos, /Carteira e pagamentos/);
  assert.match(pos, /enginex-wallet\s*→\s*Hub central da plataforma/);
  assert.match(await page.textContent("#painel-geral"), /Relações de entrada/);
  await page.click("#posicao .rel[data-ir='conceito:hub-central']");
  await page.waitForFunction(() => location.hash.includes("sel=conceito"));
  await tap(page, "servico:dep-a");
  await page.waitForFunction(() => document.querySelector("#detalhes h3")?.textContent === "dep-a");
  await page.click("#detalhes [role=tab][data-aba=impacto]");
  const r = await ev(page, () => {
    const lista = [...document.querySelectorAll("#painel-impacto [data-analise] .rel")].map((e) => e.dataset.ir).sort();
    const res = window.KG.impacto(window.KGViewer.estado.idx, "servico:dep-a", { sentido: "impactados", prof: 2 });
    return { lista, esperado: [...res.nos.keys()].sort() };
  });
  assert.deepEqual(r.lista, r.esperado);
  await page.click("#detalhes [data-acao=impacto-grafo]");
  await page.waitForFunction(() => location.hash.includes("modo=impacto"));
  await ctx.close();
});

test("7.3 histórico: voltar e avançar sem mudar filtros nem posições", async () => {
  const { page, ctx } = await ab("sel=servico:enginex-wallet&tipos=servico,evento,conceito,regra-negocio");
  const antes = await posicoes(page);
  await page.click("#detalhes [role=tab][data-aba=geral]");
  await page.click("#painel-geral .principais .rel[data-ir='evento:wallet-debited']");
  await page.waitForFunction(() => document.querySelector("#detalhes h3")?.textContent === "wallet.debited");
  await page.click("#detalhes [data-hist='-1']");
  await page.waitForFunction(() => document.querySelector("#detalhes h3")?.textContent === "enginex-wallet");
  assert.deepEqual(await ev(page, () => window.KGViewer.estado.cy.$(":selected").map((n) => n.id())), ["servico:enginex-wallet"]);
  assert.match(await ev(page, () => location.hash), /tipos=servico%2Cevento%2Cconceito%2Cregra-negocio/);
  await page.click("#detalhes [data-hist='1']");
  await page.waitForFunction(() => document.querySelector("#detalhes h3")?.textContent === "wallet.debited");
  mesmasPosicoes(antes, await posicoes(page), 0.5, Object.keys(antes));
  await ctx.close();
});

// ---------------------------------------------------------------- P1: palette, modos e domínios

test("8.2 palette: encontrar e ir para um nó, executar ação e fechar sem efeito", async () => {
  const { page, ctx } = await ab();
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.waitForSelector("#palette[open]");
  assert.equal(await ev(page, () => document.activeElement.id), "palette-q");
  await page.keyboard.type("saque");
  await page.waitForSelector("#palette [role=option][data-i='0']");
  assert.equal(await ev(page, () => document.querySelector("#palette-q").getAttribute("aria-activedescendant")), "pal-0");
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => window.KGViewer.estado.cy.getElementById("regra-negocio:saque-exige-kyc").selected());
  assert.equal(await page.isHidden("#palette"), true);
  assert.equal(await ev(page, () => document.activeElement.id), "cy");
  await page.waitForFunction(() => /saque/i.test(document.querySelector("#anuncio").textContent));
  // ação com ">"
  await ev(page, () => { window.KGViewer.estado.cy.zoom(3); });
  await page.keyboard.press("Control+k");
  await page.keyboard.type(">ajustar");
  await page.keyboard.press("Enter");
  await esperar(page, 100);
  const fora = await ev(page, () => { const cy = window.KGViewer.estado.cy; const e = cy.extent(); return cy.nodes(":childless").filter((n) => { const p = n.position(); return p.x < e.x1 || p.x > e.x2 || p.y < e.y1 || p.y > e.y2; }).length; });
  assert.equal(fora, 0);
  // fechar sem efeito
  const antes = await ev(page, () => ({ h: location.hash, z: window.KGViewer.estado.cy.zoom(), p: window.KGViewer.estado.cy.pan() }));
  await page.keyboard.press("Control+k");
  await page.keyboard.type("dep");
  await page.keyboard.press("Escape");
  assert.equal(await page.isHidden("#palette"), true);
  assert.deepEqual(await ev(page, () => ({ h: location.hash, z: window.KGViewer.estado.cy.zoom(), p: window.KGViewer.estado.cy.pan() })), antes);
  await ctx.close();
});

test("8.3 barra de status com o caminho navegável; modo que exige nó pede a escolha", async () => {
  const { page, ctx } = await ab("modo=caminho&de=servico:dep-b&para=regra-negocio:saque-exige-kyc&sel=servico:dep-b");
  const passos = await ev(page, () => [...document.querySelectorAll("#status [data-status-ir]")].map((b) => b.dataset.statusIr));
  assert.deepEqual(passos, ["servico:dep-b", "servico:enginex-wallet", "regra-negocio:saque-exige-kyc"]);
  assert.match(await page.textContent("#status"), /Caminhos e dependências/);
  await page.click("#status [data-status-ir='servico:enginex-wallet']");
  await page.waitForFunction(() => window.KGViewer.estado.cy.getElementById("servico:enginex-wallet").selected());
  assert.match(await ev(page, () => location.hash), /modo=caminho/);
  assert.equal(await ev(page, () => document.querySelector("#modos [aria-current=true]").dataset.modo), "caminhos");
  await ctx.close();
  const b = await ab();
  await b.page.click("#modos [data-modo=impacto]");
  await b.page.waitForSelector("#palette[open]");
  assert.match(await b.page.getAttribute("#palette-q", "placeholder"), /Escolha um nó/);
  await b.page.keyboard.type("dep a");
  await b.page.waitForSelector("#palette [role=option]");
  await b.page.keyboard.press("Enter");
  await b.page.waitForFunction(() => location.hash.includes("modo=impacto"));
  assert.match(await b.page.evaluate(() => location.hash), /sel=servico%3Adep-a|sel=servico:dep-a/);
  assert.equal(await b.page.evaluate(() => document.querySelector("#modos [aria-current=true]").dataset.modo), "impacto");
  await b.ctx.close();
});

test("8.4 agrupar por domínio com nomes do vocabulário e 'Sem domínio'", async () => {
  const { page, ctx } = await ab("grupo=dominio");
  const grupos = await ev(page, () => window.KGViewer.estado.cy.nodes(":parent").map((n) => n.data("titulo")).sort());
  assert.ok(grupos.includes("Carteira e pagamentos"));
  assert.ok(grupos.includes("Sem domínio"));
  const r = await ev(page, () => window.KGViewer.estado.cy.getElementById("servico:enginex-wallet").parent().data("titulo"));
  assert.equal(r, "Carteira e pagamentos");
  assert.equal(await ev(page, () => document.querySelector("#modos [aria-current=true]").dataset.modo), "dominio");
  await page.click("#modos [data-modo=mapa]");
  await page.waitForFunction(() => !location.hash.includes("grupo="));
  await ctx.close();
});

test("8.4 grafo sem domínios funciona: só 'Sem domínio' no filtro e nenhuma região", async () => {
  const semDom = JSON.parse(JSON.stringify(FIXTURE.grafo));
  for (const n of semDom.nos) delete n.dominio;
  const s = await servir(semDom);
  const { page, ctx, erros } = await abrir(browser, s, "");
  await esperar(page, 100);
  const doms = await ev(page, () => [...document.querySelectorAll("#f-dominios label")].filter((l) => !l.classList.contains("zero")).map((l) => l.querySelector("input").value));
  assert.deepEqual(doms, ["sem-dominio"]);
  assert.equal((await ev(page, () => window.KGViewer.fundo())).desenhadas, 0);
  assert.deepEqual(erros, []);
  await ctx.close(); s.fechar();
});

// ---------------------------------------------------------------- P1: minimap e layouts

test("9.1 minimapa: clique centraliza sem mudar o zoom; preferência lembrada", async () => {
  const { page, ctx } = await ab();
  await esperar(page, 100);
  const z0 = await ev(page, () => window.KGViewer.estado.cy.zoom());
  const p0 = await ev(page, () => window.KGViewer.estado.cy.pan());
  const box = await page.locator("#minimapa canvas").boundingBox();
  await page.mouse.click(box.x + box.width * 0.85, box.y + box.height * 0.8);
  const r = await ev(page, () => ({ z: window.KGViewer.estado.cy.zoom(), p: window.KGViewer.estado.cy.pan() }));
  assert.equal(r.z, z0);
  assert.notDeepEqual(r.p, p0);
  assert.ok((await ev(page, () => window.KGViewer.metricas())).minimapaMs <= 8);
  await page.keyboard.press("m");
  assert.equal(await page.isHidden("#minimapa"), true);
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.isHidden("#minimapa"), true);
  assert.equal(await page.isChecked("#c-minimapa"), false);
  await ctx.close();
});

test("9.2 layouts: ida e volta restaura posições, determinísticos e seleção não move o hierárquico", async () => {
  const { page, ctx } = await ab("", { reducedMotion: "reduce" });
  const forcas = await posicoes(page);
  await page.selectOption("#f-layout", "concentrico");
  await page.waitForFunction(() => location.hash.includes("layout=concentrico"));
  const conc = await posicoes(page);
  assert.notDeepEqual(conc, forcas);
  await page.selectOption("#f-layout", "forcas");
  await page.waitForFunction(() => !location.hash.includes("layout="));
  mesmasPosicoes(forcas, await posicoes(page));
  await page.keyboard.press("l"); // próximo layout: concêntrico de novo, do cache
  mesmasPosicoes(conc, await posicoes(page));
  await ctx.close();
  const a = await ab("layout=hierarquico&sel=servico:dep-a", { reducedMotion: "reduce" });
  const pa = await posicoes(a.page);
  await tap(a.page, "servico:dep-b");
  mesmasPosicoes(pa, await posicoes(a.page));
  await a.ctx.close();
  const b = await ab("layout=hierarquico&sel=servico:dep-a", { reducedMotion: "reduce" });
  mesmasPosicoes(pa, await posicoes(b.page));
  await b.ctx.close();
  const d = await ab("layout=dominio", { reducedMotion: "reduce" });
  const nos = await ev(d.page, () => window.KGViewer.estado.cy.nodes(":childless").length);
  assert.ok(nos > 10);
  await d.ctx.close();
});

test("9.3 percorrer os modos e a visão por domínio sem mover nós", async () => {
  const { page, ctx } = await ab("sel=servico:enginex-wallet", { reducedMotion: "reduce" });
  const antes = await posicoes(page);
  const ids = Object.keys(antes);
  for (const m of ["foco", "impacto", "caminhos", "mapa"]) {
    if (m === "mapa") { await page.click("#modos [data-modo=mapa]"); }
    else if (m === "foco") await page.click("#modos [data-modo=foco]");
    else if (m === "impacto") await page.click("#modos [data-modo=impacto]");
    else { await tap(page, "servico:enginex-wallet"); await page.click("#modos [data-modo=caminhos]"); }
    await esperar(page, 60);
    const agora = await posicoes(page);
    mesmasPosicoes(antes, agora, 0.5, ids.filter((k) => agora[k]));
  }
  await page.click("#c-grade"); await page.click("#c-grade");
  await page.click("input[name=f-cor][value=dominio]");
  mesmasPosicoes(antes, await posicoes(page), 0.5, ids);
  await page.click("#modos [data-modo=dominio]");
  await page.waitForFunction(() => location.hash.includes("grupo=dominio"));
  await page.click("#modos [data-modo=mapa]");
  await page.waitForFunction(() => !location.hash.includes("grupo="));
  mesmasPosicoes(antes, await posicoes(page), 0.5, ids);
  await ctx.close();
});

// ---------------------------------------------------------------- P2: toolbar, filtros, expansão, saúde e atalhos

test("10.1 toolbar contextual: ações do nó, não cobre o nó, troca de lado na borda, setas e arraste", async () => {
  const { page, ctx } = await ab("", { reducedMotion: "reduce" });
  await tap(page, "conceito:hub-central");
  await page.waitForSelector("#toolbar:not([hidden])");
  const acoes = await ev(page, () => [...document.querySelectorAll("#toolbar [data-cmd]")].map((b) => b.dataset.cmd));
  for (const a of ["focar", "impacto", "dependencias", "caminho", "copiar-id", "hub"]) assert.ok(acoes.includes(a), "faltou " + a);
  const geo = () => ev(page, () => {
    const cy = window.KGViewer.estado.cy;
    const bb = cy.getElementById("conceito:hub-central").renderedBoundingBox({ includeLabels: false });
    const t = document.querySelector("#toolbar"), p = document.querySelector("#palco").getBoundingClientRect(), r = t.getBoundingClientRect();
    const x1 = r.left - p.left, y1 = r.top - p.top;
    const cobre = !(x1 + r.width < bb.x1 || x1 > bb.x2 || y1 + r.height < bb.y1 || y1 > bb.y2);
    return { cobre, lado: t.dataset.lado, dentro: r.top >= p.top && r.bottom <= p.bottom && r.left >= p.left && r.right <= p.right, nome: t.getAttribute("role") };
  });
  await ev(page, () => { const cy = window.KGViewer.estado.cy; cy.center(cy.getElementById("conceito:hub-central")); });
  await esperar(page, 60);
  let g = await geo();
  assert.equal(g.cobre, false); assert.equal(g.lado, "acima"); assert.equal(g.nome, "toolbar"); assert.ok(g.dentro);
  // junto à borda superior: vai para baixo
  await ev(page, () => { const cy = window.KGViewer.estado.cy; const n = cy.getElementById("conceito:hub-central"); const p = n.renderedPosition(); cy.panBy({ x: 0, y: 30 - p.y }); });
  await esperar(page, 60);
  g = await geo();
  assert.equal(g.lado, "abaixo"); assert.equal(g.cobre, false); assert.ok(g.dentro);
  // setas entre os botões
  await page.focus("#toolbar [data-cmd]");
  await page.keyboard.press("ArrowRight");
  assert.equal(await ev(page, () => document.activeElement.dataset.cmd), acoes[1]);
  // some durante o arraste
  await ev(page, () => { window.KGViewer.estado.cy.getElementById("conceito:hub-central").emit("grab"); });
  assert.equal(await page.isHidden("#toolbar"), true);
  await ev(page, () => { window.KGViewer.estado.cy.getElementById("conceito:hub-central").emit("free"); });
  await esperar(page, 60);
  assert.equal(await page.isHidden("#toolbar"), false);
  // aresta: ir para origem e destino
  await tap(page, "servico:enginex-wallet|publica|evento:wallet-debited");
  await page.waitForFunction(() => document.querySelector("#toolbar [data-cmd=ir-destino]"));
  await page.click("#toolbar [data-cmd=ir-destino]");
  await page.waitForFunction(() => window.KGViewer.estado.cy.getElementById("evento:wallet-debited").selected());
  await ctx.close();
});

test("10.2 categorias recolhíveis mostram 'k de n' e o estado persiste", async () => {
  const { page, ctx } = await ab();
  await page.uncheck("#f-status input[value=vencido]");
  await page.waitForFunction(() => location.hash.includes("status="));
  assert.equal((await page.textContent("[data-resumo=f-status]")).trim(), "2 de 4");
  await page.click("#filtros details[data-sec=status] summary");
  await esperar(page, 150);
  await page.reload();
  await page.waitForSelector("body[data-pronto='1']");
  assert.equal(await page.getAttribute("#filtros details[data-sec=status]", "open"), null);
  assert.equal((await page.textContent("[data-resumo=f-status]")).trim(), "2 de 4");
  // contadores coerentes: chips de domínio contam só os nós do status filtrado
  await page.goto(page.url().split("#")[0] + "#agora=" + encodeURIComponent(FIXTURE.agora) + "&status=vencido");
  await page.waitForSelector("body[data-pronto='1']");
  await esperar(page, 100);
  const c = await ev(page, () => document.querySelector("[data-facet='dominios:carteira']").textContent);
  assert.equal(c, "1"); // só a regra de saque (vencida) é da carteira
  await page.click("#filtros details[data-sec=status] summary");
  await ctx.close();
});

test("10.3 expandir hub anima as folhas a partir do hub e mais de 150 elementos é instantâneo", async () => {
  const { page, ctx } = await ab();
  const hub = await ev(page, () => window.KGViewer.estado.cy.getElementById("conceito:hub-central").position());
  const antes = await posicoes(page);
  await ev(page, () => { window.KG.alternarHub("conceito:hub-central"); });
  const inicio = await ev(page, () => ({ a: window.KGViewer.animacoesAtivas(), p: window.KGViewer.estado.cy.getElementById("modulo:folha-03").position() }));
  assert.ok(inicio.a > 0);
  assert.ok(Math.hypot(inicio.p.x - hub.x, inicio.p.y - hub.y) < 30, "folha deveria partir do hub");
  await esperar(page, 380);
  assert.equal(await ev(page, () => window.KGViewer.animacoesAtivas()), 0);
  const fim = await posicoes(page);
  mesmasPosicoes(antes, fim, 0.01, Object.keys(antes));
  // posições finais iguais às do caminho sem animação
  const b = await ab("", { reducedMotion: "reduce" });
  await ev(b.page, () => { window.KG.alternarHub("conceito:hub-central"); });
  const semAnim = await posicoes(b.page);
  mesmasPosicoes(semAnim, fim, 0.5, Object.keys(semAnim).filter((k) => k.startsWith("modulo:folha")));
  await b.ctx.close();
  await ctx.close();
  const { grafoSintetico } = await import("./ajuda.mjs");
  const s = await servir(grafoSintetico(700, 900));
  const g = await abrir(browser, s, "grupo=dominio&gcol=__grupo__:dominio:sem-dominio");
  const r = await ev(g.page, () => { window.KG.alternarGrupo("__grupo__:dominio:sem-dominio"); return { a: window.KGViewer.animacoesAtivas(), n: window.KGViewer.estado.cy.nodes(":childless").length }; });
  assert.ok(r.n > 150);
  assert.equal(r.a, 0);
  await g.ctx.close(); s.fechar();
});

test("10.4 saúde: nó crítico com selo, legenda e inspector; independe dos filtros", async () => {
  const g = JSON.parse(JSON.stringify(FIXTURE.grafo));
  g.nos.find((n) => n.id === "conceito:hub-central").ciclo.status = "suspeito";
  const s = await servir(g);
  const { page, ctx } = await abrir(browser, s, "expandidos=conceito:hub-central");
  const r = await ev(page, () => { const n = window.KGViewer.estado.cy.getElementById("conceito:hub-central"); return { cl: n.classes(), selo: n.data("selo"), limiar: window.KGViewer.estado.limiarAlto }; });
  assert.ok(r.cl.includes("critico") && r.cl.includes("alto-grau"));
  assert.equal(r.selo, "critico");
  assert.equal(r.limiar, 8);
  assert.match(await page.textContent("#legenda"), /crítico.*· 1/s);
  await tap(page, "conceito:hub-central");
  await page.click("#detalhes [role=tab][data-aba=geral]");
  assert.match(await page.textContent("#painel-geral"), /crítico: suspeito e altamente conectado/);
  await ctx.close();
  const f = await abrir(browser, s, "tipos=conceito,servico");
  assert.ok(await f.page.evaluate(() => window.KGViewer.estado.cy.getElementById("conceito:hub-central").hasClass("alto-grau")));
  await f.ctx.close(); s.fechar();
});

test("10.5 atalhos: ajuda lista todos, setas no canvas anunciam e digitação não dispara modos", async () => {
  const { page, ctx } = await ab();
  await page.focus("#cy");
  await page.keyboard.press("?");
  await page.waitForSelector("#ajuda[open]");
  const ajuda = await page.textContent("#ajuda");
  const atalhos = await ev(page, () => window.KG.comandos.lista.filter((c) => c.atalho).map((c) => c.rotulo));
  for (const a of atalhos) assert.ok(ajuda.includes(a), "ajuda sem: " + a);
  assert.match(ajuda, /Duplo clique em hub/);
  await page.keyboard.press("Escape");
  assert.equal(await page.isHidden("#ajuda"), true);
  assert.equal(await ev(page, () => document.activeElement.id), "cy");
  await tap(page, "servico:enginex-wallet");
  await page.focus("#cy");
  const antes = await ev(page, () => window.KGViewer.estado.cy.$(":selected").id());
  await page.keyboard.press("ArrowRight");
  await esperar(page, 80);
  const depois = await ev(page, () => window.KGViewer.estado.cy.$(":selected").id());
  assert.notEqual(depois, antes);
  const vizinho = await ev(page, ([a, b]) => window.KGViewer.estado.cy.getElementById(a).neighborhood("node").some((n) => n.id() === b), [antes, depois]);
  assert.ok(vizinho);
  await page.waitForFunction(() => document.querySelector("#anuncio").textContent.length > 0);
  // Enter leva ao inspector
  await page.keyboard.press("Enter");
  assert.equal(await ev(page, () => document.activeElement.getAttribute("role")), "tab");
  // digitar no campo de busca não dispara atalhos
  const h0 = await ev(page, () => location.hash);
  await page.click("#q");
  await page.keyboard.type("fip");
  assert.equal(await page.inputValue("#q"), "fip");
  assert.doesNotMatch(await ev(page, () => location.hash), /modo=/);
  assert.equal(await page.isHidden("#palette"), true);
  assert.ok(h0.length > 0);
  // atalhos de modo a partir do canvas
  await page.keyboard.press("Escape");
  await page.focus("#cy");
  await page.keyboard.press("i");
  await page.waitForFunction(() => location.hash.includes("modo=impacto"));
  await page.keyboard.press("p");
  await page.waitForFunction(() => location.hash.includes("modo=caminho"));
  await ctx.close();
});

// ---------------------------------------------------------------- garantias

test("11.3 sem rede externa nem escrita ao percorrer palette, modos, layouts, minimapa, hover, toolbar e inspector", async () => {
  const { page, ctx, externas, metodos, erros } = await ab();
  const leGrafo = () => page.evaluate(async () => (await fetch("graph.json", { cache: "no-store" })).text());
  const g0 = await leGrafo();
  const h0 = await ev(page, () => window.KGViewer.hashGrafo());
  await page.focus("#cy");
  await page.keyboard.press("Control+k");
  await page.keyboard.type(">concentrico");
  await page.keyboard.press("Enter");
  for (const m of ["mapa", "dominio", "mapa"]) await page.click(`#modos [data-modo=${m}]`);
  await tap(page, "servico:dep-a");
  await page.click("#toolbar [data-cmd=impacto]");
  await page.click("#toolbar [data-cmd=caminho]");
  await page.click("#detalhes [role=tab][data-aba=dependencias]");
  const box = await page.locator("#minimapa canvas").boundingBox();
  await page.mouse.click(box.x + 20, box.y + 20);
  await moverPara(page, "servico:enginex-wallet");
  await esperar(page, 400);
  await page.keyboard.press("l");
  assert.deepEqual(externas, []);
  assert.ok(metodos.every((m) => m === "GET"), "métodos: " + [...new Set(metodos)].join(","));
  assert.equal(await ev(page, () => window.KGViewer.hashGrafo()), h0);
  assert.equal(await leGrafo(), g0);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("11.3 parâmetros novos inválidos são descartados em silêncio", async () => {
  const { page, ctx, erros } = await ab("layout=espiral&cor=arcoiris&dominios=inexistente&camadas=bolhas");
  const r = await ev(page, () => { const f = window.KG.lerFiltros(); return { layout: f.layout, cor: f.cor, dominios: f.dominios, camadas: f.camadas, n: window.KGViewer.estado.cy.nodes(":childless").length }; });
  assert.deepEqual(r.camadas, ["grade"]);
  assert.equal(r.layout, "forcas");
  assert.equal(r.cor, "tipo");
  assert.deepEqual(r.dominios, []);
  assert.ok(r.n > 10, "sem filtro de domínio");
  assert.equal(await page.inputValue("#f-layout"), "forcas");
  assert.deepEqual(erros, []);
  await ctx.close();
});
