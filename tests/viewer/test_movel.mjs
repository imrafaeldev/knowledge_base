// Telas móveis xsmall e small (spec grafo-conhecimento/visualizador-movel e espaço de trabalho no celular).
import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { FIXTURE, FIX_CANVAS, AXE, HASH_AGORA, abrirNavegador, abrir, auditarAxe, servirCanvas, servir, grafoSintetico, tap } from "./ajuda.mjs";

const ler = (n) => JSON.parse(readFileSync(join(FIX_CANVAS, n + ".json"), "utf8"));
const XS = [320, 360, 479];
const SM = [480, 600, 767];
const toque = (w, h = 740) => ({ viewport: { width: w, height: h }, hasTouch: true, isMobile: true });

/** Canvas do núcleo com descrição longa e tabela de 3 colunas com links (Markdown e URL solta) para o leitor no celular. */
function docMovel() {
  const d = ler("nucleo");
  d.descricao = "Descrição longa para o celular: " + "o leitor recolhe a descrição em três linhas e oferece ler mais. ".repeat(6);
  const andar = (x) => {
    if (Array.isArray(x)) { x.forEach(andar); return; }
    if (!x || typeof x !== "object") return;
    if (x.tipo === "tabela" && x.id === "tab") {
      x.linhas = [["aprovado", 200, "[PR #12](https://github.com/exemplo/repo/pull/12)"],
        ["negado", 403, "ver https://github.com/exemplo/repositorio-com-nome-comprido/pull/987654"], ...x.linhas.slice(1)];
    }
    if (x.id === "detalhes" && Array.isArray(x.blocos)) {
      x.blocos.push({ id: "tab-curta", tipo: "tabela", legenda: "Cabe na tela", colunas: ["Projeto", "Antes", "Depois", "Redução"],
        linhas: [["wallet", 774.7, 127.6, "83,52%"], ["casino", 183.1, 66.5, "63,70%"]] });
      // código longo: linha que não cabe no celular e caminho comprido (o nome do arquivo é o que identifica)
      x.blocos.push({ id: "sql-longo", tipo: "codigo", linguagem: "sql", arquivo: "enginex-admin-ie548/migrations/094_operator_domain_approval_and_sync.up.sql",
        codigo: "ALTER TABLE admin.operator_domains ADD COLUMN association_revision bigint NOT NULL DEFAULT 1 CHECK (association_revision > 0);\nSELECT 1;" });
      x.blocos.push({ id: "md-cerca", tipo: "markdown", texto: "Comando:\n\n```\nkg canvas atualizar guia-pool-dominios-tenant --revisao 12 --revisar --com-uma-opcao-bem-comprida-que-nao-cabe\n```" });
    }
    Object.values(x).forEach(andar);
  };
  andar(d);
  return d;
}

let browser, srv, srvGrande;
before(async () => {
  browser = await abrirNavegador();
  srv = await servirCanvas(FIXTURE.grafo, [["nucleo", ler("nucleo")], ["leitura", ler("leitura")], ["vis", ler("visuais")], ["mob", docMovel()],
    ["graf", ler("graficos")]]);
  srvGrande = await servir(grafoSintetico(320, 520));
});
after(async () => { await browser?.close(); srv?.fechar(); srvGrande?.fechar(); });

const visivel = (page, sel) => page.$eval(sel, (e) => {
  const r = e.getBoundingClientRect(), cs = getComputedStyle(e);
  return cs.visibility !== "hidden" && cs.display !== "none" && r.width > 0 && r.height > 0 && r.right > 0 && r.left < innerWidth;
}).catch(() => false);
const semRolagemH = (page) => page.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1 && document.body.scrollWidth <= innerWidth + 1);
const folha = (page) => page.evaluate(() => document.body.dataset.folha);
const quadro = (page) => page.frameLocator("#leitor-quadro");
const leitorPronto = async (page) => { await quadro(page).locator("body[data-pronto='1']").waitFor(); };
const navegar = (page, qual) => page.click(`#nav-movel [data-folha=${qual}]`);

/** Controles interativos visíveis (na tela e fora de folhas fechadas) com a menor dimensão. */
const alvos = (page) => page.evaluate(() => {
  const sel = "button, a[href], input:not([type=hidden]), select, textarea, summary, [role=tab], [role=option], [role=switch]";
  const out = [];
  for (const e of document.querySelectorAll(sel)) {
    if (e.closest("[hidden], .vh, iframe, #cy, dialog:not([open])")) continue;
    const cs = getComputedStyle(e);
    if (cs.visibility === "hidden" || cs.display === "none" || +cs.opacity === 0) continue;
    const r = e.getBoundingClientRect();
    if (r.width === 0 || r.height === 0 || r.right <= 0 || r.left >= innerWidth || r.bottom <= 0 || r.top >= innerHeight) continue;
    const ancestralOculto = (() => { for (let p = e; p; p = p.parentElement) { const c = getComputedStyle(p); if (c.visibility === "hidden" || c.display === "none") return true; } return false; })();
    if (ancestralOculto) continue;
    // checkbox/radio dentro de label: o alvo é a label
    const alvo = e.matches("input[type=checkbox], input[type=radio]") && e.closest("label") ? e.closest("label") : e;
    const b = alvo.getBoundingClientRect();
    out.push({ id: alvo.id || alvo.className || alvo.tagName, tag: alvo.tagName, min: Math.round(Math.min(b.width, b.height)), w: Math.round(b.width), h: Math.round(b.height),
      txt: (alvo.textContent || alvo.getAttribute("aria-label") || "").trim().slice(0, 24) });
  }
  return out;
});

test("faixas: xsmall e small ligam o modo móvel; 768 e 1024 ficam como antes", async () => {
  for (const w of [...XS, ...SM]) {
    const { page, ctx } = await abrir(browser, srv, "", toque(w));
    assert.ok(await visivel(page, "#nav-movel"), `barra inferior em ${w}`);
    assert.ok(await visivel(page, "#btn-busca-movel"), `busca em ${w}`);
    assert.equal(await page.$eval("#previa", (p) => p.hidden), true);
    await ctx.close();
  }
  for (const w of [768, 1024]) {
    const { page, ctx } = await abrir(browser, srv, "", { viewport: { width: w, height: 800 } });
    assert.equal(await visivel(page, "#nav-movel"), false, `sem barra em ${w}`);
    assert.equal(await visivel(page, "#btn-busca-movel"), false);
    assert.equal(await page.$eval("#veu-movel", (v) => v.hidden), true);
    assert.equal(await page.evaluate(() => document.body.dataset.folha), "");
    await ctx.close();
  }
});

test("grafo primeiro: folhas fechadas mesmo com preferências de desktop abertas", async () => {
  const antes = () => localStorage.setItem("kg-viewer:paineis", JSON.stringify({ lf: 300, lp: 400, cf: false, cp: false }));
  for (const w of [360, 600]) {
    const { page, ctx } = await abrir(browser, srv, "", { ...toque(w), antes });
    assert.equal(await folha(page), "");
    assert.equal(await visivel(page, "#filtros"), false);
    assert.equal(await visivel(page, "#painel"), false);
    const larg = await page.$eval("#cy", (c) => c.getBoundingClientRect().width);
    assert.ok(larg >= w - 2, `grafo ocupa a largura: ${larg} de ${w}`);
    assert.equal(await page.$eval("#filtros", (f) => f.getAttribute("aria-hidden")), "true");
    await ctx.close();
  }
});

