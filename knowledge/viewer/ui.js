/* Interface: filtros, chips, legenda, busca contextual, painéis e controles (design.md D11). */
(function () {
  "use strict";
  const KG = window.KG;
  const { STATUS, STATUS_PADRAO, LIMITE_PADRAO, COR_STATUS, COR_CAT, NOME_CAT, TEMA, $, esc, estado, B, lerFiltros, escreverFiltros, prefLer, prefEscrever } = KG;
  const delegar = (nome) => (...a) => KG[nome](...a);
  const renderizar = delegar("renderizar");
  const selecionar = delegar("selecionar");
  const reescrever = delegar("reescrever");
  const selo = delegar("selo");

  // ---------------------------------------------------------------- filtros ↔ tela

  function filtrosDaTela() {
    const marcados = (sel) => sel.split(",").flatMap((x) => [...document.querySelectorAll(x.trim() + " input:checked")]).map((i) => i.value);
    const total = (sel) => document.querySelectorAll(sel + " input").length;
    const atual = lerFiltros();
    const todosOuNenhum = (sel) => {
      const m = marcados(sel);
      return m.length === total(sel) ? [] : (m.length ? m : ["-"]);
    };
    const lista = (sel, chave) => {
      const m = marcados(sel);
      return m.length ? m : (atual[chave].includes("-") ? ["-"] : []);
    };
    return {
      ...atual,
      status: marcados("#f-status"),
      tipos: todosOuNenhum("#f-tipos"),
      rel: todosOuNenhum("#f-rel"),
      tags: lista("#f-tags,#f-tarefas", "tags"),
      repos: lista("#f-repos", "repos"),
      dominios: todosOuNenhum("#f-dominios"),
      nivelMin: +$("#f-nivel-min").value || 0,
      nivelMax: $("#f-nivel-max").value === "" ? 5 : +$("#f-nivel-max").value,
      prox: +$("#f-prox").value || 0,
      vence: $("#f-vence").value === "" ? null : +$("#f-vence").value,
      limite: +$("#f-limite").value || LIMITE_PADRAO,
    };
  }

  function telaDosFiltros(f) {
    const marcar = (sel, valores, todosSeVazio) => {
      for (const i of document.querySelectorAll(sel + " input")) {
        i.checked = valores.length ? valores.includes(i.value) : todosSeVazio;
      }
    };
    marcar("#f-status", f.status, false);
    marcar("#f-tipos", f.tipos, true);
    marcar("#f-rel", f.rel, true);
    marcar("#f-tags", f.tags, false);
    marcar("#f-tarefas", f.tags, false);
    marcar("#f-repos", f.repos, false);
    marcar("#f-dominios", f.dominios, true);
    for (const r of document.querySelectorAll('input[name="f-cor"]')) r.checked = r.value === f.cor;
    controlesDaLente(f);
    $("#f-layout").value = f.layout;
    $("#f-rep").value = f.rep;
    $("#f-rep-valor").textContent = formatoRep(f.rep);
    $("#f-rep-inter").value = f.repInter;
    $("#f-rep-inter-valor").textContent = formatoRep(f.repInter);
    for (const s of document.querySelectorAll("[data-camada]")) s.checked = f.camadas.includes(s.dataset.camada);
    atualizarResumos();
    $("#f-nivel-min").value = f.nivelMin;
    $("#f-nivel-max").value = f.nivelMax;
    $("#f-prox").value = f.prox;
    $("#f-prox-valor").textContent = f.prox;
    $("#f-vence").value = f.vence == null ? "" : f.vence;
    $("#f-limite").value = f.limite;
    $("#f-grupo").value = f.grupo;
    atualizarLinkTarefa();
  }

  function atualizarLinkTarefa() {
    const selecionadas = [...document.querySelectorAll("#f-tarefas input:checked")];
    const link = $("#link-pagina-tarefa");
    link.hidden = selecionadas.length !== 1;
    if (selecionadas.length === 1) link.href = "tarefa.html?t=" + encodeURIComponent(selecionadas[0].value.replace(/^tarefa-/, ""));
  }

  /** Seletor, dica e rádio "Cor dos nós" acompanham a lente: com uma lente de qualidade, a cor dos nós é a da lente. */
  function controlesDaLente(f) {
    $("#f-lente").value = f.lente;
    $("#dica-lente").textContent = window.KGLentes.LENTES.find((l) => l.id === f.lente).dica;
    $("#linha-cor").hidden = KG.lenteAtiva(f);
  }

  // facetas em que "tudo marcado" é o estado neutro (sem filtro)
  const TUDO_NEUTRO = ["f-tipos", "f-rel", "f-dominios"];

  /**
   * Cabeçalho de categoria recolhível (D16): "k de n" valores ativos, ou "todos" quando a faceta não filtra nada.
   * Com filtro ativo o resumo acende (.ativo), para achar o que está filtrando mesmo com a seção recolhida.
   * Opções que não existem no projeto (.inexistente) não contam.
   */
  function atualizarResumos() {
    for (const s of document.querySelectorAll("[data-resumo]")) {
      const id = s.dataset.resumo;
      const inputs = [...document.querySelectorAll("#" + id + " label:not(.inexistente) input")];
      const marcados = inputs.filter((i) => i.checked);
      const k = marcados.length, n = inputs.length;
      let ativo;
      if (id === "f-status") ativo = !(k === STATUS_PADRAO.length && STATUS_PADRAO.every((v) => marcados.some((i) => i.value === v)));
      else if (TUDO_NEUTRO.includes(id)) ativo = k < n;
      else ativo = k > 0;
      s.textContent = !n ? "" : TUDO_NEUTRO.includes(id) && !ativo ? "todos" : !TUDO_NEUTRO.includes(id) && id !== "f-status" && !k ? "" : `${k} de ${n}`;
      s.classList.toggle("ativo", ativo);
    }
    const f = lerFiltros();
    const outros = f.nivelMin > 0 || f.nivelMax < 5 || f.prox > 0 || f.vence != null || f.limite !== LIMITE_PADRAO;
    const ro = $("#resumo-outros");
    if (ro) { ro.textContent = outros ? "ativo" : ""; ro.classList.toggle("ativo", outros); }
  }

  const PADRAO_FILTROS = () => ({ status: STATUS_PADRAO.slice(), tipos: [], rel: [], tags: [], repos: [], dominios: [], nivelMin: 0, nivelMax: 5, prox: 0, vence: null, limite: LIMITE_PADRAO, faixa: "" });

  function aplicarFiltros(f) {
    estado.forcados.clear();
    escreverFiltros(f);
    telaDosFiltros(f);
    renderizar(false);
  }

  // ---------------------------------------------------------------- chips de filtros ativos

  function chipsDe(f) {
    const nome = (l) => (l.includes("-") ? "nenhum" : l.join(", "));
    const out = [];
    const sp = f.status.length === STATUS_PADRAO.length && STATUS_PADRAO.every((s) => f.status.includes(s));
    if (!sp) out.push({ chave: "status", texto: "status: " + (f.status.join(", ") || "nenhum") });
    if (f.tipos.length) out.push({ chave: "tipos", texto: "tipo: " + nome(f.tipos) });
    if (f.rel.length) out.push({ chave: "rel", texto: "relação: " + nome(f.rel) });
    if (f.tags.length) out.push({ chave: "tags", texto: "tags: " + nome(f.tags) });
    if (f.repos.length) out.push({ chave: "repos", texto: "repo: " + nome(f.repos) });
    if (f.dominios.length) out.push({ chave: "dominios", texto: "domínio: " + (f.dominios.includes("-") ? "nenhum" : f.dominios.map(estado.nomeDominio).join(", ")) });
    if (KG.lenteAtiva(f) && f.faixa) {
      const x = KG.faixasDaLente(f.lente).find((y) => y.id === f.faixa);
      out.push({ chave: "faixa", texto: `lente ${window.KGLentes.nomeLente(f.lente).toLowerCase()}: ${x ? x.rotulo : f.faixa}` });
    }
    if (f.nivelMin > 0 || f.nivelMax < 5) out.push({ chave: "nivel", texto: `nível: ${f.nivelMin}–${f.nivelMax}` });
    if (f.prox > 0) out.push({ chave: "prox", texto: "proximidade ≥ " + f.prox });
    if (f.vence != null) out.push({ chave: "vence", texto: "vence em ≤ " + f.vence + " d" });
    if (f.limite !== LIMITE_PADRAO) out.push({ chave: "limite", texto: "limite: " + f.limite });
    return out;
  }

  function restaurar(f, chave) {
    const p = PADRAO_FILTROS();
    if (chave === "nivel") { f.nivelMin = p.nivelMin; f.nivelMax = p.nivelMax; } else f[chave] = p[chave];
  }

  function atualizarChips(f) {
    const chips = chipsDe(f);
    const el = $("#chips");
    el.hidden = !chips.length;
    // "Limpar filtros" na barra lateral só aparece quando há o que limpar
    $("#limpar").hidden = !chips.length;
    el.innerHTML = chips.map((c) => `<button type="button" class="chip" data-chip="${esc(c.chave)}" aria-label="Remover filtro ${esc(c.texto)}">${esc(c.texto)} <span aria-hidden="true">✕</span></button>`).join("") +
      (chips.length ? '<button type="button" class="chip limpar-tudo" id="limpar-tudo">Limpar tudo</button>' : "");
    for (const b of el.querySelectorAll("[data-chip]")) {
      b.addEventListener("click", () => { const g = lerFiltros(); restaurar(g, b.dataset.chip); aplicarFiltros(g); });
    }
    const lt = $("#limpar-tudo");
    if (lt) lt.addEventListener("click", limparTudo);
  }

  function limparTudo() {
    const g = { ...lerFiltros(), ...PADRAO_FILTROS() };
    aplicarFiltros(g);
  }

  // ---------------------------------------------------------------- contagens por faceta

  /** Contagens facetadas do estado atual dos filtros; reaproveitadas entre facetas e legenda no mesmo render. */
  function contagensAtuais(f) {
    const chave = JSON.stringify({ ...f, sel: "" });
    if (!estado.contCache || estado.contCache.chave !== chave) estado.contCache = { chave, c: KG.contagens(f) };
    return estado.contCache.c;
  }

  function atualizarFacetas(f) {
    const c = contagensAtuais(f);
    for (const s of document.querySelectorAll("#filtros [data-facet]")) {
      const [grupo, ...resto] = s.dataset.facet.split(":");
      const n = (c[grupo] || {})[resto.join(":")] || 0;
      s.textContent = n;
      s.closest("label").classList.toggle("zero", n === 0);
    }
  }

  // ---------------------------------------------------------------- legenda dinâmica

  function setaSvg(cat) {
    const cor = COR_CAT[cat];
    const formas = {
      dependencia: `<polygon points="14,1 22,5 14,9" fill="${cor}"/>`,
      producao: `<path d="M13,1 L22,5 L13,9 Q16,5 13,1 Z" fill="${cor}"/>`,
      estrutura: `<polygon points="13,5 17,1 21,5 17,9" fill="${cor}"/>`,
      conhecimento: `<polyline points="13,1 21,5 13,9" fill="none" stroke="${cor}" stroke-width="1.6"/>`,
      contextual: `<polygon points="12,1 19,5 12,9" fill="${cor}"/><line x1="21" y1="1" x2="21" y2="9" stroke="${cor}" stroke-width="1.6"/>`,
    };
    return `<svg width="26" height="10" aria-hidden="true"><line x1="0" y1="5" x2="14" y2="5" stroke="${cor}" stroke-width="2"/>${formas[cat]}</svg>`;
  }

  /** Legenda da lente ativa: uma faixa por botão (filtra os nós dela), com a contagem facetada e o sinal de risco. */
  function htmlLegendaLente(f) {
    const L = window.KGLentes;
    const cont = contagensAtuais(f).faixa;
    const faixas = KG.faixasDaLente(f.lente);
    const itens = faixas.map((x) => {
      const n = cont[x.id] || 0;
      const ativa = f.faixa === x.id;
      // a amostra usa o preenchimento do nó (mesma mistura sobre a superfície) e o contorno na cor da faixa
      const preench = KG.misturar(TEMA.sup[2], x.corHex, 0.42);
      const marca = `background:${preench};border:2px solid ${x.corHex};` + (x.risco ? `box-shadow:0 0 0 2px ${TEMA.sup[0]},0 0 0 4px ${x.corHex};` : "");
      return `<button type="button" class="faixa${ativa ? " ativa" : ""}${n ? "" : " zero"}" data-faixa="${esc(x.id)}" aria-pressed="${ativa}"
        aria-label="${esc(x.rotulo)}: ${n} nós${x.risco ? ", faixa de risco" : ""}. ${ativa ? "Remover filtro" : "Filtrar por esta faixa"}">
        <span class="amostra" style="${marca}" aria-hidden="true"></span><span class="rot">${esc(x.rotulo)}</span>
        ${x.risco ? '<span class="risco" aria-hidden="true">contorno duplo</span>' : ""}<small>${n}</small></button>`;
    }).join("");
    return `<h3>Lente ${esc(L.nomeLente(f.lente))}</h3><div class="faixas-lente" role="group" aria-label="Faixas da lente ${esc(L.nomeLente(f.lente))}">${itens}</div>
      <div class="item"><small>clique numa faixa para filtrar; contagem entre os nós que atendem aos demais filtros${L.notaDe(f.lente) ? "; " + esc(L.notaDe(f.lente)) : ""}</small></div>`;
  }

  function atualizarLegenda() {
    const el = $("#legenda");
    const cy = estado.cy;
    if (!cy || !estado.contLegenda) return;
    const { tipos, cats, doms, saude } = estado.contLegenda;
    const f = lerFiltros();
    const a = estado.classesAtivas || {};
    const item = (marca, texto) => `<div class="item">${marca}${texto}</div>`;
    const anel = (css) => `<span class="anel" style="${css}"></span>`;
    const icone = (t) => KG.iconeTipo(t);
    let h = "";
    if (KG.lenteAtiva(f)) h += htmlLegendaLente(f);
    else {
      h += "<h3>Tipos de nó na visão</h3>";
      h += Object.keys(tipos).sort().map((t) => item(icone(t), `${esc(t)} <small>${tipos[t]}</small>`)).join("") || '<div class="item vazio">Nenhum nó.</div>';
    }
    if (Object.keys(doms).length) {
      h += "<h3>Domínios na visão</h3>";
      const ordem = estado.dominios.map((d) => d.id).concat(["sem-dominio"]);
      h += ordem.filter((d) => doms[d]).map((d) => item(`<span class="cor" style="background:${estado.corDominio(d)}"></span>`,
        `${esc(estado.nomeDominio(d))} <small>${doms[d]}</small>`)).join("");
    }
    h += "<h3>Relações na visão</h3>";
    h += '<div class="item"><small>linhas neutras; a cor da categoria aparece ao passar o mouse, selecionar ou focar</small></div>';
    h += Object.keys(cats).sort().map((c) => item(setaSvg(c), `${esc(NOME_CAT[c])} <small>${cats[c]}</small>`)).join("") || '<div class="item vazio">Nenhuma relação.</div>';
    h += "<h3>Status</h3>";
    const estilo = { suspeito: "dashed", obsoleto: "dotted" };
    h += STATUS.map((s) => item(anel(`border:2px ${estilo[s] || "solid"} ${COR_STATUS[s]};opacity:${s === "obsoleto" ? 0.6 : 1}`), `borda ${s}`)).join("");
    h += item(`<svg width="26" height="10" aria-hidden="true"><line x1="0" y1="5" x2="22" y2="5" stroke="${TEMA.texto3}" stroke-width="2" stroke-dasharray="4 3"/></svg>`, "relação destacada tracejada = vencida ou suspeita");
    h += [0, 2, 5].map((n) => item(anel(`border:${1.5 + n * 1.3}px solid ${COR_STATUS.ativo}`), `nível ${n} de consolidação`)).join("");
    h += item("", "espessura e comprimento da relação = proximidade");
    h += item("", "obsoleto oculto por padrão (marque em Status)");
    h += "<h3>Saúde e relevância</h3>";
    h += item(anel(`border:1px solid ${TEMA.bordaForte};box-shadow:0 0 0 2px ${TEMA.sup[0]},0 0 0 3px ${TEMA.bordaForte}`),
      `altamente conectado <small>grau ≥ ${estado.limiarAlto} · ${saude.alto}</small>`);
    h += item(`<img alt="" src="${KG.imagemNo("conceito", TEMA.texto3, "critico", COR_STATUS.suspeito, TEMA.sup[0])}">`,
      `crítico <small>vencido ou suspeito e altamente conectado · ${saude.critico}</small>`);
    h += item(`<img alt="" src="${KG.imagemNo("conceito", TEMA.texto3, "suspeito", COR_STATUS.suspeito, TEMA.sup[0])}">`, `suspeito <small>${saude.suspeito}</small>`);
    h += item(`<img alt="" src="${KG.imagemNo("conceito", TEMA.texto3, "vencido", COR_STATUS.vencido, TEMA.sup[0])}">`, `vencido <small>${saude.vencido}</small>`);
    if (estado.canvasesPorNo && estado.canvasesPorNo.size) {
      h += item(`<img alt="" src="${KG.imagemNo("conceito", TEMA.texto3, null, null, TEMA.sup[0], TEMA.est.canvas)}">`,
        `explicado em canvas <small>${estado.canvasesPorNo.size} nós</small>`);
    }
    const est = [];
    const brilho = (cor, op) => anel(`background:${cor};opacity:${op}`);
    if (f.sel) est.push(item(anel(`border:2px solid ${TEMA.est.selecao};box-shadow:0 0 0 3px ${TEMA.sup[0]},0 0 6px 4px ${TEMA.est.selecao}`), "selecionado"));
    if (a.foco) {
      est.push(item(brilho(TEMA.est.saida, 0.6), "vizinho de saída"));
      est.push(item(brilho(TEMA.est.entrada, 0.6), "vizinho de entrada"));
    }
    if (a.foco || a.impacto || a.caminho) est.push(item(brilho(TEMA.texto3, 0.25), "atenuado"));
    if (a.busca) est.push(item(brilho(TEMA.est.busca, 0.5), "resultado da busca"));
    if (a.impacto) {
      est.push(item(brilho(TEMA.est.impacto, 0.8), "impacto direto"));
      est.push(item(brilho(TEMA.est.impacto, 0.4), "impacto transitivo"));
    }
    if (a.caminho) est.push(item(brilho(TEMA.est.caminho, 0.8), "caminho"));
    if (estado.canvasAberto) est.push(item(anel(`border:2px dashed ${TEMA.est.canvas}`), "citado pelo canvas aberto <small>pontilhado: trazido à visão</small>"));
    if (est.length) h += "<h3>Estados</h3>" + est.join("");
    // só reconstrói quando muda (evita recriar as imagens SVG da legenda a cada filtro)
    if (estado.legendaHtml !== h) {
      // o botão de faixa clicado é recriado: devolve o foco a ele
      const foco = document.activeElement && document.activeElement.dataset ? document.activeElement.dataset.faixa : null;
      estado.legendaHtml = h; el.innerHTML = h;
      if (foco != null) { const b = el.querySelector(`[data-faixa="${CSS.escape(foco)}"]`); if (b) b.focus(); }
    }
  }

  // ---------------------------------------------------------------- modos nomeados e barra de status (D13)

  function atualizarModos(f) {
    f = f || lerFiltros();
    const ativo = KG.comandos.modoAtivo(f);
    const nav = $("#modos");
    if (!nav.childElementCount) {
      nav.innerHTML = Object.entries(KG.comandos.nomeModo).map(([id, nome]) => {
        const ic = { mapa: "mapa", foco: "mira", caminhos: "rota", impacto: "pulso", dominio: "camadas" }[id];
        return `<button type="button" data-modo="${id}">${KG.icone(ic)}<span>${esc(nome)}</span></button>`;
      }).join("");
      for (const b of nav.querySelectorAll("[data-modo]")) b.addEventListener("click", () => KG.comandos.irModo(b.dataset.modo));
    }
    for (const b of nav.querySelectorAll("[data-modo]")) {
      if (b.dataset.modo === ativo) b.setAttribute("aria-current", "true"); else b.removeAttribute("aria-current");
    }
  }

  function atualizarStatus(f) {
    f = f || lerFiltros();
    const el = $("#status");
    const ativo = KG.comandos.modoAtivo(f);
    const nome = (id) => (estado.nosPorId.get(id) || {}).titulo || id;
    const ic = { mapa: "mapa", foco: "mira", caminhos: "rota", impacto: "pulso", dominio: "camadas" }[ativo];
    let resumo = "";
    const res = KG.resultadoModo(f);
    if (ativo === "caminhos") {
      if (res && res.nos && res.nos.length) {
        resumo = `<span>Caminho em destaque:</span> ` + res.nos.map((id, i) => (i ? '<span class="seta" aria-hidden="true">→</span>' : "") +
          `<button type="button" data-status-ir="${esc(id)}">${esc(nome(id))}</button>`).join("");
        if (res.tipo === "nao-direcionado") resumo += ' <span class="selo">ignorando a direção</span>';
      } else if (f.para) resumo = "Não existe caminho entre as entidades.";
      else resumo = `Caminho a partir de <strong>${esc(nome(f.de))}</strong>: escolha o destino no inspector.`;
    } else if (ativo === "impacto" && res) {
      const por = {};
      for (const [, i] of res.nos) por[i.prof] = (por[i.prof] || 0) + 1;
      const partes = Object.keys(por).sort().map((p) => `${p === "1" ? "diretos" : p + " saltos"}: ${por[p]}`);
      resumo = `<span>${res.sentido === "impactados" ? "Impactados por" : "Dependências de"} <strong>${esc(nome(res.raiz))}</strong></span> · ${partes.join(" · ") || "nenhum"}${res.truncado ? " · truncado" : ""}`;
    } else if (ativo === "foco") {
      const v = (estado.arestasPorNo.get(f.sel) || []).length;
      resumo = `Foco em <strong>${esc(nome(f.sel))}</strong> · ${v} relações`;
    } else {
      const cy = estado.cy;
      const doms = new Set(cy.nodes(":childless").map((n) => (estado.nosPorId.get(n.id()) || {}).dominio).filter(Boolean));
      resumo = `${doms.size} domínios · ${cy.nodes(":childless").length} nós · ${cy.edges().filter((e) => !e.hasClass("agregada")).length} relações na visão`;
    }
    el.innerHTML = `<div class="modo-ativo">${KG.icone(ic)}<span>Modo ativo</span> <strong>${esc(KG.comandos.nomeModo[ativo])}</strong></div>
      <div class="resumo-modo">${resumo}</div>
      <div class="dir"><span><kbd>Ctrl K</kbd> paleta</span><span><kbd>?</kbd> atalhos</span></div>`;
    for (const b of el.querySelectorAll("[data-status-ir]")) b.addEventListener("click", () => selecionar(b.dataset.statusIr, true, { manterModo: true }));
  }

  function atualizarInterface(f) {
    const cy = estado.cy;
    const tipos = {};
    const cats = {};
    const doms = {};
    const saude = { alto: 0, critico: 0, suspeito: 0, vencido: 0 };
    cy.nodes().forEach((n) => {
      const no = estado.nosPorId.get(n.id());
      if (!no) return;
      tipos[no.tipo] = (tipos[no.tipo] || 0) + 1;
      const d = B.dominioDe(no);
      doms[d] = (doms[d] || 0) + 1;
      const s = KG.saudeNo(no);
      if (s.alto) saude.alto++;
      if (s.critico) saude.critico++;
      if (s.st === "suspeito") saude.suspeito++;
      if (s.st === "vencido") saude.vencido++;
    });
    cy.edges().forEach((e) => { const c = e.data("cat"); if (c && !e.hasClass("agregada")) cats[c] = (cats[c] || 0) + 1; });
    estado.contLegenda = { tipos, cats, doms, saude };
    atualizarFacetas(f);
    atualizarChips(f);
    atualizarResumos();
    atualizarLegenda();
    KG.mostrarModo(f);
    $("#f-grupo").value = f.grupo;
    atualizarModos(f);
    atualizarStatus(f);
    if (KG.toolbar) KG.toolbar.atualizar();
    if (KG.minimapa) KG.minimapa.redesenhar();
  }

  // ---------------------------------------------------------------- ações de exploração

  function ativarImpacto(id, sentido) {
    reescrever((x) => { x.sel = id; x.modo = "impacto"; x.sentido = sentido; x.relImpacto = null; });
    renderizar(false);
  }
  function ativarCaminho(id) {
    reescrever((x) => { x.sel = id; x.modo = "caminho"; x.de = id; x.para = ""; });
    renderizar(false);
  }
  function alternarGrupo(gid) {
    const cy = estado.cy;
    const g = cy.getElementById(gid);
    const recolhendo = !lerFiltros().gcol.includes(gid);
    // centro do grupo: o nó composto (ao recolher) ou o nó sintético recolhido (ao expandir)
    const origem = g.length ? { ...g.position() } : null;
    const saindo = recolhendo && g.length ? g.children() : cy.collection();
    KG.comAnimacaoDeSubgrafo(origem, saindo, () => {
      reescrever((x) => { x.gcol = x.gcol.includes(gid) ? x.gcol.filter((k) => k !== gid) : x.gcol.concat(gid); });
      renderizar(false);
    });
  }

  // ---------------------------------------------------------------- busca contextual

  function rotuloMotivo(m) {
    return { filtro: "oculto pelos filtros", limite: "oculto pelo limite de renderização", hub: "em hub recolhido", grupo: "em grupo recolhido" }[m.tipo] || "";
  }

  function atualizarContador() {
    const b = estado.busca;
    const el = $("#busca-contador");
    if (!b) { el.textContent = ""; return; }
    el.textContent = b.idx >= 0 ? `${b.idx + 1} de ${b.res.length}` : `${b.res.length} resultados`;
  }

  function limparBusca(limparCampo) {
    estado.busca = null;
    if (limparCampo) $("#q").value = "";
    $("#resultados").hidden = true;
    $("#resultados").innerHTML = "";
    atualizarContador();
    if (estado.cy) { KG.aplicarClasses(lerFiltros()); KG.atualizarLegenda(); KG.atualizarRotulos(true); }
  }

  function irPara(i) {
    const b = estado.busca;
    if (!b || !b.res.length) return;
    b.idx = ((i % b.res.length) + b.res.length) % b.res.length;
    atualizarContador();
    $("#resultados").hidden = true;
    selecionar(b.res[b.idx].id, true);
  }

  function buscarNaTela() {
    const q = $("#q").value;
    const lista = $("#resultados");
    if (!q.trim()) { limparBusca(false); return; }
    const f = lerFiltros();
    const res = B.buscar(estado.grafo, q, KG.opcoesBusca({ limite: Infinity, incluir_obsoletos: f.status.includes("obsoleto") }));
    estado.busca = { q, res, ids: new Set(res.map((r) => r.id)), idx: -1 };
    lista.hidden = false;
    lista.innerHTML = res.length
      ? res.slice(0, 50).map((r, i) => {
        const visivel = estado.cy.getElementById(r.id).length > 0;
        const motivo = visivel ? "" : rotuloMotivo(KG.motivoOculto(r.id, f) || {});
        return `<li tabindex="0" data-id="${esc(r.id)}" data-i="${i}"><span class="cor" style="background:${estado.corTipo[r.tipo]}"></span>
          ${esc(r.titulo)} ${r.status !== "ativo" ? selo(r.status) : ""}${motivo ? ` <span class="selo oculto">${esc(motivo)}</span>` : ""}<small>${esc(r.id)} — ${KG.trechoHtml(r.segmentos)}</small></li>`;
      }).join("") + `<li class="ver-todos" tabindex="0" data-todos="1">Ver todos os resultados <small>nós e canvases, com trechos e filtros</small></li>`
      : `<li class="nenhum">Nenhum resultado.</li><li class="ver-todos" tabindex="0" data-todos="1">Buscar também nos canvases</li>`;
    const todos = lista.querySelector("[data-todos]");
    const irTodos = () => { location.href = KG.urlBusca(q); };
    todos.addEventListener("click", irTodos);
    todos.addEventListener("keydown", (e) => {
      if (e.key === "Enter") irTodos();
      if (e.key === "ArrowUp") { (todos.previousElementSibling && todos.previousElementSibling.tabIndex >= 0 ? todos.previousElementSibling : $("#q")).focus(); e.preventDefault(); }
      if (e.key === "Escape") limparBusca(true);
    });
    for (const li of lista.querySelectorAll("li[data-id]")) {
      li.addEventListener("click", () => irPara(+li.dataset.i));
      li.addEventListener("keydown", (e) => {
        if (e.key === "Enter") irPara(+li.dataset.i);
        if (e.key === "ArrowDown" && li.nextElementSibling) { li.nextElementSibling.focus(); e.preventDefault(); }
        if (e.key === "ArrowUp") { (li.previousElementSibling || $("#q")).focus(); e.preventDefault(); }
        if (e.key === "Escape") limparBusca(true);
      });
    }
    atualizarContador();
    KG.aplicarClasses(f);
    KG.atualizarLegenda();
  }

  // ---------------------------------------------------------------- painéis recolhíveis e redimensionáveis

  const LIM = { lf: [180, 480], lp: [280, 640], lpl: [420, 960] };  // lpl: largura de leitura do canvas encaixado

  function larguras() {
    const lpl = Math.max(LIM.lpl[0], Math.min(LIM.lpl[1], Math.round(window.innerWidth * 0.46)));
    return { lf: 264, lp: 380, lpl, cf: false, cp: false, ...prefLer("paineis", {}) };
  }

  function aplicarPaineis(p) {
    const r = document.documentElement.style;
    r.setProperty("--lf", (p.cf ? 0 : p.lf) + "px");
    r.setProperty("--lp", (p.cp ? 0 : estado.lendo ? p.lpl : p.lp) + "px");
    $("#filtros").classList.toggle("recolhido", p.cf);
    $("#painel").classList.toggle("recolhido", p.cp);
    $("#btn-filtros").setAttribute("aria-expanded", String(!p.cf));
    $("#btn-painel").setAttribute("aria-expanded", String(!p.cp));
    $("#alca-filtros").setAttribute("aria-valuenow", String(p.lf));
    $("#alca-painel").setAttribute("aria-valuenow", String(estado.lendo ? p.lpl : p.lp));
    $("#alca-painel").setAttribute("aria-valuemin", String(LIM[estado.lendo ? "lpl" : "lp"][0]));
    $("#alca-painel").setAttribute("aria-valuemax", String(LIM[estado.lendo ? "lpl" : "lp"][1]));
  }

  function mudarPaineis(mod) {
    const cy = estado.cy;
    const antes = cy ? { w: cy.width(), h: cy.height() } : null;
    const p = larguras();
    mod(p);
    prefEscrever("paineis", p);
    aplicarPaineis(p);
    if (cy) requestAnimationFrame(() => {
      cy.resize();
      cy.panBy({ x: (cy.width() - antes.w) / 2, y: (cy.height() - antes.h) / 2 });
      KG.atualizarRotulos(false);
    });
  }

  function montarPaineis() {
    aplicarPaineis(larguras());
    $("#btn-filtros").addEventListener("click", () => mudarPaineis((p) => { p.cf = !p.cf; }));
    $("#btn-painel").addEventListener("click", () => mudarPaineis((p) => { p.cp = !p.cp; }));
    for (const [id, lado] of [["#alca-filtros", "lf"], ["#alca-painel", "lp"]]) {
      const alca = $(id);
      alca.addEventListener("pointerdown", (e) => {
        alca.setPointerCapture(e.pointerId);
        const main = $("main").getBoundingClientRect();
        const mover = (ev) => {
          const v = lado === "lf" ? ev.clientX - main.left : main.right - ev.clientX;
          const l = lado === "lp" && estado.lendo ? "lpl" : lado;
          const val = Math.max(LIM[l][0], Math.min(LIM[l][1], Math.round(v)));
          mudarPaineis((p) => { p[l] = val; p[lado === "lf" ? "cf" : "cp"] = false; });
        };
        const fim = () => { alca.removeEventListener("pointermove", mover); alca.removeEventListener("pointerup", fim); };
        alca.addEventListener("pointermove", mover);
        alca.addEventListener("pointerup", fim);
      });
      alca.addEventListener("keydown", (e) => {
        const passo = e.key === "ArrowLeft" ? -20 : e.key === "ArrowRight" ? 20 : 0;
        if (!passo) return;
        const sinal = lado === "lf" ? 1 : -1;
        const l = lado === "lp" && estado.lendo ? "lpl" : lado;
        mudarPaineis((p) => { p[l] = Math.max(LIM[l][0], Math.min(LIM[l][1], p[l] + passo * sinal)); });
      });
    }
  }

  // ---------------------------------------------------------------- controles de navegação e atalhos

  function zoomPor(fator) {
    const cy = estado.cy;
    cy.stop();
    const nivel = Math.max(cy.minZoom(), Math.min(cy.maxZoom(), cy.zoom() * fator));
    cy.zoom({ level: nivel, renderedPosition: { x: cy.width() / 2, y: cy.height() / 2 } });
  }
  function ajustar() {
    const cy = estado.cy;
    cy.stop();
    if (!cy.nodes().length) return;
    if (KG.movel && KG.movel.ativo()) KG.movel.enquadrar(cy.elements(), { legivel: false });
    else cy.fit(cy.elements(), 40);
  }
  function centralizar() {
    const cy = estado.cy;
    cy.stop();
    const sel = cy.$(":selected");
    KG.camera.irPara(sel.length ? sel : cy.elements(), { zoomMin: 0 });
  }
  function redefinir() {
    estado.forcados.clear();
    estado.cy.elements().unselect();
    reescrever((x) => { x.sel = ""; x.modo = "foco"; x.de = ""; x.para = ""; x.relImpacto = null; });
    limparBusca(true);
    renderizar(false);
    ajustar();
  }

  function montarControles() {
    $("#z-mais").addEventListener("click", () => zoomPor(1.25));
    $("#z-menos").addEventListener("click", () => zoomPor(0.8));
    $("#z-ajustar").addEventListener("click", ajustar);
    $("#z-centro").addEventListener("click", centralizar);
    $("#z-reset").addEventListener("click", redefinir);
    // atalhos de teclado: registro único em comandos.js (D8)
  }

  // ---------------------------------------------------------------- montagem

  const COR_FACETA = {
    "#f-status": (s) => COR_STATUS[s], "#f-dominios": (d) => estado.corDominio(d), "#f-tipos": (t) => estado.corTipo[t],
    "#f-rel": (r) => COR_CAT[KG.CATEGORIA[r]] || COR_CAT.contextual,
  };
  /** Repinta as amostras de cor das facetas (troca de tema). */
  function recolorirFiltros() {
    for (const [sel, cor] of Object.entries(COR_FACETA)) {
      for (const i of document.querySelectorAll(sel + " input")) {
        const c = i.parentElement.querySelector(".cor");
        if (c) c.style.background = cor(i.value);
      }
    }
  }

  function montarFiltros() {
    const checks = (sel, valores, cor, facet, nome) => {
      $(sel).innerHTML = valores.map((v) =>
        `<label><input type="checkbox" value="${esc(v)}">${cor ? `<span class="cor" style="background:${cor(v)}"></span>` : ""}${esc(nome ? nome(v) : v)} <span class="n" data-facet="${facet}:${esc(v)}"></span></label>`
      ).join("");
    };
    checks("#f-status", STATUS, COR_FACETA["#f-status"], "status");
    checks("#f-dominios", estado.dominios.map((d) => d.id).concat(["sem-dominio"]), COR_FACETA["#f-dominios"], "dominios", estado.nomeDominio);
    checks("#f-tipos", estado.schema.tiposNo, COR_FACETA["#f-tipos"], "tipos");
    checks("#f-rel", estado.schema.tiposRelacao, COR_FACETA["#f-rel"], "rel");
    // tipos de nó e de relação que o schema prevê mas o projeto não usa só poluiriam a lista (seguem no DOM, ocultos)
    const usados = { tipos: new Set(estado.grafo.nos.map((n) => n.tipo)), rel: new Set(estado.grafo.arestas.map((a) => a.tipo)) };
    for (const [sel, set] of [["#f-tipos", usados.tipos], ["#f-rel", usados.rel]]) {
      for (const i of document.querySelectorAll(sel + " input")) i.closest("label").classList.toggle("inexistente", !set.has(i.value));
    }
    const tags = new Set();
    const tarefas = new Set();
    const repos = new Set();
    for (const n of estado.grafo.nos) {
      (n.tags || []).forEach((t) => (B.ehTarefa(t) ? tarefas : tags).add(t));
      B.repos(n).forEach((r) => repos.add(r));
    }
    checks("#f-tags", [...tags].sort(), null, "tags");
    checks("#f-tarefas", [...tarefas].sort(), null, "tags", B.nomeTarefa);
    $("#sec-tarefas").hidden = !tarefas.size;
    checks("#f-repos", [...repos].sort(), null, "repos");

    const secoes = prefLer("secoes-filtros", {});
    for (const d of document.querySelectorAll("#filtros details.sec")) {
      if (secoes[d.dataset.sec] != null) d.open = secoes[d.dataset.sec];
      d.addEventListener("toggle", () => { const s = prefLer("secoes-filtros", {}); s[d.dataset.sec] = d.open; prefEscrever("secoes-filtros", s); });
    }

    for (const b of document.querySelectorAll("[data-todos]")) {
      b.addEventListener("click", () => {
        const g = $("#" + b.dataset.todos);
        for (const i of g.querySelectorAll("input")) i.checked = ["f-status", "f-tipos", "f-rel", "f-dominios"].includes(b.dataset.todos);
        aplicarFiltros(filtrosDaTela());
      });
    }
    for (const b of document.querySelectorAll("[data-nenhum]")) {
      b.addEventListener("click", () => {
        const id = b.dataset.nenhum;
        for (const i of $("#" + id).querySelectorAll("input")) i.checked = false;
        const f = filtrosDaTela();
        if (id === "f-tags" || id === "f-tarefas") f.tags = ["-"];
        if (id === "f-repos") f.repos = ["-"];
        aplicarFiltros(f);
      });
    }
    for (const c of document.querySelectorAll(".filtro-texto")) {
      c.addEventListener("input", () => {
        const q = B.normalizar(c.value);
        for (const l of $("#" + c.dataset.alvo).querySelectorAll("label")) l.hidden = !!q && !B.normalizar(l.textContent).includes(q);
      });
    }

    const aoMudar = (e) => {
      if (e.target.matches(".filtro-texto")) return;
      if (e.target.closest('[data-sec="visao"]')) return;
      $("#f-prox-valor").textContent = $("#f-prox").value;
      aplicarFiltros(filtrosDaTela());
    };
    $("#filtros").addEventListener("change", aoMudar);
    $("#f-prox").addEventListener("input", () => { $("#f-prox-valor").textContent = $("#f-prox").value; });
    $("#limpar").addEventListener("click", limparTudo);
    $("#reorganizar").addEventListener("click", () => renderizar(true));
    montarVisao();
    $("#f-grupo").addEventListener("change", () => {
      reescrever((x) => { x.grupo = $("#f-grupo").value; x.gcol = []; });
      renderizar(false);
    });
    let espera;
    $("#q").addEventListener("input", () => { clearTimeout(espera); espera = setTimeout(buscarNaTela, 120); });
    $("#q").addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        clearTimeout(espera);
        if (!estado.busca || estado.busca.q !== $("#q").value) buscarNaTela();
        const b = estado.busca;
        if (!b || !b.res.length) return;
        irPara(e.shiftKey ? (b.idx < 0 ? b.res.length - 1 : b.idx - 1) : b.idx + 1);
      } else if (e.key === "Escape") {
        limparBusca(true);
      } else if (e.key === "ArrowDown") {
        const p = $("#resultados li[data-id]");
        if (p && !$("#resultados").hidden) { p.focus(); e.preventDefault(); }
      }
    });
    window.addEventListener("hashchange", () => {
      const f = lerFiltros();
      // faixa que não existe na lente (URL editada à mão ou trocando de lente): descartada
      if (f.faixa && !KG.faixasDaLente(f.lente).some((x) => x.id === f.faixa)) { f.faixa = ""; escreverFiltros(f); }
      telaDosFiltros(f);
      renderizar(false);
    });
    window.addEventListener("resize", () => { if (estado.cy) { estado.cy.resize(); KG.atualizarRotulos(false); } });
  }

  // ---------------------------------------------------------------- visão: cor, layout, camadas e preferências

  function trocarLayout(layout) {
    const f = lerFiltros();
    if (f.layout === layout) return;
    if (layout === "hierarquico") estado.raizHier = f.sel || "";
    reescrever((x) => { x.layout = layout; });
    $("#f-layout").value = layout;
    renderizar(false);
    anunciar(`Layout ${$("#f-layout").selectedOptions[0].textContent}`);
  }

  function trocarCor(cor) {
    reescrever((x) => { x.cor = cor; });
    for (const r of document.querySelectorAll('input[name="f-cor"]')) r.checked = r.value === cor;
    renderizar(false);
  }

  /** Troca a lente de cor (lentes.js): não mexe em layout, filtros comuns, seleção nem dados; só zera o filtro de faixa. */
  function trocarLente(lente, faixa) {
    const L = window.KGLentes;
    const f = reescrever((x) => {
      const mesma = x.lente === L.conhecida(lente);
      x.lente = L.conhecida(lente);
      x.faixa = x.lente === L.PADRAO ? "" : faixa != null ? faixa : mesma ? x.faixa : "";
    });
    controlesDaLente(f);
    renderizar(false);
    if (KG.lenteAtiva(f)) { const d = document.querySelector('[data-sec="legenda"]'); if (d) d.open = true; }
    anunciar(`Lente ${L.nomeLente(f.lente)}`);
    return f;
  }

  /** Clique numa faixa da legenda: filtra pelos nós dela; clicar de novo remove o filtro. */
  function filtrarFaixa(id) {
    const f = reescrever((x) => { x.faixa = x.faixa === id ? "" : id; });
    renderizar(false);
    anunciar(f.faixa ? `Filtro de faixa: ${(KG.faixasDaLente(f.lente).find((y) => y.id === f.faixa) || {}).rotulo}` : "Filtro de faixa removido");
    return f;
  }

  function alternarCamada(camada, ligada) {
    const f = reescrever((x) => {
      const s = new Set(x.camadas);
      if (ligada == null ? !s.has(camada) : ligada) s.add(camada); else s.delete(camada);
      x.camadas = KG.CAMADAS.filter((c) => s.has(c));
    });
    for (const s of document.querySelectorAll("[data-camada]")) s.checked = f.camadas.includes(s.dataset.camada);
    KG.fundo.redesenhar();
  }

  function definirMovimento(reduzir) {
    KG.movimento.definirReduzido(reduzir);
    $("#c-movimento").checked = KG.movimento.reduzido();
    KG.reestilizar();
  }

  const formatoRep = (v) => (Math.round(v * 10) / 10).toFixed(1).replace(".", ",") + "×";

  function definirRepulsao(valor) {
    const f = reescrever((x) => { x.rep = Math.max(0.5, Math.min(3, Math.round(valor * 10) / 10)); });
    $("#f-rep").value = f.rep;
    $("#f-rep-valor").textContent = formatoRep(f.rep);
    renderizar(true);
    anunciar(`Repulsão ${formatoRep(f.rep)}`);
    return f;
  }

  function definirRepInter(valor) {
    const f = reescrever((x) => { x.repInter = Math.max(1, Math.min(3, Math.round(valor * 10) / 10)); });
    $("#f-rep-inter").value = f.repInter;
    $("#f-rep-inter-valor").textContent = formatoRep(f.repInter);
    renderizar(true);
    anunciar(`Repulsão entre domínios ${formatoRep(f.repInter)}`);
    return f;
  }

  function montarVisao() {
    for (const r of document.querySelectorAll('input[name="f-cor"]')) r.addEventListener("change", () => trocarCor(r.value));
    $("#f-lente").innerHTML = window.KGLentes.LENTES.map((l) => `<option value="${l.id}">${esc(l.nome)}</option>`).join("");
    $("#f-lente").addEventListener("change", () => trocarLente($("#f-lente").value));
    $("#legenda").addEventListener("click", (e) => { const b = e.target.closest("[data-faixa]"); if (b) filtrarFaixa(b.dataset.faixa); });
    $("#f-layout").addEventListener("change", () => trocarLayout($("#f-layout").value));
    $("#f-rep").addEventListener("input", () => { $("#f-rep-valor").textContent = formatoRep(+$("#f-rep").value); });
    $("#f-rep").addEventListener("change", () => definirRepulsao(+$("#f-rep").value));
    $("#f-rep-inter").addEventListener("input", () => { $("#f-rep-inter-valor").textContent = formatoRep(+$("#f-rep-inter").value); });
    $("#f-rep-inter").addEventListener("change", () => definirRepInter(+$("#f-rep-inter").value));
    for (const s of document.querySelectorAll("[data-camada]")) s.addEventListener("change", () => alternarCamada(s.dataset.camada, s.checked));
    $("#c-movimento").checked = KG.movimento.reduzido();
    $("#c-movimento").addEventListener("change", () => definirMovimento($("#c-movimento").checked));
    KG.movimento.aoMudar(() => { $("#c-movimento").checked = KG.movimento.reduzido(); });
  }

  /** Mensagem para leitores de tela (região aria-live educada). */
  function anunciar(texto) {
    const el = $("#anuncio");
    if (!el) return;
    el.textContent = "";
    setTimeout(() => { el.textContent = texto; }, 30);
  }

  function preencherIcones(raiz) {
    for (const el of (raiz || document).querySelectorAll("[data-ico]")) {
      el.outerHTML = KG.icone(el.dataset.ico, el.dataset.classe ? el.dataset.classe + " ico" : "ico");
    }
  }

  function atualizarCabecalho() {
    const g = estado.grafo.geradoEm;
    const el = $("#atualizado-txt");
    if (!el) return;
    if (!g) { el.textContent = "sem data de geração"; return; }
    const dias = (new Date(g) - estado.agora) / 86400000;
    const rtf = new Intl.RelativeTimeFormat("pt-BR", { numeric: "auto" });
    const abs = Math.abs(dias);
    const txt = abs < 1 / 24 ? rtf.format(Math.round(dias * 1440), "minute") : abs < 1 ? rtf.format(Math.round(dias * 24), "hour") : rtf.format(Math.round(dias), "day");
    el.textContent = "grafo atualizado " + txt;
    el.parentElement.title = "geradoEm: " + g;
  }

  function montarUI() {
    preencherIcones();
    atualizarCabecalho();
    montarFiltros();
    montarPaineis();
    montarControles();
  }

  Object.assign(KG, { recolorirFiltros, montarUI, filtrosDaTela, telaDosFiltros, atualizarInterface, atualizarLegenda, ativarImpacto, ativarCaminho,
    alternarGrupo, limparBusca, buscarNaTela, atualizarModos, atualizarStatus, trocarLayout, trocarCor, trocarLente, filtrarFaixa, alternarCamada, definirMovimento, definirRepulsao, definirRepInter, anunciar, preencherIcones,
    zoomPor, ajustar, centralizar, redefinir, mudarPaineis, irPara, limparTudo });
})();
