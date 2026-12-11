/* Espaço único: canvases encaixados ao lado do grafo (spec conhecimento-canvas/espaco-de-trabalho).
 * O leitor roda num iframe de mesma origem (canvas.html?embutido=1) para isolar CSS e JS; os dois lados conversam por
 * postMessage: o leitor avisa qual canvas está aberto, em que modo e seção, e pede foco em nós; o grafo destaca os nós
 * citados, guarda tudo na URL e abre canvases vindos da barra lateral, da paleta e do inspector.
 * Sem canvases no projeto, nada aqui aparece nem muda o visualizador. */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, esc, estado, lerFiltros } = KG;
  const ESTADO_DEEP = { rascunho: "rascunho", revisado: "revisada", "revisao-desatualizada": "revisão desatualizada" };

  let aberto = null;
  const quadro = () => $("#leitor-quadro");
  const porId = (id) => (estado.canvases || []).find((c) => c.id === id);

  // ---------------------------------------------------------------- abas do painel

  /** semFolha: no móvel, não abre/fecha a folha (quem chama cuida); botao: controle que abriu (o foco volta a ele). */
  function ativarAba(aba, focar, semFolha, botao) {
    const lendo = aba === "canvas" && !!aberto;
    estado.lendo = lendo;
    if (KG.movel && KG.movel.ativo() && !semFolha) KG.movel.abrir(lendo ? "canvas" : "painel", botao);
    $("#painel-inspector").hidden = lendo;
    $("#leitor").hidden = !lendo;
    $("#painel").classList.toggle("lendo", lendo);
    for (const [id, a] of [["#tab-inspector", "inspector"], ["#tab-canvas", "canvas"]]) {
      const sel = (a === "canvas") === lendo;
      $(id).setAttribute("aria-selected", String(sel));
      $(id).tabIndex = sel ? 0 : -1;
      if (sel && focar) $(id).focus();
    }
    KG.mudarPaineis((p) => { p.cp = false; });
  }

  // ---------------------------------------------------------------- abrir e fechar

  function abrir(id, opcoes) {
    const o = opcoes || {};
    const c = porId(id);
    if (!c) return false;
    const mudou = aberto !== id;
    aberto = id;
    estado.canvasAberto = { id, nos: (c.citados || c.nos || []).filter((n) => estado.nosPorId.has(n)) };
    KG.reescrever((f) => {
      f.c = id;
      f.foco = o.foco != null ? !!o.foco : mudou ? false : f.foco;
      f.secao = o.secao || (mudou ? "" : f.secao);
    });
    const f = lerFiltros();
    const hash = new URLSearchParams({ c: id });
    if (f.foco) hash.set("foco", "1");
    // legado: "visão geral" virou o índice expandido; o leitor converte (só na primeira abertura)
    if (o.perfilLegado === "visao-geral") hash.set("perfil", "visao-geral");
    if (f.secao) hash.set("secao", f.secao);
    if (f.agora) hash.set("agora", f.agora);
    const src = "canvas.html?embutido=1#" + hash.toString();
    if (mudou || !quadro().dataset.src) carregarQuadro(src);
    $("#leitor-titulo").textContent = c.titulo;
    $("#leitor-avulso").setAttribute("href", "canvas.html?avulso=1#" + hash.toString());
    $("#abas-painel").hidden = false;
    ativarAba("canvas");
    if (!o.semRenderizar) KG.renderizar(false);  // na montagem, quem desenha é o iniciar (uma vez só)
    atualizarLista();
    if (mudou && !o.semEnquadrar) requestAnimationFrame(() => enquadrar());
    if (mudou) KG.anunciar(`Canvas aberto ao lado do grafo: ${c.titulo}. ${estado.canvasAberto.nos.length} nós destacados.`);
    return true;
  }

  /**
   * Troca o documento do quadro sem criar entrada no histórico: navegar um iframe já carregado empilharia uma
   * entrada, e o Voltar do aparelho voltaria ao canvas anterior dentro do quadro em vez de fechar a folha.
   */
  function carregarQuadro(src) {
    const q = quadro();
    try {
      const w = q.contentWindow;
      if (w && w.location.href !== "about:blank") {
        w.location.replace(new URL(src, location.href).href);
        q.dataset.src = src;
        return;
      }
    } catch (e) { /* sem acesso ao quadro: navegação normal */ }
    q.setAttribute("src", src);
    q.dataset.src = src;
  }

  function fechar() {
    if (!aberto) return;
    const titulo = (porId(aberto) || {}).titulo || aberto;
    aberto = null;
    estado.canvasAberto = null;
    KG.reescrever((f) => { f.c = ""; f.foco = false; f.secao = ""; });
    quadro().removeAttribute("src");
    quadro().dataset.src = "";
    $("#leitor").classList.remove("barra-oculta");
    $("#abas-painel").hidden = true;
    ativarAba("inspector", false, true);
    if (KG.movel) KG.movel.fechar();
    KG.renderizar(false);
    atualizarLista();
    KG.anunciar(`Canvas fechado: ${titulo}`);
  }

  function enquadrar() {
    const cy = estado.cy;
    if (!cy || !estado.canvasAberto) return;
    const nos = cy.nodes(":childless").filter((n) => estado.canvasAberto.nos.includes(n.id()));
    if (!nos.length) return;
    cy.stop();
    // ajusta aos nós citados sem passar de um zoom de leitura (um nó só não pode encher a tela)
    const bb = nos.boundingBox();
    const pad = 90, w = cy.width(), h = cy.height();
    const zoom = Math.max(cy.minZoom(), Math.min(1.4, (w - 2 * pad) / Math.max(bb.w, 1), (h - 2 * pad) / Math.max(bb.h, 1)));
    const pan = { x: w / 2 - zoom * (bb.x1 + bb.w / 2), y: h / 2 - zoom * (bb.y1 + bb.h / 2) };
    const reduzido = KG.movimento && KG.movimento.reduzido && KG.movimento.reduzido();
    if (reduzido) cy.viewport({ zoom, pan });
    else cy.animate({ zoom, pan }, { duration: 320, easing: "ease-in-out-cubic" });
  }

  // ---------------------------------------------------------------- mensagens do leitor

  /** Espera o leitor desenhar o canvas (ou `limite` ms). No celular a folha cobre o grafo: o layout pesado do grafo
   *  pode esperar, e o quadro, que divide a mesma thread, mostra o conteúdo primeiro. */
  const esperas = [];
  function leitorPronto(limite) {
    return new Promise((ok) => {
      const fim = () => { const i = esperas.indexOf(fim); if (i >= 0) esperas.splice(i, 1); ok(); };
      esperas.push(fim);
      setTimeout(fim, limite || 1500);
    });
  }
  function liberarEsperas() {
    // dois quadros: o conteúdo do leitor chega à tela antes de a thread voltar ao grafo
    requestAnimationFrame(() => requestAnimationFrame(() => esperas.slice().forEach((f) => f())));
  }

  function receber(e) {
    const q = quadro();
    if (!q || e.source !== q.contentWindow || e.origin !== location.origin) return;
    const m = e.data || {};
    if (m.tipo === "kg:canvas") liberarEsperas();
    if (m.tipo === "kg:barras") {
      // o leitor rolou para baixo (ou abriu um diagrama em tela cheia): o cabeçalho da folha sai de cena
      const barra = $("#leitor .leitor-barra");
      if (barra && m.ocultar) $("#leitor").style.setProperty("--leitor-barra-h", barra.offsetHeight + "px");
      $("#leitor").classList.toggle("barra-oculta", !!m.ocultar && !!(KG.movel && KG.movel.ativo()));
      return;
    }
    if (m.tipo === "kg:canvas" && m.c && m.c !== aberto && porId(m.c)) abrir(m.c, { semEnquadrar: false });
    else if (m.tipo === "kg:leitura" && aberto) {
      KG.reescrever((f) => { f.foco = !!m.foco; f.secao = m.secao || ""; });
    } else if (m.tipo === "kg:focar" && estado.nosPorId.has(m.no)) {
      KG.selecionar(m.no, true);
      if (KG.movel && KG.movel.ativo()) KG.movel.fechar(false); // o canvas cobre o grafo: mostra o nó selecionado
      const no = estado.nosPorId.get(m.no);
      KG.anunciar(`${no.titulo} selecionado no grafo`);
    } else if (m.tipo === "kg:lista") mostrarLista();
    else if (m.tipo === "kg:fechar") fechar();
  }

  // ---------------------------------------------------------------- barra lateral

  function atualizarLista() {
    const ul = $("#canvases-lista");
    if (!ul || !(estado.canvases || []).length) return;
    const ts = KG.B.termos($("#canvases-q").value);
    const doNo = $("#canvases-do-no").checked ? lerFiltros().sel : "";
    const lista = estado.canvases.filter((c) => {
      if (doNo && !(c.citados || c.nos || []).includes(doNo)) return false;
      const alvo = KG.B.normalizar([c.titulo, c.descricao, (c.tags || []).join(" ")].join(" "));
      return ts.every((t) => alvo.includes(t));
    });
    $("#canvases-resumo").textContent = lista.length === estado.canvases.length ? String(lista.length) : `${lista.length} de ${estado.canvases.length}`;
    ul.innerHTML = lista.map((c) => {
      const nos = (c.citados || c.nos || []).length;
      const selos = [c.estado === "desatualizado" ? '<span class="selo suspeito">desatualizado</span>' : "",
        c.estadoDeep ? `<span class="selo">${esc(ESTADO_DEEP[c.estadoDeep] || c.estadoDeep)}</span>` : ""].join("");
      return `<li><button type="button" class="canvas-item${c.id === aberto ? " ativo" : ""}" data-abrir-canvas="${esc(c.id)}"
        ${c.id === aberto ? 'aria-current="true"' : ""} title="${esc(c.descricao || c.titulo)}">${KG.icone("documento")}
        <span class="txt"><span class="nome">${esc(c.titulo)}</span><small>${nos} ${nos === 1 ? "nó" : "nós"} · r${esc(c.revisao)}</small>${selos}</span></button></li>`;
    }).join("") || '<li class="vazio">Nenhum canvas corresponde.</li>';
  }

  function mostrarLista() {
    if ($("#filtros").classList.contains("recolhido")) KG.mudarPaineis((p) => { p.cf = false; });
    if (KG.movel && KG.movel.ativo()) KG.movel.abrir("filtros", null);
    const d = $("#sec-canvases");
    d.open = true;
    d.scrollIntoView({ block: "nearest" });
    $("#canvases-q").focus();
  }

  // ---------------------------------------------------------------- montagem

  function montar(f) {
    if (!(estado.canvases || []).length) return;
    $("#sec-canvases").hidden = false;
    $("#canvases-q").addEventListener("input", atualizarLista);
    $("#canvases-do-no").addEventListener("change", atualizarLista);
    $("#canvases-lista").addEventListener("click", (e) => {
      const b = e.target.closest("[data-abrir-canvas]");
      if (b) abrir(b.dataset.abrirCanvas);
    });
    $("#tab-inspector").addEventListener("click", () => ativarAba("inspector"));
    $("#tab-canvas").addEventListener("click", () => ativarAba("canvas"));
    $("#abas-painel").addEventListener("keydown", (e) => {
      if (e.key === "ArrowLeft" || e.key === "ArrowRight") { e.preventDefault(); ativarAba(estado.lendo ? "inspector" : "canvas", true); }
    });
    $("#leitor-fechar").addEventListener("click", fechar);
    $("#leitor-enquadrar").addEventListener("click", enquadrar);
    montarExportar();
    window.addEventListener("message", receber);
    atualizarLista();
    if (f.c && porId(f.c)) abrir(f.c, { foco: f.foco, secao: f.secao, perfilLegado: f.perfilLegado, semEnquadrar: true, semRenderizar: true });
  }

  /** Exportar (HTML, SVG, PNG, Markdown ou PDF) na barra do canvas: quem gera o arquivo é o leitor, dentro do quadro (mesma origem). */
  function montarExportar() {
    const lugar = $("#leitor-exportar-lugar");
    const exp = window.KGC && window.KGC.exportar;
    if (!lugar || !exp) return;
    const caixa = exp.criarMenu(document, async (formato, escopo) => {
      try {
        const leitor = quadro().contentWindow && quadro().contentWindow.KGC;
        if (!leitor || !leitor.exportar || !leitor.estado || !leitor.estado.doc) throw new Error("o canvas ainda está carregando");
        if (formato === "imprimir") { leitor.exportar.imprimir(); return; }
        const nome = await leitor.exportar.baixar(formato, { escopo });
        KG.anunciar("Canvas exportado: " + nome);
      } catch (e) {
        KG.anunciar("Falha ao exportar: " + (e && e.message ? e.message : e));
      }
    }, {
      id: "leitor-exportar", classe: "icone fantasma",
      conteudo: (b) => { b.setAttribute("aria-label", "Exportar o canvas (HTML, SVG, PNG, Markdown ou PDF)"); b.innerHTML = KG.icone("baixar"); },
    });
    lugar.replaceWith(caixa);
  }

  /** Chamado a cada seleção: mantém o filtro "do nó selecionado" e o destaque do aberto no inspector. */
  function aoSelecionar() {
    if ($("#canvases-do-no") && $("#canvases-do-no").checked) atualizarLista();
  }

  KG.espaco = { montar, abrir, fechar, enquadrar, mostrarLista, aoSelecionar, aberto: () => aberto, ativarAba, leitorPronto };
})();