test("uma folha por vez: barra, véu, Escape e foco devolvido", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360));
  await navegar(page, "filtros");
  assert.equal(await folha(page), "filtros");
  await page.waitForTimeout(300);
  assert.ok(await visivel(page, "#filtros"), "filtros visível");
  assert.equal(await page.$eval("#nav-movel [data-folha=filtros]", (b) => b.getAttribute("aria-expanded")), "true");
  const w = await page.$eval("#filtros", (f) => f.getBoundingClientRect().width);
  assert.ok(Math.abs(w - 360) < 2, "xsmall: tela cheia, " + w);
  await navegar(page, "painel");
  assert.equal(await folha(page), "painel");
  await page.waitForTimeout(300);
  assert.equal(await visivel(page, "#filtros"), false, "a anterior fecha");
  assert.ok(await visivel(page, "#painel"), "painel visível");
  await page.keyboard.press("Escape");
  assert.equal(await folha(page), "");
  assert.equal(await page.evaluate(() => document.activeElement && document.activeElement.dataset.folha), "painel", "foco volta ao botão que abriu");
  await navegar(page, "filtros");
  await navegar(page, "grafo");
  assert.equal(await folha(page), "");
  assert.equal(await page.$eval("#nav-movel [data-folha=grafo]", (b) => b.getAttribute("aria-current")), "true");
  await ctx.close();
  const sm = await abrir(browser, srv, "", toque(600));
  await navegar(sm.page, "filtros");
  const ws = await sm.page.$eval("#filtros", (f) => f.getBoundingClientRect().width);
  assert.ok(ws <= 421 && ws >= 300, "small: até 420 px, " + ws);
  // véu: tocar fora da folha fecha
  await sm.page.waitForTimeout(300);
  assert.equal(await sm.page.$eval("#veu-movel", (v) => v.hidden), false);
  await sm.page.touchscreen.tap(590, 300);
  assert.equal(await folha(sm.page), "", "véu fecha a folha");
  await sm.ctx.close();
});

test("cabeçalho compacto e busca pela paleta", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360));
  const h = await page.$eval("header", (e) => e.getBoundingClientRect().height);
  assert.ok(h <= 56, "cabeçalho " + h);
  assert.equal(await visivel(page, ".busca"), false);
  assert.equal(await visivel(page, "#btn-filtros"), false);
  assert.equal(await visivel(page, ".estat"), false);
  await page.tap("#btn-busca-movel");
  await page.waitForSelector("#palette[open]");
  assert.equal(await page.evaluate(() => document.activeElement.id), "palette-q");
  const largura = await page.$eval("#palette", (d) => d.getBoundingClientRect().width);
  assert.ok(largura >= 300 && largura <= 360, "paleta " + largura);
  assert.ok(await semRolagemH(page));
  await ctx.close();
});

test("faixa de prévia ao selecionar: sem abrir folha, com Detalhes e sem cobrir o zoom", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360));
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#previa:not([hidden])");
  assert.equal(await folha(page), "");
  assert.match(await page.textContent("#previa-titulo"), /enginex-wallet/);
  assert.match(await page.textContent("#previa-meta"), /servico/);
  assert.equal(await page.$eval("#previa-canvas", (b) => b.hidden), true, "sem canvas aberto, sem atalho");
  const prev = await page.$eval("#previa", (e) => e.getBoundingClientRect().toJSON());
  const ctrl = await page.$eval("#controles", (e) => e.getBoundingClientRect().toJSON());
  const nav = await page.$eval("#nav-movel", (e) => e.getBoundingClientRect().toJSON());
  assert.ok(ctrl.bottom <= prev.top + 1, "zoom acima da prévia");
  assert.ok(prev.bottom <= nav.top + 1, "prévia acima da barra");
  assert.equal(await visivel(page, "#minimapa"), false);
  assert.equal(await visivel(page, "#status"), false);
  await page.tap("#previa-detalhes");
  assert.equal(await folha(page), "painel");
  assert.match(await page.textContent("#detalhes h3"), /enginex-wallet/);
  await navegar(page, "grafo");
  await page.evaluate(() => window.KG.limparSelecao());
  assert.equal(await page.$eval("#previa", (p) => p.hidden), true);
  await ctx.close();
});

test("ações do elemento na prévia, com rótulos; sem toolbar flutuante sobre o grafo", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360));
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#previa:not([hidden])");
  assert.equal(await visivel(page, "#toolbar"), false, "toolbar flutuante oculta no celular");
  const acoes = await page.$$eval("#previa-acoes button", (x) => x.map((b) => ({ id: b.dataset.cmd, txt: b.textContent.trim(),
    label: b.getAttribute("aria-label"), h: Math.round(b.getBoundingClientRect().height), vis: getComputedStyle(b.querySelector("span")).display })));
  assert.deepEqual(acoes.slice(0, 4).map((a) => a.txt), ["Focar", "Impacto", "Dependências", "Caminho"]);
  assert.ok(acoes.every((a) => a.vis !== "none" && a.h >= 44 && a.label), JSON.stringify(acoes));
  // a fileira rola na horizontal sem rolar a página
  assert.equal(await page.$eval("#previa-acoes", (e) => getComputedStyle(e).overflowX), "auto");
  assert.ok(await semRolagemH(page));
  await page.tap('#previa-acoes [data-cmd="impacto"]');
  await page.waitForFunction(() => location.hash.includes("modo=impacto"));
  // desktop: a toolbar flutuante continua lá
  const d = await abrir(browser, srv, "", { viewport: { width: 1440, height: 900 } });
  await tap(d.page, "servico:enginex-wallet");
  await d.page.waitForSelector("#toolbar:not([hidden])");
  assert.equal(await visivel(d.page, "#previa"), false);
  await d.ctx.close();
  await ctx.close();
});

test("grafo grande abre legível no celular, com 'Ver tudo'; desktop segue ajustando tudo", async () => {
  const { page, ctx, erros } = await abrir(browser, srvGrande, "", toque(390, 844));
  const z = await page.evaluate(() => window.KGViewer.estado.cy.zoom());
  assert.ok(z >= 0.6 - 1e-6, "zoom legível: " + z);
  await page.waitForSelector("#aviso-movel:not([hidden])");
  assert.match(await page.textContent("#aviso-movel"), /região mais conectada/);
  await page.tap("#aviso-movel .acao");
  await page.waitForTimeout(500);
  const tudo = await page.evaluate(() => {
    const cy = window.KGViewer.estado.cy, a = window.KG.movel.areaLivre(), b = cy.elements().renderedBoundingBox();
    return { z: cy.zoom(), b, a };
  });
  assert.ok(tudo.z < 0.6, "Ver tudo afasta: " + tudo.z);
  assert.ok(tudo.b.y2 <= tudo.a.y2 + 1, `nada sob a barra inferior: ${tudo.b.y2} > ${tudo.a.y2}`);
  assert.ok(tudo.b.x1 >= -1 && tudo.b.x2 <= tudo.a.x2 + 1, "cabe na largura");
  assert.equal(await page.$eval("#aviso-movel", (e) => e.hidden), true);
  assert.deepEqual(erros, []);
  await ctx.close();
  const d = await abrir(browser, srvGrande, "", { viewport: { width: 1440, height: 900 } });
  assert.ok(await d.page.evaluate(() => window.KGViewer.estado.cy.zoom()) < 0.6, "desktop ajusta tudo");
  assert.equal(await visivel(d.page, "#aviso-movel"), false);
  await d.ctx.close();
});

