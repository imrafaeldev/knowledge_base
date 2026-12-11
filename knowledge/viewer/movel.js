/* Telas móveis (xsmall < 480 px, small 480–767 px): grafo primeiro e folhas sob demanda (spec visualizador-movel).
 * O layout em si é CSS (@media); este módulo cuida do estado: qual folha está aberta (uma por vez) e em que altura,
 * barra inferior, véu, foco, Escape, botão Voltar do sistema, gestos de arraste, faixa de prévia com as ações do
 * elemento selecionado, menu de toque longo, toque tolerante, controles enxutos e enquadramento legível.
 * Fora do móvel, nada aqui muda a interface. */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, esc, estado, lerFiltros, prefLer, prefEscrever } = KG;
  const mq = window.matchMedia("(max-width: 767px)");
  const FOLHAS = ["filtros", "painel", "canvas"];
  const ZOOM_LEGIVEL = 0.6;   // abaixo disso, no celular, só hubs têm rótulo e os nós viram pontos
  const RAIO_TOQUE = 24;      // px de tolerância ao redor do nó para um toque "quase em cima"
  const LIMIAR_ARRASTE = 48;  // px de arraste vertical que contam como gesto

  let folha = null;
  let altura = "cheia";       // altura da folha de detalhes: "metade" (grafo visível acima) ou "cheia"
  let origem = null;          // botão que abriu a folha (o foco volta a ele)

  const ativo = () => mq.matches;

  // ---------------------------------------------------------------- medidas (obstruções sobre o grafo)

  function medir() {
    const raiz = document.documentElement.style;
    const nav = $("#nav-movel"), previa = $("#previa");
    raiz.setProperty("--nav-altura", (ativo() && !nav.hidden ? nav.offsetHeight : 0) + "px");
    raiz.setProperty("--previa-altura", (ativo() && !previa.hidden ? previa.offsetHeight : 0) + "px");
  }

  /** Retângulo livre do grafo (coordenadas do #cy), descontando barra inferior, prévia e folha em meia altura. */
  function areaLivre() {
    const cy = estado.cy;
    const caixa = $("#cy").getBoundingClientRect();
    let fundo = caixa.bottom;
    for (const sel of ["#nav-movel", "#previa"]) {
      const el = $(sel);
      if (el && !el.hidden && getComputedStyle(el).display !== "none") fundo = Math.min(fundo, el.getBoundingClientRect().top);
    }
    if (folha === "painel" && altura === "metade") fundo = Math.min(fundo, $("#painel").getBoundingClientRect().top);
    return { x1: 0, y1: 0, x2: cy.width(), y2: Math.max(80, fundo - caixa.top) };
  }

  // ---------------------------------------------------------------- enquadramento legível

  function animarOuAplicar(alvo, animar) {
    const cy = estado.cy;
    cy.stop(true, false);
    if (animar === false || KG.movimento.reduzido()) { cy.viewport(alvo); return; }
    cy.animate(alvo, { duration: 350, easing: "ease-in-out-cubic" });
  }

  /** Pan que põe o ponto do modelo `p` no centro da área livre com o zoom `z`. */
  function panPara(p, z, area) {
    return { x: (area.x1 + area.x2) / 2 - p.x * z, y: (area.y1 + area.y2) / 2 - p.y * z };
  }

  /**
   * Ajusta os elementos à área livre (sem ficar sob a barra inferior ou a prévia). Com `legivel`, se o ajuste
   * deixaria os nós ilegíveis, aproxima até o zoom legível na região mais conectada e avisa como ver tudo.
   */
  function enquadrar(eles, opcoes) {
    const o = opcoes || {};
    const cy = estado.cy;
    if (!eles || !eles.length) return false;
    const area = areaLivre();
    const bb = eles.boundingBox();
    const folga = 24;
    const w = Math.max(1, bb.w), h = Math.max(1, bb.h);
    let z = Math.min((area.x2 - area.x1 - 2 * folga) / w, (area.y2 - area.y1 - 2 * folga) / h);
    z = Math.max(cy.minZoom(), Math.min(cy.maxZoom(), z, 1.6));
    let centro = { x: bb.x1 + w / 2, y: bb.y1 + h / 2 };
    let parcial = false;
    if (o.legivel && z < ZOOM_LEGIVEL) {
      const nos = eles.nodes(":childless");
      const sel = lerFiltros().sel && cy.getElementById(lerFiltros().sel);
      const ancora = sel && sel.length && sel.isNode() ? sel : nos.length ? nos.max((n) => n.degree(false)).ele : null;
      if (ancora) {
        // centro de massa da vizinhança da âncora: a região mais conectada, não um nó na borda dela
        const viz = ancora.closedNeighborhood("node:childless");
        let sx = 0, sy = 0;
        viz.forEach((n) => { const p = n.position(); sx += p.x; sy += p.y; });
        centro = { x: sx / viz.length, y: sy / viz.length };
        z = ZOOM_LEGIVEL;
        parcial = true;
      }
    }
    animarOuAplicar({ zoom: z, pan: panPara(centro, z, area) }, o.animar);
    if (parcial) {
      aviso("Mostrando a região mais conectada.", "Ver tudo", () => enquadrar(cy.elements(), { legivel: false }));
      cy.one("tapstart", () => esconderAviso());
    }
    return parcial;
  }

  /** Centraliza o elemento na área livre (acima da prévia ou da folha em meia altura), sem afastar. */
  function centralizarNaArea(el, animar) {
    const cy = estado.cy;
    if (!el || !el.length) return;
    const area = areaLivre();
    const z = Math.max(cy.zoom(), ZOOM_LEGIVEL + 0.2);
    const bb = el.boundingBox();
    animarOuAplicar({ zoom: z, pan: panPara({ x: bb.x1 + bb.w / 2, y: bb.y1 + bb.h / 2 }, z, area) }, animar);
  }

  // ---------------------------------------------------------------- aviso efêmero acima da barra

  let avisoTempo = 0;
  function aviso(texto, rotuloAcao, acao, ms) {
    if (!ativo()) return;
    const el = $("#aviso-movel");
    el.querySelector(".txt").textContent = texto;
    const b = el.querySelector(".acao");
    b.hidden = !rotuloAcao;
    b.textContent = rotuloAcao || "";
    b.onclick = acao ? () => { esconderAviso(); acao(); } : null;
    el.hidden = false;
    clearTimeout(avisoTempo);
    avisoTempo = setTimeout(esconderAviso, ms || 6000);
  }
  function esconderAviso() { clearTimeout(avisoTempo); const el = $("#aviso-movel"); if (el) el.hidden = true; }

  // ---------------------------------------------------------------- Voltar do sistema (histórico)

  // Uma única entrada-sentinela no histórico enquanto houver camada aberta (folha, paleta ou menu do nó):
  // o Voltar do aparelho fecha a camada de cima em vez de sair da página. Fechar pela interface consome a sentinela.
  let sentinela = false;
  let tamanhoSentinela = 0;          // history.length logo após empilhar: uma navegação nova muda esse número, o Voltar não
  let ignorarPop = 0;
  let urlAoRecuar = "";
  const camadasExtras = new Set();   // "palette", "menu"
  const algumaCamada = () => !!folha || camadasExtras.size > 0;

  function empurrarSentinela() {
    if (!ativo() || sentinela) return;
    try {
      history.pushState({ kgCamada: 1 }, "", location.href);
      sentinela = true;
      tamanhoSentinela = history.length;
    } catch (e) { /* sem histórico */ }
  }
  function recuarSentinela() {
    // adiado: se outra camada abrir em seguida (paleta → canvas), a mesma sentinela continua valendo
    setTimeout(() => {
      if (!sentinela || algumaCamada()) return;
      sentinela = false;
      if (!(history.state && history.state.kgCamada)) return;   // a sentinela já não está no topo
      ignorarPop++;
      urlAoRecuar = location.href;
      history.back();
    }, 0);
  }
  function camadaAberta(nome) { camadasExtras.add(nome); empurrarSentinela(); }
  function camadaFechada(nome) { camadasExtras.delete(nome); recuarSentinela(); }

  /** A entrada de baixo guarda a URL de quando a camada abriu: o estado atual do grafo prevalece. */
  function restaurarUrl(url) {
    if (url && location.href !== url) history.replaceState(history.state, "", url);
  }

  function aoVoltar() {
    if (ignorarPop > 0) { ignorarPop--; restaurarUrl(urlAoRecuar); return; }
    if (!sentinela) return;
    // trocar o hash (link, URL editada) também dispara popstate, mas empilha uma entrada nova: não é o Voltar
    if (history.length !== tamanhoSentinela || (history.state && history.state.kgCamada)) { sentinela = false; return; }
    sentinela = false;
    restaurarUrl(KG.urlVigente);
    if (camadasExtras.has("menu")) fecharMenu(true);
    else if (camadasExtras.has("palette")) { camadasExtras.delete("palette"); KG.palette.fechar(true); }
    else if (folha === "painel" && altura === "cheia" && lerFiltros().sel && !(KG.espaco && KG.espaco.aberto())) definirAltura("metade");
    else if (folha) fechar(true, { semHistorico: true });
    if (algumaCamada()) empurrarSentinela();
  }

  // ---------------------------------------------------------------- folhas

  function marcarNav() {
    const atual = ativo() ? folha || "grafo" : "grafo";
    for (const b of document.querySelectorAll("#nav-movel [data-folha]")) {
      const sel = b.dataset.folha === atual;
      if (b.dataset.folha === "grafo") b.setAttribute("aria-current", String(sel));
      else { b.setAttribute("aria-expanded", String(sel)); if (sel) b.setAttribute("aria-current", "true"); else b.removeAttribute("aria-current"); }
    }
  }

  function aplicar() {
    const f = ativo() ? folha : null;
    document.body.dataset.folha = f || "";
    document.body.dataset.altura = f === "painel" ? altura : "";
    // em meia altura o grafo acima continua tocável: sem véu
    $("#veu-movel").hidden = !f || (f === "painel" && altura === "metade");
    // barra inferior e busca do cabeçalho só existem no móvel; no desktop ficam ocultas
    $("#nav-movel").hidden = !ativo();
    $("#btn-busca-movel").hidden = !ativo();
    marcarNav();
    for (const id of ["#filtros", "#painel"]) {
      const aberta = (id === "#filtros" && f === "filtros") || (id === "#painel" && (f === "painel" || f === "canvas"));
      if (ativo()) { $(id).setAttribute("aria-hidden", String(!aberta)); } else $(id).removeAttribute("aria-hidden");
    }
    const botaoAltura = document.querySelector('[data-folha-topo="painel"] .folha-altura');
    if (botaoAltura) {
      const metade = altura === "metade";
      botaoAltura.setAttribute("aria-label", metade ? "Expandir a folha" : "Reduzir a folha à metade");
      botaoAltura.title = metade ? "Expandir" : "Reduzir";
      botaoAltura.innerHTML = KG.icone(metade ? "expandir" : "menos");
      botaoAltura.hidden = !lerFiltros().sel;
    }
    atualizarPrevia();
    medir();
  }

  function abrir(qual, botao, opcoes) {
    if (!ativo() || !FOLHAS.includes(qual)) return;
    const o = opcoes || {};
    const mudou = folha !== qual;
    const alturaAntes = altura;
    folha = qual;
    altura = qual === "painel" ? o.altura || (mudou ? "cheia" : altura) : "cheia";
    if (botao) origem = botao;
    esconderAviso();
    fecharControles();
    aplicar();
    empurrarSentinela();
    if (mudou) {
      const alvo = qual === "filtros" ? $("#filtros") : $("#painel");
      alvo.tabIndex = -1;
      alvo.focus({ preventScroll: true });
      if (qual !== "canvas") alvo.scrollTop = 0;
    }
    if (qual === "painel" && altura === "metade" && (mudou || alturaAntes !== "metade")) centralizarSelecao();
  }

  function definirAltura(a) {
    if (folha !== "painel" || altura === a) return;
    altura = a;
    aplicar();
    if (a === "metade") centralizarSelecao();
  }

  function centralizarSelecao() {
    const sel = lerFiltros().sel;
    const el = sel && estado.cy.getElementById(sel);
    if (el && el.length) requestAnimationFrame(() => centralizarNaArea(el));
  }

  function fechar(devolverFoco, opcoes) {
    if (!folha) return;
    const o = opcoes || {};
    folha = null;
    altura = "cheia";
    aplicar();
    if (!o.semHistorico) recuarSentinela();
    if (devolverFoco !== false) {
      const b = origem && origem.isConnected && !origem.closest("[hidden]") ? origem : document.querySelector('#nav-movel [data-folha="grafo"]');
      if (b) b.focus({ preventScroll: true });
    }
    origem = null;
  }

  function cliqueNav(e) {
    const b = e.target.closest("[data-folha]");
    if (!b) return;
    const qual = b.dataset.folha;
    if (qual === "grafo") { fechar(); return; }
    if (folha === qual && qual !== "painel") { fechar(); return; }
    if (qual === "filtros") { abrir("filtros", b); return; }
    if (qual === "painel") {
      // com um canvas aberto, "Detalhes" mostra o inspector (a aba Canvas fica para o botão Canvas)
      if (KG.espaco && KG.espaco.aberto()) KG.espaco.ativarAba("inspector", false, false, b);
      else abrir("painel", b, { altura: "cheia" });
      return;
    }
    if (qual === "canvas") {
      if (KG.espaco && KG.espaco.aberto()) KG.espaco.ativarAba("canvas", false, false, b);
      else { abrir("filtros", b); KG.espaco && KG.espaco.mostrarLista(); }
    }
  }

  // ---------------------------------------------------------------- gestos de arraste vertical

  /** Arraste vertical num elemento (alça, cabeçalho da folha, prévia); botões internos continuam clicáveis. */
  function arrastavel(el, aoSoltar, aoMover) {
    let ini = null;
    el.addEventListener("pointerdown", (e) => {
      if (!ativo() || e.button > 0) return;
      if (e.target.closest("button, a, input, select, [role=toolbar]")) return;
      ini = { y: e.clientY, t: performance.now(), id: e.pointerId };
    });
    el.addEventListener("pointermove", (e) => {
      if (!ini || e.pointerId !== ini.id) return;
      const dy = e.clientY - ini.y;
      if (Math.abs(dy) > 8 && !el.hasPointerCapture(e.pointerId)) { try { el.setPointerCapture(e.pointerId); } catch (x) { /* já solto */ } }
      if (aoMover) aoMover(dy);
    });
    const fim = (e) => {
      if (!ini || e.pointerId !== ini.id) return;
      const dy = e.clientY - ini.y;
      const v = dy / Math.max(1, performance.now() - ini.t);   // px/ms; um "peteleco" conta mesmo curto
      ini = null;
      if (aoMover) aoMover(0);
      if (Math.abs(dy) >= LIMIAR_ARRASTE || (Math.abs(dy) > 16 && Math.abs(v) > 0.5)) aoSoltar(dy < 0 ? "cima" : "baixo");
    };
    el.addEventListener("pointerup", fim);
    el.addEventListener("pointercancel", (e) => { if (ini && e.pointerId === ini.id) { ini = null; if (aoMover) aoMover(0); } });
  }

  function deslocar(el) {
    return (dy) => {
      if (KG.movimento.reduzido()) return;
      el.style.transform = dy ? `translateY(${Math.max(-40, dy)}px)` : "";
      el.style.transition = dy ? "none" : "";
    };
  }

  // ---------------------------------------------------------------- ações do elemento selecionado

  const CURTO = { focar: "Focar", impacto: "Impacto", dependencias: "Dependências", caminho: "Caminho", "ir-origem": "Origem",
    "ir-destino": "Destino", desafixar: "Desafixar", "copiar-id": "Copiar id" };

  function comandosDaSelecao() {
    const ctx = KG.comandos.contexto();
    return KG.comandos.lista.filter((c) => c.toolbar && (!c.disponivel || c.disponivel(ctx))).map((c) => {
      const longo = c.rotuloCtx ? c.rotuloCtx(ctx) : c.rotulo;
      return { id: c.id, icone: c.icone, longo, curto: CURTO[c.id] || longo.split(" ")[0] };
    });
  }

  function desenharAcoes() {
    const caixa = $("#previa-acoes");
    if (!caixa) return;
    caixa.innerHTML = comandosDaSelecao().map((c, i) =>
      `<button type="button" data-cmd="${esc(c.id)}" aria-label="${esc(c.longo)}" title="${esc(c.longo)}" tabindex="${i === 0 ? 0 : -1}">${KG.icone(c.icone)}<span aria-hidden="true">${esc(c.curto)}</span></button>`).join("");
  }

  // ---------------------------------------------------------------- faixa de prévia do nó selecionado

  let assinaturaPrevia = "";
  function atualizarPrevia() {
    const el = $("#previa");
    if (!el) return;
    const f = lerFiltros();
    let titulo = "", meta = "", tipo = null;
    const no = f.sel && estado.nosPorId.get(f.sel);
    if (no) { titulo = no.titulo; meta = `${no.tipo} · ${KG.saudeNo(no).st}`; tipo = no.tipo; }
    else if (f.sel) {
      const a = estado.grafo.arestas.find((x) => x.id === f.sel);
      if (a) { titulo = `${a.tipo}: ${(estado.nosPorId.get(a.origem) || {}).titulo || a.origem} → ${(estado.nosPorId.get(a.destino) || {}).titulo || a.destino}`; meta = "relação"; }
    }
    // a folha de detalhes em meia altura perde o sentido sem seleção: volta ao grafo
    if (ativo() && !titulo && folha === "painel" && altura === "metade") { fechar(false); return; }
    const mostrar = ativo() && !folha && !!titulo;
    const mudou = el.hidden === mostrar;
    el.hidden = !mostrar;
    document.body.classList.toggle("com-previa", mostrar);
    if (mostrar) {
      $("#previa-titulo").textContent = titulo;
      $("#previa-meta").textContent = meta;
      $("#previa-ico").innerHTML = tipo ? KG.iconeTipo(tipo) : KG.icone("rota");
      $("#previa-canvas").hidden = !(KG.espaco && KG.espaco.aberto());
      const assinatura = f.sel + "|" + comandosDaSelecao().map((c) => c.id + c.longo).join(",");
      if (assinatura !== assinaturaPrevia) {
        // uma seleção nova vence o aviso de enquadramento (a dica do toque longo pode substituí-lo)
        if (!assinaturaPrevia) esconderAviso();
        assinaturaPrevia = assinatura;
        desenharAcoes();
      }
      dicaSegurar();
    } else assinaturaPrevia = "";
    if (mudou) medir();
  }

  function dicaSegurar() {
    if (prefLer("dica-segurar", false)) return;
    prefEscrever("dica-segurar", true);
    aviso("Dica: toque e segure um nó para ver todas as ações.", null, null, 5000);
  }

  // ---------------------------------------------------------------- toque tolerante e toque longo

  /**
   * Toque no fundo do grafo perto de nós: com nós esparsos, seleciona o mais próximo (até RAIO_TOQUE px da borda);
   * num aglomerado ilegível, aproxima em vez de adivinhar. Devolve true se tratou o toque.
   */
  function toqueProximo(e, sobreNo) {
    if (!ativo() || !e || !e.renderedPosition) return false;
    // num nó: só intervém em toque real (não em eventos sintéticos) e quando o nó está ilegível num aglomerado
    if (sobreNo && (!e.originalEvent || estado.cy.zoom() >= ZOOM_LEGIVEL)) return false;
    const cy = estado.cy;
    const p = e.renderedPosition;
    const perto = [];
    cy.nodes(":childless:visible").forEach((n) => {
      const q = n.renderedPosition();
      const r = (n.renderedOuterWidth() || 0) / 2;
      const d = Math.hypot(q.x - p.x, q.y - p.y) - r;
      if (d <= RAIO_TOQUE * 2) perto.push({ n, d });
    });
    if (!perto.length) return false;
    perto.sort((a, b) => a.d - b.d);
    if (cy.zoom() < ZOOM_LEGIVEL && perto.length >= 4) {
      const nivel = Math.min(cy.maxZoom(), Math.max(cy.zoom() * 2.5, ZOOM_LEGIVEL + 0.2));
      const modelo = { x: (p.x - cy.pan().x) / cy.zoom(), y: (p.y - cy.pan().y) / cy.zoom() };
      cy.stop(true, false);
      if (KG.movimento.reduzido()) cy.zoom({ level: nivel, renderedPosition: p });
      else cy.animate({ zoom: { level: nivel, position: modelo } }, { duration: 300, easing: "ease-in-out-cubic" });
      KG.anunciar("Aproximado na região tocada");
      return true;
    }
    if (sobreNo || perto[0].d > RAIO_TOQUE) return false;
    KG.selecionar(perto[0].n.id(), false);
    return true;
  }

  function vibrar() { try { if (navigator.vibrate) navigator.vibrate(12); } catch (e) { /* sem vibração */ } }

  function abrirMenu(id) {
    const d = $("#menu-no");
    if (!d || !ativo()) return;
    const no = estado.nosPorId.get(id);
    $("#menu-no-titulo").textContent = no ? no.titulo : id;
    $("#menu-no-meta").textContent = no ? `${no.tipo} · ${KG.saudeNo(no).st}` : "";
    $("#menu-no-ico").innerHTML = no ? KG.iconeTipo(no.tipo) : KG.icone("rota");
    const extras = [{ id: "detalhes", icone: "painel", longo: "Ver detalhes" }];
    if (KG.espaco && KG.espaco.aberto()) extras.push({ id: "canvas", icone: "documento", longo: "Voltar ao canvas" });
    $("#menu-no-lista").innerHTML = comandosDaSelecao().concat(extras).map((c) =>
      `<button type="button" data-menu="${esc(c.id)}">${KG.icone(c.icone)}<span>${esc(c.longo)}</span></button>`).join("");
    if (!d.open) d.showModal();
    camadaAberta("menu");
    const primeiro = d.querySelector("[data-menu]");
    if (primeiro) primeiro.focus();
  }

  function fecharMenu(semHistorico) {
    const d = $("#menu-no");
    if (!d || !d.open) return;
    d.close();
    camadasExtras.delete("menu");
    if (!semHistorico) recuarSentinela();
  }

  function escolherMenu(e) {
    const b = e.target.closest("[data-menu]");
    if (!b) return;
    const id = b.dataset.menu;
    fecharMenu();
    if (id === "detalhes") abrir("painel", null, { altura: "metade" });
    else if (id === "canvas") KG.espaco.ativarAba("canvas");
    else KG.comandos.executar(id);
  }

  // ---------------------------------------------------------------- controles do grafo enxutos

  function alternarControles(abrirOuFechar) {
    const c = $("#controles");
    const v = abrirOuFechar == null ? !c.classList.contains("expandido") : abrirOuFechar;
    c.classList.toggle("expandido", v);
    const b = $("#z-mais-acoes");
    b.setAttribute("aria-expanded", String(v));
    b.setAttribute("aria-label", v ? "Menos controles do grafo" : "Mais controles do grafo");
    b.innerHTML = KG.icone(v ? "fechar" : "reticencias");
  }
  function fecharControles() { if ($("#controles").classList.contains("expandido")) alternarControles(false); }

  // ---------------------------------------------------------------- rodapé de Explorar e menu do leitor

  function aposRenderizar() {
    const ult = estado.ultima;
    const b = $("#ver-no-grafo");
    if (b && ult) {
      const n = ult.visao.ids.length;
      b.textContent = `Ver ${n} ${n === 1 ? "nó" : "nós"} no grafo`;
    }
  }

  function montarMenuLeitor() {
    const b = $("#leitor-mais"), menu = $("#leitor-mais-menu");
    if (!b || !menu) return;
    const alternar = (v) => { menu.hidden = !v; b.setAttribute("aria-expanded", String(v)); if (v) { const x = menu.querySelector("[role=menuitem]"); if (x) x.focus(); } };
    b.addEventListener("click", () => alternar(menu.hidden));
    menu.addEventListener("click", (e) => {
      const it = e.target.closest("[data-leitor-mais]");
      if (!it) return;
      alternar(false);
      if (it.dataset.leitorMais === "enquadrar") $("#leitor-enquadrar").click();
      else window.open($("#leitor-avulso").href, "_blank", "noopener");
    });
    menu.addEventListener("keydown", (e) => { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); alternar(false); b.focus(); } });
    document.addEventListener("pointerdown", (e) => { if (!menu.hidden && !e.target.closest(".leitor-mais")) alternar(false); }, true);
  }

  // ---------------------------------------------------------------- paleta no celular (altura do teclado virtual)

  function ajustarViewportVisual() {
    const vv = window.visualViewport;
    const raiz = document.documentElement.style;
    if (!vv) return;
    raiz.setProperty("--vv-altura", Math.round(vv.height) + "px");
    raiz.setProperty("--vv-topo", Math.round(vv.offsetTop) + "px");
  }

  // ---------------------------------------------------------------- montagem

  function montar() {
    KG.preencherIcones(document.body);
    KG.urlVigente = KG.urlVigente || location.href;
    $("#nav-movel").addEventListener("click", cliqueNav);
    $("#veu-movel").addEventListener("click", () => fechar());
    $("#btn-busca-movel").addEventListener("click", () => KG.palette.abrir());
    $("#previa-detalhes").addEventListener("click", (e) => {
      if (KG.espaco && KG.espaco.aberto()) KG.espaco.ativarAba("inspector", false, false, e.currentTarget);
      else abrir("painel", e.currentTarget, { altura: "metade" });
    });
    $("#previa-canvas").addEventListener("click", (e) => KG.espaco.ativarAba("canvas", false, false, e.currentTarget));
    $("#previa-acoes").addEventListener("click", (e) => { const b = e.target.closest("[data-cmd]"); if (b) KG.comandos.executar(b.dataset.cmd); });
    $("#previa-acoes").addEventListener("keydown", (e) => {
      const bs = [...$("#previa-acoes").querySelectorAll("button")];
      const i = bs.indexOf(document.activeElement);
      const j = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: bs.length - 1 }[e.key];
      if (j == null || i < 0) return;
      e.preventDefault();
      const alvo = bs[(j + bs.length) % bs.length];
      bs.forEach((b) => { b.tabIndex = b === alvo ? 0 : -1; });
      alvo.focus();
    });
    $("#leitor-voltar").addEventListener("click", () => fechar());
    // prévia: arrastar para cima abre os detalhes em meia altura; para baixo, solta a seleção
    arrastavel($("#previa"), (dir) => {
      if (dir === "cima") $("#previa-detalhes").click();
      else KG.limparSelecao();
    }, deslocar($("#previa")));
    // cabeçalho das folhas: alça, título, altura e fechar
    for (const topo of document.querySelectorAll("[data-folha-topo]")) {
      topo.querySelector(".folha-fechar").addEventListener("click", () => fechar());
      const ba = topo.querySelector(".folha-altura");
      if (ba) ba.addEventListener("click", () => definirAltura(altura === "metade" ? "cheia" : "metade"));
      arrastavel(topo, (dir) => {
        if (topo.dataset.folhaTopo === "painel") {
          if (dir === "cima") definirAltura("cheia");
          else if (altura === "cheia" && lerFiltros().sel) definirAltura("metade");
          else fechar();
        } else if (dir === "baixo") fechar();
      });
    }
    $("#ver-no-grafo").addEventListener("click", () => fechar());
    // menu do toque longo
    $("#menu-no-lista").addEventListener("click", escolherMenu);
    $("#menu-no-cancelar").addEventListener("click", () => fecharMenu());
    $("#menu-no").addEventListener("cancel", (e) => { e.preventDefault(); fecharMenu(); });
    $("#menu-no").addEventListener("click", (e) => { if (e.target === $("#menu-no")) fecharMenu(); });
    const cy = estado.cy;
    cy.on("taphold", "node", (e) => {
      if (!ativo() || e.target.isParent()) return;
      vibrar();
      KG.selecionar(e.target.id(), false);
      abrirMenu(e.target.id());
    });
    // controles: no celular, só "Ajustar" e "⋯" à vista
    $("#z-mais-acoes").addEventListener("click", () => alternarControles());
    $("#controles").addEventListener("click", (e) => {
      const b = e.target.closest("button");
      if (b && ativo() && !["z-mais-acoes", "z-mais", "z-menos"].includes(b.id)) fecharControles();
    });
    cy.on("tapstart", () => { if (ativo()) fecharControles(); });
    montarMenuLeitor();
    if (window.visualViewport) {
      window.visualViewport.addEventListener("resize", () => { if ($("#palette").open) ajustarViewportVisual(); });
      window.visualViewport.addEventListener("scroll", () => { if ($("#palette").open) ajustarViewportVisual(); });
    }
    document.addEventListener("keydown", (e) => {
      if (e.key !== "Escape" || !ativo() || e.defaultPrevented) return;
      if (document.querySelector("dialog[open]")) return;
      if ($("#controles").classList.contains("expandido")) { e.preventDefault(); fecharControles(); $("#z-mais-acoes").focus(); return; }
      if (!folha) return;
      e.preventDefault();
      fechar();
    });
    window.addEventListener("popstate", aoVoltar);
    window.addEventListener("hashchange", () => { KG.urlVigente = location.href; });
    const aoMudar = () => {
      if (!ativo()) { folha = null; altura = "cheia"; fecharControles(); esconderAviso(); }
      aplicar();
      if (estado.cy) requestAnimationFrame(() => estado.cy.resize());
    };
    if (mq.addEventListener) mq.addEventListener("change", aoMudar); else mq.addListener(aoMudar);
    if (window.ResizeObserver) { const ro = new ResizeObserver(medir); ro.observe($("#nav-movel")); ro.observe($("#previa")); }
    if ((estado.canvases || []).length) $('#nav-movel [data-folha="canvas"]').hidden = false;
    alternarControles(false);
    aplicar();
  }

  KG.movel = {
    montar, ativo, abrir, fechar, atualizarPrevia, folha: () => folha, altura: () => altura, definirAltura,
    enquadrar, centralizarNaArea, areaLivre, toqueProximo, abrirMenu, fecharMenu, camadaAberta, camadaFechada,
    aposRenderizar, ajustarViewportVisual, aviso, ZOOM_LEGIVEL,
  };
})();
