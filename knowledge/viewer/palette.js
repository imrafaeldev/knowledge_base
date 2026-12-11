/* Command palette: <dialog> modal com combobox e listbox; nós (mesma busca da CLI), ações, modos e layouts (design.md D9). */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, esc, estado, B, TEMA, lerFiltros } = KG;

  let itens = [];
  let ativo = 0;
  let opcoes = {};
  let focoAnterior = null;

  const ROTULO_SECAO = { recente: "Recentes", no: "Nós", canvas: "Canvases", busca: "Busca", modo: "Modos de exploração", layout: "Layouts", acao: "Ações" };
  const movel = () => !!(KG.movel && KG.movel.ativo());

  // nós escolhidos pela busca no celular: sugeridos quando a busca abre vazia (sem teclado para "lembrar" a consulta)
  function recentes() {
    return (KG.prefLer("buscas-recentes", []) || []).map((id) => estado.nosPorId.get(id)).filter(Boolean).slice(0, 5);
  }
  function lembrar(id) {
    const l = (KG.prefLer("buscas-recentes", []) || []).filter((x) => x !== id);
    l.unshift(id);
    KG.prefEscrever("buscas-recentes", l.slice(0, 8));
  }

  function comandosFiltrados(q) {
    const ctx = KG.comandos.contexto();
    const termos = B.termos(q);
    return KG.comandos.lista.filter((c) => !c.oculto && (!c.disponivel || c.disponivel(ctx))).filter((c) => {
      const alvo = B.normalizar(c.rotulo + " " + c.id + " " + (c.secao === "modo" ? "modo" : c.secao === "layout" ? "layout" : ""));
      return termos.every((t) => alvo.includes(t));
    }).map((c) => ({ tipo: c.secao, id: c.id, rotulo: c.rotuloCtx ? c.rotuloCtx(ctx) : c.rotulo, atalho: c.atalho, icone: c.icone }));
  }

  function calcular(q) {
    const soAcoes = q.trim().startsWith(">");
    const texto = soAcoes ? q.trim().slice(1) : q;
    const out = [];
    if (!soAcoes && !texto.trim() && movel()) {
      for (const no of recentes()) out.push({ tipo: "recente", id: no.id, rotulo: no.titulo, desc: no.id, noTipo: no.tipo, status: B.statusEfetivo(no, estado.agora) });
    }
    if (!soAcoes && (texto.trim() || opcoes.somenteNos)) {
      const f = lerFiltros();
      const obs = { incluir_obsoletos: f.status.includes("obsoleto") };
      const nos = texto.trim() ? B.buscar(estado.grafo, texto, KG.opcoesBusca({ limite: 8, ...obs })) : [];
      for (const r of nos) out.push({ tipo: "no", id: r.id, rotulo: r.titulo, desc: r.id + " — ", segs: r.segmentos, noTipo: r.tipo, status: r.status });
      // canvases na mesma busca unificada (espaço único): conteúdo e seções, com o trecho e a seção que casou
      if (B.termos(texto).length && !opcoes.somenteNos) {
        const achados = B.buscarTudo(estado.grafo, texto, KG.opcoesBusca({ limite: 5, natureza: ["canvas"], ...obs })).resultados
          .filter((c) => (estado.canvases || []).some((x) => x.id === c.id));
        for (const c of achados) {
          const s = c.secoes[0];
          out.push({ tipo: "canvas", id: c.id, rotulo: c.titulo, secao: s ? s.id : "", icone: "documento",
            desc: s ? "§ " + s.titulo + " — " : "", segs: s ? s.segmentos : c.segmentos });
        }
      }
      if (texto.trim() && !opcoes.somenteNos) {
        out.push({ tipo: "busca", id: "ver-todos", rotulo: `Ver todos os resultados para “${texto.trim()}”`, icone: "lupa", q: texto.trim() });
      }
    }
    if (!opcoes.somenteNos) {
      const cmds = comandosFiltrados(texto);
      const ordem = ["modo", "layout", "acao"];
      cmds.sort((a, b) => ordem.indexOf(a.tipo) - ordem.indexOf(b.tipo));
      out.push(...(texto.trim() || soAcoes ? cmds : cmds.filter((c) => c.tipo === "modo").concat(cmds.filter((c) => c.tipo === "acao").slice(0, 6))));
    }
    return out;
  }

  function desenhar() {
    const q = $("#palette-q").value;
    KG.movimento.medir("palette", () => {
      itens = calcular(q);
      ativo = Math.min(ativo, Math.max(0, itens.length - 1));
      const ul = $("#palette-lista");
      if (!itens.length) {
        ul.innerHTML = `<li class="vazio" role="presentation">${q.trim() ? "Nenhum resultado." : "Digite para buscar nós e canvases; use &gt; para ações, modos e layouts."}</li>`;
        $("#palette-q").removeAttribute("aria-activedescendant");
        return;
      }
      let h = "", secao = null;
      itens.forEach((it, i) => {
        if (it.tipo !== secao) { secao = it.tipo; h += `<li class="secao" role="presentation">${ROTULO_SECAO[secao]}</li>`; }
        const ic = it.tipo === "no" || it.tipo === "recente"
          ? KG.iconeTipo(it.noTipo)
          : KG.icone(it.icone || "comando");
        const extra = it.segs ? `<small>${esc(it.desc || "")}${KG.trechoHtml(it.segs)}</small>`
          : it.tipo === "no" || it.tipo === "recente" || (it.tipo === "canvas" && it.desc) ? `<small>${esc(it.desc)}</small>` : "";
        const st = (it.tipo === "no" || it.tipo === "recente") && it.status && it.status !== "ativo" ? ` ${KG.selo(it.status)}` : "";
        h += `<li role="option" id="pal-${i}" data-i="${i}" aria-selected="${i === ativo}">${ic}<span class="txt">${esc(it.rotulo)}${st}${extra}</span>${it.atalho ? `<kbd>${esc(it.atalho)}</kbd>` : ""}</li>`;
      });
      ul.innerHTML = h;
      $("#palette-q").setAttribute("aria-activedescendant", "pal-" + ativo);
    });
  }

  function marcar(i) {
    if (!itens.length) return;
    ativo = (i + itens.length) % itens.length;
    for (const li of document.querySelectorAll("#palette-lista [role=option]")) li.setAttribute("aria-selected", String(+li.dataset.i === ativo));
    $("#palette-q").setAttribute("aria-activedescendant", "pal-" + ativo);
    const li = document.getElementById("pal-" + ativo);
    if (li) li.scrollIntoView({ block: "nearest" });
  }

  function escolher(i) {
    const it = itens[i];
    if (!it) return;
    const cb = opcoes.aoEscolher;
    fechar(false);
    if (it.tipo === "no" || it.tipo === "recente") {
      if (movel() && !cb) lembrar(it.id);
      if (cb) cb(it.id);
      else KG.selecionar(it.id, true);
      const no = estado.nosPorId.get(it.id);
      if (no) KG.anunciar(`${no.titulo}, ${no.tipo}, ${KG.saudeNo(no).st}`);
    } else if (it.tipo === "canvas") {
      KG.espaco.abrir(it.id, it.secao ? { secao: it.secao } : undefined);
    } else if (it.tipo === "busca") {
      location.href = KG.urlBusca(it.q);
    } else {
      KG.comandos.executar(it.id);
    }
  }

  function abrir(o) {
    opcoes = o || {};
    const d = $("#palette");
    if (d.open) return;
    focoAnterior = document.activeElement;
    const t0 = performance.now();
    $("#palette-q").value = opcoes.inicial || "";
    $("#palette-q").placeholder = opcoes.titulo || (movel() ? "Buscar nós e canvases" : "Buscar nós e canvases… ou > para ações, modos e layouts");
    d.setAttribute("aria-label", opcoes.titulo || "Paleta de comandos");
    ativo = 0;
    desenhar();
    if (movel()) KG.movel.ajustarViewportVisual();
    d.showModal();
    if (movel()) KG.movel.camadaAberta("palette");
    $("#palette-q").focus();
    estado.paletteAberturaMs = performance.now() - t0;
  }

  function fechar(restaurar) {
    const d = $("#palette");
    if (!d.open) return;
    d.close();
    if (KG.movel) KG.movel.camadaFechada("palette");
    if (restaurar !== false && focoAnterior && focoAnterior.focus) focoAnterior.focus();
    else if (focoAnterior && focoAnterior.focus) focoAnterior.focus();
    opcoes = {};
  }

  function montar() {
    const d = $("#palette");
    $("#palette-q").addEventListener("input", () => { ativo = 0; desenhar(); });
    $("#palette-q").addEventListener("keydown", (e) => {
      if (e.key === "ArrowDown") { e.preventDefault(); marcar(ativo + 1); }
      else if (e.key === "ArrowUp") { e.preventDefault(); marcar(ativo - 1); }
      else if (e.key === "Home" && e.ctrlKey) { e.preventDefault(); marcar(0); }
      else if (e.key === "Enter") { e.preventDefault(); escolher(ativo); }
    });
    $("#palette-lista").addEventListener("click", (e) => { const li = e.target.closest("[role=option]"); if (li) escolher(+li.dataset.i); });
    $("#palette-lista").addEventListener("mousemove", (e) => { const li = e.target.closest("[role=option]"); if (li && +li.dataset.i !== ativo) marcar(+li.dataset.i); });
    // Escape nativo do <dialog> dispara "cancel": devolve o foco sem efeito algum
    d.addEventListener("cancel", (e) => { e.preventDefault(); fechar(true); });
    d.addEventListener("click", (e) => { if (e.target === d) fechar(true); });
    $("#btn-palette").addEventListener("click", () => abrir());
    $("#palette-cancelar").addEventListener("click", () => fechar(true));
  }

  KG.palette = { abrir, fechar, montar, itens: () => itens.map((i) => ({ tipo: i.tipo, id: i.id, rotulo: i.rotulo })) };
})();