test("toque tolerante: perto de um nó seleciona; num aglomerado ilegível, aproxima", async () => {
  const { page, ctx } = await abrir(browser, srvGrande, "", toque(390, 844));
  // aglomerado: afasta até tudo virar ponto e toca no centro do maior hub
  await page.evaluate(() => { const cy = window.KGViewer.estado.cy; cy.stop(); cy.fit(cy.elements(), 10); });
  const z0 = await page.evaluate(() => window.KGViewer.estado.cy.zoom());
  const ponto = (id) => page.evaluate((i) => {
    const cy = window.KGViewer.estado.cy, c = document.querySelector("#cy").getBoundingClientRect();
    const n = i ? cy.getElementById(i) : cy.nodes(":childless").max((x) => x.degree()).ele;
    const p = n.renderedPosition();
    return { x: c.left + p.x, y: c.top + p.y, id: n.id(), r: n.renderedOuterWidth() / 2 };
  }, id);
  const hub = await ponto();
  await page.touchscreen.tap(hub.x + hub.r + 6, hub.y);
  await page.waitForTimeout(500);
  const z1 = await page.evaluate(() => window.KGViewer.estado.cy.zoom());
  assert.ok(z1 > z0 * 2, `aproximou: ${z0} → ${z1}`);
  // nós legíveis: tocar a até ~20 px da borda seleciona o nó mais próximo
  await page.evaluate((i) => { const cy = window.KGViewer.estado.cy; cy.stop(); cy.zoom(1.4); cy.center(cy.getElementById(i)); }, hub.id);
  await page.waitForTimeout(200);
  const alvo = await ponto(hub.id);
  const livre = await page.evaluate(({ x, y }) => {
    // um ponto a ~16 px da borda do hub, fora de qualquer nó
    const cy = window.KGViewer.estado.cy, c = document.querySelector("#cy").getBoundingClientRect();
    for (const ang of [0, 90, 180, 270, 45, 135, 225, 315]) {
      const a = ang * Math.PI / 180, n = cy.$id(window.__hub);
      const r = n.renderedOuterWidth() / 2 + 16;
      const px = x + Math.cos(a) * r, py = y + Math.sin(a) * r;
      const ocupado = cy.nodes(":childless").some((m) => { const q = m.renderedPosition(); return Math.hypot(q.x + c.left - px, q.y + c.top - py) < m.renderedOuterWidth() / 2 + 2; });
      if (!ocupado) return { x: px, y: py };
    }
    return null;
  }, await page.evaluate((a) => { window.__hub = a.id; return a; }, alvo));
  assert.ok(livre, "achou um ponto livre perto do hub");
  await page.touchscreen.tap(livre.x, livre.y);
  await page.waitForFunction((i) => decodeURIComponent(location.hash).includes("sel=" + i), hub.id);
  // longe de tudo: limpa a seleção
  await page.evaluate(() => { const cy = window.KGViewer.estado.cy; cy.stop(); cy.pan({ x: -100000, y: -100000 }); });
  await page.touchscreen.tap(195, 300);
  await page.waitForFunction(() => !location.hash.includes("sel="));
  await ctx.close();
});

test("detalhes em meia altura: grafo visível acima, nó centralizado, alça e botões", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360, 740));
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#previa:not([hidden])");
  await page.tap("#previa-detalhes");
  assert.equal(await folha(page), "painel");
  assert.equal(await page.evaluate(() => document.body.dataset.altura), "metade");
  await page.waitForTimeout(500);
  assert.equal(await page.$eval("#veu-movel", (v) => v.hidden), true, "sem véu: o grafo acima continua tocável");
  const r = await page.$eval("#painel", (p) => p.getBoundingClientRect().toJSON());
  assert.ok(r.top > 740 * 0.4 && r.top < 740 * 0.55, "topo da folha " + r.top);
  const no = await page.evaluate(() => { const cy = window.KGViewer.estado.cy, c = document.querySelector("#cy").getBoundingClientRect();
    return c.top + cy.getElementById("servico:enginex-wallet").renderedPosition().y; });
  assert.ok(no > 56 && no < r.top, `nó visível acima da folha: ${no} < ${r.top}`);
  assert.match(await page.textContent("#detalhes h3"), /enginex-wallet/);
  // cabeçalho fixo com título, expandir e fechar (44 px)
  const topo = await page.$$eval('[data-folha-topo="painel"] button:not([hidden])', (x) => x.map((b) => Math.round(Math.min(b.offsetWidth, b.offsetHeight))));
  assert.deepEqual(topo, [44, 44]);
  await page.tap('[data-folha-topo="painel"] .folha-altura');
  assert.equal(await page.evaluate(() => document.body.dataset.altura), "cheia");
  assert.equal(await page.$eval("#veu-movel", (v) => v.hidden), false);
  // tocar outro nó no grafo (meia altura) troca os detalhes sem fechar a folha
  await page.tap('[data-folha-topo="painel"] .folha-altura');
  await tap(page, "regra-negocio:saque-exige-kyc");
  assert.equal(await folha(page), "painel");
  assert.match(await page.textContent("#detalhes h3"), /saque/i);
  // tocar no vazio solta a seleção e a folha em meia altura fecha
  await page.evaluate(() => window.KG.limparSelecao());
  assert.equal(await folha(page), "");
  // arrastar a prévia para cima abre os detalhes; para baixo, solta a seleção
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#previa:not([hidden])");
  const arrastar = async (dy) => {
    const b = await page.$eval("#previa .previa-txt", (e) => e.getBoundingClientRect().toJSON());
    const x = b.left + 20, y = b.top + 10;
    await page.dispatchEvent("#previa .previa-txt", "pointerdown", { pointerId: 7, clientX: x, clientY: y, button: 0, isPrimary: true });
    for (let i = 1; i <= 5; i++) await page.dispatchEvent("#previa", "pointermove", { pointerId: 7, clientX: x, clientY: y + (dy * i) / 5 });
    await page.dispatchEvent("#previa", "pointerup", { pointerId: 7, clientX: x, clientY: y + dy });
  };
  await arrastar(-90);
  assert.equal(await folha(page), "painel");
  assert.equal(await page.evaluate(() => document.body.dataset.altura), "metade");
  await page.tap('[data-folha-topo="painel"] .folha-fechar');
  assert.equal(await folha(page), "");
  await page.waitForSelector("#previa:not([hidden])");
  await arrastar(90);
  await page.waitForFunction(() => !location.hash.includes("sel="));
  await ctx.close();
});

test("Voltar do aparelho fecha a camada de cima e não desfaz o estado do grafo", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360));
  const base = await page.evaluate(() => history.length);
  await navegar(page, "filtros");
  assert.equal(await page.evaluate(() => history.state && history.state.kgCamada), 1);
  // trocar de folha não empilha outra entrada
  await navegar(page, "painel");
  assert.equal(await page.evaluate(() => history.length), base + 1);
  // mudar o grafo com a folha aberta e voltar: a folha fecha, a seleção fica
  await page.evaluate(() => window.KG.selecionar("servico:enginex-wallet", false));
  await page.goBack();
  // com seleção, os detalhes em tela cheia descem à metade antes de fechar (como o gesto de arrastar)
  await page.waitForFunction(() => document.body.dataset.altura === "metade");
  await page.goBack();
  await page.waitForFunction(() => document.body.dataset.folha === "");
  assert.ok(decodeURIComponent(await page.evaluate(() => location.hash)).includes("sel=servico:enginex-wallet"), "seleção preservada");
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.$(":selected").id()), "servico:enginex-wallet");
  // detalhes cheios → Voltar reduz à metade → Voltar fecha
  await page.tap("#previa-detalhes");
  await page.tap('[data-folha-topo="painel"] .folha-altura');
  assert.equal(await page.evaluate(() => document.body.dataset.altura), "cheia");
  await page.goBack();
  await page.waitForFunction(() => document.body.dataset.altura === "metade");
  await page.goBack();
  await page.waitForFunction(() => document.body.dataset.folha === "");
  // paleta e menu do toque longo também fecham com Voltar
  await page.tap("#btn-busca-movel");
  await page.waitForSelector("#palette[open]");
  await page.goBack();
  await page.waitForSelector("#palette:not([open])", { state: "attached" });
  await page.evaluate(() => window.KGViewer.estado.cy.getElementById("servico:enginex-wallet").emit("taphold"));
  await page.waitForSelector("#menu-no[open]");
  await page.goBack();
  await page.waitForSelector("#menu-no:not([open])", { state: "attached" });
  // fechar pela interface consome a entrada: o Voltar seguinte não fica "morto"
  await navegar(page, "filtros");
  await page.tap('[data-folha-topo="filtros"] .folha-fechar');
  await page.waitForFunction(() => !(history.state && history.state.kgCamada));
  assert.equal(await folha(page), "");
  // o canvas embutido não cria entradas próprias: Voltar fecha a folha do canvas
  await page.evaluate(() => window.KG.espaco.abrir("nucleo"));
  await leitorPronto(page);
  await quadro(page).locator(".indice-botao").tap();
  await quadro(page).locator(".indice-lista [data-ir=detalhes]").tap();
  await page.waitForFunction(() => location.hash.includes("secao=detalhes"));
  await page.evaluate(() => window.KG.espaco.abrir("leitura"));
  await leitorPronto(page);
  assert.equal(await folha(page), "canvas");
  await page.goBack();
  await page.waitForFunction(() => document.body.dataset.folha === "");
  assert.ok((await page.evaluate(() => location.hash)).includes("c=leitura"), "o canvas segue aberto, só a folha fechou");
  await ctx.close();
});

