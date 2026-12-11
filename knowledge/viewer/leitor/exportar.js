/* Exportação do canvas aberto: HTML autocontido, SVG, PNG e Markdown, do documento inteiro, da seção atual ou de um bloco,
 * e impressão/PDF. HTML, SVG e PNG partem do documento já renderizado: clonam o conteúdo, tiram os controles (índice, Foco,
 * barras de diagrama e roteiro), abrem as seções e abas escondidas, trocam links internos por texto e embutem o CSS do leitor
 * com o tema atual. O HTML continua legível sem JS; o SVG embrulha o mesmo HTML num <foreignObject> do tamanho do conteúdo
 * (abre em navegadores; editores vetoriais podem ignorar) e o PNG rasteriza esse SVG em escala 2 (mesma técnica do vídeo).
 * O Markdown vem pronto do kg (rota /canvas/<id>.md), idêntico ao de `kg canvas exportar`. */
(function (raiz) {
  "use strict";

  const LARGURA_MIN = 720, LARGURA_MAX = 1120, LARGURA_MIN_PARTE = 480;
  const PNG_ESCALA = 2, PNG_ALTURA_MAX = 16000;
  const FORMATOS = {
    html: { ext: "html", mime: "text/html;charset=utf-8", rotulo: "HTML", dica: "página autocontida" },
    svg: { ext: "svg", mime: "image/svg+xml;charset=utf-8", rotulo: "SVG", dica: "imagem vetorial" },
    png: { ext: "png", mime: "image/png", rotulo: "PNG", dica: "imagem em escala 2×, com o fundo do tema" },
    md: { ext: "md", mime: "text/markdown;charset=utf-8", rotulo: "Markdown", dica: "texto para PR ou ticket" },
  };
  const ESCOPOS = { documento: "Documento inteiro", secao: "Seção atual", bloco: "Bloco" };

  // ------------------------------------------------------------------ funções puras

  const slug = (t) => String(t == null ? "" : t).normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase()
    .replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, 60).replace(/-+$/, "");

  /** Nome de arquivo seguro: título (ou id) do canvas, mais o título da seção ou do bloco quando houver, e a extensão. */
  function nomeArquivo(titulo, formato, parte) {
    const f = FORMATOS[formato];
    if (!f) throw new Error("formato desconhecido: " + formato);
    return [slug(titulo) || "canvas", slug(parte)].filter(Boolean).join("-") + "." + f.ext;
  }

  /** Bloco com o id dado, em qualquer profundidade (seções, abas, sanfonas e grades); null se não existir. */
  function acharBloco(doc, id) {
    const buscar = (lista) => {
      for (const b of lista || []) {
        if (b.id === id) return b;
        const filhos = [b.blocos, ...(b.abas || []).map((a) => a.blocos), ...(b.tipo === "sanfona" ? (b.itens || []).map((i) => i.blocos) : [])];
        for (const f of filhos) { const r = buscar(f); if (r) return r; }
      }
      return null;
    };
    if (!doc) return null;
    return buscar(doc.blocos) || (doc.secoes || []).reduce((r, s) => r || buscar(s.blocos), null);
  }

  /** Altura do PNG para um conteúdo de `altura` px; levanta erro acionável acima do limite do navegador. */
  function alturaPng(altura) {
    const px = Math.ceil(altura) * PNG_ESCALA;
    if (px > PNG_ALTURA_MAX) throw new Error(`a imagem teria ${px} px de altura (máximo ${PNG_ALTURA_MAX}); exporte uma seção por vez`);
    return px;
  }

  /** Caminho (relativo) e consulta da rota do Markdown para o escopo; `base` é a URL do visualizador usada nos links. */
  function urlMarkdown(id, escopo, secao, base) {
    const q = new URLSearchParams();
    if (escopo === "secao" && secao) q.set("secao", secao);
    if (base) q.set("base", base);
    const s = q.toString();
    return "canvas/" + encodeURIComponent(id) + ".md" + (s ? "?" + s : "");
  }

  const escAttr = (s) => String(s == null ? "" : s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

  /** Largura do SVG: a do conteúdo na tela, dentro de limites legíveis. */
  const larguraSvg = (atual, minimo) => Math.round(Math.min(LARGURA_MAX, Math.max(minimo || LARGURA_MIN, Number(atual) || 0)));

  const api = { nomeArquivo, larguraSvg, acharBloco, alturaPng, urlMarkdown, FORMATOS, ESCOPOS, PNG_ESCALA, PNG_ALTURA_MAX };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGC = raiz.KGC || {};
  raiz.KGC.exportar = api;
  if (typeof document === "undefined") return;

  // ------------------------------------------------------------------ snapshot do documento

  // controles que não fazem sentido fora do leitor
  const REMOVER = [".indice", ".foco-nav", ".continuar", ".secao-fim", ".md-codigo-barra", ".dg-dica", "#alternar-destaques", "[role=toolbar]", ".dg-info",
    ".rt-opcoes", ".bloco-exportar", "script", "iframe"].join(", ");
  // num SVG/PNG (imagem estática), <details> fechado só mostra o resumo: some o que é metadado ou alternativa textual
  const REMOVER_SVG = [".sobre", ".sobre-compacto", ".dg-lista", ".deep-evidencias", ".deep-alegacoes", ".deep-etapas"].join(", ");
  const estatico = (formato) => formato === "svg" || formato === "png";

  function trocarTag(x, tag) {
    const n = x.ownerDocument.createElement(tag);
    if (x.className) n.className = x.className;
    if (x.title) n.title = x.title;
    n.append(...x.childNodes);
    x.replaceWith(n);
    return n;
  }

  /** Clona `origem` pronto para viver fora do leitor. */
  function prepararClone(origem, formato) {
    const refazer = raiz.KGC.desarrumarTopo ? raiz.KGC.desarrumarTopo() : null;  // celular: o topo volta ao lugar antes de clonar
    const c = origem.cloneNode(true);
    if (refazer) refazer();
    for (const x of c.querySelectorAll(REMOVER)) x.remove();
    if (estatico(formato)) for (const x of c.querySelectorAll(REMOVER_SVG)) x.remove();
    // abas: todos os painéis visíveis, cada um com o título da sua aba
    for (const lista of c.querySelectorAll("[role=tablist]")) {
      for (const t of lista.querySelectorAll("[role=tab]")) {
        const p = c.querySelector("#" + CSS.escape(t.getAttribute("aria-controls") || ""));
        if (!p) continue;
        p.hidden = false;
        for (const a of ["role", "aria-labelledby", "data-titulo"]) p.removeAttribute(a);
        const h = c.ownerDocument.createElement("h4");
        h.className = "aba-titulo";
        h.textContent = t.textContent;
        p.prepend(h);
      }
      lista.remove();
    }
    // Foco mostra uma seção por vez; o arquivo leva o que o escopo pede, aberto
    for (const x of [c, ...c.querySelectorAll(".secao[hidden], .abertura[hidden]")]) if (x.matches(".secao, .abertura")) x.hidden = false;
    for (const x of [c, ...c.querySelectorAll(".secao.atual")]) x.classList.remove("atual");
    if (estatico(formato)) for (const d of c.querySelectorAll("details")) d.open = true;
    // links para o grafo, a galeria e outros canvases só funcionam dentro do kg
    const XHTML = "http://www.w3.org/1999/xhtml";
    for (const a of c.querySelectorAll("a[href]")) {
      if (a.namespaceURI === XHTML && !/^(https?:|mailto:)/i.test(a.getAttribute("href"))) trocarTag(a, "span");
    }
    for (const b of c.querySelectorAll("button")) trocarTag(b, "span");
    for (const x of c.querySelectorAll("[tabindex]")) x.removeAttribute("tabindex");
    for (const x of c.querySelectorAll("[aria-live]")) x.removeAttribute("aria-live");
    return c;
  }

  /** Todo o CSS de mesma origem do leitor (com @media e temas), como texto. */
  function coletarCss(doc) {
    const partes = [];
    for (const f of doc.styleSheets) {
      let regras;
      try { regras = f.cssRules; } catch (e) { continue; } // folha de outra origem
      partes.push(Array.from(regras, (r) => r.cssText).join("\n"));
    }
    return partes.join("\n");
  }

  const CSS_EXTRA = `
.aba-titulo { margin: 16px 0 8px; font-size: 15px; }
.exportado-rodape { margin-top: 32px; padding-top: 12px; border-top: 1px solid var(--borda); color: var(--texto-3); font-size: 12px; }
`;
  const CSS_EXTRA_SVG = `
main { padding-bottom: 32px; }
.dg-regiao { overflow: hidden !important; max-height: none !important; }
.dg-svg { max-width: 100%; height: auto; }
`;

  function rodape(doc, estado) {
    const d = estado.doc;
    const p = doc.createElement("p");
    p.className = "exportado-rodape";
    const quando = new Date().toISOString().replace("T", " ").replace(/:\d\d\.\d+Z$/, "Z");
    p.textContent = `Exportado do kg em ${quando} · canvas ${d.id} · revisão ${d.revisao}`;
    return p;
  }

  // ------------------------------------------------------------------ escopo (documento, seção atual ou bloco)

  const esperar = (ms) => new Promise((ok) => setTimeout(ok, ms));
  const quadros = () => Promise.race([new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok))), esperar(400)]);

  /** Resolve o escopo pedido: {escopo, secao?, bloco?, parte}. `parte` dá o sufixo do nome do arquivo. Sem seções, a seção é o documento. */
  function resolverAlvo(opcoes) {
    const o = opcoes || {};
    const estado = raiz.KGC.estado;
    if (!estado || !estado.doc) throw new Error("nenhum canvas aberto");
    const doc = estado.doc;
    const escopo = o.escopo || "documento";
    if (!ESCOPOS[escopo]) throw new Error("escopo desconhecido: " + escopo);
    if (escopo === "bloco") {
      const b = acharBloco(doc, o.bloco);
      if (!b) throw new Error("bloco não encontrado: " + o.bloco);
      return { escopo, bloco: b.id, parte: b.titulo || b.id };
    }
    if (escopo === "secao" && (doc.secoes || []).length) {
      const id = o.secao || (estado.leitura && estado.leitura.secao);
      const s = doc.secoes.find((x) => x.id === id) || doc.secoes[0];
      return { escopo, secao: s.id, parte: s.titulo };
    }
    return { escopo: "documento", parte: "" };
  }

  /** Elemento vivo do alvo no leitor (para medir a largura na tela). */
  function elementoVivo(alvo) {
    const principal = document.getElementById("principal");
    if (alvo.escopo === "secao") return document.getElementById("secao-" + alvo.secao) || principal;
    if (alvo.escopo === "bloco") return document.getElementById("bloco-" + alvo.bloco) || principal;
    return principal;
  }

  /** Bloco renderizado de novo, no estado inicial (sem passo de roteiro nem seleção), medido fora da tela na largura pedida. */
  async function blocoLimpo(id, largura, formato) {
    const KGC = raiz.KGC;
    const palco = document.createElement("div");
    palco.setAttribute("aria-hidden", "true");
    palco.style.cssText = `position:fixed;left:-20000px;top:0;width:${largura}px;visibility:hidden;pointer-events:none`;
    try {
      palco.append(KGC.renderizarBloco(acharBloco(KGC.estado.doc, id), KGC.estado.ctx));
      document.body.append(palco);
      await quadros(); // a composição em colunas é aplicada depois do primeiro quadro
      return prepararClone(palco.firstElementChild, formato);
    } finally {
      palco.remove();
    }
  }

  /** `<main>` com o conteúdo do escopo preparado. */
  async function montarConteudo(formato, alvo, largura) {
    const estado = raiz.KGC.estado;
    let main;
    if (alvo.escopo === "documento") {
      main = prepararClone(document.getElementById("principal"), formato);
    } else {
      main = document.createElement("main");
      main.id = "principal";
      if (alvo.escopo === "secao") {
        const vivo = elementoVivo(alvo);
        if (!vivo || !vivo.matches(".secao")) throw new Error("seção não encontrada: " + alvo.secao);
        main.append(prepararClone(vivo, formato));
      } else {
        main.append(await blocoLimpo(alvo.bloco, largura, formato));
      }
    }
    if (alvo.escopo !== "bloco") main.append(rodape(document, estado));
    return main;
  }

  const larguraDoAlvo = (alvo) => {
    const vivo = elementoVivo(alvo);
    return larguraSvg(vivo && vivo.getBoundingClientRect().width, alvo.escopo === "documento" ? LARGURA_MIN : LARGURA_MIN_PARTE);
  };

  /** HTML autocontido do escopo (string). `formato`: "html" (padrão) ou "svg"/"png" (imagem estática, usada pelos outros). */
  async function montarHtml(formato, alvoPedido, larguraPedida) {
    const estado = raiz.KGC.estado;
    if (!estado || !estado.doc) throw new Error("nenhum canvas aberto");
    const alvo = alvoPedido || { escopo: "documento", parte: "" };
    formato = formato || "html";
    const main = await montarConteudo(formato, alvo, larguraPedida || larguraDoAlvo(alvo));
    const tema = document.documentElement.dataset.tema || "grafite";
    const classes = document.body.classList.contains("sem-destaques") ? ' class="sem-destaques"' : "";
    const css = coletarCss(document) + CSS_EXTRA + (estatico(formato) ? CSS_EXTRA_SVG : "");
    const titulo = estado.doc.titulo + (alvo.parte ? " — " + alvo.parte : "");
    return "<!doctype html>\n" +
      `<html lang="pt-BR" data-tema="${escAttr(tema)}">\n<head>\n<meta charset="utf-8">\n` +
      '<meta name="viewport" content="width=device-width, initial-scale=1">\n<meta name="generator" content="kg">\n' +
      `<title>${escAttr(titulo)}</title>\n<style>\n${css.replace(/<\/style/gi, "<\\/style")}\n</style>\n</head>\n` +
      `<body${classes}>\n<main id="principal">${main.innerHTML}</main>\n</body>\n</html>\n`;
  }

  /** SVG do escopo: o HTML exportado medido num quadro fora da tela e embrulhado num foreignObject. {texto, largura, altura}. */
  async function medirSvg(alvoPedido) {
    const alvo = alvoPedido || { escopo: "documento", parte: "" };
    const largura = larguraDoAlvo(alvo);
    const html = await montarHtml("svg", alvo, largura);
    const quadro = document.createElement("iframe");
    quadro.setAttribute("aria-hidden", "true");
    quadro.tabIndex = -1;
    quadro.style.cssText = `position:fixed;left:-20000px;top:0;width:${largura}px;height:200px;border:0;visibility:hidden;pointer-events:none`;
    try {
      const carregado = new Promise((ok) => quadro.addEventListener("load", ok, { once: true }));
      quadro.srcdoc = html;
      document.body.append(quadro);
      await carregado;
      const d = quadro.contentDocument;
      const altura = Math.ceil(Math.max(d.documentElement.scrollHeight, d.body.scrollHeight));
      const csBody = d.defaultView.getComputedStyle(d.body);
      const fundo = d.defaultView.getComputedStyle(d.documentElement).backgroundColor;
      // no SVG não há <html>/<body>: o invólucro carrega o tema e o que o body herdaria
      const w = d.createElement("div");
      w.setAttribute("data-tema", d.documentElement.dataset.tema || "grafite");
      if (d.body.className) w.className = d.body.className;
      w.style.cssText = ["font-family", "font-size", "line-height", "color", "-webkit-font-smoothing"]
        .map((p) => `${p}:${csBody.getPropertyValue(p)}`).join(";") + `;background:${fundo};width:${largura}px;min-height:${altura}px;margin:0`;
      const estilo = d.createElement("style");
      estilo.textContent = Array.from(d.querySelectorAll("style"), (s) => s.textContent).join("\n");
      w.append(estilo, ...Array.from(d.body.childNodes, (n) => n.cloneNode(true)));
      const corpo = new XMLSerializer().serializeToString(w);
      const titulo = escAttr(raiz.KGC.estado.doc.titulo + (alvo.parte ? " — " + alvo.parte : ""));
      const texto = `<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" width="${largura}" height="${altura}" ` +
        `viewBox="0 0 ${largura} ${altura}" role="img" aria-label="${titulo}"><title>${titulo}</title>` +
        `<foreignObject x="0" y="0" width="${largura}" height="${altura}">${corpo}</foreignObject></svg>\n`;
      return { texto, largura, altura };
    } finally {
      quadro.remove();
    }
  }

  const montarSvg = async (alvo) => (await medirSvg(alvo)).texto;

  /** PNG (Blob) do escopo: o SVG rasterizado em escala 2, com o fundo do tema (o SVG já o leva no invólucro). */
  async function montarPng(alvo) {
    const { texto, largura, altura } = await medirSvg(alvo);
    const h = alturaPng(altura);
    const img = new Image();
    img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(texto);
    await img.decode();
    const c = document.createElement("canvas");
    c.width = largura * PNG_ESCALA;
    c.height = h;
    c.getContext("2d").drawImage(img, 0, 0, c.width, c.height);
    return new Promise((ok, falha) => {
      try { c.toBlob((b) => (b ? ok(b) : falha(new Error("o navegador não gerou o PNG"))), "image/png"); } catch (e) { falha(e); }
    });
  }

  /** Markdown do escopo, gerado pelo kg (a mesma conversão da CLI e do MCP). */
  async function montarMarkdown(alvo) {
    if (alvo.escopo === "bloco") throw new Error("o Markdown não é gerado por bloco; exporte a seção");
    const base = new URL("./", location.href).href;
    const r = await fetch(urlMarkdown(raiz.KGC.estado.doc.id, alvo.escopo, alvo.secao, base), { cache: "no-store" });
    const texto = await r.text();
    if (!r.ok) throw new Error(`o kg não gerou o Markdown (HTTP ${r.status})` + (texto ? ": " + texto.slice(0, 200) : ""));
    return texto;
  }

  function baixarBlob(blob, nome) {
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url; a.download = nome;
    document.body.append(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 10000);
  }

  /** Gera e baixa o canvas aberto no formato pedido ("html", "svg", "png" ou "md"). `opcoes`: {escopo: "documento" | "secao" |
   * "bloco", secao, bloco}; a seção padrão é a atual. Devolve o nome do arquivo. */
  async function baixar(formato, opcoes) {
    const f = FORMATOS[formato];
    if (!f) throw new Error("formato desconhecido: " + formato);
    const alvo = resolverAlvo(opcoes);
    const estado = raiz.KGC.estado;
    let blob;
    if (formato === "png") blob = await montarPng(alvo);
    else if (formato === "md") blob = new Blob([await montarMarkdown(alvo)], { type: f.mime });
    else blob = new Blob([formato === "svg" ? await montarSvg(alvo) : await montarHtml("html", alvo)], { type: f.mime });
    const nome = nomeArquivo(estado.doc.titulo || estado.doc.id, formato, alvo.parte);
    baixarBlob(blob, nome);
    return nome;
  }

  // ------------------------------------------------------------------ impressão e PDF

  const abertosAntes = [];
  /** Antes de imprimir: abre as sanfonas e as fontes (o CSS de impressão cuida do resto). Depois, devolve como estavam. */
  function antesDeImprimir() {
    for (const d of document.querySelectorAll("#principal details:not([open])")) { d.open = true; abertosAntes.push(d); }
  }
  function depoisDeImprimir() {
    for (const d of abertosAntes.splice(0)) d.open = false;
  }
  window.addEventListener("beforeprint", antesDeImprimir);
  window.addEventListener("afterprint", depoisDeImprimir);

  /** Abre o diálogo de impressão (Imprimir ou Salvar como PDF) do canvas aberto. */
  function imprimir() {
    if (!raiz.KGC.estado || !raiz.KGC.estado.doc) throw new Error("nenhum canvas aberto");
    window.print();
  }

  // ------------------------------------------------------------------ botão com menu

  /** Botão "Exportar" que abre um menu de escopo, formatos e impressão. `documento`: onde montar (o do leitor ou o do espaço do
   * grafo); `aoEscolher(formato, escopo)`: o que fazer com a escolha (`formato` "imprimir" para Imprimir / PDF); `opcoes`: {id,
   * classe, conteudo(botao), titulo, formatos (padrão todos), escopo (fixo: sem seletor de escopo nem impressão)}. */
  function criarMenu(documento, aoEscolher, opcoes) {
    const o = opcoes || {};
    const novo = (tag, attrs, texto) => {
      const e = documento.createElement(tag);
      for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, v);
      if (texto != null) e.textContent = texto;
      return e;
    };
    const base = o.id || "exportar";
    const fixo = o.escopo || null;
    let escopo = fixo || "documento";
    const caixa = novo("div", { class: "exportar" });
    const botao = novo("button", { type: "button", id: base, "aria-haspopup": "menu", "aria-expanded": "false",
      "aria-controls": base + "-menu", title: o.titulo || "Exportar como HTML, SVG, PNG, Markdown ou PDF" });
    if (o.classe) botao.className = o.classe;
    if (o.conteudo) o.conteudo(botao); else botao.textContent = "Exportar";
    const menu = novo("div", { id: base + "-menu", class: "exportar-menu", role: "menu", "aria-label": o.titulo || "Exportar" });
    menu.hidden = true;
    const itens = [];
    const radios = [];
    if (!fixo) {
      for (const id of ["documento", "secao"]) {
        const it = novo("button", { type: "button", role: "menuitemradio", "data-escopo": id, "aria-checked": String(id === escopo), tabindex: "-1" }, ESCOPOS[id]);
        it.addEventListener("click", () => { escopo = id; for (const r of radios) r.setAttribute("aria-checked", String(r === it)); });
        menu.append(it);
        itens.push(it);
        radios.push(it);
      }
      menu.append(novo("div", { role: "separator" }));
    }
    for (const id of o.formatos || Object.keys(FORMATOS)) {
      const f = FORMATOS[id];
      const it = novo("button", { type: "button", role: "menuitem", "data-formato": id, tabindex: "-1" });
      it.append(novo("strong", null, f.rotulo), novo("small", null, f.dica));
      it.addEventListener("click", () => { fechar(true); aoEscolher(id, escopo); });
      menu.append(it);
      itens.push(it);
    }
    if (!fixo) {
      menu.append(novo("div", { role: "separator" }));
      const it = novo("button", { type: "button", role: "menuitem", "data-acao": "imprimir", tabindex: "-1" });
      it.append(novo("strong", null, "Imprimir / PDF"), novo("small", null, "documento inteiro, uma seção por página"));
      it.addEventListener("click", () => { fechar(true); aoEscolher("imprimir", escopo); });
      menu.append(it);
      itens.push(it);
    }
    caixa.append(botao, menu);

    function abrir(focar) {
      menu.hidden = false;
      botao.setAttribute("aria-expanded", "true");
      if (focar) itens[0].focus();
      documento.addEventListener("pointerdown", fora, true);
    }
    function fechar(devolver) {
      if (menu.hidden) return;
      menu.hidden = true;
      botao.setAttribute("aria-expanded", "false");
      documento.removeEventListener("pointerdown", fora, true);
      if (devolver) botao.focus();
    }
    function fora(e) { if (!caixa.contains(e.target)) fechar(false); }
    botao.addEventListener("click", () => (menu.hidden ? abrir(true) : fechar(false)));
    botao.addEventListener("keydown", (e) => { if (e.key === "ArrowDown") { e.preventDefault(); abrir(true); } });
    menu.addEventListener("keydown", (e) => {
      const i = itens.indexOf(documento.activeElement);
      if (e.key === "Escape" || e.key === "Tab") { if (e.key === "Escape") e.preventDefault(); fechar(e.key === "Escape"); }
      else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        itens[(i + (e.key === "ArrowDown" ? 1 : itens.length - 1)) % itens.length].focus();
      } else if (e.key === "Home" || e.key === "End") { e.preventDefault(); itens[e.key === "Home" ? 0 : itens.length - 1].focus(); }
    });
    return caixa;
  }
  api.criarMenu = criarMenu;
  api.montarHtml = montarHtml;
  api.montarSvg = montarSvg;
  api.montarPng = montarPng;
  api.baixar = baixar;
  api.imprimir = imprimir;
  api.resolverAlvo = resolverAlvo;

  /** Executa a escolha do menu: baixa o arquivo ou imprime, anunciando o resultado (uma falha nunca interrompe a leitura). */
  function executar(formato, escopo, extra) {
    const { anunciar } = raiz.KGC;
    const msg = (e) => "Falha ao exportar: " + (e && e.message ? e.message : e);
    if (formato === "imprimir") {
      try { imprimir(); } catch (e) { anunciar(msg(e)); }
      return Promise.resolve();
    }
    return baixar(formato, { escopo, ...(extra || {}) }).then((nome) => anunciar("Canvas exportado: " + nome), (e) => anunciar(msg(e)));
  }
  api.executar = executar;

  /** Botão de exportação da barra do leitor avulso. */
  api.criarBotao = () => criarMenu(document, (formato, escopo) => { executar(formato, escopo); });

  // ------------------------------------------------------------------ ação "Exportar imagem" nos blocos visuais

  const VISUAIS = ".bloco-diagrama, .bloco-visual, .bloco-grafo";

  /** Depois de renderizar: ação "Exportar imagem" (PNG ou SVG) em cada diagrama, padrão visual, gráfico e recorte do grafo,
   * e o título das abas para a impressão. */
  function decorar(ctx, area) {
    for (const bloco of area.querySelectorAll(VISUAIS)) {
      const id = bloco.dataset.bloco;
      if (!id || bloco.querySelector(":scope > .bloco-exportar") || bloco.querySelector(":scope > .nao-suportado")) continue;
      const caixa = criarMenu(document, (formato) => { executar(formato, "bloco", { bloco: id }); }, {
        id: "exportar-bloco-" + id, classe: "fantasma", formatos: ["png", "svg"], escopo: "bloco", titulo: "Exportar a imagem deste bloco",
        conteudo: (b) => { b.textContent = "Exportar imagem"; b.setAttribute("aria-label", "Exportar imagem: " + (bloco.getAttribute("aria-label") || id)); },
      });
      const acao = document.createElement("div");
      acao.className = "bloco-exportar";
      acao.append(caixa);
      bloco.append(acao);
    }
    for (const t of area.querySelectorAll("[role=tab][aria-controls]")) {
      const p = document.getElementById(t.getAttribute("aria-controls"));
      if (p) p.setAttribute("data-titulo", t.textContent);
    }
  }
  const EXT = (raiz.KGC.extensoes = raiz.KGC.extensoes || { topo: [], secao: [], fim: [], depois: [] });
  EXT.depois.push(decorar);
})(typeof window !== "undefined" ? window : globalThis);
