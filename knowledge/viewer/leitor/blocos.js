/* Renderers dos blocos do núcleo (spec conhecimento-canvas/documento, "Blocos de conteúdo"). Texto sempre escapado;
 * Markdown sanitizado; código inerte com realce local simples. */
(function () {
  "use strict";
  const KGC = window.KGC;
  const { el, markdown, renderers, renderizarBlocos, compor, prefLer, prefEscrever } = KGC;
  const icone = (n) => (window.KG && window.KG.icone ? window.KG.icone(n) : "");

  // ---------------------------------------------------------------- código

  const PALAVRAS = new Set(("func function return if else for while do switch case break continue const let var def class " +
    "import from export package type interface struct public private protected static new try catch finally throw async await " +
    "yield nil null None true false True False self this select insert update delete where join create table go defer range " +
    "map chan fn pub mut impl use enum match in of not and or is lambda with as").split(" "));
  const TOKEN = /(\/\/.*$|#.*$|--\s.*$|\/\*.*?\*\/)|("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|`[^`]*`)|(\b\d+(?:\.\d+)?\b)|([A-Za-z_][A-Za-z0-9_]*)/g;

  function realcar(linha, linguagem) {
    const frag = document.createDocumentFragment();
    let ultimo = 0;
    const comentarioHash = !/^(go|js|javascript|ts|typescript|java|c|cpp|rust|kotlin|swift|json)$/i.test(linguagem || "");
    for (const m of linha.matchAll(TOKEN)) {
      let classe = null;
      if (m[1]) classe = m[1].startsWith("#") && !comentarioHash ? null : "tk-comentario";
      else if (m[2]) classe = "tk-texto";
      else if (m[3]) classe = "tk-numero";
      else if (m[4] && PALAVRAS.has(m[4])) classe = "tk-chave";
      if (!classe) continue;
      if (m.index > ultimo) frag.append(linha.slice(ultimo, m.index));
      frag.append(el("span", { class: classe }, m[0]));
      ultimo = m.index + m[0].length;
    }
    if (ultimo < linha.length) frag.append(linha.slice(ultimo));
    return frag;
  }

  function blocoCodigo(codigo, linguagem, arquivo) {
    const pre = el("pre", { tabindex: "0", "aria-label": "Código" + (arquivo ? " de " + arquivo : "") });
    const code = el("code");
    String(codigo).split("\n").forEach((l, i) => {
      const s = el("span", { class: "linha", "data-n": i + 1, "data-linha": i + 1 });
      s.append(realcar(l, linguagem));
      code.append(s);
    });
    pre.append(code);
    // caminho longo: a pasta encolhe com reticências e o nome do arquivo fica inteiro (o fim é o que identifica)
    const corte = arquivo ? Math.max(String(arquivo).lastIndexOf("/") + 1, 0) : 0;
    const nome = arquivo ? el("span", { class: "cab-arquivo", title: arquivo },
      corte ? el("span", { class: "cab-pasta" }, String(arquivo).slice(0, corte)) : null, el("span", { class: "cab-nome" }, String(arquivo).slice(corte))) : el("span");
    const cab = el("div", { class: "cab-codigo" }, nome, linguagem ? el("span", { class: "cab-ling" }, linguagem) : null,
      KGC.barraCodigo(() => String(codigo), arquivo ? "o código de " + arquivo : "o código"));
    return el("div", { class: "codigo" }, cab, pre);
  }
  KGC.blocoCodigo = blocoCodigo;

  // ---------------------------------------------------------------- blocos simples

  renderers.markdown = (b) => markdown(b.texto);

  renderers.cabecalho = (b) => el("h" + Math.min(6, (b.nivel || 2) + 1), { class: "cabecalho" }, b.texto);

  renderers.destaque = (b) => el("div", { class: "destaque" },
    el("h2", null, b.titulo), b.subtitulo ? el("p", { class: "subtitulo" }, b.subtitulo) : null, b.texto ? markdown(b.texto) : null);

  const ICONE_AVISO = { info: "ajuda", sucesso: "pulso", atencao: "alerta", perigo: "alerta" };
  const NOME_AVISO = { info: "Nota", sucesso: "Sucesso", atencao: "Atenção", perigo: "Perigo" };
  renderers.aviso = (b) => {
    const v = b.variante || "info";
    const d = el("div", { class: "aviso " + v, role: v === "perigo" ? "alert" : "note" });
    const ic = el("span", { "aria-hidden": "true" });
    ic.innerHTML = icone(ICONE_AVISO[v]);
    d.append(ic, el("div", null, el("span", { class: "variante" }, NOME_AVISO[v]), markdown(b.texto)));
    return d;
  };

  renderers.lista = (b) => el(b.ordenada ? "ol" : "ul", { class: "lista" }, b.itens.map((t) => el("li", null, t)));

  renderers.checklist = (b, ctx) => {
    const chave = "check:" + ctx.canvasId + ":" + b.id;
    const marcados = new Set(prefLer(chave, []));
    const prog = el("p", { class: "progresso", "aria-live": "polite" });
    const atualizar = () => { prog.textContent = `${marcados.size} de ${b.itens.length} concluídos`; };
    const ul = el("ul", { class: "checklist" }, b.itens.map((it) => {
      const cb = el("input", { type: "checkbox", "data-item": it.id });
      cb.checked = marcados.has(it.id);
      const label = el("label", { class: cb.checked ? "feito" : "" }, cb,
        el("span", null, it.rotulo, it.detalhes ? el("small", null, it.detalhes) : null));
      cb.addEventListener("change", () => {
        if (cb.checked) marcados.add(it.id); else marcados.delete(it.id);
        label.className = cb.checked ? "feito" : "";
        prefEscrever(chave, [...marcados]);
        atualizar();
      });
      return el("li", null, label);
    }));
    atualizar();
    return el("div", null, ul, prog);
  };

  // células de tabela: texto escapado, com links Markdown ([texto](https://…)), URLs soltas e `código` viram elementos
  const INLINE = /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)|(https?:\/\/[^\s<>()]+[^\s<>().,;:!?])|`([^`]+)`/g;
  function encurtarUrl(u) {
    const s = u.replace(/^https?:\/\//, "").replace(/\/$/, "");
    return s.length <= 40 ? s : s.slice(0, 18) + "…" + s.slice(-18);
  }
  /** Identificador longo (id de nó, caminho, URL) ganha pontos de quebra após os separadores, sem mudar o texto. */
  function quebravel(s) {
    const frag = document.createDocumentFragment();
    s.split(/(\S{25,})/).forEach((p, i) => {
      if (!(i % 2)) { if (p) frag.append(p); return; }
      p.split(/(?<=[/:_#|.\-])/).forEach((q, j) => { if (j) frag.append(document.createElement("wbr")); frag.append(q); });
    });
    return frag;
  }
  function celula(valor) {
    const texto = String(valor);
    const frag = document.createDocumentFragment();
    let ultimo = 0;
    for (const m of texto.matchAll(INLINE)) {
      if (m.index > ultimo) frag.append(quebravel(texto.slice(ultimo, m.index)));
      if (m[4] != null) frag.append(el("code", null, m[4]));
      else {
        const href = m[2] || m[3];
        frag.append(el("a", { href, target: "_blank", rel: "noopener noreferrer", title: href }, m[1] || encurtarUrl(href)));
      }
      ultimo = m.index + m[0].length;
    }
    if (ultimo < texto.length) frag.append(quebravel(texto.slice(ultimo)));
    return frag;
  }
  KGC.celulaTabela = celula;

  renderers.tabela = (b) => {
    const num = (v) => typeof v === "number" || /^-?\d+(?:[.,]\d+)?%?$/.test(String(v));
    // coluna "curta" (ID, nível, estado…): o valor não quebra
    const curtas = b.colunas.map((_, i) => b.linhas.every((l) => String(l[i] ?? "").length <= 18));
    // alinhada à direita só a coluna toda numérica: "1.1" ao lado de "1.1, 1.2" fica à esquerda como o resto
    const numericas = b.colunas.map((_, i) => b.linhas.every((l) => ["", "—"].includes(String(l[i] ?? "")) || num(l[i])));
    const t = el("table", null,
      b.legenda ? el("caption", null, b.legenda) : null,
      el("thead", null, el("tr", null, b.colunas.map((c) => el("th", { scope: "col" }, c)))),
      el("tbody", null, b.linhas.map((l) => el("tr", null, l.map((c, i) => el(i === 0 ? "th" : "td",
        { scope: i === 0 ? "row" : null, class: [i && numericas[i] && num(c) ? "num" : "", curtas[i] ? "curta" : ""].join(" ").trim() || null,
          "data-col": b.colunas[i] || "" }, celula(c)))))));
    const caixa = el("div", { class: "tabela", tabindex: "0", role: "region", "aria-label": b.legenda || b.titulo || "Tabela" }, t);
    // 3+ colunas cujo corpo não cabe na largura sem quebrar linhas (o cabeçalho pode quebrar): no celular (CSS .compacto), cada linha vira um cartão
    // com o rótulo da coluna ao lado do valor. Tabela que cabe (ex.: só números) continua tabela.
    if (b.colunas.length >= 3 && window.ResizeObserver) {
      let largura = -1;
      new ResizeObserver(() => {
        const w = caixa.clientWidth;
        if (!w || w === largura) return;
        largura = w;
        caixa.classList.remove("cartoes");
        caixa.classList.add("medindo");
        const naoCabe = t.scrollWidth > caixa.clientWidth + 1;
        caixa.classList.remove("medindo");
        caixa.classList.toggle("cartoes", naoCabe);
      }).observe(caixa);
    }
    return caixa;
  };

  renderers.codigo = (b) => blocoCodigo(b.codigo, b.linguagem, b.arquivo);

  renderers.metrica = (b) => el("div", { class: "metrica" },
    el("div", { class: "rotulo" }, b.rotulo), el("div", { class: "valor" }, String(b.valor)),
    b.variacao || b.tendencia ? el("div", { class: "variacao", "data-tendencia": b.tendencia },
      b.variacao || { alta: "em alta", baixa: "em baixa", estavel: "estável" }[b.tendencia]) : null,
    b.contexto ? el("div", { class: "variacao" }, b.contexto) : null);

  renderers.cartoes = (b, ctx) => {
    const g = el("div", { class: "grade-compor", "data-composicao": b.composicao }, b.itens.map((it) => {
      const no = it.no && ctx.grafo ? ctx.grafo.nos.get(it.no) : null;
      return el("article", { class: "cartao" },
        it.rotulo ? el("div", { class: "rotulo" }, it.rotulo) : null,
        el("h3", null, it.titulo), it.texto ? markdown(it.texto) : null,
        it.no ? el("div", { class: "ligados" }, KGC.linkNo(it.no, no, ctx.agora)) : null);
    }));
    return compor(g, b.itens.length, b.composicao === "assimetrica" ? 280 : 220);
  };

  renderers.etapas = (b) => el("ol", { class: "etapas" }, b.itens.map((it) =>
    el("li", null, el("h3", null, it.titulo), it.texto ? markdown(it.texto) : null)));

  renderers.comparacao = (b) => compor(el("div", { class: "comparacao" }, b.colunas.map((c) =>
    el("article", { class: "cartao", "data-destaque": c.destaque ? "1" : null },
      el("h3", null, c.titulo), c.texto ? markdown(c.texto) : null,
      c.itens && c.itens.length ? el("ul", null, c.itens.map((t) => el("li", null, t))) : null))), b.colunas.length, 200);

  renderers.abas = (b, ctx) => {
    const base = "abas-" + b.id;
    const lista = el("div", { class: "abas-lista", role: "tablist", "aria-label": b.titulo || "Abas" });
    const paineis = [];
    const ativar = (i, focar) => {
      [...lista.children].forEach((t, j) => { t.setAttribute("aria-selected", String(i === j)); t.tabIndex = i === j ? 0 : -1; });
      paineis.forEach((p, j) => { p.hidden = i !== j; });
      if (focar) lista.children[i].focus();
    };
    b.abas.forEach((a, i) => {
      const tab = el("button", { type: "button", role: "tab", id: `${base}-t-${a.id}`, "aria-controls": `${base}-p-${a.id}` }, a.titulo);
      tab.addEventListener("click", () => ativar(i));
      tab.addEventListener("keydown", (e) => {
        if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
          e.preventDefault();
          ativar((i + (e.key === "ArrowRight" ? 1 : b.abas.length - 1)) % b.abas.length, true);
        }
      });
      lista.append(tab);
      const p = el("div", { role: "tabpanel", id: `${base}-p-${a.id}`, "aria-labelledby": `${base}-t-${a.id}`, tabindex: "0" },
        renderizarBlocos(a.blocos, ctx));
      paineis.push(p);
    });
    const d = el("div", null, lista, paineis);
    ativar(0);
    return d;
  };

  renderers.sanfona = (b, ctx) => el("div", null, b.itens.map((it) =>
    el("details", { class: "sanfona" }, el("summary", null, it.titulo), renderizarBlocos(it.blocos, ctx))));

  function noArvore(n) {
    return el("li", null, el("span", null, n.rotulo), n.detalhes ? el("small", null, n.detalhes) : null,
      n.filhos && n.filhos.length ? el("ul", null, n.filhos.map(noArvore)) : null);
  }
  renderers.arvore = (b) => el("ul", { class: "arvore" }, noArvore(b.raiz));

  // grade só de métricas: no celular cabem 2 por linha (cartões e demais blocos continuam com o mínimo de 200 px)
  renderers.grade = (b, ctx) => {
    const soMetricas = b.blocos.every((x) => x.tipo === "metrica");
    const minimo = soMetricas && document.documentElement.classList.contains("compacto") ? 140 : 200;
    return compor(el("div", { class: "grade-compor", "data-composicao": b.composicao },
      b.blocos.map((x) => KGC.renderizarBloco(x, ctx))), b.blocos.length, minimo);
  };

  // ---------------------------------------------------------------- recorte vivo do grafo

  /** Nós e arestas do recorte: os citados e vizinhos até a profundidade, pelas relações pedidas (sem obsoletos). */
  function recorte(b, g, agora) {
    const prof = b.profundidade || 0;
    const rels = b.relacoes && b.relacoes.length ? new Set(b.relacoes) : null;
    const adj = new Map();
    for (const a of g.arestas) {
      if (rels && !rels.has(a.tipo)) continue;
      if (KGC.statusNo(a, agora) === "obsoleto") continue;
      for (const [x, y] of [[a.origem, a.destino], [a.destino, a.origem]]) {
        if (!adj.has(x)) adj.set(x, []);
        adj.get(x).push(y);
      }
    }
    const ids = new Set(b.nos);
    let fronteira = [...b.nos];
    for (let d = 0; d < prof; d++) {
      const prox = [];
      for (const id of fronteira) for (const v of adj.get(id) || []) {
        if (!ids.has(v) && g.nos.has(v) && KGC.statusNo(g.nos.get(v), agora) !== "obsoleto") { ids.add(v); prox.push(v); }
      }
      fronteira = prox;
    }
    const arestas = g.arestas.filter((a) => ids.has(a.origem) && ids.has(a.destino) && (!rels || rels.has(a.tipo))
      && KGC.statusNo(a, agora) !== "obsoleto");
    return { ids: [...ids], citados: new Set(b.nos), arestas };
  }
  KGC.recorte = recorte;

  function listaRecorte(r, g, agora) {
    const titulo = (id) => (g.nos.get(id) ? g.nos.get(id).titulo : id);
    return el("div", { class: "grafo-lista" },
      el("div", { class: "ligados" }, r.ids.map((id) => KGC.linkNo(id, g.nos.get(id), agora))),
      r.arestas.length ? el("ul", { class: "grafo-rel", "aria-label": "Relações" }, r.arestas.map((a) =>
        el("li", null, `${titulo(a.origem)} → ${a.tipo} → ${titulo(a.destino)}`,
          a.descricao ? el("span", { class: "vh" }, ": " + a.descricao) : null))) : null);
  }
  KGC.listaRecorte = listaRecorte;

  renderers.grafo = (b, ctx) => {
    const g = ctx.grafo;
    if (!g) return el("p", { class: "vazio" }, "Carregando o grafo…");
    const r = recorte(b, g, ctx.agora);
    if (KGC.desenharRecorte) return KGC.desenharRecorte(b, r, g, ctx);
    return listaRecorte(r, g, ctx.agora);
  };
})();