test("trocar o hash com uma folha aberta não é confundido com o Voltar", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360));
  await navegar(page, "filtros");
  await page.evaluate(() => { location.hash = location.hash + "&sel=servico:enginex-wallet"; });
  await page.waitForFunction(() => window.KGViewer.estado.cy.$(":selected").id() === "servico:enginex-wallet");
  await page.waitForTimeout(200);
  assert.ok(decodeURIComponent(await page.evaluate(() => location.hash)).includes("sel=servico:enginex-wallet"), "o hash novo vale");
  assert.equal(await folha(page), "filtros", "a folha não fecha");
  // e o Voltar seguinte volta ao hash anterior, como numa página comum
  await page.goBack();
  await page.waitForFunction(() => !location.hash.includes("sel="));
  await ctx.close();
});

test("toque longo num nó: vibração, menu de ações com rótulos e 'Ver detalhes'", async () => {
  const { page, ctx } = await abrir(browser, srv, "", { ...toque(360), antes: () => { window.__vibrou = 0; navigator.vibrate = () => { window.__vibrou++; return true; }; } });
  await page.evaluate(() => window.KGViewer.estado.cy.getElementById("servico:enginex-wallet").emit("taphold"));
  await page.waitForSelector("#menu-no[open]");
  assert.equal(await page.evaluate(() => window.__vibrou), 1);
  assert.match(await page.textContent("#menu-no-titulo"), /enginex-wallet/);
  const itens = await page.$$eval("#menu-no-lista button", (x) => x.map((b) => ({ t: b.textContent.trim(), h: Math.round(b.getBoundingClientRect().height) })));
  assert.ok(itens.some((i) => i.t === "Focar no nó") && itens.some((i) => i.t === "Ver detalhes"), JSON.stringify(itens));
  assert.ok(itens.every((i) => i.h >= 48), "itens com 48 px");
  const r = await page.$eval("#menu-no", (d) => d.getBoundingClientRect().toJSON());
  assert.ok(Math.abs(r.bottom - 740) < 2 && Math.abs(r.width - 360) < 2, "folha de ações na base: " + JSON.stringify(r));
  assert.deepEqual(await auditarAxe(page), [], "menu");
  await page.tap('#menu-no-lista [data-menu="detalhes"]');
  assert.equal(await page.$eval("#menu-no", (d) => d.open), false);
  assert.equal(await folha(page), "painel");
  assert.equal(await page.evaluate(() => document.body.dataset.altura), "metade");
  // desktop: segurar não abre menu
  const d = await abrir(browser, srv, "", { viewport: { width: 1440, height: 900 } });
  await d.page.evaluate(() => window.KGViewer.estado.cy.getElementById("servico:enginex-wallet").emit("taphold"));
  assert.equal(await d.page.$eval("#menu-no", (x) => x.open), false);
  await d.ctx.close();
  await ctx.close();
});

test("controles do grafo enxutos: Ajustar e '⋯'; o resto abre sob demanda", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360));
  const vis = () => page.$$eval("#controles button", (x) => x.filter((b) => getComputedStyle(b).display !== "none").map((b) => b.id));
  assert.deepEqual(await vis(), ["z-ajustar", "z-mais-acoes"]);
  const h = await page.$eval("#controles", (c) => c.getBoundingClientRect().height);
  assert.ok(h < 110, "coluna curta: " + h);
  await page.tap("#z-mais-acoes");
  assert.equal(await page.$eval("#z-mais-acoes", (b) => b.getAttribute("aria-expanded")), "true");
  assert.deepEqual((await vis()).sort(), ["reorganizar", "z-ajustar", "z-centro", "z-mais", "z-mais-acoes", "z-menos", "z-reset"].sort());
  // zoom não recolhe (toques repetidos); as demais ações recolhem
  await page.tap("#z-mais");
  assert.equal(await page.$eval("#controles", (c) => c.classList.contains("expandido")), true);
  await page.tap("#z-reset");
  assert.equal(await page.$eval("#controles", (c) => c.classList.contains("expandido")), false);
  await page.tap("#z-mais-acoes");
  await page.keyboard.press("Escape");
  assert.equal(await page.$eval("#controles", (c) => c.classList.contains("expandido")), false);
  assert.equal(await page.evaluate(() => document.activeElement.id), "z-mais-acoes");
  await ctx.close();
  const d = await abrir(browser, srv, "", { viewport: { width: 1440, height: 900 } });
  assert.equal(await visivel(d.page, "#z-mais-acoes"), false);
  assert.ok(await visivel(d.page, "#z-reset"));
  await d.ctx.close();
});

test("busca no celular: campo no cabeçalho, tela cheia, Cancelar e recentes", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360, 740));
  const campo = await page.$eval("#btn-busca-movel", (b) => ({ w: b.getBoundingClientRect().width, txt: b.textContent.trim() }));
  assert.ok(campo.w >= 150, "campo largo: " + campo.w);
  assert.equal(campo.txt, "Buscar nós e canvases");
  await page.tap("#btn-busca-movel");
  await page.waitForSelector("#palette[open]");
  const r = await page.$eval("#palette", (d) => d.getBoundingClientRect().toJSON());
  assert.ok(r.height >= 700 && r.width >= 359, "tela cheia: " + JSON.stringify(r));
  assert.equal(await visivel(page, "#palette .rodape"), false, "sem dicas de teclado físico");
  assert.equal(await page.$eval("#palette-q", (i) => i.getAttribute("enterkeyhint")), "search");
  assert.ok(await visivel(page, "#palette-cancelar"));
  await page.tap("#palette-cancelar");
  assert.equal(await page.$eval("#palette", (d) => d.open), false);
  // escolher um nó pela busca o põe nos recentes da próxima busca vazia
  await page.tap("#btn-busca-movel");
  await page.fill("#palette-q", "wallet");
  await page.waitForSelector("#palette-lista [role=option]");
  await page.keyboard.press("Enter");
  await page.waitForSelector("#palette:not([open])", { state: "attached" });
  await page.tap("#btn-busca-movel");
  const secoes = await page.$$eval("#palette-lista .secao", (x) => x.map((s) => s.textContent));
  assert.equal(secoes[0], "Recentes");
  assert.match(await page.textContent("#palette-lista [role=option]"), /wallet/i);
  await ctx.close();
});

test("Explorar: cabeçalho fixo, botões das seções com 44 px e 'Ver N nós no grafo'", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360));
  await navegar(page, "filtros");
  await page.waitForTimeout(300);
  assert.match(await page.textContent('[data-folha-topo="filtros"] .folha-titulo'), /Explorar/);
  const secs = await page.$$eval("#filtros .acoes-sec button", (x) => x.filter((b) => b.offsetParent).map((b) => Math.round(b.getBoundingClientRect().height)));
  assert.ok(secs.length && secs.every((h) => h >= 44), "todos/nenhum: " + secs);
  const n = await page.evaluate(() => window.KGViewer.estado.ultima.visao.ids.length);
  assert.equal((await page.textContent("#ver-no-grafo")).trim(), `Ver ${n} nós no grafo`);
  // o rodapé fica acima da barra inferior e o cabeçalho continua visível após rolar
  const rod = await page.$eval(".folha-rodape", (e) => e.getBoundingClientRect().bottom);
  const nav = await page.$eval("#nav-movel", (e) => e.getBoundingClientRect().top);
  assert.ok(rod <= nav + 1, `rodapé acima da barra: ${rod} / ${nav}`);
  await page.$eval("#filtros", (f) => { f.scrollTop = 600; });
  const topo = await page.$eval('[data-folha-topo="filtros"]', (e) => e.getBoundingClientRect().top);
  const folhaTopo = await page.$eval("#filtros", (e) => e.getBoundingClientRect().top);
  assert.ok(Math.abs(topo - folhaTopo) <= 1, `cabeçalho fixo: ${topo} / ${folhaTopo}`);
  await page.tap("#ver-no-grafo");
  assert.equal(await folha(page), "");
  await ctx.close();
});

