/* Núcleo do leitor de canvases: utilidades de DOM, Markdown sanitizado, preferências, dados e registro de renderers. */
(function () {
  "use strict";
  const KGC = (window.KGC = window.KGC || {});
  const B = window.KGBusca;

  const esc = (s) => String(s == null ? "" : s).replace(/[&<>"']/g, (c) =>
    ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

  /** Cria um elemento: el("div", {class: "x", "aria-label": "y"}, filho1, "texto", ...). Texto é sempre textContent. */
  function el(tag, attrs, ...filhos) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v == null || v === false) continue;
      if (k === "class") e.className = v;
      else if (k === "html") e.innerHTML = v;
      else if (k.startsWith("on") && typeof v === "function") e.addEventListener(k.slice(2), v);
      else e.setAttribute(k, v === true ? "" : String(v));
    }
    for (const f of filhos.flat()) if (f != null && f !== false) e.append(f instanceof Node ? f : document.createTextNode(String(f)));
    return e;
  }

  // ---------------------------------------------------------------- blocos de código: copiar e quebrar linhas
  // No celular o código quebra linhas por padrão (preferência única, lembrada); Copiar vale em qualquer tela.
  const quebraLigada = () => prefLer("quebrar-codigo", true);
  function aplicarQuebra(v) {
    document.documentElement.classList.toggle("sem-quebra", !v);
    for (const b of document.querySelectorAll(".cod-quebrar")) b.setAttribute("aria-pressed", String(v));
  }
  async function copiarTexto(texto) {
    try { await navigator.clipboard.writeText(texto); return true; } catch (e) { /* sem permissão: cai no método antigo */ }
    try {
      const t = el("textarea", { readonly: true, style: "position:fixed;opacity:0;top:0;left:0" });
      t.value = texto;
      document.body.append(t);
      t.select();
      const ok = document.execCommand("copy");
      t.remove();
      return ok;
    } catch (e) { return false; }
  }
  /** Barra de ações de um bloco de código; `texto()` devolve o código como foi escrito. */
  function barraCodigo(texto, rotulo) {
    const copiar = el("button", { type: "button", class: "cod-copiar", "aria-label": "Copiar " + (rotulo || "o código") }, "Copiar");
    copiar.addEventListener("click", async () => {
      const ok = await copiarTexto(texto());
      copiar.textContent = ok ? "Copiado" : "Não copiou";
      anunciar(ok ? "Código copiado" : "Não foi possível copiar");
      setTimeout(() => { copiar.textContent = "Copiar"; }, 1500);
    });
    const quebrar = el("button", { type: "button", class: "cod-quebrar", "aria-pressed": String(quebraLigada()), title: "Quebrar linhas longas" }, "Quebrar linhas");
    quebrar.addEventListener("click", () => {
      const v = quebrar.getAttribute("aria-pressed") !== "true";
      prefEscrever("quebrar-codigo", v);
      aplicarQuebra(v);
    });
    return el("span", { class: "cod-acoes", role: "toolbar", "aria-label": "Ações do código" }, quebrar, copiar);
  }
  if (typeof document !== "undefined") aplicarQuebra(quebraLigada());

  function markdown(md) {
    const html = window.marked ? window.marked.parse(String(md || ""), { gfm: true, breaks: false }) : esc(md);
    const limpo = window.DOMPurify.sanitize(html, { FORBID_TAGS: ["style", "form", "input", "iframe", "img", "video", "audio", "source", "picture", "object", "embed"], FORBID_ATTR: ["style"] });
    const d = el("div", { class: "md" });
    d.innerHTML = limpo;
    for (const a of d.querySelectorAll("a[href]")) {
      if (/^https?:/i.test(a.getAttribute("href"))) { a.target = "_blank"; a.rel = "noopener noreferrer"; }
    }
    for (const pre of d.querySelectorAll("pre")) {
      const caixa = el("div", { class: "md-codigo" });
      pre.replaceWith(caixa);
      caixa.append(el("div", { class: "md-codigo-barra" }, barraCodigo(() => pre.textContent.replace(/\n$/, ""))), pre);
    }
    return d;
  }

  function prefLer(chave, padrao) {
    try { const v = localStorage.getItem("kg-canvas:" + chave); return v == null ? padrao : JSON.parse(v); } catch (e) { return padrao; }
  }
  function prefEscrever(chave, valor) {
    try { localStorage.setItem("kg-canvas:" + chave, JSON.stringify(valor)); } catch (e) { /* sem armazenamento */ }
  }

  function anunciar(texto) {
    const a = document.getElementById("anuncio");
    if (!a) return;
    a.textContent = "";
    setTimeout(() => { a.textContent = texto; }, 30);
  }

  async function obterJSON(url) {
    const r = await fetch(url, { cache: "no-store" });
    if (!r.ok) { const e = new Error("HTTP " + r.status); e.status = r.status; throw e; }
    return r.json();
  }

  // grafo e schema carregados uma vez por página (status vivo dos nós; métricas dos gráficos de medições)
  let schemaPromessa = null;
  let grafoPromessa = null;
  /** Embutido no espaço único, o visualizador ao lado já carregou grafo e schema: o leitor usa os mesmos dados
   *  (só leitura) em vez de baixar e interpretar o graph.json de novo. */
  function doVisualizador(campo) {
    try {
      if (window.parent === window || !/[?&]embutido\b/.test(location.search)) return null;
      const e = window.parent.KG && window.parent.KG.estado;
      return (e && e[campo]) || null;
    } catch (err) { return null; }
  }
  function schema() {
    if (!schemaPromessa) {
      const pronto = doVisualizador("schema");
      schemaPromessa = (pronto ? Promise.resolve(pronto) : obterJSON("schema.json")).catch(() => ({}));
    }
    return schemaPromessa;
  }
  function grafo() {
    if (!grafoPromessa) {
      const pronto = doVisualizador("grafo");
      grafoPromessa = (pronto ? Promise.resolve(pronto) : obterJSON("graph.json")).then((g) => {
        const nos = new Map((g.nos || []).map((n) => [n.id, n]));
        return { bruto: g, nos, arestas: g.arestas || [] };
      }).catch(() => ({ bruto: { nos: [], arestas: [] }, nos: new Map(), arestas: [] }));
    }
    return grafoPromessa;
  }

  function statusNo(no, agora) {
    return no ? B.statusEfetivo(no, agora || KGC.agora || new Date()) : "ausente";
  }

  function linkNo(id, no, agora) {
    const st = statusNo(no, agora);
    const tipo = no ? no.tipo : (id.split(":")[0] || "outro");
    const a = el("a", { class: "no-link", href: "index.html#sel=" + encodeURIComponent(id), title: id, "data-no": id });
    a.innerHTML = window.KG && window.KG.iconeTipo ? window.KG.iconeTipo(tipo) : "";
    a.append(el("span", null, no ? no.titulo : id));
    if (st !== "ativo") a.append(el("span", { class: "selo " + st }, st));
    return a;
  }

  // ---------------------------------------------------------------- composição aplicada (ResizeObserver)

  const observados = new WeakMap();
  const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver((entradas) => {
    for (const e of entradas) aplicarColunas(e.target);
  }) : null;

  function aplicarColunas(alvo) {
    const cfg = observados.get(alvo);
    if (!cfg) return;
    const largura = alvo.clientWidth || alvo.getBoundingClientRect().width || 960;
    const c = KGC.colunas(cfg.n, largura, cfg.minimo, cfg.maximo, 16);
    alvo.style.setProperty("--cols", String(c));
    alvo.dataset.cols = String(c);
  }

  /** Liga o motor de composição a um contêiner de grade com n itens. */
  function compor(alvo, n, minimo, maximo) {
    observados.set(alvo, { n, minimo: minimo || 220, maximo: maximo || 4 });
    if (ro) ro.observe(alvo);
    requestAnimationFrame(() => aplicarColunas(alvo));
    return alvo;
  }

  // ---------------------------------------------------------------- renderers

  const renderers = {};
  KGC.extensoes = KGC.extensoes || { topo: [], secao: [], fim: [], depois: [] };

  function renderizarBloco(b, ctx) {
    const fn = renderers[b.tipo];
    let corpo;
    try {
      corpo = fn ? fn(b, ctx) : el("div", { class: "nao-suportado", role: "note" }, "bloco não suportado: " + b.tipo);
    } catch (e) {
      console.error(e);
      corpo = el("div", { class: "nao-suportado", role: "note" }, "não foi possível exibir o bloco " + b.id);
    }
    const envoltorio = el("section", {
      class: "bloco bloco-" + b.tipo, id: "bloco-" + b.id, "data-bloco": b.id,
      "data-importancia": b.importancia, "data-densidade": b.densidade, "data-span": b.span,
      style: b.span ? "--span:" + b.span : null, "aria-label": b.titulo || null,
    });
    if (b.titulo && !["destaque"].includes(b.tipo)) envoltorio.append(el("h3", { class: "titulo-bloco" }, b.titulo));
    envoltorio.append(corpo);
    return envoltorio;
  }

  function renderizarBlocos(lista, ctx) {
    return el("div", { class: "pilha" }, (lista || []).map((b) => renderizarBloco(b, ctx)));
  }

  Object.assign(KGC, { barraCodigo, esc, el, markdown, prefLer, prefEscrever, anunciar, obterJSON, grafo, schema, statusNo, linkNo, compor, renderers,
    renderizarBloco, renderizarBlocos, B });
})();
