/* Leitor de canvases: rotas no hash (#c=…&secao=…&foco=1), leitura única com índice e Foco, temas, destaques e
 * atualização ao vivo. Somente leitura: só faz GET (design.md D5, D7, D8). */
(function () {
  "use strict";
  const KGC = window.KGC;
  const { el, prefLer, prefEscrever, anunciar } = KGC;
  const $ = (s) => document.querySelector(s);
  const EXT = (KGC.extensoes = KGC.extensoes || { topo: [], secao: [], fim: [], depois: [] });

  const estado = { url: {}, doc: null, ctx: null, sondagem: null };
  KGC.estado = estado;

  // ---------------------------------------------------------------- modos: embutido (no espaço único), avulso e redirecionamento
  const busca = new URLSearchParams(location.search);
  const EMBUTIDO = busca.has("embutido") && window.parent !== window;
  const AVULSO = busca.has("avulso");
  KGC.embutido = EMBUTIDO;
  if (!EMBUTIDO && !AVULSO && window.top === window) {
    // canvas.html aberto direto: o lugar dos canvases é o espaço único, ao lado do grafo
    const h = KGC.lerHash(location.hash);
    const destino = new URLSearchParams();
    const legado = h.perfil ? KGC.converterPerfil(h.perfil) : null;
    for (const k of ["c", "secao", "agora"]) if (h[k]) destino.set(k, h[k]);
    if (h.foco === "1" || (legado && legado.foco)) destino.set("foco", "1");
    if (!h.c && h.no) destino.set("sel", h.no);
    location.replace("index.html" + (destino.toString() ? "#" + destino.toString() : ""));
    return;
  }
  if (EMBUTIDO) document.documentElement.classList.add("embutido");
  if (!AVULSO) window.KGFontes.ligar(document);  // escuta os botões de trecho das fontes
  // compacto = tela móvel (< 768 px). Embutido, vale a janela de topo: no desktop o painel é estreito, mas a tela não.
  const larguraRef = () => { try { return EMBUTIDO ? window.parent.innerWidth : window.innerWidth; } catch (e) { return window.innerWidth; } };
  const marcarCompacto = () => {
    const antes = document.documentElement.classList.contains("compacto");
    const agora = document.documentElement.classList.toggle("compacto", larguraRef() < 768);
    if (antes !== agora && KGC.arrumarTopo) KGC.arrumarTopo();
  };
  marcarCompacto();
  window.addEventListener("resize", marcarCompacto);
  if (EMBUTIDO) { try { window.parent.addEventListener("resize", marcarCompacto); } catch (e) { /* sem acesso ao pai */ } }
  function avisarGrafo(msg) { if (EMBUTIDO) window.parent.postMessage(msg, location.origin); }
  /** No espaço único, ativar um nó do kg foca o grafo ao lado, sem sair do canvas. */
  KGC.focarNoGrafo = (id) => { if (EMBUTIDO && id) { avisarGrafo({ tipo: "kg:focar", no: id }); return true; } return false; };

  function navegar(novo, substituir) {
    const h = KGC.montarHash(novo);
    const alvo = location.pathname + location.search + h;
    // embutido, quem guarda o histórico é o grafo: o quadro só substitui (senão o Voltar do aparelho anda dentro dele)
    if (substituir || EMBUTIDO) history.replaceState(null, "", alvo); else history.pushState(null, "", alvo);
    estado.url = KGC.lerHash(h);
    if (novo.c) avisarGrafo({ tipo: "kg:leitura", c: novo.c, secao: novo.secao || "", foco: novo.foco === true || novo.foco === "1" });
  }
  KGC.navegar = navegar;

  // ---------------------------------------------------------------- destaques semânticos no DOM

  const IGNORAR = "code, pre, a, kbd, script, style, mark, svg, textarea, input, select, button, .no-link, .cab-codigo, [data-sem-ignorar]";

  function aplicarDestaques(raiz, preparados) {
    if (!preparados.length) return 0;
    const walker = document.createTreeWalker(raiz, NodeFilter.SHOW_TEXT, {
      acceptNode: (n) => (!n.nodeValue.trim() || (n.parentElement && n.parentElement.closest(IGNORAR))
        ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
    });
    const nos = [];
    while (walker.nextNode()) nos.push(walker.currentNode);
    let total = 0;
    for (const n of nos) {
      const texto = n.nodeValue;
      const achados = KGC.encontrar(texto, preparados);
      if (!achados.length) continue;
      const frag = document.createDocumentFragment();
      let i = 0;
      for (const a of achados) {
        if (a.inicio > i) frag.append(texto.slice(i, a.inicio));
        frag.append(el("mark", { class: "sem sem-" + a.papel, "data-papel": a.papel, title: KGC.NOME_PAPEL[a.papel] },
          texto.slice(a.inicio, a.fim)));
        i = a.fim;
        total++;
      }
      if (i < texto.length) frag.append(texto.slice(i));
      n.parentNode.replaceChild(frag, n);
    }
    return total;
  }
  KGC.aplicarDestaques = aplicarDestaques;

  function legendaSemantica(termos) {
    const usados = KGC.PAPEIS.filter((p) => termos.some((t) => t.papel === p));
    if (!usados.length) return null;
    const ligado = prefLer("destaques", true);
    document.body.classList.toggle("sem-destaques", !ligado);
    const b = el("button", { type: "button", id: "alternar-destaques", "aria-pressed": String(ligado) },
      ligado ? "Destaques ligados" : "Destaques desligados");
    b.addEventListener("click", () => {
      const v = b.getAttribute("aria-pressed") !== "true";
      b.setAttribute("aria-pressed", String(v));
      b.textContent = v ? "Destaques ligados" : "Destaques desligados";
      document.body.classList.toggle("sem-destaques", !v);
      prefEscrever("destaques", v);
    });
    return el("div", { class: "legenda-sem", role: "group", "aria-label": "Legenda dos destaques" },
      el("span", null, "Leitura:"), usados.map((p) => el("span", null,
        el("mark", { class: "sem sem-" + p + " amostra", "data-sem-ignorar": true }, KGC.NOME_PAPEL[p]))), b);
  }

  /** No celular a descrição abre recolhida em 3 linhas; o botão só aparece se houver o que expandir. */
  function botaoDescricao() {
    const b = el("button", { type: "button", class: "descricao-mais", "aria-expanded": "false", "aria-controls": "descricao-doc" }, "Ler mais");
    b.addEventListener("click", () => {
      const aberta = b.getAttribute("aria-expanded") !== "true";
      b.setAttribute("aria-expanded", String(aberta));
      b.textContent = aberta ? "Ler menos" : "Ler mais";
      const p = document.getElementById("descricao-doc");
      if (p) p.classList.toggle("aberta", aberta);
    });
    const conferir = () => {
      const p = document.getElementById("descricao-doc");
      if (!p || !b.isConnected) return;
      if (p.classList.contains("aberta")) { b.hidden = false; return; }
      b.hidden = !(p.scrollHeight > p.clientHeight + 1);
    };
    requestAnimationFrame(conferir);
    window.addEventListener("resize", conferir);
    return b;
  }

  // ---------------------------------------------------------------- tema

  const { conhecido: temaConhecido, nome: nomeTema } = window.KGTemas;

  /** Encaixado ao lado do grafo, o leitor usa o tema do visualizador; avulso, o do leitor (lembrado por canvas) ou o do documento. */
  function temaDoGrafo() {
    try { return temaConhecido(window.parent.document.documentElement.dataset.tema); } catch (e) { return null; }
  }

  function aplicarTema(id, doc) {
    const t = EMBUTIDO ? temaDoGrafo() || "grafite"
      : temaConhecido(prefLer("tema:" + id, null)) || (doc && temaConhecido(doc.tema)) || "grafite";
    document.documentElement.dataset.tema = t;
    return t;
  }

  function botaoTema(id, doc) {
    const atual = aplicarTema(id, doc);
    const b = el("button", { type: "button", id: "alternar-tema", "aria-haspopup": "dialog", "aria-label": "Escolher tema (atual: " + nomeTema(atual) + ")" },
      "Tema: " + nomeTema(atual));
    const seletor = window.KGTemas.seletor((novo) => {
      prefEscrever("tema:" + id, novo);
      document.documentElement.dataset.tema = novo;
      b.textContent = "Tema: " + nomeTema(novo);
      b.setAttribute("aria-label", "Escolher tema (atual: " + nomeTema(novo) + ")");
      anunciar("Tema " + nomeTema(novo));
    });
    b.addEventListener("click", () => seletor.abrir());
    return b;
  }

  // ---------------------------------------------------------------- documento

  function data(iso) { return iso ? iso.replace("T", " ").replace(/:\d\dZ$/, "Z") : "—"; }

  function htmlFontes(doc) {
    if (!doc.fontes || !doc.fontes.length) return el("p", { class: "vazio" }, "Sem fontes.");
    const ul = el("ul", { class: "fontes" });
    // avulso (arquivo exportado): as fontes ficam como texto, sem expansão (spec "Fontes do canvas")
    ul.innerHTML = window.KGFontes.lista(doc.id, doc.fontes, { expandir: !AVULSO });
    return ul;
  }

  function avisoDesatualizado(doc) {
    if (doc.estado !== "desatualizado") return null;
    const cmd = `kg canvas atualizar ${doc.id} --revisao ${doc.revisao} --revisar`;
    const copiar = el("button", { type: "button" }, "Copiar comando");
    copiar.addEventListener("click", async () => {
      try { await navigator.clipboard.writeText(cmd); } catch (e) { /* sem área de transferência */ }
      copiar.textContent = "Copiado!";
      setTimeout(() => { copiar.textContent = "Copiar comando"; }, 1500);
    });
    const d = el("div", { class: "aviso atencao aviso-topo", role: "status", id: "aviso-desatualizado" });
    const ic = el("span", { "aria-hidden": "true" });
    ic.innerHTML = window.KG.icone("alerta");
    d.append(ic, el("div", null, el("strong", { class: "titulo-aviso" }, "Este canvas está desatualizado"),
      el("ul", null, (doc.divergencias || []).map((x) => el("li", null, x))),
      el("p", null, "Confira as mudanças, ajuste o canvas e revise-o:"),
      el("div", { class: "comando" }, el("code", null, cmd), copiar)));
    return d;
  }

  /** Nós de `nos` sob suspeita, com as divergências (spec conhecimento-canvas/armazenamento, "Apoio suspeito do canvas").
   *  Calculado do grafo na leitura: não muda o estado nem a revisão do canvas. */
  function apoioSuspeito(doc, g, agora) {
    return (doc.nos || []).map((id) => ({ id, no: g.nos.get(id) }))
      .filter((x) => x.no && KGC.statusNo(x.no, agora) === "suspeito")
      .map((x) => ({ ...x, divergencias: (x.no.ciclo && x.no.ciclo.divergencias) || [] }));
  }

  function seloApoioSuspeito(lista, agora) {
    if (!lista.length) return null;
    const n = lista.length;
    return el("details", { class: "apoio-suspeito", id: "apoio-suspeito" },
      el("summary", null, el("span", { class: "selo suspeito" }, "apoio suspeito"),
        el("span", { class: "meta" }, n === 1 ? " 1 nó explicado está sob suspeita" : ` ${n} nós explicados estão sob suspeita`)),
      el("ul", null, lista.map((x) => el("li", { "data-no": x.id }, KGC.linkNo(x.id, x.no, agora),
        x.divergencias.length ? el("ul", { class: "divergencias" }, x.divergencias.map((d) => el("li", null, d))) : null))),
      el("p", { class: "meta" }, "Confira esses nós no grafo antes de confiar no canvas."));
  }

  function botaoCompararCom(id) {
    const bt = el("button", { type: "button", class: "acao" }, "Comparar com…");
    bt.addEventListener("click", async () => {
      if (bt.dataset.aberto) return;
      bt.dataset.aberto = "1";
      try {
        const indice = await KGC.obterJSON("canvas/indice.json");
        const outros = indice.filter((x) => x.id !== id);
        if (!outros.length) { bt.replaceChildren(el("span", null, "não há outro canvas")); return; }
        const escolha = el("select", { "aria-label": "canvas para comparar" }, outros.map((x) => el("option", { value: x.id }, x.id)));
        bt.replaceChildren(escolha, " ", el("button", { type: "button" }, "Comparar"));
        bt.querySelector("button").addEventListener("click", () => navegar(
          { comparar: id + "," + escolha.value, agora: estado.url.agora }, false) || rotear());
      } catch (e) { bt.replaceChildren(el("span", null, "índice indisponível")); }
    });
    return bt;
  }

  function sobre(doc) {
    const hist = (doc.historico || []).slice().reverse();
    const opcoes = (sel) => hist.map((h) => el("option", { value: String(h.revisao), selected: String(h.revisao) === String(sel) },
      `r${h.revisao} — ${h.por}`));
    const seletorDiff = el("div", { class: "diff-seletor", "aria-label": "Comparar duas revisões" },
      "Diferenças: ",
      el("select", { "aria-label": "revisão inicial" }, opcoes(estado.url.diff ? String(estado.url.diff).split("-")[0] : hist[1] && hist[1].revisao)),
      " → ",
      el("select", { "aria-label": "revisão final" }, opcoes(estado.url.diff ? String(estado.url.diff).split("-")[1] : hist[0] && hist[0].revisao)),
      " ",
      el("button", { type: "button", class: "diff-ver" }, "Ver diferenças"));
    seletorDiff.querySelector(".diff-ver").addEventListener("click", () => {
      const selects = seletorDiff.querySelectorAll("select");
      navegar({ c: doc.id, diff: selects[0].value + "-" + selects[1].value, agora: estado.url.agora }, false);
      rotear();
    });
    return el("div", { class: "sobre" },
      el("details", { id: "historico" }, el("summary", null, `Histórico (${hist.length} revisões registradas)`),
        el("table", null, el("thead", null, el("tr", null, ["Revisão", "Em", "Por", "Nota"].map((h) => el("th", { scope: "col" }, h)))),
          el("tbody", null, hist.map((h) => el("tr", null, el("td", null, "r" + h.revisao), el("td", null, data(h.em)),
            el("td", null, h.por), el("td", null, h.nota || ""))))),
        el("p", null, seletorDiff)),
      el("details", { id: "fontes" }, el("summary", null, `Fontes (${(doc.fontes || []).length})`), htmlFontes(doc)));
  }

  function renderSecao(s, ctx, comCabecalho) {
    const sec = el("section", { class: "secao", id: "secao-" + s.id, "data-secao": s.id, "aria-labelledby": "t-secao-" + s.id });
    if (comCabecalho) {
      sec.append(el("header", null,
        s.pergunta ? el("p", { class: "pergunta" }, s.pergunta) : null,
        el("h2", { id: "t-secao-" + s.id, tabindex: "-1" }, s.titulo),
        s.lead ? el("p", { class: "lead" }, s.lead) : null));
    }
    for (const f of EXT.secao) { const x = f(ctx, s); if (x) sec.append(x); }
    sec.append(KGC.renderizarBlocos(s.blocos || [], ctx));
    return sec;
  }

  // ---------------------------------------------------------------- leitura única: documento + índice + Foco
  // (spec conhecimento-canvas/leitor: "Leitura única com índice", "Foco", "Uma posição de leitura", "Progresso")

  const reduzido = () => !!(KGC.movimentoReduzido && KGC.movimentoReduzido());
  const tituloDe = (id) => ((estado.doc && estado.doc.secoes) || []).find((s) => s.id === id)?.titulo || "";

  function progresso(id) { return prefLer("leitura:" + id, { lidas: [], ultima: null }); }
  function salvarProgresso(id, mod) {
    const p = progresso(id);
    mod(p);
    p.em = new Date().toISOString();
    prefEscrever("leitura:" + id, p);
    return p;
  }

  /** Monta o documento contínuo uma vez; o Foco e a posição só mudam atributos depois (aplicarLeitura). */
  function montarLeitura(doc, ctx, r) {
    const area = el("div", { id: "conteudo", "data-foco": "0" });
    const temSecoes = r.temSecoes;
    if (temSecoes) area.append(barraIndice(doc));
    if (doc.blocos && doc.blocos.length) area.append(el("div", { class: "abertura" }, KGC.renderizarBlocos(doc.blocos, ctx)));
    for (const s of doc.secoes || []) {
      const sec = renderSecao(s, ctx, true);
      sec.append(el("div", { class: "secao-fim", "data-fim": s.id, "aria-hidden": "true" }));
      area.append(sec);
    }
    if (temSecoes) area.append(navFoco());
    if (!temSecoes && !(doc.blocos || []).length) area.append(el("p", { class: "vazio" }, "Sem conteúdo."));
    return area;
  }

  function barraIndice(doc) {
    const lista = el("ol", { class: "indice-lista", id: "indice-lista", hidden: true }, doc.secoes.map((s, i) =>
      el("li", null, el("button", { type: "button", "data-ir": s.id },
        el("span", { class: "indice-num", "aria-hidden": "true" }, String(i + 1)),
        el("span", { class: "indice-txt" }, el("strong", null, s.titulo),
          s.pergunta ? el("small", { class: "indice-pergunta" }, s.pergunta) : null,
          s.lead ? el("small", null, s.lead) : null),
        el("span", { class: "indice-lida" }, "")))));
    const botao = el("button", { type: "button", class: "indice-botao", "aria-expanded": "false", "aria-controls": "indice-lista" },
      el("span", { class: "indice-pos" }), el("span", { class: "indice-atual" }),
      el("span", { class: "indice-seta", "aria-hidden": "true" }, "▾"));
    const barra = el("div", { class: "indice-progresso", role: "progressbar", "aria-label": "Seções lidas", "aria-valuemin": "0",
      "aria-valuemax": String(doc.secoes.length) }, el("span"));
    const continuar = el("button", { type: "button", class: "continuar", hidden: true });
    const foco = el("button", { type: "button", class: "foco-botao", "aria-pressed": "false", title: "Uma seção por vez" }, "Foco");
    // celular: a lista abre como folha inferior, com véu e atalho ao alcance do polegar
    const veu = el("div", { class: "indice-veu", "aria-hidden": "true" });
    const atalho = el("button", { type: "button", class: "indice-atalho", "aria-controls": "indice-lista", "aria-expanded": "false",
      "aria-label": "Seções do canvas" }, el("span", { class: "indice-atalho-ico", "aria-hidden": "true" }, "☰"), el("span", { class: "indice-atalho-pos" }));
    botao.addEventListener("click", () => abrirIndice(botao.getAttribute("aria-expanded") !== "true"));
    atalho.addEventListener("click", () => abrirIndice(!estado.leitura.indiceAberto, false, atalho));
    veu.addEventListener("click", () => abrirIndice(false, true));
    arrastarParaFechar(lista);
    lista.addEventListener("click", (e) => {
      const b = e.target.closest("[data-ir]");
      if (!b) return;
      abrirIndice(false);
      irPara(b.dataset.ir, { focarTitulo: true });
    });
    continuar.addEventListener("click", () => { const id = continuar.dataset.ir; continuar.hidden = true; irPara(id, { focarTitulo: true }); });
    foco.addEventListener("click", () => alternarFoco());
    return el("nav", { class: "indice", "aria-label": "Índice do canvas" },
      el("div", { class: "indice-linha" }, botao, continuar, foco), barra, veu, lista, atalho);
  }

  /** Folha inferior do índice: puxar para baixo (com a lista no topo) fecha. */
  function arrastarParaFechar(lista) {
    let y0 = null, dy = 0;
    lista.addEventListener("touchstart", (e) => {
      if (!document.documentElement.classList.contains("compacto") || lista.scrollTop > 0 || e.touches.length !== 1) { y0 = null; return; }
      y0 = e.touches[0].clientY; dy = 0;
    }, { passive: true });
    lista.addEventListener("touchmove", (e) => {
      if (y0 == null) return;
      dy = Math.max(0, e.touches[0].clientY - y0);
      lista.style.transform = dy ? `translateY(${dy}px)` : "";
    }, { passive: true });
    const soltar = () => {
      if (y0 == null) return;
      y0 = null;
      lista.style.transform = "";
      if (dy > 80) abrirIndice(false, true);
    };
    lista.addEventListener("touchend", soltar);
    lista.addEventListener("touchcancel", soltar);
  }

  function navFoco() {
    const ant = el("button", { type: "button", "data-guia": "anterior" }, "← Anterior");
    const prox = el("button", { type: "button", "data-guia": "proxima" }, "Próxima →");
    ant.addEventListener("click", () => passo(-1));
    prox.addEventListener("click", () => passo(1));
    // a posição abre o índice (no celular, a folha inferior): pular de seção sem subir até o topo
    const pos = el("button", { type: "button", class: "pos", "aria-live": "polite", "aria-controls": "indice-lista", title: "Seções do canvas" });
    pos.addEventListener("click", () => abrirIndice(!estado.leitura.indiceAberto, false, pos));
    return el("nav", { class: "guia foco-nav", "aria-label": "Navegação do Foco", hidden: true }, ant, pos, prox);
  }

  let origemIndice = null;
  function abrirIndice(abrir, devolverFoco, origem) {
    const lista = $("#indice-lista");
    if (!lista) return;
    const botao = $(".indice-botao");
    const eraAberto = !lista.hidden;
    estado.leitura.indiceAberto = !!abrir;
    lista.hidden = !abrir;
    botao.setAttribute("aria-expanded", String(!!abrir));
    const atalho = $(".indice-atalho");
    if (atalho) atalho.setAttribute("aria-expanded", String(!!abrir));
    $(".indice").classList.toggle("aberta", !!abrir);
    document.documentElement.classList.toggle("indice-aberto", !!abrir);
    if (abrir) {
      if (origem) origemIndice = origem;
      if (!eraAberto && document.documentElement.classList.contains("compacto")) {
        // folha: começa mostrando a seção atual
        const atual = lista.querySelector("[aria-current=true]");
        if (atual) requestAnimationFrame(() => atual.scrollIntoView({ block: "center" }));
        mostrarBarras();
      }
    } else {
      const volta = origemIndice && origemIndice.isConnected && origemIndice.offsetParent ? origemIndice : botao;
      origemIndice = null;
      if (devolverFoco) volta.focus();
    }
  }

  /** Aplica a posição, o Foco e o progresso ao DOM já montado e grava a URL (sem criar histórico). */
  function aplicarLeitura(opcoes) {
    const o = opcoes || {};
    const { doc } = estado;
    const L = estado.leitura;
    const area = $("#conteudo");
    if (!area || !doc) return;
    const temSecoes = (doc.secoes || []).length > 0;
    area.dataset.foco = L.foco ? "1" : "0";
    if (temSecoes) {
      const v = KGC.vizinhas(doc, L.secao);
      const lidas = new Set(progresso(doc.id).lidas || []);
      for (const sec of area.querySelectorAll(".secao")) {
        const atual = sec.dataset.secao === L.secao;
        sec.classList.toggle("atual", atual);
        sec.hidden = L.foco && !atual;
      }
      const abertura = area.querySelector(".abertura");
      if (abertura) abertura.hidden = L.foco && v.posicao !== 1;
      $(".indice-pos").textContent = `${v.posicao} de ${v.total}`;
      $(".indice-atual").textContent = tituloDe(L.secao);
      for (const b of area.querySelectorAll(".indice-lista [data-ir]")) {
        const atual = b.dataset.ir === L.secao;
        if (atual) b.setAttribute("aria-current", "true"); else b.removeAttribute("aria-current");
        const lida = lidas.has(b.dataset.ir);
        b.classList.toggle("lida", lida);
        b.querySelector(".indice-lida").textContent = atual ? "lendo" : lida ? "lida" : "";
      }
      const prog = area.querySelector(".indice-progresso");
      prog.setAttribute("aria-valuenow", String(lidas.size));
      prog.setAttribute("aria-valuetext", `${lidas.size} de ${v.total} seções lidas`);
      prog.firstChild.style.width = `${Math.round((lidas.size / v.total) * 100)}%`;
      const foco = area.querySelector(".foco-botao");
      foco.setAttribute("aria-pressed", String(L.foco));
      const nav = area.querySelector(".foco-nav");
      nav.hidden = !L.foco;
      nav.querySelector("[data-guia=anterior]").disabled = !v.anterior;
      nav.querySelector("[data-guia=proxima]").disabled = !v.proxima;
      nav.querySelector(".pos").textContent = `${v.posicao} de ${v.total}`;
      const atalhoPos = area.querySelector(".indice-atalho-pos");
      if (atalhoPos) atalhoPos.textContent = `${v.posicao}/${v.total}`;
      area.querySelector(".indice-atalho").setAttribute("aria-label", `Seções do canvas (${v.posicao} de ${v.total})`);
      abrirIndice(L.indiceAberto);
    }
    if (o.gravar !== false) gravarPosicao();
    if (temSecoes) contarLeitura();
  }

  let gravarTimer = null;
  function gravarPosicao() {
    clearTimeout(gravarTimer);
    gravarTimer = setTimeout(() => {
      const L = estado.leitura;
      const temSecoes = estado.doc && (estado.doc.secoes || []).length > 0;
      navegar({ ...estado.url, perfil: null, secao: temSecoes ? L.secao : null, foco: L.foco }, true);
      if (temSecoes) salvarProgresso(estado.doc.id, (p) => { p.ultima = L.secao; });
    }, 250);
  }

  // seção "lida": atual por 2 s, ou com o fim da seção visível
  let lidaTimer = null;
  function contarLeitura() {
    clearTimeout(lidaTimer);
    const { doc } = estado;
    const id = estado.leitura.secao;
    lidaTimer = setTimeout(() => marcarLida(doc.id, id), 2000);
  }
  function marcarLida(docId, secId) {
    if (!estado.doc || estado.doc.id !== docId) return;
    const p = progresso(docId);
    if ((p.lidas || []).includes(secId)) return;
    salvarProgresso(docId, (x) => { x.lidas = [...new Set([...(x.lidas || []), secId])]; });
    aplicarLeitura({ gravar: false });
  }

  function rolarAte(id, comportamento) {
    const alvo = document.getElementById("secao-" + id);
    if (!alvo) return;
    estado.rolagemProgramada = Date.now();
    alvo.scrollIntoView({ block: "start", behavior: comportamento || (reduzido() ? "auto" : "smooth") });
  }

  /** Vai para uma seção: no Foco, exibe só ela; no documento contínuo, rola até ela. */
  function irPara(id, opcoes) {
    const o = opcoes || {};
    if (!id || !estado.doc) return;
    estado.leitura.secao = id;
    const cont = $(".continuar");
    if (cont) cont.hidden = true;
    aplicarLeitura();
    if (estado.leitura.foco) {
      const area = $("#conteudo");
      estado.rolagemProgramada = Date.now();
      area.scrollIntoView({ block: "start", behavior: "auto" });
    } else rolarAte(id, o.comportamento);
    if (o.focarTitulo) {
      const h = document.getElementById("t-secao-" + id);
      if (h) h.focus({ preventScroll: true });
      const v = KGC.vizinhas(estado.doc, id);
      anunciar(`Seção ${v.posicao} de ${v.total}: ${tituloDe(id)}`);
    }
  }

  function passo(delta) {
    const v = KGC.vizinhas(estado.doc, estado.leitura.secao);
    const alvo = delta < 0 ? v.anterior : v.proxima;
    if (alvo) irPara(alvo, { focarTitulo: true });
  }

  function alternarFoco(ligar) {
    const L = estado.leitura;
    L.foco = ligar == null ? !L.foco : !!ligar;
    aplicarLeitura();
    if (L.foco) {
      estado.rolagemProgramada = Date.now();
      $("#conteudo").scrollIntoView({ block: "start", behavior: "auto" });
    } else {
      rolarAte(L.secao, "auto"); // desligar mantém o lugar: volta à mesma seção, não ao topo
    }
    anunciar(L.foco ? `Foco ligado: ${tituloDe(L.secao)}` : "Foco desligado: documento completo");
  }

  // posição durante a rolagem do documento contínuo
  let observador = null, observadorFim = null;
  function observarSecoes(area) {
    if (observador) observador.disconnect();
    if (observadorFim) observadorFim.disconnect();
    if (typeof IntersectionObserver === "undefined" || !area.querySelector(".secao")) return;
    observador = new IntersectionObserver((entradas) => {
      if (estado.leitura.foco) return;
      const vis = entradas.filter((e) => e.isIntersecting).sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top)[0];
      if (!vis) return;
      const id = vis.target.dataset.secao;
      if (id && id !== estado.leitura.secao) { estado.leitura.secao = id; aplicarLeitura(); }
    }, { rootMargin: "-25% 0px -65% 0px" });
    observadorFim = new IntersectionObserver((entradas) => {
      for (const e of entradas) if (e.isIntersecting && estado.doc) marcarLida(estado.doc.id, e.target.dataset.fim);
    });
    for (const sec of area.querySelectorAll(".secao")) observador.observe(sec);
    for (const fim of area.querySelectorAll(".secao-fim")) observadorFim.observe(fim);
  }

  /** Altura do que fica fixo acima do índice (cabeçalho avulso fixo), para o índice grudar logo abaixo. */
  function medirTopo() {
    const barra = document.querySelector(".barra");
    const fixo = barra && getComputedStyle(barra).position === "sticky" && getComputedStyle(barra).display !== "none" ? barra.offsetHeight : 0;
    document.documentElement.style.setProperty("--topo-fixo", fixo + "px");
  }

  /** No celular a primeira tela é do conteúdo: apoio suspeito, nós explicados e legenda dos destaques mudam para
   *  "Sobre este canvas" (os mesmos elementos, movidos; um marcador guarda o lugar de volta no desktop). */
  const MOVIDOS_TOPO = ["#apoio-suspeito", ".doc-topo .ligados", ".legenda-sem"];
  function arrumarTopo(forcar) {
    const corpo = document.querySelector(".sobre-compacto .sobre-corpo");
    if (!corpo) return;
    const compacto = forcar == null ? document.documentElement.classList.contains("compacto") : forcar;
    for (const sel of MOVIDOS_TOPO) {
      const e = document.querySelector(sel);
      if (!e) continue;
      if (!e._lugar) { e._lugar = document.createComment("lugar"); e.before(e._lugar); }
      if (compacto) corpo.append(e); else e._lugar.after(e);
    }
  }
  KGC.arrumarTopo = arrumarTopo;

  /** Faixas que rolam de lado (nós ligados, abas): um esmaecido na borda mostra que há mais para o lado. */
  const FAIXAS = ".bloco-grafo .ligados, .diagrama > .ligados, .abas-lista, .doc-topo .ligados, .legenda-sem";
  const roFaixas = typeof ResizeObserver !== "undefined" ? new ResizeObserver((es) => es.forEach((e) => marcarFaixa(e.target))) : null;
  function marcarFaixa(f) {
    const max = f.scrollWidth - f.clientWidth;
    f.classList.toggle("faixa-mais", max > 2 && f.scrollLeft < max - 2);
    f.classList.toggle("faixa-antes", max > 2 && f.scrollLeft > 2);
  }
  function observarFaixas(raiz) {
    for (const f of raiz.querySelectorAll(FAIXAS)) {
      if (f._faixa) continue;
      f._faixa = true;
      f.addEventListener("scroll", () => marcarFaixa(f), { passive: true });
      if (roFaixas) roFaixas.observe(f);
      marcarFaixa(f);
    }
  }
  /** Exportar clona o documento com o topo no lugar de sempre; devolve quem refaz o arranjo do celular. */
  KGC.desarrumarTopo = () => { arrumarTopo(false); return () => arrumarTopo(); };

  async function abrirCanvas(id, preservar) {
    const raiz = $("#principal");
    const rota = estado.rota;
    let doc;
    try {
      doc = await KGC.obterJSON("canvas/" + encodeURIComponent(id) + ".json");
      if (rota !== estado.rota) return;
    } catch (e) {
      if (rota !== estado.rota) return;
      raiz.replaceChildren(el("h1", null, "Canvas não encontrado"), el("p", null, "Não há canvas com o id ", el("code", null, id), ". ",
        el("a", { href: "#", "data-galeria": true }, "Voltar à galeria")));
      document.title = "Canvas não encontrado — kg";
      $("#acoes").replaceChildren();
      return;
    }
    const g = await KGC.grafo();
    if (rota !== estado.rota) return;
    const rolagem = preservar ? window.scrollY : 0;
    const ctx = { doc, canvasId: doc.id, grafo: g, schema: await KGC.schema(), agora: KGC.agora };
    estado.doc = doc;
    estado.ctx = ctx;
    estado.termos = KGC.preparar(doc.semantica && doc.semantica.termos);
    document.title = doc.titulo + " — kg";

    const ligados = (doc.nos || []).length ? el("div", { class: "ligados", "aria-label": "Nós do grafo explicados" },
      el("span", { class: "meta" }, "Explica:"), doc.nos.map((nid) => KGC.linkNo(nid, g.nos.get(nid), ctx.agora))) : null;
    const topo = el("header", { class: "doc-topo" },
      el("nav", { class: "meta", "aria-label": "Trilha" }, el("a", { href: "#", "data-galeria": true }, "Canvases"), el("span", { "aria-hidden": "true" }, "›"),
        el("span", null, doc.id)),
      el("h1", { id: "titulo-doc" }, doc.titulo),
      doc.descricao ? el("p", { class: "descricao", id: "descricao-doc" }, doc.descricao) : null,
      el("div", { class: "meta" },
        el("span", { class: "selo " + (doc.estado || "atual") }, doc.estado || "atual"),
        el("span", { id: "revisao-atual" }, "revisão " + doc.revisao),
        el("span", null, "atualizado " + data(doc.atualizadoEm) + " por " + doc.atualizadoPor),
        ...(doc.tags || []).map((t) => el("a", { class: "selo", href: KGC.montarHash({ tag: t }) }, "#" + t))),
      seloApoioSuspeito(apoioSuspeito(doc, g, ctx.agora), ctx.agora),
      ligados);
    const suspeitos = apoioSuspeito(doc, g, ctx.agora).length;
    const resumoSobre = el("summary", null, el("span", null, "Sobre este canvas"),
      (doc.nos || []).length ? el("span", { class: "sobre-qtd" }, `${doc.nos.length} ${doc.nos.length === 1 ? "nó" : "nós"}`) : null,
      suspeitos ? el("span", { class: "selo suspeito" }, suspeitos === 1 ? "1 suspeito" : `${suspeitos} suspeitos`) : null);
    topo.append(el("div", { class: "topo-linha" }, doc.descricao ? botaoDescricao() : null, el("details", { class: "sobre-compacto" }, resumoSobre,
      el("div", { class: "sobre-corpo" }),
      el("dl", null, el("dt", null, "Estado"), el("dd", null, doc.estado || "atual"), el("dt", null, "Revisão"), el("dd", null, "r" + doc.revisao),
        el("dt", null, "Atualizado"), el("dd", null, data(doc.atualizadoEm) + " por " + doc.atualizadoPor),
        (doc.tags || []).length ? [el("dt", null, "Tags"), el("dd", null, ...(doc.tags || []).map((t) => el("a", { class: "selo", href: KGC.montarHash({ tag: t }) }, "#" + t)))] : null))));
    const partes = [topo, avisoDesatualizado(doc)];
    if (estado.url.diff) {
      const [de, para] = String(estado.url.diff).split("-").map(Number);
      if (de && para) try { partes.push(await KGC.diferencas.painel(doc.id, de, para)); } catch (e) { /* sem diff: segue o documento */ }
    }
    for (const f of EXT.topo) partes.push(f(ctx));
    // estado de leitura: URL (nova ou legada) > documento > padrão; ao vivo, preserva o índice aberto
    const anterior = preservar && estado.leitura ? estado.leitura : null;
    const r = KGC.resolver(doc, estado.url, progresso(doc.id));
    if (r.reescrever) {
      history.replaceState(null, "", location.pathname + location.search + r.reescrever);
      estado.url = KGC.lerHash(r.reescrever);
    }
    estado.leitura = { secao: r.secao, foco: r.foco, indiceAberto: anterior ? anterior.indiceAberto : r.indiceAberto };
    const area = montarLeitura(doc, ctx, r);
    partes.push(legendaSemantica((doc.semantica && doc.semantica.termos) || []), area);
    for (const f of EXT.fim) partes.push(f(ctx));
    partes.push(sobre(doc));
    raiz.replaceChildren(...partes.filter(Boolean));
    arrumarTopo();
    $("#acoes").replaceChildren(KGC.exportar.criarBotao(), botaoCompararCom(doc.id), botaoTema(doc.id, doc));
    medirTopo();
    if (!estado.semDestaques) aplicarDestaques(area, estado.termos);
    aplicarLeitura({ gravar: !!(r.reescrever || estado.url.secao || estado.leitura.foco) });
    observarSecoes(area);
    for (const f of EXT.depois) f(ctx, area);
    observarFaixas(raiz);
    if (r.continuar && !preservar) {
      const cont = $(".continuar");
      cont.textContent = "Continuar em " + tituloDe(r.continuar);
      cont.dataset.ir = r.continuar;
      cont.hidden = false;
      estado.ofertaEm = Date.now();
    }
    if (preservar) window.scrollTo(0, rolagem);
    else if (r.secaoValida && !r.foco) requestAnimationFrame(() => rolarAte(r.secao, "auto"));
    document.body.dataset.pronto = "1";
    document.body.dataset.revisao = String(doc.revisao);
    avisarGrafo({ tipo: "kg:canvas", c: doc.id, titulo: doc.titulo });
    const voltar = document.getElementById("voltar-espaco");
    if (voltar) voltar.setAttribute("href", "index.html#c=" + encodeURIComponent(doc.id));
  }

  async function sondar() {
    if (!estado.doc || document.visibilityState !== "visible" || estado.sondando) return;
    estado.sondando = true;
    try {
      const indice = await KGC.obterJSON("canvas/indice.json");
      const r = indice.find((x) => x.id === estado.doc.id);
      if (r && (r.revisao !== estado.doc.revisao || (r.estado || "atual") !== (estado.doc.estado || "atual"))) {
        await abrirCanvas(estado.doc.id, true);
        anunciar("Canvas atualizado para a revisão " + r.revisao);
      }
    } catch (e) { /* servidor fora do ar: tenta de novo depois */ } finally { estado.sondando = false; }
  }

  async function abrirComparacao(pari) {
    const par = String(pari || "").split(",");
    const raiz = $("#principal");
    const rota = estado.rota;
    if (par.length !== 2 || !par[0] || !par[1]) {
      raiz.replaceChildren(el("h1", null, "Comparação inválida"), el("p", null, "Use #comparar=<canvas-a>,<canvas-b>."));
      document.body.dataset.pronto = "1";
      return;
    }
    aplicarTema("galeria", null);
    $("#acoes").replaceChildren(botaoTema("galeria", null));
    document.title = "Comparação — kg";
    try {
      const corpo = await KGC.diferencas.comparar(par[0], par[1], () => navegar({ agora: estado.url.agora }, false));
      if (rota !== estado.rota) return;
      raiz.replaceChildren(corpo);
    } catch (e) {
      if (rota !== estado.rota) return;
      raiz.replaceChildren(el("h1", null, "Canvas não encontrado"),
        el("p", null, "Um dos canvases (", el("code", null, par.join(", ")), ") não existe."));
    }
    if (rota === estado.rota) document.body.dataset.pronto = "1";
  }

  async function rotear() {
    const rota = (estado.rota = (estado.rota || 0) + 1);
    estado.url = KGC.lerHash(location.hash);
    KGC.agora = estado.url.agora ? new Date(estado.url.agora) : new Date();
    document.body.dataset.pronto = "";
    if (estado.url.comparar) {
      await abrirComparacao(estado.url.comparar);
    } else if (estado.url.c) {
      await abrirCanvas(estado.url.c, false);
    } else {
      estado.doc = null;
      aplicarTema("galeria", null);
      $("#acoes").replaceChildren(botaoTema("galeria", null));
      await KGC.galeria.montar($("#principal"), estado.url, navegar, () => rota === estado.rota);
      if (rota === estado.rota) document.body.dataset.pronto = "1";
    }
  }

  function teclado(e) {
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key !== "Escape" && e.target.closest && e.target.closest("input, textarea, select, [contenteditable], [role=tab], [role=application]")) return;
    if (!estado.doc || !estado.leitura) return;
    if (e.key === "Escape" && estado.leitura.indiceAberto) { e.preventDefault(); abrirIndice(false, true); return; }
    if (!estado.leitura.foco) return;
    if (e.key === "ArrowRight") { e.preventDefault(); passo(1); }
    if (e.key === "ArrowLeft") { e.preventDefault(); passo(-1); }
  }

  document.addEventListener("click", (e) => {
    const noLink = EMBUTIDO && e.target.closest('a[href^="index.html#sel="]');
    if (noLink) {
      e.preventDefault();
      KGC.focarNoGrafo(decodeURIComponent(noLink.getAttribute("href").slice("index.html#sel=".length)));
      return;
    }
    if (EMBUTIDO && e.target.closest("[data-galeria]")) { e.preventDefault(); avisarGrafo({ tipo: "kg:lista" }); return; }
    const g = e.target.closest("[data-galeria]");
    if (g) { e.preventDefault(); navegar({ agora: estado.url.agora }, false); rotear(); return; }
    const c = e.target.closest("a[data-canvas]");
    if (c) { e.preventDefault(); navegar({ c: c.dataset.canvas, agora: estado.url.agora }, false); rotear(); window.scrollTo(0, 0); return; }
    if (estado.leitura && estado.leitura.indiceAberto && !e.target.closest(".indice, .foco-nav .pos")) abrirIndice(false);
  });
  // "Continuar em" some quando o leitor começa a rolar por conta própria
  window.addEventListener("scroll", () => {
    const cont = document.querySelector(".continuar");
    if (!cont || cont.hidden) return;
    if (Date.now() - (estado.rolagemProgramada || 0) < 800 || Date.now() - (estado.ofertaEm || 0) < 800) return;
    if (window.scrollY > 120) cont.hidden = true;
  }, { passive: true });
  // celular: rolar para baixo recolhe as barras (índice aqui e cabeçalho da folha no grafo); para cima, elas voltam.
  // Assim o texto ganha a tela e o que é de navegação reaparece quando o leitor volta.
  let ultimaRolagem = 0, barrasOcultas = false;
  function definirBarras(ocultar) {
    if (ocultar === barrasOcultas) return;
    barrasOcultas = ocultar;
    const ind = document.querySelector(".indice");
    if (ind) document.documentElement.style.setProperty("--indice-h", ind.offsetHeight + "px");
    document.documentElement.classList.toggle("barras-ocultas", ocultar);
    avisarGrafo({ tipo: "kg:barras", ocultar });
  }
  function mostrarBarras() { definirBarras(false); }
  /** Diagrama em tela cheia no celular: recolhe o cabeçalho da folha enquanto a camada estiver aberta. */
  KGC.avisarBarras = (ocultar) => {
    if (!document.documentElement.classList.contains("compacto")) return;
    if (ocultar) avisarGrafo({ tipo: "kg:barras", ocultar: true });
    else { barrasOcultas = true; definirBarras(false); }  // ao fechar, tudo volta: cabeçalho da folha e índice
  };
  window.addEventListener("scroll", () => {
    const y = window.scrollY, dy = y - ultimaRolagem;
    const compacto = document.documentElement.classList.contains("compacto");
    const longe = y > innerHeight * 0.5;
    document.documentElement.classList.toggle("rolou", compacto && longe);
    if (Math.abs(dy) < 8 && y > 4) return;
    ultimaRolagem = y;
    if (!compacto || (estado.leitura && estado.leitura.indiceAberto) || document.querySelector(".diagrama.tela-cheia")) return;
    if (Date.now() - (estado.rolagemProgramada || 0) < 800) return;  // ir para uma seção não esconde nada
    definirBarras(dy > 0 && y > 120);
  }, { passive: true });
  KGC.mostrarBarras = mostrarBarras;
  window.addEventListener("resize", () => medirTopo());
  const logo = document.querySelector(".barra .logo");
  if (logo && window.KG && window.KG.icone) logo.innerHTML = window.KG.icone("logo");
  window.addEventListener("hashchange", rotear);
  window.addEventListener("popstate", rotear);
  document.addEventListener("keydown", teclado);
  estado.sondagem = setInterval(sondar, 3000);
  window.KGCanvas = { estado, sondar, rotear };
  rotear().catch((e) => {
    console.error(e);
    $("#principal").replaceChildren(el("p", { role: "alert" }, "Falha ao carregar: " + e.message));
  });
})();