test("leitor no celular: descrição recolhida, tabela em cartões com links e '⋯' na barra", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "c=mob", toque(360, 740));
  await leitorPronto(page);
  const q = quadro(page);
  // barra: ações raras no "⋯"
  assert.equal(await visivel(page, "#leitor-enquadrar"), false);
  assert.equal(await visivel(page, "#leitor-avulso"), false);
  await page.tap("#leitor-mais");
  assert.deepEqual(await page.$$eval("#leitor-mais-menu [role=menuitem]", (x) => x.map((b) => b.textContent.trim())), ["Enquadrar nós no grafo", "Abrir em aba avulsa"]);
  await page.keyboard.press("Escape");
  assert.equal(await page.$eval("#leitor-mais-menu", (m) => m.hidden), true);
  // descrição: três linhas e "Ler mais"
  const desc = await q.locator("#descricao-doc").evaluate((p) => ({ h: p.clientHeight, lh: parseFloat(getComputedStyle(p).lineHeight) }));
  assert.ok(desc.h <= desc.lh * 3 + 2, "recolhida: " + JSON.stringify(desc));
  await q.locator(".descricao-mais").tap();
  assert.ok(await q.locator("#descricao-doc").evaluate((p) => p.clientHeight) > desc.h, "expandiu");
  assert.equal(await q.locator(".descricao-mais").textContent(), "Ler menos");
  // tabela de 3 colunas: cartões, rótulo da coluna, links clicáveis e encurtados
  await q.locator(".indice-botao").tap();
  await q.locator(".indice-lista [data-ir=detalhes]").tap();
  const tab = q.locator("#bloco-tab .tabela.cartoes");
  await tab.scrollIntoViewIfNeeded();
  assert.equal(await tab.locator("tr").first().evaluate((t) => getComputedStyle(t).display), "block");
  assert.equal(await tab.locator("td").first().evaluate((t) => getComputedStyle(t, "::before").content), '"HTTP"');
  // rótulo em cima do valor: o valor ganha a largura do cartão
  assert.equal(await tab.locator("td").first().evaluate((t) => getComputedStyle(t, "::before").display), "block");
  const larguras = await tab.locator("tbody tr").first().evaluate((tr) => ({ tr: tr.clientWidth, td: tr.querySelector("td").clientWidth }));
  assert.ok(larguras.td >= larguras.tr - 2, "valor com a largura toda: " + JSON.stringify(larguras));
  const links = await tab.locator("a").evaluateAll((x) => x.map((a) => ({ t: a.textContent, h: a.getAttribute("href"), alvo: a.target })));
  assert.deepEqual(links[0], { t: "PR #12", h: "https://github.com/exemplo/repo/pull/12", alvo: "_blank" });
  assert.ok(links[1].t.includes("…") && links[1].h.endsWith("/pull/987654"), JSON.stringify(links[1]));
  assert.ok(await q.locator("html").evaluate((h) => h.scrollWidth <= innerWidth + 1), "sem rolagem lateral");
  assert.ok(!(await tab.textContent()).includes("]("), "sem Markdown cru");
  // tabela de números que cabe na largura continua tabela
  const curta = q.locator("#bloco-tab-curta .tabela");
  assert.equal(await curta.evaluate((t) => t.classList.contains("cartoes")), false, "tabela que cabe não vira cartões");
  assert.equal(await curta.locator("tr").first().evaluate((t) => getComputedStyle(t).display), "table-row");
  // desktop: tabela de verdade, com os mesmos links
  const d = await abrir(browser, srv, "c=mob", { viewport: { width: 1440, height: 900 } });
  await leitorPronto(d.page);
  const qd = quadro(d.page);
  assert.equal(await qd.locator("#bloco-tab .tabela tr").first().evaluate((t) => getComputedStyle(t).display), "table-row");
  assert.equal(await qd.locator(".descricao-mais").evaluate((b) => getComputedStyle(b).display), "none");
  await d.ctx.close();
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("alvos de toque: principais com 44 px e todos com pelo menos 24 px, em cada estado", async () => {
  const principais = /nav-movel|btn-busca|previa|controles|canvas-item|modos|toolbar/i;
  for (const w of [360, 600]) {
    const { page, ctx } = await abrir(browser, srv, "", toque(w));
    const estados = {};
    estados.grafo = await alvos(page);
    await tap(page, "servico:enginex-wallet");
    await page.waitForSelector("#previa:not([hidden])");
    estados.previa = await alvos(page);
    await navegar(page, "filtros");
    await page.waitForTimeout(300);
    estados.filtros = await alvos(page);
    await navegar(page, "painel");
    await page.waitForTimeout(300);
    estados.detalhes = await alvos(page);
    const pequenos = [], principaisPequenos = [];
    for (const [nome, lista] of Object.entries(estados)) {
      for (const a of lista) {
        if (a.min < 24) pequenos.push(`${w}/${nome}: ${a.tag}.${a.id} "${a.txt}" ${a.w}x${a.h}`);
        else if (a.min < 44 && principais.test(String(a.id)) ) principaisPequenos.push(`${w}/${nome}: ${a.tag}.${a.id} "${a.txt}" ${a.w}x${a.h}`);
      }
    }
    assert.deepEqual(pequenos, [], "< 24 px");
    assert.deepEqual(principaisPequenos, [], "principais < 44 px");
    // barra inferior: 48 px ou mais
    const nav = await page.$$eval("#nav-movel button:not([hidden])", (x) => x.map((b) => Math.round(b.getBoundingClientRect().height)));
    assert.ok(nav.every((h) => h >= 48), "barra: " + nav);
    // campos com 16 px ou mais
    const campos = await page.$$eval("input[type=search], input[type=number], select", (x) => x.filter((e) => e.offsetParent).map((e) => parseFloat(getComputedStyle(e).fontSize)));
    assert.ok(campos.every((f) => f >= 16), "campos: " + campos);
    await ctx.close();
  }
});

test("sem rolagem horizontal em 320–767 px, em retrato e paisagem, em todos os estados", async () => {
  const tamanhos = [[320, 640], [360, 740], [480, 800], [600, 900], [767, 900], [640, 360], [740, 360]];
  for (const [w, h] of tamanhos) {
    const { page, ctx } = await abrir(browser, srv, "", toque(w, h));
    const falhas = [];
    const ok = async (rotulo) => { if (!(await semRolagemH(page))) falhas.push(`${w}x${h} ${rotulo}`); };
    await ok("grafo");
    await tap(page, "servico:enginex-wallet");
    await ok("prévia");
    await navegar(page, "filtros"); await ok("filtros");
    await navegar(page, "painel"); await ok("detalhes");
    await navegar(page, "grafo");
    await page.keyboard.press("Control+k"); await page.waitForSelector("#palette[open]"); await ok("paleta");
    await page.keyboard.press("Escape");
    await page.evaluate(() => window.KG.comandos.executar("ajuda")); await page.waitForSelector("#ajuda[open]"); await ok("ajuda");
    await page.keyboard.press("Escape");
    await page.evaluate(() => window.KG.espaco.abrir("nucleo")); await leitorPronto(page); await page.waitForTimeout(400);
    await ok("canvas (casca)");
    assert.ok(await quadro(page).locator("html").evaluate((h) => h.scrollWidth <= innerWidth + 1), `${w}x${h} canvas (conteúdo)`);
    await page.evaluate(() => window.KG.espaco.abrir("vis")); await leitorPronto(page); await page.waitForTimeout(600);
    assert.ok(await quadro(page).locator("html").evaluate((h) => h.scrollWidth <= innerWidth + 1), `${w}x${h} canvas visual`);
    assert.deepEqual(falhas, []);
    await ctx.close();
  }
});

