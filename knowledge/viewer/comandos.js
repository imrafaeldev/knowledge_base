/* Registro único de comandos: palette, toolbar contextual, atalhos de teclado e ajuda leem daqui (design.md D8). */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, estado, lerFiltros } = KG;

  /** Contexto atual: seleção (nó, aresta, grupo), hub e fixação. */
  function contexto() {
    const f = lerFiltros();
    const sel = f.sel;
    const no = sel && estado.nosPorId.get(sel);
    const el = sel && estado.cy ? estado.cy.getElementById(sel) : null;
    return {
      f, sel, no,
      noVisivel: !!(no && el && el.length),
      aresta: sel && !no && estado.grafo.arestas.find((a) => a.id === sel),
      grupo: sel && estado.grupoInfo.has(sel) ? sel : null,
      hub: sel && estado.hubInfo.get(sel),
      fixado: sel && estado.fixados.has(sel),
    };
  }

  const temNo = (c) => !!c.no;
  const nomeModo = { mapa: "Mapa do ecossistema", foco: "Foco em nó", caminhos: "Caminhos e dependências", impacto: "Análise de impacto", dominio: "Visão por domínio" };

  function modoAtivo(f) {
    if (f.grupo === "dominio") return "dominio";
    if (f.modo === "impacto") return "impacto";
    if (f.modo === "caminho") return "caminhos";
    if (f.sel && estado.nosPorId.has(f.sel)) return "foco";
    return "mapa";
  }

  /** Modo que exige nó sem seleção: pede um nó pela palette. */
  function comNo(rotulo, fn) {
    return (c) => {
      if (c.no) { fn(c.no.id); return; }
      KG.palette.abrir({ somenteNos: true, titulo: `Escolha um nó para ${rotulo}`, aoEscolher: (id) => fn(id) });
    };
  }

  function irModo(modo) {
    const c = contexto();
    if (modo === "mapa") {
      KG.reescrever((x) => {
        x.sel = ""; x.modo = "foco"; x.de = ""; x.para = "";
        if (x.grupo === "dominio") { x.grupo = "nenhum"; x.gcol = []; }
        if (!x.camadas.includes("regioes")) x.camadas = KG.CAMADAS.filter((k) => k === "regioes" || x.camadas.includes(k));
      });
      KG.renderizar(false);
    } else if (modo === "dominio") {
      KG.reescrever((x) => { x.grupo = "dominio"; x.gcol = []; });
      KG.renderizar(false);
    } else if (modo === "foco") comNo("o foco", (id) => KG.focar(id))(c);
    else if (modo === "caminhos") comNo("explorar caminhos", (id) => KG.ativarCaminho(id))(c);
    else if (modo === "impacto") comNo("a análise de impacto", (id) => KG.ativarImpacto(id, "impactados"))(c);
    KG.anunciar("Modo " + nomeModo[modo]);
  }

  async function copiar(texto) {
    try { await navigator.clipboard.writeText(texto); } catch (e) { /* sem área de transferência */ }
    KG.anunciar("Id copiado");
  }

  const LAYOUTS = [["forcas", "Forças"], ["concentrico", "Concêntrico"], ["hierarquico", "Hierárquico"], ["dominio", "Por domínio"]];

  const lista = [
    // modos
    ...Object.entries(nomeModo).map(([id, rotulo]) => ({
      id: "modo:" + id, rotulo, secao: "modo", icone: { mapa: "mapa", foco: "mira", caminhos: "rota", impacto: "pulso", dominio: "camadas" }[id],
      executar: () => irModo(id),
    })),
    // layouts
    ...LAYOUTS.map(([id, rotulo]) => ({ id: "layout:" + id, rotulo: "Layout: " + rotulo, secao: "layout", icone: "rede", executar: () => KG.trocarLayout(id) })),
    // ações sobre a seleção (também na toolbar)
    { id: "focar", rotulo: "Focar no nó", secao: "acao", atalho: "f", icone: "mira", toolbar: true, disponivel: temNo, executar: comNo("o foco", (id) => KG.focar(id)) },
    { id: "impacto", rotulo: "Análise de impacto", secao: "acao", atalho: "i", icone: "pulso", toolbar: true, disponivel: temNo,
      executar: comNo("a análise de impacto", (id) => KG.ativarImpacto(id, "impactados")) },
    { id: "dependencias", rotulo: "Dependências", secao: "acao", atalho: "d", icone: "garfo", toolbar: true, disponivel: temNo,
      executar: comNo("ver dependências", (id) => KG.ativarImpacto(id, "dependencias")) },
    { id: "caminho", rotulo: "Caminho a partir daqui", secao: "acao", atalho: "p", icone: "rota", toolbar: true, disponivel: temNo,
      executar: comNo("explorar caminhos", (id) => KG.ativarCaminho(id)) },
    { id: "hub", rotulo: "Expandir ou recolher vizinhança", secao: "acao", icone: "expandir", toolbar: true, disponivel: (c) => !!c.hub,
      rotuloCtx: (c) => (c.hub && c.hub.colapsado ? "Expandir vizinhança" : "Recolher vizinhança"), executar: (c) => KG.alternarHub(c.sel) },
    { id: "grupo", rotulo: "Recolher ou expandir grupo", secao: "acao", icone: "camadas", toolbar: true, disponivel: (c) => !!c.grupo,
      rotuloCtx: (c) => (c.f.gcol.includes(c.grupo) ? "Expandir grupo" : "Recolher grupo"), executar: (c) => KG.alternarGrupo(c.grupo) },
    { id: "ir-origem", rotulo: "Ir para a origem", secao: "acao", icone: "voltar", toolbar: true, disponivel: (c) => !!c.aresta, executar: (c) => KG.selecionar(c.aresta.origem, true) },
    { id: "ir-destino", rotulo: "Ir para o destino", secao: "acao", icone: "avancar", toolbar: true, disponivel: (c) => !!c.aresta, executar: (c) => KG.selecionar(c.aresta.destino, true) },
    { id: "desafixar", rotulo: "Desafixar o nó", secao: "acao", atalho: "u", icone: "alfinete", toolbar: true, disponivel: (c) => !!c.fixado,
      executar: (c) => { estado.fixados.delete(c.sel); KG.anunciar("Nó desafixado"); KG.atualizarToolbar && KG.atualizarToolbar(); } },
    { id: "copiar-id", rotulo: "Copiar id", secao: "acao", icone: "copiar", toolbar: true, disponivel: (c) => !!c.sel, executar: (c) => copiar(c.sel) },
    // navegação e interface
    { id: "palette", rotulo: "Abrir a paleta de comandos", secao: "acao", atalho: "Ctrl+K", icone: "comando", oculto: true, executar: () => KG.palette.abrir() },
    { id: "buscar", rotulo: "Ir para a busca", secao: "acao", atalho: "/", icone: "lupa", executar: () => { $("#q").focus(); $("#q").select(); } },
    { id: "ajustar", rotulo: "Ajustar à tela", secao: "acao", atalho: "0", icone: "ajustar", executar: () => KG.ajustar() },
    { id: "aproximar", rotulo: "Aproximar", secao: "acao", atalho: "+", icone: "mais", executar: () => KG.zoomPor(1.25) },
    { id: "afastar", rotulo: "Afastar", secao: "acao", atalho: "-", icone: "menos", executar: () => KG.zoomPor(0.8) },
    { id: "centralizar", rotulo: "Centralizar na seleção", secao: "acao", atalho: "c", icone: "mira", executar: () => KG.centralizar() },
    { id: "redefinir", rotulo: "Redefinir a visão", secao: "acao", atalho: "r", icone: "redefinir", executar: () => KG.redefinir() },
    { id: "reorganizar", rotulo: "Reorganizar o layout", secao: "acao", icone: "rede", executar: () => KG.renderizar(true) },
    { id: "proximo-layout", rotulo: "Próximo layout", secao: "acao", atalho: "l", icone: "rede", executar: () => {
      const i = LAYOUTS.findIndex(([k]) => k === lerFiltros().layout);
      KG.trocarLayout(LAYOUTS[(i + 1) % LAYOUTS.length][0]);
    } },
    { id: "limpar-filtros", rotulo: "Limpar filtros", secao: "acao", icone: "filtro", executar: () => KG.limparTudo() },
    { id: "painel-filtros", rotulo: "Recolher ou expandir a barra lateral", secao: "acao", atalho: "[", icone: "menu", executar: () => KG.mudarPaineis((p) => { p.cf = !p.cf; }) },
    { id: "painel-inspector", rotulo: "Recolher ou expandir o inspector", secao: "acao", atalho: "]", icone: "painel", executar: () => KG.mudarPaineis((p) => { p.cp = !p.cp; }) },
    { id: "minimapa", rotulo: "Mostrar ou ocultar o minimapa", secao: "acao", atalho: "m", icone: "mapa", executar: () => KG.minimapa.alternar() },
    { id: "tema", rotulo: "Escolher tema", secao: "acao", icone: "paleta", executar: () => $("#btn-tema").click() },
    { id: "cor", rotulo: "Alternar cor dos nós (tipo ou domínio)", secao: "acao", icone: "olho", disponivel: () => !KG.lenteAtiva(lerFiltros()), executar: () => KG.trocarCor(lerFiltros().cor === "tipo" ? "dominio" : "tipo") },
    ...window.KGLentes.LENTES.map((l) => ({ id: "lente-" + l.id, rotulo: "Lente de cor: " + l.nome, secao: "acao", icone: "olho", executar: () => KG.trocarLente(l.id) })),
    { id: "regioes", rotulo: "Mostrar ou ocultar regiões de domínio", secao: "acao", icone: "camadas", executar: () => KG.alternarCamada("regioes") },
    { id: "reduzir-movimento", rotulo: "Reduzir movimento (alternar)", secao: "acao", icone: "pulso", executar: () => KG.definirMovimento(!KG.movimento.reduzido()) },
    { id: "changes", rotulo: "Abrir Changes e specs", secao: "acao", icone: "confere",
      disponivel: () => !(document.getElementById("link-changes") || { hidden: true }).hidden, executar: () => location.assign("changes.html") },
    { id: "canvases", rotulo: "Abrir canvases", secao: "acao", icone: "documento", disponivel: () => !!(estado.canvases || []).length,
      executar: () => KG.espaco.mostrarLista() },
    { id: "fechar-canvas", rotulo: "Fechar o canvas", secao: "acao", icone: "fechar", disponivel: () => !!(KG.espaco && KG.espaco.aberto()),
      executar: () => KG.espaco.fechar() },
    { id: "enquadrar-canvas", rotulo: "Enquadrar nós do canvas", secao: "acao", icone: "ajustar", disponivel: () => !!(KG.espaco && KG.espaco.aberto()),
      executar: () => KG.espaco.enquadrar() },
    { id: "ajuda", rotulo: "Atalhos de teclado e gestos", secao: "acao", atalho: "?", icone: "ajuda", executar: () => abrirAjuda() },
  ];

  const porId = new Map(lista.map((c) => [c.id, c]));

  function executar(id) {
    const c = porId.get(id);
    if (!c) return false;
    const ctx = contexto();
    if (c.disponivel && !c.disponivel(ctx)) return false;
    c.executar(ctx);
    return true;
  }

  // ---------------------------------------------------------------- teclado (D19)

  const editavel = (t) => t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable);

  /** Vizinho visível mais próximo na direção (setor de ±60°, custo distância × (1 + desvio/45°)). */
  function vizinhoNaDirecao(id, dx, dy) {
    const cy = estado.cy;
    const n = cy.getElementById(id);
    if (!n.length) return null;
    const p = n.position();
    let melhor = null, custo = Infinity;
    n.neighborhood("node").forEach((v) => {
      if (v.isParent()) return;
      const q = v.position();
      const vx = q.x - p.x, vy = q.y - p.y;
      const d = Math.hypot(vx, vy);
      if (d < 0.01) return;
      const desvio = Math.acos(Math.max(-1, Math.min(1, (vx * dx + vy * dy) / d))) * 180 / Math.PI;
      if (desvio > 60) return;
      const k = d * (1 + desvio / 45);
      if (k < custo || (k === custo && v.id() < melhor.id())) { custo = k; melhor = v; }
    });
    return melhor;
  }

  function teclaSeta(e) {
    const dir = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
    if (!dir) return false;
    e.preventDefault();
    const cy = estado.cy;
    const f = lerFiltros();
    let alvo = null;
    if (f.sel && cy.getElementById(f.sel).length && cy.getElementById(f.sel).isNode()) alvo = vizinhoNaDirecao(f.sel, dir[0], dir[1]);
    else {
      const ext = cy.extent();
      alvo = cy.nodes(":childless").filter((n) => { const p = n.position(); return p.x >= ext.x1 && p.x <= ext.x2 && p.y >= ext.y1 && p.y <= ext.y2; })
        .toArray().sort((a, b) => b.degree() - a.degree() || (a.id() < b.id() ? -1 : 1))[0] || null;
    }
    if (alvo) {
      KG.selecionar(alvo.id(), false, { manterModo: f.modo !== "foco" });
      const no = estado.nosPorId.get(alvo.id());
      KG.anunciar(no ? `${no.titulo}, ${no.tipo}, ${KG.saudeNo(no).st}` : alvo.id());
    }
    return true;
  }

  function aoTeclar(e) {
    const t = e.target;
    if ((e.ctrlKey || e.metaKey) && (e.key === "k" || e.key === "K")) { e.preventDefault(); KG.palette.abrir(); return; }
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    if (document.querySelector("dialog[open]")) return;
    if (e.key === "Escape" && !editavel(t)) {
      if (!$("#resultados").hidden) { $("#resultados").hidden = true; return; }
      KG.limparSelecao();
      return;
    }
    if (editavel(t)) return;
    if (t && t.id === "cy") {
      if (teclaSeta(e)) return;
      if (e.key === "Enter") { e.preventDefault(); const a = document.querySelector("#detalhes [role=tab][aria-selected=true]") || $("#painel"); a.focus(); return; }
    }
    const tecla = e.key === "=" ? "+" : e.key;
    const c = lista.find((x) => x.atalho === tecla);
    if (!c) return;
    e.preventDefault();
    executar(c.id);
  }

  // ---------------------------------------------------------------- ajuda de atalhos

  const GESTOS = [
    ["Clique", "seleciona o nó ou a relação"],
    ["Duplo clique em hub", "expande ou recolhe a vizinhança"],
    ["Duplo clique em grupo", "recolhe ou expande o grupo"],
    ["Duplo clique em nó", "entra no foco"],
    ["Arrastar nó", "fixa o nó na posição (desafixe com u)"],
    ["Arrastar o fundo", "move a visão"],
    ["Roda do mouse", "zoom"],
    ["Setas (grafo em foco)", "vai ao vizinho mais próximo na direção"],
    ["Enter (grafo em foco)", "leva o foco ao inspector"],
    ["Esc", "fecha listas e limpa a seleção"],
  ];
  // no celular (< 768 px) a ajuda mostra também os gestos de toque
  const GESTOS_TOQUE = [
    ["Tocar e segurar um nó", "abre o menu com todas as ações do nó"],
    ["Tocar perto de um nó", "seleciona o mais próximo; num aglomerado, aproxima"],
    ["Pinça", "zoom"],
    ["Arrastar a prévia para cima", "abre os detalhes em meia altura"],
    ["Arrastar a prévia para baixo", "solta a seleção"],
    ["Arrastar o topo da folha", "expande, reduz ou fecha a folha"],
    ["Voltar do aparelho", "fecha a folha, a busca ou o menu aberto"],
  ];

  function abrirAjuda() {
    const kbd = (s) => s.split("+").map((p) => `<kbd>${KG.esc(p)}</kbd>`).join("+");
    const secao = (titulo, itens) => `<h3>${titulo}</h3><dl>${itens.map(([k, v]) => `<dt>${k}</dt><dd>${KG.esc(v)}</dd>`).join("")}</dl>`;
    const atalhos = lista.filter((c) => c.atalho).map((c) => [kbd(c.atalho), c.rotulo]);
    const toque = KG.movel && KG.movel.ativo() ? secao("Gestos de toque", GESTOS_TOQUE.map(([k, v]) => [KG.esc(k), v])) : "";
    $("#ajuda-corpo").innerHTML = toque + secao("Atalhos de teclado", atalhos) + secao("Gestos", GESTOS.map(([k, v]) => [KG.esc(k), v]));
    const d = $("#ajuda");
    estado.focoAntesAjuda = document.activeElement;
    d.showModal();
    $("#ajuda-fechar").focus();
  }

  function montarComandos() {
    document.addEventListener("keydown", aoTeclar);
    $("#ajuda-fechar").addEventListener("click", () => $("#ajuda").close());
    $("#ajuda").addEventListener("close", () => { if (estado.focoAntesAjuda && estado.focoAntesAjuda.focus) estado.focoAntesAjuda.focus(); });
    $("#btn-ajuda").addEventListener("click", abrirAjuda);
  }

  KG.comandos = { lista, porId, executar, contexto, modoAtivo, nomeModo, irModo, abrirAjuda, montar: montarComandos, GESTOS, GESTOS_TOQUE };
})();
