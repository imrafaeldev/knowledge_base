/* Changes e specs vigentes, só leitura. O conteúdo normativo chega resolvido do servidor (contrato da revisão), e os
 * blocos usam o mesmo renderizador do leitor de canvases. Rotas: changes/indice.json, changes/<id>.json?revisao=,
 * changes/<id>/diff.json?de=&para=, specs/indice.json e specs/<capacidade>.json.
 *
 * A página acrescenta semântica ao que o leitor desenha: palavras normativas (SHALL, MUST, DEVE…) marcadas pela força,
 * passos de cenário (WHEN/THEN…) com o papel de cada um, estados de tabela como selos, ciclo de vida da Change e um
 * índice lateral que acompanha a leitura. */
(function () {
  "use strict";
  const KGC = window.KGC;
  const { el, anunciar, obterJSON } = KGC;
  const principal = document.getElementById("principal");
  const CICLO = ["rascunho", "proposta", "aprovada", "em-implementacao", "verificada", "arquivada"];
  const ESTADOS = [...CICLO, "cancelada"];
  const ROTULOS = { rascunho: "rascunho", proposta: "proposta", aprovada: "aprovada", "em-implementacao": "em implementação",
    verificada: "verificada", arquivada: "arquivada", cancelada: "cancelada" };
  const SENTIDO = { rascunho: "o agente ainda escreve", proposta: "aguarda aprovação", aprovada: "pronta para implementar",
    "em-implementacao": "tarefas em execução", verificada: "evidências conferidas", arquivada: "consolidada nas specs",
    cancelada: "não segue adiante" };
  const APRESENTACAO = { atual: "canvas atual", desatualizada: "canvas desatualizado", ausente: "sem canvas", historica: "revisão histórica" };
  const ICONE_SECAO = { "visao-geral": "mira", narrativa: "documento", mudancas: "garfo", requisitos: "balanca", decisoes: "marco",
    tarefas: "confere", progresso: "pulso", impacto: "rede", conformidade: "lupa" };
  let pedido = 0;
  let espiao = null;

  // ---------------------------------------------------------------- utilidades

  const quando = (iso) => (iso ? iso.replace("T", " ").replace(/:\d\dZ$/, " UTC") : "—");
  function relativo(iso) {
    if (!iso) return "—";
    const s = (Date.now() - Date.parse(iso)) / 1000;
    if (!Number.isFinite(s)) return quando(iso);
    if (s < 60) return "agora";
    const [n, u] = s < 3600 ? [s / 60, "min"] : s < 86400 ? [s / 3600, "h"] : s < 86400 * 30 ? [s / 86400, "d"] : [0, ""];
    return u ? `há ${Math.floor(n)} ${u}` : iso.slice(0, 10).split("-").reverse().join("/");
  }
  const tempo = (iso) => el("time", { datetime: iso || null, title: quando(iso) }, relativo(iso));
  const icone = (nome, classe) => {
    const s = el("span", { class: "ch-ico " + (classe || ""), "aria-hidden": "true" });
    if (window.KG && window.KG.icone) s.innerHTML = window.KG.icone(nome);
    return s;
  };
  const selo = (texto, classe) => el("span", { class: "selo " + (classe || "") }, texto);
  const seloEstado = (e) => el("span", { class: "selo ch-estado ch-" + e, "data-estado": e }, el("span", { class: "ch-ponto", "aria-hidden": "true" }), ROTULOS[e] || e);
  /** "grafo-conhecimento/ciclo-de-vida" → "Ciclo de vida"; o id técnico continua visível ao lado. */
  const bonito = (slug) => { const t = String(slug || "").split("/").pop().replace(/[-_]+/g, " ").trim(); return t.charAt(0).toUpperCase() + t.slice(1); };
  const dominio = (cap) => (cap.includes("/") ? cap.split("/")[0] : "geral");
  /** Markdown → texto corrido (para resumos de cartão, sem asteriscos nem crases à mostra). */
  const textoPlano = (md) => KGC.markdown(md || "").textContent.replace(/\s+/g, " ").trim();
  /** Markdown de uma linha: o conteúdo do primeiro parágrafo, sem o <p> em volta. */
  function inline(md) {
    const d = KGC.markdown(md || "");
    const p = d.children.length === 1 && d.firstElementChild.tagName === "P" ? d.firstElementChild : d;
    return el("span", { class: "md-inline" }, ...p.childNodes);
  }
  const montarHash = (o) => "#" + new URLSearchParams(Object.entries(o).filter(([, v]) => v)).toString();

  function lerHash() {
    const h = location.hash.slice(1);
    if (h === "specs" || h.startsWith("spec=")) { const p = new URLSearchParams(h); return { specs: true, spec: p.get("spec"), req: p.get("req") }; }
    const p = new URLSearchParams(h);
    return { m: p.get("m"), rev: Number(p.get("rev")) || null, comparar: p.get("comparar"), secao: p.get("secao"),
      estado: p.get("estado"), q: p.get("q"), previa: p.get("previa") };
  }

  function vazio(titulo, texto) {
    return [el("h1", null, titulo), el("p", { class: "vazio" }, texto)];
  }

  function progresso(t) {
    const pct = t.total ? Math.round((100 * t.concluidas) / t.total) : 0;
    return el("span", { class: "ch-progresso", "data-completo": t.total && t.concluidas === t.total ? "1" : null },
      el("progress", { max: String(t.total || 1), value: String(t.concluidas), "aria-label": `Tarefas concluídas: ${t.concluidas} de ${t.total}` }),
      el("span", null, `${t.concluidas}/${t.total} tarefas`), t.total ? el("span", { class: "ch-pct" }, pct + "%") : null);
  }

  /** Anel de progresso (decorativo: o número vem escrito ao lado). */
  const anel = (pct) => el("span", { class: "ch-anel", style: `--p:${pct}`, "aria-hidden": "true" });

  function kpi(rotulo, valor, detalhe, tom) {
    return el("div", { class: "ch-kpi", "data-tom": tom || null }, el("span", { class: "ch-kpi-valor" }, String(valor)),
      el("span", { class: "ch-kpi-rotulo" }, rotulo), detalhe ? el("span", { class: "ch-kpi-detalhe" }, detalhe) : null);
  }

  // ---------------------------------------------------------------- semântica sobre o conteúdo renderizado

  const FORCA = [
    [/^(MUST NOT|SHALL NOT|NÃO DEVE|NÃO DEVEM|NÃO PODE|NÃO PODEM)$/, "proibido"],
    [/^(MUST|SHALL|REQUIRED|DEVE|DEVEM|OBRIGATÓRIO)$/, "obrigatorio"],
    [/^(SHOULD NOT|NÃO DEVERIA)$/, "desaconselhado"],
    [/^(SHOULD|RECOMMENDED|DEVERIA|DEVERIAM)$/, "recomendado"],
    [/^(MAY|OPTIONAL|PODE|PODEM|OPCIONAL)$/, "opcional"],
  ];
  const RE_NORMA = /(?<![\p{L}\p{N}_`])(MUST NOT|SHALL NOT|SHOULD NOT|NÃO DEVE|NÃO DEVEM|NÃO PODE|NÃO PODEM|NÃO DEVERIA|MUST|SHALL|SHOULD|MAY|REQUIRED|RECOMMENDED|OPTIONAL|DEVE|DEVEM|DEVERIA|DEVERIAM|PODE|PODEM|OBRIGATÓRIO|OPCIONAL)(?![\p{L}\p{N}_])/gu;
  const PASSO = { WHEN: "quando", QUANDO: "quando", THEN: "entao", "ENTÃO": "entao", ENTAO: "entao", AND: "e", E: "e",
    GIVEN: "dado", DADO: "dado", DADOS: "dado", BUT: "mas", MAS: "mas" };
  const RE_PASSO = /^\s*(WHEN|THEN|AND|GIVEN|BUT|QUANDO|ENTÃO|ENTAO|DADOS?|MAS|E)(?=[\s:,])/;

  /** Marca as palavras normativas (força do requisito) nos textos, fora de código e links. */
  function marcarNormas(raiz) {
    const andar = document.createTreeWalker(raiz, NodeFilter.SHOW_TEXT, {
      acceptNode: (n) => (n.parentElement.closest("code, pre, a, .ch-rfc, .ch-passo, svg") ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
    });
    const nos = [];
    while (andar.nextNode()) if (RE_NORMA.test(andar.currentNode.data)) nos.push(andar.currentNode);
    for (const n of nos) {
      const frag = document.createDocumentFragment();
      let ultimo = 0;
      n.data.replace(RE_NORMA, (m, _g, i) => {
        frag.append(n.data.slice(ultimo, i));
        const forca = (FORCA.find(([re]) => re.test(m)) || [0, "obrigatorio"])[1];
        frag.append(el("strong", { class: "ch-rfc", "data-forca": forca }, m));
        ultimo = i + m.length;
        return m;
      });
      frag.append(n.data.slice(ultimo));
      n.replaceWith(frag);
    }
  }

  /** Passo de cenário com o papel destacado: "WHEN x" → [WHEN] x. Devolve o li já decorado. */
  function decorarPasso(li) {
    const primeiro = li.firstChild;
    if (!primeiro || primeiro.nodeType !== 3) return false;
    const m = RE_PASSO.exec(primeiro.data);
    if (!m) return false;
    primeiro.data = primeiro.data.slice(m[0].length).replace(/^[\s:,]+/, "");
    // o resto do passo num só elemento: o li é uma grade de duas colunas (papel | texto)
    const texto = el("span", { class: "md-inline" }, ...li.childNodes);
    li.replaceChildren(el("span", { class: "ch-passo", "data-passo": PASSO[m[1].toUpperCase()] || "e" }, m[1]), " ", texto);
    li.classList.add("ch-passo-li");
    return true;
  }

  const TOM_VALOR = [
    [/^(concluída|concluida|aprovado|aprovada|verificada|resolvido|ok|passou|sucesso)/i, "ok"],
    [/^(falhou|bloqueia|bloqueada|bloqueante|reprovado|erro|alta|crítico|critico)/i, "perigo"],
    [/^(desatualizad|aviso|reconciliar|média|media|parcial)/i, "atencao"],
    [/^(em andamento|despachada|em implementação|direto|complexo)/i, "info"],
  ];
  const COLUNAS_ESTADO = new Set(["Estado", "Situação", "Gravidade", "Grau", "Nível"]);

  /** Acrescenta semântica ao que o leitor desenhou: força normativa, passos de cenário, estados e operações. */
  function decorar(raiz) {
    for (const ul of raiz.querySelectorAll(".md ul, .md ol")) {
      const itens = [...ul.children].filter((x) => x.tagName === "LI");
      if (itens.length && itens.map(decorarPasso).filter(Boolean).length === itens.length) {
        ul.classList.add("ch-passos");
        // "**Cenário: nome**" (ou em itálico) logo antes vira o cabeçalho do cartão do cenário
        const ant = ul.previousElementSibling;
        const caixa = el("div", { class: "ch-cenario-md" });
        ul.replaceWith(caixa);
        if (ant && ant.tagName === "P" && /^\s*Cenário:/.test(ant.textContent)) { ant.classList.add("ch-cenario-nome"); caixa.append(ant); }
        caixa.append(ul);
      }
    }
    for (const td of raiz.querySelectorAll("td[data-col]")) {
      if (!COLUNAS_ESTADO.has(td.dataset.col) || td.querySelector("a, code")) continue;
      const t = td.textContent.trim();
      const tom = (TOM_VALOR.find(([re]) => re.test(t)) || [0, "neutro"])[1];
      td.replaceChildren(el("span", { class: "ch-valor-estado", "data-tom": tom }, t));
    }
    for (const h of raiz.querySelectorAll(".bloco-cabecalho .cabecalho")) {
      const m = /^(Novo requisito|Requisito alterado|Requisito renomeado|Requisito removido) · (.+?) · ([^·]+)$/.exec(h.textContent);
      if (!m) continue;
      const op = { "Novo requisito": "adicionar", "Requisito alterado": "modificar", "Requisito renomeado": "renomear", "Requisito removido": "remover" }[m[1]];
      h.classList.add("ch-delta-titulo");
      h.replaceChildren(el("span", { class: "ch-op", "data-op": op }, m[1]), el("span", { class: "ch-delta-nome" }, m[2]),
        el("code", { class: "ch-delta-cap" }, m[3].trim()));
      h.closest(".bloco").classList.add("ch-delta");
    }
    marcarNormas(raiz);
  }

  // ---------------------------------------------------------------- índice lateral que acompanha a leitura

  function acompanhar(indice, seletor, prefixo) {
    if (espiao) espiao.disconnect();
    if (!("IntersectionObserver" in window)) return;
    const visiveis = new Map();
    espiao = new IntersectionObserver((entradas) => {
      for (const e of entradas) visiveis.set(e.target.id, e.isIntersecting ? e.boundingClientRect.top : null);
      const ativos = [...visiveis].filter(([, t]) => t != null).sort((a, b) => a[1] - b[1]);
      if (!ativos.length) return;
      const id = ativos[0][0].slice(prefixo.length);
      for (const b of indice.querySelectorAll("[data-ir]")) {
        const atual = b.dataset.ir === id;
        if (atual) b.setAttribute("aria-current", "true"); else b.removeAttribute("aria-current");
        if (atual && indice.scrollWidth > indice.clientWidth + 4) {
          const ol = b.closest("ol");
          if (ol && ol.scrollWidth > ol.clientWidth) ol.scrollTo({ left: b.parentElement.offsetLeft - 16, behavior: "auto" });
        }
      }
    }, { rootMargin: "-72px 0px -55% 0px" });
    for (const s of document.querySelectorAll(seletor)) espiao.observe(s);
  }

  // ---------------------------------------------------------------- lista

  function alertasChange(c) {
    return [
      c.apresentacao !== "atual" ? selo(APRESENTACAO[c.apresentacao] || c.apresentacao, "desatualizado") : null,
      c.conflitosBloqueantes ? selo(c.conflitosBloqueantes === 1 ? "1 conflito bloqueante" : c.conflitosBloqueantes + " conflitos bloqueantes", "suspeito") : null,
      c.verificacaoDesatualizada ? selo("verificação desatualizada", "desatualizado") : null];
  }

  function cartaoChange(c, ativo) {
    const busca = [c.titulo, c.id, c.objetivo, ...(c.capacidades || [])].join(" ");
    return el("li", { class: "ch-cartao", "data-change": c.id, "data-estado": c.estado, "data-busca": KGC.B ? KGC.B.normalizar(busca) : busca.toLowerCase() },
      el("h3", null, el("a", { href: montarHash({ m: c.id }), "aria-controls": "ch-previa", "aria-expanded": String(ativo) }, c.titulo)),
      el("div", { class: "ch-cartao-pe meta" }, el("span", { class: "vh" }, ROTULOS[c.estado] || c.estado), progresso(c.tarefas), ...alertasChange(c)));
  }

  function previaChange(c, fechar) {
    if (!c) return el("div", { class: "ch-previa-vazia" },
      el("h2", null, "Nenhuma Change selecionada"),
      el("p", null, "Selecione um item da lista para ver o objetivo e acompanhar o progresso."));
    return el("div", null,
      el("div", { class: "ch-previa-barra" }, el("span", null, "Prévia da Change"),
        el("button", { type: "button", onclick: fechar }, "Fechar prévia")),
      el("h2", { tabindex: "-1" }, c.titulo),
      el("p", { class: "meta" }, seloEstado(c.estado), el("code", null, c.id), ...alertasChange(c)),
      el("a", { class: "ch-abrir", href: montarHash({ m: c.id }) }, "Abrir Change completa"),
      el("div", { class: "ch-previa-bloco" },
        el("h3", null, "Objetivo"), KGC.markdown(c.objetivo || "Sem objetivo registrado.")),
      el("dl", { class: "ch-previa-dados" },
        el("div", null, el("dt", null, "Progresso"), el("dd", null, progresso(c.tarefas))),
        el("div", null, el("dt", null, "Revisão"), el("dd", null, "r" + c.revisao, c.importada ? " · importada" : "")),
        el("div", null, el("dt", null, "Atualizada em"), el("dd", null, el("time", { datetime: c.atualizadoEm }, quando(c.atualizadoEm)))),
        c.capacidades?.length ? el("div", null, el("dt", null, "Capacidades"), el("dd", null, c.capacidades.join(" · "))) : null));
  }

  async function lista(url, n) {
    const todas = await obterJSON("changes/indice.json");
    if (n !== pedido) return;
    document.title = "Changes — kg";
    if (!todas.length) {
      principal.replaceChildren(...vazio("Changes", "Nenhuma Change neste projeto. Um agente as cria com kg:propose."));
      return;
    }
    todas.sort((a, b) => String(b.atualizadoEm).localeCompare(String(a.atualizadoEm)));
    const conta = (e) => todas.filter((c) => c.estado === e).length;
    const filtro = el("select", { id: "ch-filtro" }, el("option", { value: "" }, "Todos os estados"),
      ESTADOS.filter((e) => conta(e)).map((e) => el("option", { value: e }, `${ROTULOS[e]} (${conta(e)})`)));
    filtro.value = url.estado || "";
    const busca = el("input", { id: "ch-busca", type: "search", placeholder: "Título ou ID", autocomplete: "off", value: url.q || "" });

    // pipeline: o ciclo de vida inteiro, com quantas Changes estão em cada fase (também filtra)
    const fases = el("ol", null, CICLO.map((e) => el("li", null, el("button", { type: "button", "data-estado": e, "aria-pressed": "false",
      disabled: conta(e) ? null : true, "aria-label": `${ROTULOS[e]}: ${conta(e)}` },
    el("span", { class: "ch-fase-num" }, String(conta(e))), el("span", { class: "ch-fase-rot" }, ROTULOS[e]),
    el("span", { class: "ch-fase-sentido" }, SENTIDO[e])))));
    const pipeline = el("nav", { class: "ch-pipeline", "aria-label": "Changes por fase do ciclo de vida" }, fases,
      conta("cancelada") ? el("button", { type: "button", class: "ch-fase-cancelada", "data-estado": "cancelada", "aria-pressed": "false" },
        `${conta("cancelada")} cancelada(s)`) : null);

    const tarefas = todas.reduce((s, c) => ({ feitas: s.feitas + c.tarefas.concluidas, total: s.total + c.tarefas.total }), { feitas: 0, total: 0 });
    const caps = new Set(todas.flatMap((c) => c.capacidades || []));
    const ativas = todas.filter((c) => !["arquivada", "cancelada"].includes(c.estado)).length;
    const resumo = el("div", { class: "ch-kpis" },
      kpi("Changes", todas.length, `${ativas} em aberto`),
      kpi("Tarefas concluídas", `${tarefas.feitas}/${tarefas.total}`, tarefas.total ? Math.round((100 * tarefas.feitas) / tarefas.total) + "% do total" : null),
      kpi("Capacidades tocadas", caps.size),
      kpi("Com alerta", todas.filter((c) => c.apresentacao !== "atual" || c.conflitosBloqueantes || c.verificacaoDesatualizada).length,
        "canvas, conflito ou verificação", "atencao"));

    const grupos = el("div", { class: "ch-grupos ch-grupos-changes" });
    const contador = el("p", { class: "ch-contagem", role: "status" });
    const painel = el("aside", { id: "ch-previa", class: "ch-previa", "aria-label": "Prévia da Change" });
    const resultados = el("div", { class: "ch-resultados" }, el("div", { class: "ch-controles" },
      el("div", { class: "ch-campo ch-campo-busca" }, el("label", { for: "ch-busca" }, "Buscar"), busca),
      el("div", { class: "ch-campo" }, el("label", { for: "ch-filtro" }, "Estado"), filtro), contador), grupos);
    const contexto = el("details", { class: "ch-contexto-lista" }, el("summary", null, "Resumo e fases das Changes"), resumo, pipeline);
    const explorador = el("div", { class: "ch-explorador" }, contexto, resultados, painel);
    let selecionada = url.previa;
    const lembrar = () => {
      const hash = montarHash({ estado: filtro.value, q: busca.value.trim(), previa: selecionada });
      history.replaceState(null, "", hash === "#" ? location.pathname + location.search : hash);
    };
    const linhaSelecionada = () => grupos.querySelector('[aria-expanded="true"]');

    function mostrarPrevia(id) {
      selecionada = id;
      explorador.classList.toggle("ch-com-previa", Boolean(id));
      painel.replaceChildren(previaChange(todas.find((c) => c.id === id), fecharPrevia));
    }

    function fecharPrevia() {
      const linha = linhaSelecionada();
      linha?.setAttribute("aria-expanded", "false");
      mostrarPrevia(null);
      lembrar();
      linha?.focus();
    }

    function desenhar() {
      const q = KGC.B ? KGC.B.normalizar(busca.value.trim()) : busca.value.trim().toLowerCase();
      const visiveis = todas.filter((c) => !filtro.value || c.estado === filtro.value);
      const secoes = ESTADOS.map((e) => {
        const cs = visiveis.filter((c) => c.estado === e).map((c) => cartaoChange(c, c.id === selecionada))
          .filter((li) => !q || li.dataset.busca.includes(q));
        return cs.length ? el("section", { class: "ch-grupo", "data-estado": e, "aria-labelledby": "g-" + e },
          el("h2", { id: "g-" + e }, seloEstado(e), el("span", { class: "ch-grupo-sentido" }, SENTIDO[e]), el("span", { class: "ch-grupo-n" }, String(cs.length))),
          el("ul", { class: "ch-lista" }, cs)) : null;
      }).filter(Boolean);
      const total = secoes.reduce((s, x) => s + x.querySelectorAll(".ch-cartao").length, 0);
      grupos.replaceChildren(...(secoes.length ? secoes : [el("p", { class: "vazio" }, "Nenhuma Change com esses filtros.")]));
      mostrarPrevia(linhaSelecionada() ? selecionada : null);
      for (const b of pipeline.querySelectorAll("[data-estado]")) b.setAttribute("aria-pressed", String(b.dataset.estado === filtro.value));
      contador.textContent = `${total} ${total === 1 ? "Change" : "Changes"}`;
    }
    const atualizarFiltros = () => { desenhar(); lembrar(); };
    filtro.addEventListener("change", atualizarFiltros);
    busca.addEventListener("input", atualizarFiltros);
    pipeline.addEventListener("click", (e) => {
      const b = e.target.closest("[data-estado]");
      if (!b) return;
      filtro.value = filtro.value === b.dataset.estado ? "" : b.dataset.estado;
      atualizarFiltros();
    });
    grupos.addEventListener("click", (e) => {
      const link = e.target.closest("[aria-controls='ch-previa']");
      if (!link || e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
      e.preventDefault();
      linhaSelecionada()?.setAttribute("aria-expanded", "false");
      link.setAttribute("aria-expanded", "true");
      mostrarPrevia(link.closest("[data-change]").dataset.change);
      lembrar();
      const titulo = painel.querySelector("h2");
      if (window.matchMedia("(max-width: 760px)").matches) {
        titulo.focus({ preventScroll: true });
        painel.scrollIntoView({ block: "nearest" });
      } else if (e.detail === 0) titulo.focus();
      else anunciar("Prévia: " + titulo.textContent);
    });
    explorador.addEventListener("keydown", (e) => {
      if (e.key === "Escape" && selecionada && e.target !== filtro && e.target !== busca) fecharPrevia();
    });
    principal.replaceChildren(
      el("header", { class: "ch-hero" },
        el("h1", null, "Changes"),
        el("p", { class: "descricao" }, "Consulte mudanças do rascunho à consolidação nas specs.")),
      explorador);
    desenhar();
  }

  // ---------------------------------------------------------------- detalhe

  function valorDiff(v) {
    if (v == null) return el("span", { class: "meta" }, "—");
    if (typeof v === "string") return el("div", { class: "ch-valor" }, v);
    return el("pre", { class: "ch-valor" }, JSON.stringify(v, null, 2));
  }

  async function painelDiff(id, comparar) {
    const [de, para] = comparar.split("-").map(Number);
    if (!de || !para) return null;
    const d = await obterJSON(`changes/${encodeURIComponent(id)}/diff.json?de=${de}&para=${para}`);
    const corpo = d.mudancas.length ? el("ul", { class: "ch-diff-lista" }, d.mudancas.map((m) => el("li", { "data-mudanca": m.mudanca },
      el("h3", null, selo(m.mudanca, "ch-" + m.mudanca), " ", m.secao + (m.id ? " · " + m.id : "")),
      el("div", { class: "ch-antes-depois" },
        el("div", { class: "ch-antes" }, el("h4", null, "Antes (r" + d.de + ")"), valorDiff(m.antes)),
        el("div", { class: "ch-depois" }, el("h4", null, "Depois (r" + d.para + ")"), valorDiff(m.depois))))))
      : el("p", null, "Sem diferenças normativas entre estas revisões.");
    return el("section", { class: "ch-diff", "aria-labelledby": "ch-diff-titulo" },
      el("h2", { id: "ch-diff-titulo" }, icone("garfo"), `Diferenças: revisão ${d.de} → ${d.para}`), corpo);
  }

  function seletores(v, url) {
    if (v.revisoes.length < 2) return null;
    const opcoes = (atual) => v.revisoes.map((r) => el("option", { value: String(r.revisao), selected: r.revisao === atual }, `r${r.revisao} · ${quando(r.em)}`));
    const rev = el("select", { id: "ch-revisao" }, opcoes(v.revisao));
    rev.addEventListener("change", () => {
      location.hash = montarHash({ m: v.id, rev: Number(rev.value) === v.revisaoAtual ? null : rev.value });
    });
    const comparar = el("select", { id: "ch-comparar" }, el("option", { value: "" }, "não comparar"),
      v.revisoes.filter((r) => r.revisao !== v.revisao).map((r) =>
        el("option", { value: String(r.revisao), selected: url.comparar === `${r.revisao}-${v.revisao}` || url.comparar === `${v.revisao}-${r.revisao}` }, "r" + r.revisao)));
    comparar.addEventListener("change", () => {
      const o = Number(comparar.value);
      location.hash = montarHash({ m: v.id, rev: v.revisao === v.revisaoAtual ? null : v.revisao,
        comparar: o ? `${Math.min(o, v.revisao)}-${Math.max(o, v.revisao)}` : null });
    });
    return el("div", { class: "ch-controles ch-revisoes" },
      el("div", { class: "ch-campo" }, el("label", { for: "ch-revisao" }, "Revisão exibida"), rev),
      el("div", { class: "ch-campo" }, el("label", { for: "ch-comparar" }, "Comparar com"), comparar));
  }

  /** Ciclo de vida com a fase atual marcada; cancelada sai do trilho. */
  function ciclo(estado) {
    const i = CICLO.indexOf(estado);
    return el("ol", { class: "ch-ciclo", "aria-label": "Ciclo de vida da Change", "data-cancelada": estado === "cancelada" ? "1" : null },
      CICLO.map((e, j) => el("li", { "data-fase": i < 0 ? "futura" : j < i ? "feita" : j === i ? "atual" : "futura",
        "aria-current": j === i ? "step" : null },
      el("span", { class: "ch-ciclo-marca", "aria-hidden": "true" }), el("span", { class: "ch-ciclo-rot" }, ROTULOS[e]),
      j < i ? el("span", { class: "vh" }, " (concluída)") : null)));
  }

  function ficha(v) {
    const a = v.aprovacao, ver = v.verificacao;
    const t = v.tarefas;
    const pct = t.total ? Math.round((100 * t.concluidas) / t.total) : 0;
    const dado = (titulo, d, tom) => el("div", { "data-tom": tom || null }, el("dt", null, titulo), el("dd", null, d));
    return el("dl", { class: "ch-ficha" },
      dado("Estado", el("span", { class: "ch-ficha-estado" }, seloEstado(v.estado), el("small", null, SENTIDO[v.estado] || "")), null),
      dado("Revisão", v.revisao === v.revisaoAtual ? "r" + v.revisao + " (atual)" : `r${v.revisao} de r${v.revisaoAtual}`),
      dado("Progresso", el("span", { class: "ch-ficha-progresso" }, anel(pct), progresso(t)), t.total && t.concluidas === t.total ? "ok" : null),
      dado("Apresentação", APRESENTACAO[v.apresentacao] || v.apresentacao, v.apresentacao === "atual" ? null : "atencao"),
      dado("Aprovação", a ? `${a.aprovadoPor}, revisão ${a.revisao}, ${quando(a.em)} (registrada por ${a.registradoPor})` : "pendente", a ? "ok" : null),
      dado("Verificação", v.verificacaoDesatualizada ? selo("desatualizada: refaça a verificação", "desatualizado")
        : ver ? `${ver.resultado} por ${ver.por}, ${quando(ver.em)}` : "não verificada", v.verificacaoDesatualizada ? "perigo" : ver ? "ok" : null),
      dado("Conflitos", v.bloqueios ? selo(v.bloqueios + (v.bloqueios === 1 ? " bloqueante" : " bloqueantes"), "suspeito") : "nenhum bloqueante",
        v.bloqueios ? "perigo" : null));
  }

  function auditoria(v) {
    return el("details", { class: "ch-auditoria" }, el("summary", null, icone("relogio"), `Auditoria (${v.historico.length} registros)`),
      el("div", { class: "ch-rolavel", tabindex: "0", role: "region", "aria-label": "Registros de auditoria" }, el("table", null,
        el("thead", null, el("tr", null, ["Em", "Operação", "Revisão", "Por", "Sessão", "Detalhe"].map((h) => el("th", { scope: "col" }, h)))),
        el("tbody", null, v.historico.slice().reverse().map((h) => el("tr", null, el("td", null, quando(h.em)), el("td", null, el("span", { class: "ch-operacao" }, h.operacao)),
          el("td", null, "r" + h.revisao), el("td", null, h.por), el("td", null, h.sessao),
          el("td", null, [h.de && h.para ? `${h.de} → ${h.para}` : null, h.tarefa, h.nota].filter(Boolean).join(" · "))))))));
  }

  /** Resumo do objetivo: recolhido quando é longo, com botão para ler tudo. */
  function resumo(md) {
    const corpo = KGC.markdown(md);
    corpo.classList.add("ch-resumo");
    corpo.id = "ch-resumo";
    if (textoPlano(md).length < 420) return corpo;
    corpo.dataset.recolhido = "1";
    const b = el("button", { type: "button", class: "ch-ler-mais", "aria-expanded": "false", "aria-controls": "ch-resumo" }, "Ler o objetivo inteiro");
    b.addEventListener("click", () => {
      const aberto = corpo.dataset.recolhido !== "1";
      corpo.dataset.recolhido = aberto ? "1" : "";
      b.setAttribute("aria-expanded", String(!aberto));
      b.textContent = aberto ? "Ler o objetivo inteiro" : "Recolher";
    });
    return el("div", null, corpo, b);
  }

  async function detalhe(url, n) {
    let v;
    try {
      v = await obterJSON(`changes/${encodeURIComponent(url.m)}.json` + (url.rev ? "?revisao=" + url.rev : ""));
    } catch (e) {
      if (n !== pedido) return;
      principal.replaceChildren(el("h1", null, "Change não encontrada"), el("p", null, "Não há a Change ", el("code", null, url.m),
        url.rev ? ` na revisão ${url.rev}` : "", ". ", el("a", { href: "#" }, "Ver todas")));
      return;
    }
    const [g, schema] = await Promise.all([KGC.grafo(), KGC.schema()]);
    const diff = url.comparar ? await painelDiff(v.id, url.comparar).catch(() =>
      el("p", { class: "vazio", role: "alert" }, "Não foi possível comparar essas revisões.")) : null;
    if (n !== pedido) return;
    document.title = v.titulo + " — Changes — kg";
    const ctx = { doc: v.canvas, canvasId: v.id, grafo: g, schema, agora: KGC.agora };
    const secoes = v.canvas.secoes || [];
    const indice = el("nav", { class: "ch-indice", "aria-label": "Seções da Change" },
      el("p", { class: "ch-indice-titulo", "aria-hidden": "true" }, "Nesta Change"),
      el("ol", null, secoes.map((s) => el("li", null, el("button", { type: "button", "data-ir": s.id }, icone(ICONE_SECAO[s.id] || "documento"), el("span", null, s.titulo))))));
    const conteudo = el("div", { id: "conteudo" }, secoes.map((s, i) => el("section", { class: "secao ch-secao", id: "secao-" + s.id, "data-secao": s.id, "aria-labelledby": "t-secao-" + s.id },
      el("header", { class: "ch-secao-cab" }, el("span", { class: "ch-secao-icone" }, icone(ICONE_SECAO[s.id] || "documento")),
        el("span", { class: "ch-secao-num", "aria-hidden": "true" }, String(i + 1).padStart(2, "0")),
        el("h2", { id: "t-secao-" + s.id, tabindex: "-1" }, s.titulo)),
      KGC.renderizarBlocos(s.blocos || [], ctx))));
    decorar(conteudo);
    indice.addEventListener("click", (e) => {
      const b = e.target.closest("[data-ir]");
      if (b) irPara(b.dataset.ir);
    });
    principal.replaceChildren(...[
      el("header", { class: "doc-topo ch-hero ch-hero-change", "data-estado": v.estado },
        el("nav", { class: "meta ch-trilha", "aria-label": "Trilha" }, el("a", { href: "#" }, "Changes"), el("span", { "aria-hidden": "true" }, "›"), el("span", null, v.id)),
        el("div", { class: "ch-hero-linha" }, seloEstado(v.estado), el("code", null, v.id), el("span", null, "revisão " + v.revisao),
          v.historico.length ? el("span", null, "atualizada ", tempo(v.historico[v.historico.length - 1].em)) : null),
        el("h1", null, v.titulo), resumo(v.objetivo), ciclo(v.estado), ficha(v), seletores(v, url)),
      v.aviso ? el("p", { class: "ch-aviso", role: "status" }, icone("alerta"), el("span", null, v.aviso)) : null,
      diff, el("div", { class: "ch-corpo" }, indice, conteudo), auditoria(v)].filter(Boolean));
    acompanhar(indice, ".ch-secao", "secao-");
    document.body.dataset.pronto = "1";
    if (url.secao) irPara(url.secao, true);
  }

  function irPara(id, semFoco) {
    const alvo = document.getElementById("t-secao-" + id);
    if (!alvo) return;
    alvo.scrollIntoView({ block: "start", behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
    if (!semFoco) alvo.focus({ preventScroll: true });
    const p = lerHash();
    history.replaceState(null, "", montarHash({ m: p.m, rev: p.rev, comparar: p.comparar, secao: id }));
  }

  // ---------------------------------------------------------------- specs vigentes

  function passos(lista) {
    return el("ol", { class: "ch-passos" }, lista.map((p) => {
      const li = el("li", null, p);
      const m = RE_PASSO.exec(p);
      li.replaceChildren(...(m ? [el("span", { class: "ch-passo", "data-passo": PASSO[m[1].toUpperCase()] || "e" }, m[1]), " ",
        inline(p.slice(m[0].length).replace(/^[\s:,]+/, ""))] : [inline(p)]));
      li.classList.toggle("ch-passo-li", !!m);
      return li;
    }));
  }

  function requisito(r, i, g) {
    const cen = r.cenarios || [];
    const ligados = (r.nos || []).length ? el("div", { class: "ch-req-ligados" }, el("span", { class: "ch-rotulo" }, "No grafo"),
      r.nos.map((id) => KGC.linkNo(id, g.nos.get(id), KGC.agora))) : null;
    const depende = (r.depende || []).length ? el("p", { class: "ch-req-depende" }, el("span", { class: "ch-rotulo" }, "Depende de"),
      r.depende.map((d) => el("a", { href: "#req-" + d.split("#").pop() }, d))) : null;
    const fontes = (r.fontes || []).length ? el("ul", { class: "ch-req-fontes", "aria-label": "Fontes" },
      r.fontes.map((f) => el("li", null, el("code", null, typeof f === "string" ? f : f.referencia || f.caminho || JSON.stringify(f))))) : null;
    const origem = r.atualizadoPorChange && !/^importacao/.test(r.atualizadoPorChange)
      ? el("a", { href: montarHash({ m: r.atualizadoPorChange }) }, r.atualizadoPorChange) : r.atualizadoPorChange;
    const corpo = el("article", { class: "secao ch-requisito", id: "req-" + r.id, "aria-labelledby": "t-req-" + r.id },
      el("header", { class: "ch-req-cab" },
        el("span", { class: "ch-req-num", "aria-hidden": "true" }, "R" + (i + 1)),
        el("div", null, el("h2", { id: "t-req-" + r.id, tabindex: "-1" }, r.nome),
          el("p", { class: "meta" }, el("code", null, r.id), el("span", null, "revisão " + r.revisao),
            el("span", null, "por ", origem), r.atualizadoEm ? el("span", null, tempo(r.atualizadoEm)) : null))),
      el("div", { class: "ch-enunciado" }, KGC.markdown(r.enunciado)),
      ligados, depende, fontes,
      cen.length ? el("h3", { class: "ch-cenarios-titulo" }, `Cenários (${cen.length})`) : null,
      cen.length ? el("div", { class: "ch-cenarios" }, cen.map((c) => el("article", { class: "ch-cenario", "aria-label": "Cenário: " + c.nome },
        el("h4", null, icone("confere"), el("span", null, "Cenário: " + c.nome)),
        el("p", { class: "ch-cenario-meta" }, el("code", null, c.id), c.obrigatorio === false ? selo("opcional", "") : selo("obrigatório", "ch-obrigatorio")),
        passos(c.passos || [])))) : el("p", { class: "vazio" }, "Sem cenários registrados."));
    marcarNormas(corpo);
    return corpo;
  }

  async function spec(url, n) {
    const [s, g] = await Promise.all([obterJSON("specs/" + url.spec.split("/").map(encodeURIComponent).join("/") + ".json"), KGC.grafo()]);
    if (n !== pedido) return;
    document.title = bonito(s.capacidade) + " — specs — kg";
    const cenarios = s.requisitos.reduce((t, r) => t + (r.cenarios || []).length, 0);
    const obrigatorios = s.requisitos.reduce((t, r) => t + (r.cenarios || []).filter((c) => c.obrigatorio !== false).length, 0);
    const ultima = s.requisitos.map((r) => r.atualizadoEm).filter(Boolean).sort().pop();
    const indice = el("nav", { class: "ch-indice", "aria-label": "Requisitos da spec" },
      el("p", { class: "ch-indice-titulo", "aria-hidden": "true" }, "Requisitos"),
      el("ol", null, s.requisitos.map((r, i) => el("li", null, el("button", { type: "button", "data-ir": r.id },
        el("span", { class: "ch-req-num-mini", "aria-hidden": "true" }, "R" + (i + 1)), el("span", null, r.nome))))));
    indice.addEventListener("click", (e) => {
      const b = e.target.closest("[data-ir]");
      if (!b) return;
      const alvo = document.getElementById("t-req-" + b.dataset.ir);
      alvo.scrollIntoView({ block: "start", behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
      alvo.focus({ preventScroll: true });
      history.replaceState(null, "", montarHash({ spec: s.capacidade, req: b.dataset.ir }));
    });
    const removidos = s.removidos.length ? el("details", { class: "ch-auditoria" }, el("summary", null, `Requisitos removidos (${s.removidos.length})`),
      el("ul", { class: "ch-removidos" }, s.removidos.map((r) => el("li", null, el("strong", null, r.nome || r.id), " ", el("code", null, r.id),
        r.motivo ? el("span", null, " — " + r.motivo) : null)))) : null;
    const historico = (s.historico || []).length ? el("details", { class: "ch-auditoria" }, el("summary", null, icone("relogio"), `Histórico da spec (${s.historico.length} revisões)`),
      el("ol", { class: "ch-linha-tempo" }, s.historico.slice().reverse().map((h) => el("li", null,
        el("p", null, el("strong", null, "r" + h.revisao), " · ", h.change && !/^importacao/.test(h.change) ? el("a", { href: montarHash({ m: h.change }) }, h.change) : h.change,
          " · ", h.por, " · ", tempo(h.em)),
        el("ul", { class: "ch-ops" }, (h.operacoes || []).map((o) => el("li", null, el("span", { class: "ch-op", "data-op": o.operacao }, o.operacao), " ", el("code", null, o.requisito)))))))) : null;
    principal.replaceChildren(
      el("header", { class: "doc-topo ch-hero ch-hero-spec" },
        el("nav", { class: "meta ch-trilha", "aria-label": "Trilha" }, el("a", { href: "#specs" }, "Specs vigentes"), el("span", { "aria-hidden": "true" }, "›"),
          el("span", null, bonito(dominio(s.capacidade))), el("span", { "aria-hidden": "true" }, "›"), el("span", null, bonito(s.capacidade))),
        el("p", { class: "ch-sobrelinha" }, icone("balanca"), "Especificação vigente · ", bonito(dominio(s.capacidade))),
        el("h1", null, bonito(s.capacidade)),
        el("p", { class: "ch-id" }, el("code", null, s.capacidade)),
        el("p", { class: "descricao ch-proposito" }, s.proposito ? inline(s.proposito) : "Sem propósito registrado."),
        el("div", { class: "ch-kpis" },
          kpi("Requisitos", s.requisitos.length, s.removidos.length ? `${s.removidos.length} removido(s)` : "nenhum removido"),
          kpi("Cenários", cenarios, `${obrigatorios} obrigatório(s)`),
          kpi("Revisão", "r" + s.revisao, (s.historico || []).length + " no histórico"),
          kpi("Atualizada", ultima ? relativo(ultima) : "—", ultima ? quando(ultima) : null)),
        el("p", { class: "meta ch-legenda" }, el("span", null, "Força normativa:"),
          [["obrigatorio", "MUST · DEVE"], ["proibido", "MUST NOT · NÃO DEVE"], ["recomendado", "SHOULD"], ["opcional", "MAY · PODE"]].map(([f, t]) =>
            el("strong", { class: "ch-rfc", "data-forca": f }, t)))),
      el("div", { class: "ch-corpo" }, indice, el("div", { id: "conteudo" }, s.requisitos.map((r, i) => requisito(r, i, g)), removidos, historico)));
    acompanhar(indice, ".ch-requisito", "req-");
    if (url.req) {
      const alvo = document.getElementById("t-req-" + url.req);
      if (alvo) alvo.scrollIntoView({ block: "start" });
    }
  }

  async function specs(url, n) {
    if (url.spec) return spec(url, n);
    const r = await obterJSON("specs/indice.json");
    if (n !== pedido) return;
    document.title = "Specs vigentes — kg";
    const autoridade = { kg: ["O kg é a autoridade normativa.", "ok"], "em-transicao": ["Em transição: o cutover ainda não foi aprovado; o OpenSpec segue como autoridade.", "atencao"],
      nenhuma: ["Nenhuma especificação no kg ainda.", "info"] }[r.autoridade] || [r.autoridade, "info"];
    const porDominio = new Map();
    for (const s of r.specs) {
      const d = dominio(s.capacidade);
      if (!porDominio.has(d)) porDominio.set(d, []);
      porDominio.get(d).push(s);
    }
    const reqs = r.specs.reduce((t, s) => t + s.requisitos.length, 0);
    const busca = el("input", { id: "ch-busca", type: "search", placeholder: "Capacidade ou requisito…", autocomplete: "off" });
    const cartao = (s) => {
      const alvo = [s.capacidade, s.proposito, ...s.requisitos.map((x) => x.nome)].join(" ");
      return el("li", { class: "ch-cartao ch-spec-cartao", "data-busca": KGC.B ? KGC.B.normalizar(alvo) : alvo.toLowerCase() },
        el("h3", null, el("a", { href: montarHash({ spec: s.capacidade }) }, el("span", { class: "ch-spec-nome" }, bonito(s.capacidade)),
          el("code", null, s.capacidade))),
        s.proposito ? el("p", { class: "ch-objetivo" }, textoPlano(s.proposito)) : el("p", { class: "ch-objetivo vazio" }, "Sem propósito registrado."),
        el("ul", { class: "ch-req-mini", "aria-label": "Requisitos" }, s.requisitos.slice(0, 4).map((x) => el("li", null, el("a", { href: montarHash({ spec: s.capacidade, req: x.id }) }, x.nome))),
          s.requisitos.length > 4 ? el("li", { class: "ch-mais" }, `+${s.requisitos.length - 4} requisitos`) : null),
        el("p", { class: "ch-cartao-pe meta" }, el("span", null, `${s.requisitos.length} requisito(s)`), el("span", null, "revisão " + s.revisao),
          s.removidos ? el("span", null, `${s.removidos} removido(s)`) : null));
    };
    const grupos = el("div", { class: "ch-grupos" }, [...porDominio].map(([d, lista]) => el("section", { class: "ch-grupo", "aria-labelledby": "d-" + d },
      el("h2", { id: "d-" + d }, icone("camadas"), el("span", null, bonito(d)), el("span", { class: "ch-grupo-n" }, String(lista.length))),
      el("ul", { class: "ch-lista ch-lista-specs" }, lista.map(cartao)))));
    const semResultados = el("p", { class: "vazio", role: "status", hidden: true }, "Nenhuma spec com essa busca.");
    busca.addEventListener("input", () => {
      const q = KGC.B ? KGC.B.normalizar(busca.value.trim()) : busca.value.trim().toLowerCase();
      for (const li of grupos.querySelectorAll(".ch-cartao")) li.hidden = !!q && !li.dataset.busca.includes(q);
      for (const sec of grupos.querySelectorAll(".ch-grupo")) {
        const visiveis = sec.querySelectorAll(".ch-cartao:not([hidden])").length;
        sec.hidden = visiveis === 0;
        sec.querySelector(".ch-grupo-n").textContent = String(visiveis);
      }
      semResultados.hidden = Boolean(grupos.querySelector(".ch-grupo:not([hidden])"));
    });
    principal.replaceChildren(
      el("header", { class: "ch-hero" },
        el("h1", null, "Specs vigentes"),
        el("p", { class: "ch-autoridade", "data-tom": autoridade[1] }, icone(autoridade[1] === "ok" ? "confere" : "alerta"), el("span", null, autoridade[0])),
        r.specs.length ? el("div", { class: "ch-kpis" }, kpi("Capacidades", r.specs.length), kpi("Requisitos", reqs), kpi("Domínios", porDominio.size)) : null),
      r.specs.length ? el("div", { class: "ch-controles" }, el("div", { class: "ch-campo ch-campo-busca" }, el("label", { for: "ch-busca" }, "Buscar"), busca)) : null,
      r.specs.length ? grupos : el("p", { class: "vazio" }, "Arquive uma Change para criar a primeira spec."), semResultados);
  }

  // ---------------------------------------------------------------- rotas

  async function rotear(focar) {
    const url = lerHash();
    const n = ++pedido;
    document.body.dataset.pronto = "";
    document.body.dataset.rota = url.specs ? (url.spec ? "spec" : "specs") : url.m ? "change" : "changes";
    for (const a of document.querySelectorAll('.barra nav a[href^="#"]')) {
      const ativo = (a.getAttribute("href") === "#specs") === !!url.specs;
      if (ativo) a.setAttribute("aria-current", "page"); else a.removeAttribute("aria-current");
    }
    if (espiao) { espiao.disconnect(); espiao = null; }
    try {
      if (url.specs) await specs(url, n);
      else if (url.m) await detalhe(url, n);
      else await lista(url, n);
    } catch (e) {
      console.error(e);
      if (n !== pedido) return;
      principal.replaceChildren(el("h1", null, "Não foi possível carregar"), el("p", { role: "alert" }, "O servidor não respondeu (" + (e.status || e.message) + "). Recarregue a página."));
    }
    if (n !== pedido) return;
    document.body.dataset.pronto = "1";
    if (focar && !url.secao && !url.req) { window.scrollTo(0, 0); principal.focus({ preventScroll: true }); }
  }

  // mesma marca do leitor de canvases: em tela estreita os blocos usam o desenho compacto (tabelas em cartões…);
  // o corte é 900 px porque a tabela de tarefas, com 6 colunas, não cabe abaixo disso
  const marcarCompacto = () => document.documentElement.classList.toggle("compacto", window.innerWidth < 900);
  marcarCompacto();
  window.addEventListener("resize", marcarCompacto);

  window.addEventListener("hashchange", () => rotear(true));
  const seletorTema = window.KGTemas.seletor((t) => {
    document.documentElement.dataset.tema = t;
    try { localStorage.setItem(document.documentElement.dataset.temaChave, JSON.stringify(t)); } catch (e) { /* sem armazenamento */ }
    anunciar("Tema " + window.KGTemas.nome(t));
  });
  document.getElementById("ch-tema").addEventListener("click", () => seletorTema.abrir());
  const logo = document.querySelector(".barra .logo");
  if (logo && window.KG && window.KG.icone) logo.innerHTML = window.KG.icone("logo");
  rotear(false);
})();