test("canvas no celular: folha de tela cheia, voltar ao grafo e conteúdo organizado", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "c=nucleo&secao=fluxo", toque(360));
  await leitorPronto(page);
  assert.equal(await folha(page), "canvas");
  const r = await page.$eval("#painel", (p) => p.getBoundingClientRect().toJSON());
  assert.ok(Math.abs(r.width - 360) < 2 && r.left < 2 && r.top < 2, JSON.stringify(r));
  assert.equal(await visivel(page, "#abas-painel"), false, "abas Inspector/Canvas escondidas no móvel");
  assert.ok(await visivel(page, "#leitor-voltar"));
  const q = quadro(page);
  assert.equal(await q.locator("html").evaluate((h) => h.classList.contains("compacto")), true);
  // cabeçalho enxuto: metadados recolhidos; nós explicados dentro de "Sobre este canvas", quebrando linha
  assert.equal(await q.locator(".sobre-compacto").evaluate((d) => !d.open && getComputedStyle(d).display !== "none"), true);
  assert.equal(await q.locator(".doc-topo > .meta").first().evaluate((e) => getComputedStyle(e).display), "none");
  assert.equal(await q.locator(".sobre-compacto .sobre-corpo > .ligados").count(), 1);
  assert.equal(await q.locator(".doc-topo .ligados").evaluate((e) => getComputedStyle(e).flexWrap), "wrap");
  // índice fixo no topo: lista na largura da tela; escolher uma seção leva até ela e recolhe
  assert.equal(await q.locator(".indice").evaluate((e) => getComputedStyle(e).position), "sticky");
  await q.locator(".indice-botao").tap();
  const larg = await q.locator(".indice-lista").evaluate((e) => Math.round(e.getBoundingClientRect().width));
  assert.ok(larg >= 330, "lista na largura da tela: " + larg);
  assert.deepEqual(await q.locator(".indice-lista [data-ir] strong").allTextContents(), ["Visão geral", "Fluxo", "Detalhes"]);
  await q.locator(".indice-lista [data-ir=detalhes]").tap();
  assert.equal(await q.locator("#indice-lista").evaluate((l) => l.hidden), true);
  await q.locator(".indice-lista [data-ir=detalhes][aria-current=true]").waitFor({ state: "attached" });
  await q.locator("#secao-detalhes").evaluate((e) => new Promise((ok, falha) => {
    const t0 = Date.now();
    const ver = () => (Math.abs(e.getBoundingClientRect().top) < 200 ? ok() : Date.now() - t0 > 3000 ? falha(new Error("não rolou até a seção")) : requestAnimationFrame(ver));
    ver();
  }));
  // alvos da barra do índice com 44 px
  const alvosIndice = await q.locator(".indice-botao, .foco-botao").evaluateAll((x) => x.map((b) => Math.round(b.getBoundingClientRect().height)));
  assert.ok(alvosIndice.every((h) => h >= 44), "índice: " + alvosIndice);
  // tocar num nó do canvas fecha a folha, seleciona no grafo e a prévia oferece voltar ao canvas
  await q.locator(".indice-botao").tap();
  await q.locator(".indice-lista [data-ir=visao]").tap();
  await q.locator("#bloco-cartoes-partes a[data-no='regra-negocio:saque-exige-kyc']").tap();
  await page.waitForFunction(() => document.body.dataset.folha === "");
  assert.equal(await page.evaluate(() => window.KGViewer.estado.cy.$(":selected").id()), "regra-negocio:saque-exige-kyc");
  await page.waitForSelector("#previa:not([hidden])");
  assert.equal(await page.$eval("#previa-canvas", (b) => b.hidden), false);
  assert.ok((await page.evaluate(() => location.hash)).includes("c=nucleo"));
  await page.tap("#previa-canvas");
  assert.equal(await folha(page), "canvas");
  await leitorPronto(page);
  assert.equal(await q.locator(".indice-atual").textContent(), "Visão geral", "volta à mesma seção");
  // voltar fecha só a folha: o canvas continua aberto
  await page.tap("#leitor-voltar");
  assert.equal(await folha(page), "");
  assert.ok((await page.evaluate(() => location.hash)).includes("c=nucleo"));
  // fechar o canvas pelo X limpa a URL
  await navegar(page, "canvas");
  assert.equal(await folha(page), "canvas");
  await page.tap("#leitor-fechar");
  assert.equal(await folha(page), "");
  assert.ok(!(await page.evaluate(() => location.hash)).includes("c="));
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("Foco no celular: anterior e próxima fixos embaixo", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=nucleo&foco=1&secao=fluxo", toque(360, 700));
  await leitorPronto(page);
  const q = quadro(page);
  assert.equal(await q.locator("#conteudo > .foco-nav").count(), 1);
  const guia = q.locator("#conteudo > .foco-nav");
  const pos = await guia.evaluate((e) => { const r = e.getBoundingClientRect(); return { bottom: r.bottom, h: r.height, vh: innerHeight, pos: getComputedStyle(e).position }; });
  assert.equal(pos.pos, "sticky");
  assert.ok(pos.bottom >= pos.vh - 1 && pos.bottom <= pos.vh + 1, `grudada embaixo: ${pos.bottom}/${pos.vh}`);
  const botoes = await guia.locator("button").evaluateAll((x) => x.map((b) => Math.round(b.getBoundingClientRect().height)));
  assert.ok(botoes.every((h) => h >= 48), "botões " + botoes);
  await guia.locator("[data-guia=proxima]").tap();
  await page.waitForFunction(() => location.hash.includes("secao=detalhes"));
  assert.equal(await q.locator("#conteudo > .foco-nav .pos").textContent(), "3 de 3");
  await ctx.close();
});

test("desktop inalterado: canvas encaixado sem modo compacto", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=nucleo", { viewport: { width: 1440, height: 900 } });
  await leitorPronto(page);
  const q = quadro(page);
  assert.equal(await q.locator("html").evaluate((h) => h.classList.contains("compacto")), false);
  assert.equal(await q.locator(".indice").evaluate((e) => getComputedStyle(e).position), "sticky", "índice também no desktop");
  assert.equal(await q.locator(".sobre-compacto").evaluate((e) => getComputedStyle(e).display), "none");
  assert.equal(await visivel(page, "#abas-painel"), true);
  assert.equal(await visivel(page, "#nav-movel"), false);
  await ctx.close();
  const semCanvas = await abrir(browser, srv, "", { viewport: { width: 1440, height: 900 } });
  assert.equal(await visivel(semCanvas.page, "#abas-painel"), false, "abas só com canvas aberto");
  await semCanvas.ctx.close();
});

test("acessibilidade no celular: grafo, folhas e canvas", async () => {
  const { page, ctx } = await abrir(browser, srv, "", toque(360));
  assert.deepEqual(await auditarAxe(page), [], "grafo");
  await tap(page, "servico:enginex-wallet");
  await page.waitForSelector("#previa:not([hidden])");
  assert.deepEqual(await auditarAxe(page), [], "prévia");
  await navegar(page, "filtros"); await page.waitForTimeout(300);
  assert.deepEqual(await auditarAxe(page), [], "filtros");
  await navegar(page, "painel"); await page.waitForTimeout(300);
  assert.deepEqual(await auditarAxe(page), [], "detalhes");
  await page.evaluate(() => window.KG.espaco.abrir("nucleo")); await leitorPronto(page); await page.waitForTimeout(400);
  assert.deepEqual(await auditarAxe(page), [], "canvas (casca)");
  const f = page.frames().find((x) => x.url().includes("embutido"));
  await f.addScriptTag({ path: AXE });
  const viol = await f.evaluate(async () => {
    const r = await window.axe.run(document, { runOnly: { type: "tag", values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"] } });
    return r.violations.filter((v) => v.impact === "serious" || v.impact === "critical").map((v) => `${v.id}: ${v.nodes.slice(0, 2).map((n) => n.target.join(" ")).join(" | ")}`);
  });
  assert.deepEqual(viol, [], "canvas (conteúdo compacto)");
  await ctx.close();
});

// ---------------------------------------------------------------- canvas no iPhone 15 (393 × 659 úteis, em retrato)
const IPHONE = toque(393, 659);

test("canvas no iPhone: o leitor pinta antes do layout do grafo e reaproveita o grafo já carregado", async () => {
  const ctx = await browser.newContext(IPHONE);
  await ctx.addInitScript(() => {
    if (window.top !== window) return;
    window.addEventListener("message", (e) => { if (e.data && e.data.tipo === "kg:canvas" && !window.__canvasEm) window.__canvasEm = performance.now(); });
    new MutationObserver(() => { if (document.body && document.body.dataset.pronto === "1" && !window.__grafoEm) window.__grafoEm = performance.now(); })
      .observe(document, { subtree: true, attributes: true, attributeFilter: ["data-pronto"] });
  });
  const page = await ctx.newPage();
  const pedidos = [];
  page.on("request", (r) => { if (/graph\.json/.test(r.url())) pedidos.push(r.url()); });
  await page.goto(srv.url + "index.html#" + HASH_AGORA + "&c=nucleo");
  await page.waitForSelector("body[data-pronto='1']");
  await leitorPronto(page);
  const t = await page.evaluate(() => ({ canvas: window.__canvasEm, grafo: window.__grafoEm }));
  assert.ok(t.canvas && t.grafo && t.canvas < t.grafo, "canvas antes do grafo: " + JSON.stringify(t));
  assert.equal(pedidos.length, 1, "graph.json baixado uma vez só: " + pedidos.join(", "));
  // canvas.html traz um esqueleto: o quadro não fica vazio enquanto carrega
  const html = await (await page.request.get(srv.url + "canvas.html")).text();
  assert.match(html, /class="esqueleto"/);
  await ctx.close();
});

test("canvas no iPhone: primeira tela é do conteúdo; nós, legenda e apoio suspeito em 'Sobre este canvas'", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "c=nucleo", IPHONE);
  await leitorPronto(page);
  const q = quadro(page);
  const sobre = q.locator(".sobre-compacto");
  assert.match(await sobre.locator("summary").textContent(), /Sobre este canvas.*3 nós/);
  assert.equal(await q.locator(".sobre-corpo .ligados .no-link").count(), 3);
  // o índice (e o começo do conteúdo) aparece na primeira metade da tela
  const topoIndice = await q.locator(".indice").evaluate((e) => e.getBoundingClientRect().top / innerHeight);
  assert.ok(topoIndice < 0.6, "índice a " + Math.round(topoIndice * 100) + "% da altura");
  await sobre.locator("summary").tap();
  assert.equal(await q.locator(".sobre-corpo .ligados").evaluate((e) => e.getBoundingClientRect().height > 0), true);
  // exportar no celular leva o topo como no desktop (nós fora do "Sobre", que some no arquivo)
  const clone = await q.locator("html").evaluate(() => {
    const d = window.KGC.desarrumarTopo(); const c = document.querySelector("#principal").cloneNode(true); d();
    return { fora: !!c.querySelector(".doc-topo > .ligados"), dentro: document.querySelectorAll(".sobre-corpo .ligados").length };
  });
  assert.deepEqual(clone, { fora: true, dentro: 1 });
  assert.deepEqual(erros, []);
  await ctx.close();
  // desktop: tudo no lugar de sempre
  const d = await abrir(browser, srv, "c=nucleo", { viewport: { width: 1440, height: 900 } });
  await leitorPronto(d.page);
  assert.equal(await quadro(d.page).locator(".doc-topo > .ligados").count(), 1);
  assert.equal(await quadro(d.page).locator(".sobre-corpo > *").count(), 0);
  await d.ctx.close();
});

test("canvas no iPhone: índice em folha inferior, atalho ao alcance do polegar e posição do Foco abre o índice", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=mob", IPHONE);
  await leitorPronto(page);
  const q = quadro(page);
  await q.locator(".indice-botao").tap();
  const folhaIdx = await q.locator(".indice-lista").evaluate((e) => { const r = e.getBoundingClientRect(); return { pos: getComputedStyle(e).position, fundo: Math.round(r.bottom), vh: innerHeight, w: Math.round(r.width) }; });
  assert.equal(folhaIdx.pos, "fixed");
  assert.ok(Math.abs(folhaIdx.fundo - folhaIdx.vh) <= 1 && folhaIdx.w >= 390, JSON.stringify(folhaIdx));
  assert.equal(await q.locator(".indice-veu").evaluate((e) => getComputedStyle(e).display), "block");
  await q.locator(".indice-veu").tap({ position: { x: 20, y: 20 } });
  assert.equal(await q.locator("#indice-lista").evaluate((l) => l.hidden), true, "tocar no véu fecha");
  // rolando o documento: aparece o atalho com a posição; tocar abre a folha
  assert.equal(await q.locator(".indice-atalho").isVisible(), false, "no topo, sem atalho");
  await q.locator("html").evaluate(() => window.scrollTo(0, innerHeight * 1.5));
  await q.locator(".indice-atalho").waitFor({ state: "visible" });
  const atalho = await q.locator(".indice-atalho").evaluate((b) => { const r = b.getBoundingClientRect(); return { h: r.height, direita: innerWidth - r.right, fundo: innerHeight - r.bottom }; });
  assert.ok(atalho.h >= 44 && atalho.direita < 30 && atalho.fundo < 40, JSON.stringify(atalho));
  assert.match(await q.locator(".indice-atalho").getAttribute("aria-label"), /Seções do canvas \(\d de 3\)/);
  await q.locator(".indice-atalho").tap();
  assert.equal(await q.locator("#indice-lista").evaluate((l) => l.hidden), false);
  await q.locator(".indice-lista [data-ir=visao]").tap();
  assert.equal(await q.locator("#indice-lista").evaluate((l) => l.hidden), true);
  await ctx.close();
  // Foco: a posição entre Anterior e Próxima abre a mesma folha
  const f = await abrir(browser, srv, "c=nucleo&foco=1&secao=fluxo", IPHONE);
  await leitorPronto(f.page);
  const qf = quadro(f.page);
  await qf.locator(".foco-nav .pos").tap();
  assert.equal(await qf.locator("#indice-lista").evaluate((l) => l.hidden), false);
  await qf.locator(".indice-lista [data-ir=detalhes]").tap();
  await f.page.waitForFunction(() => location.hash.includes("secao=detalhes"));
  assert.equal(await qf.locator(".foco-nav .pos").textContent(), "3 de 3");
  await f.ctx.close();
});

test("canvas no iPhone: rolar para baixo recolhe índice e cabeçalho da folha; para cima, voltam", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=mob", IPHONE);
  await leitorPronto(page);
  const q = quadro(page);
  const altura0 = await page.$eval("#leitor-quadro", (f) => f.getBoundingClientRect().height);
  for (let i = 0; i < 6; i++) { await q.locator("html").evaluate(() => window.scrollBy(0, 120)); await page.waitForTimeout(40); }
  await page.waitForFunction(() => document.querySelector("#leitor").classList.contains("barra-oculta"));
  assert.equal(await q.locator("html").evaluate((h) => h.classList.contains("barras-ocultas")), true);
  await page.waitForTimeout(350);
  assert.ok(await page.$eval("#leitor-quadro", (f) => f.getBoundingClientRect().height) > altura0 + 40, "o quadro ganha a altura do cabeçalho");
  assert.ok(await q.locator(".indice").evaluate((e) => e.getBoundingClientRect().bottom) <= 1, "índice fora da tela");
  await q.locator("html").evaluate(() => window.scrollBy(0, -60));
  await page.waitForFunction(() => !document.querySelector("#leitor").classList.contains("barra-oculta"));
  assert.equal(await q.locator("html").evaluate((h) => h.classList.contains("barras-ocultas")), false);
  await ctx.close();
});

test("canvas no iPhone: diagrama ajustado à largura, pinça, toque duplo e tela cheia própria", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "c=vis", IPHONE);
  await leitorPronto(page);
  const q = quadro(page);
  const dg = q.locator("#bloco-grupos .diagrama");
  await dg.scrollIntoViewIfNeeded();
  await q.locator("#bloco-grupos .dg-svg").waitFor();
  const cabe = await dg.evaluate((w) => ({ svg: w.querySelector(".dg-svg").getBoundingClientRect().width, reg: w.querySelector(".dg-regiao").clientWidth, z: w._diagrama.zoom, L: w._diagrama.layout.largura }));
  assert.ok(cabe.svg <= cabe.reg + 1 || cabe.z <= 0.551, "abre ajustado: " + JSON.stringify(cabe));
  assert.equal(await dg.locator(".dg-regiao").evaluate((r) => getComputedStyle(r).touchAction), "pan-x pan-y");
  assert.equal(await dg.locator(".dg-dica").isVisible(), true);
  // pinça (dois dedos se afastando) amplia
  const z0 = await dg.evaluate((w) => w._diagrama.zoom);
  await dg.locator(".dg-regiao").evaluate((r) => {
    const b = r.getBoundingClientRect(), cx = b.left + b.width / 2, cy = b.top + 60;
    const t = (id, x) => new Touch({ identifier: id, target: r, clientX: x, clientY: cy });
    const ev = (tipo, d) => r.dispatchEvent(new TouchEvent(tipo, { bubbles: true, cancelable: true, touches: tipo === "touchend" ? [] : [t(1, cx - d), t(2, cx + d)], changedTouches: [t(1, cx - d), t(2, cx + d)] }));
    ev("touchstart", 40); ev("touchmove", 60); ev("touchmove", 80); ev("touchend", 80);
  });
  const z1 = await dg.evaluate((w) => w._diagrama.zoom);
  assert.ok(z1 > z0 * 1.8, `pinça amplia: ${z0} → ${z1}`);
  // toque duplo volta ao ajuste
  await dg.locator(".dg-regiao").evaluate((r) => {
    const b = r.getBoundingClientRect();
    const t = new Touch({ identifier: 3, target: r, clientX: b.left + 30, clientY: b.top + 30 });
    for (let i = 0; i < 2; i++) r.dispatchEvent(new TouchEvent("touchend", { bubbles: true, touches: [], changedTouches: [t] }));
  });
  assert.ok(Math.abs((await dg.evaluate((w) => w._diagrama.zoom)) - z0) < 0.02, "toque duplo ajusta de novo");
  // tela cheia: camada sobre o leitor, cabeçalho da folha recolhido, Fechar devolve tudo
  await dg.locator(".dg-barra button[aria-label='Tela cheia']").tap();
  const cheia = await dg.evaluate((w) => { const r = w.getBoundingClientRect(); return { classe: w.classList.contains("tela-cheia"), w: r.width, h: r.height, vw: innerWidth, vh: innerHeight, role: w.getAttribute("role") }; });
  assert.ok(cheia.classe && cheia.role === "dialog", JSON.stringify(cheia));
  await page.waitForFunction(() => document.querySelector("#leitor").classList.contains("barra-oculta"));
  await page.waitForTimeout(300);
  const cheia2 = await dg.evaluate((w) => { const r = w.getBoundingClientRect(); return { w: r.width, h: r.height, vw: innerWidth, vh: innerHeight, top: r.top }; });
  assert.ok(Math.abs(cheia2.w - cheia2.vw) <= 1 && Math.abs(cheia2.h - cheia2.vh) <= 1 && cheia2.top === 0, JSON.stringify(cheia2));
  assert.ok(cheia2.vh > 640, "o quadro tomou a folha inteira: " + cheia2.vh);
  assert.equal(await dg.locator(".dg-barra [aria-pressed=true]").textContent(), "Fechar");
  await dg.locator(".dg-barra [aria-pressed=true]").tap();
  assert.equal(await dg.evaluate((w) => w.classList.contains("tela-cheia")), false);
  await page.waitForFunction(() => !document.querySelector("#leitor").classList.contains("barra-oculta"));
  assert.ok(Math.abs((await dg.evaluate((w) => w._diagrama.zoom)) - z0) < 0.02, "zoom de antes da tela cheia");
  // Escape também fecha
  await dg.locator(".dg-barra button[aria-label='Tela cheia']").tap();
  await page.keyboard.press("Escape");
  assert.equal(await dg.evaluate((w) => w.classList.contains("tela-cheia")), false);
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("canvas no iPhone: rótulos de aresta não cobrem nós nem outros rótulos", async () => {
  const { page, ctx } = await abrir(browser, srv, "c=vis", IPHONE);
  await leitorPronto(page);
  const q = quadro(page);
  await q.locator("html").evaluate(async () => { for (const s of document.querySelectorAll(".secao")) s.hidden = false; await new Promise((ok) => setTimeout(ok, 600)); });
  const r = await q.locator("html").evaluate(() => {
    const cobre = (a, b) => Math.min(a.right, b.right) - Math.max(a.left, b.left) > 2 && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 2;
    let rn = 0, rr = 0, n = 0;
    for (const s of document.querySelectorAll(".dg-svg")) {
      const nos = [...s.querySelectorAll(".dg-caixa")].map((e) => e.getBoundingClientRect());
      const rs = [...s.querySelectorAll(".dg-rotulo rect")].map((e) => e.getBoundingClientRect());
      n += rs.length;
      for (const x of rs) if (nos.some((y) => cobre(x, y))) rn++;
      for (let i = 0; i < rs.length; i++) for (let j = i + 1; j < rs.length; j++) if (cobre(rs[i], rs[j])) rr++;
    }
    return { n, rn, rr };
  });
  assert.ok(r.n > 0, "há rótulos");
  assert.deepEqual({ rn: r.rn, rr: r.rr }, { rn: 0, rr: 0 }, JSON.stringify(r));
  await ctx.close();
});

test("canvas no iPhone: barras deitadas com texto em tamanho real", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "c=graf", IPHONE);
  await leitorPronto(page);
  const q = quadro(page);
  const g = q.locator("#bloco-g-barras");
  await g.scrollIntoViewIfNeeded();
  assert.equal(await g.locator(".g-svg.g-deitado").count(), 1);
  const texto = await g.locator(".g-cat, .g-valor").evaluateAll((x) => x.map((t) => t.getBoundingClientRect().height));
  assert.ok(texto.length && Math.min(...texto) >= 12, "texto >= 12 px: " + texto.map(Math.round));
  assert.equal(await g.locator("[transform*=rotate]").count(), 0, "sem rótulos girados");
  // os demais gráficos desenham na largura da tela (escala perto de 1)
  const escala = await q.locator("#bloco-g-linhas .g-svg").evaluate((s) => s.getBoundingClientRect().width / s.viewBox.baseVal.width);
  assert.ok(escala > 0.85, "escala " + escala);
  assert.ok(await q.locator("html").evaluate((h) => h.scrollWidth <= innerWidth + 1));
  assert.deepEqual(erros, []);
  await ctx.close();
});

test("canvas no iPhone: código quebra linhas por padrão, com Copiar e nome do arquivo inteiro", async () => {
  const { page, ctx, erros } = await abrir(browser, srv, "c=mob&secao=detalhes", IPHONE);
  await ctx.grantPermissions(["clipboard-read", "clipboard-write"]);
  await leitorPronto(page);
  const q = quadro(page);
  const cod = q.locator("#bloco-sql-longo .codigo");
  await cod.scrollIntoViewIfNeeded();
  assert.equal(await cod.locator("pre").evaluate((p) => getComputedStyle(p).whiteSpace), "pre-wrap");
  assert.ok(await cod.locator("pre").evaluate((p) => p.scrollWidth <= p.clientWidth + 1), "sem rolagem lateral no código");
  assert.equal(await cod.locator(".cab-nome").textContent(), "094_operator_domain_approval_and_sync.up.sql");
  assert.ok(await cod.locator(".cab-nome").evaluate((e) => e.scrollWidth <= e.clientWidth + 1), "nome inteiro, sem corte");
  await cod.locator(".cod-copiar").tap();
  assert.match(await q.locator("html").evaluate(() => navigator.clipboard.readText()), /^ALTER TABLE admin\.operator_domains[\s\S]*\nSELECT 1;$/);
  // Markdown com cerca também ganha as ações
  assert.equal(await q.locator("#bloco-md-cerca .md-codigo .cod-copiar").count(), 1);
  assert.equal(await q.locator("#bloco-md-cerca pre").evaluate((p) => getComputedStyle(p).whiteSpace), "pre-wrap");
  // desligar a quebra vale para todos os blocos e fica lembrado
  await cod.locator(".cod-quebrar").tap();
  assert.equal(await cod.locator("pre").evaluate((p) => getComputedStyle(p).whiteSpace), "pre");
  assert.equal(await q.locator("#bloco-md-cerca .cod-quebrar").getAttribute("aria-pressed"), "false");
  await page.reload();
  await leitorPronto(page);
  assert.equal(await q.locator("#bloco-sql-longo pre").evaluate((p) => getComputedStyle(p).whiteSpace), "pre");
  await q.locator("#bloco-sql-longo .cod-quebrar").tap();
  assert.deepEqual(erros, []);
  await ctx.close();
});
