/* Página de tarefa: lê os mesmos dados e Markdown servidos à CLI/MCP; dados externos só entram como texto. */
(function () {
  "use strict";
  const $ = (s) => document.querySelector(s);
  const conteudo = $("#pt-conteudo");
  const id = new URLSearchParams(location.search).get("t");
  let projetoDaPagina = "";
  const el = (tag, cls, text) => {
    const n = document.createElement(tag);
    if (cls) n.className = cls;
    if (text != null) n.textContent = text;
    return n;
  };
  const link = (href, text) => {
    const a = el("a", null, text);
    a.href = href;
    return a;
  };
  const caminhoProjeto = (projeto, pagina) =>
    (projeto && projeto !== projetoDaPagina ? encodeURIComponent(projeto) + "/" : "") + pagina;
  const fmt = (d) => d ? d.replace("T", " ").replace(/:\d\dZ$/, "Z") : "não registrado";
  const copiarTexto = async (texto) => {
    try {
      await navigator.clipboard.writeText(texto);
    } catch (e) {
      const area = el("textarea");
      area.value = texto;
      area.setAttribute("readonly", "");
      area.style.position = "fixed";
      area.style.left = "-9999px";
      document.body.append(area);
      area.select();
      const copiou = document.execCommand("copy");
      area.remove();
      if (!copiou) throw e;
    }
  };

  const svg = (nome) => {
    const t = document.createElement("template");
    t.innerHTML = window.KG && KG.icone ? KG.icone(nome, "ico") : "";  // SVG fixo do tema.js, sem dados
    return t.content.firstElementChild || el("span");
  };
  const plural = (n, um, varios) => `${n} ${n === 1 ? um : varios}`;
  const DIA = 86400000;
  function quando(iso, agora) {
    const t = Date.parse(iso || "");
    if (!Number.isFinite(t)) return "sem atividade";
    const min = Math.max(0, Math.round((agora - t) / 60000));
    if (min < 1) return "agora";
    if (min < 60) return `há ${min} min`;
    if (min < 1440) return `há ${Math.round(min / 60)} h`;
    const dias = Math.round(min / 1440);
    return dias < 31 ? `há ${plural(dias, "dia", "dias")}` : new Date(t).toLocaleDateString("pt-BR", { day: "numeric", month: "short", year: "numeric" });
  }
  function faixa(iso, agora) {
    const t = Date.parse(iso || "");
    if (!Number.isFinite(t)) return "Sem data";
    const hoje = new Date(agora); hoje.setHours(0, 0, 0, 0);
    if (t >= hoje.getTime()) return "Hoje";
    if (t >= hoje.getTime() - DIA) return "Ontem";
    if (t >= hoje.getTime() - 6 * DIA) return "Nesta semana";
    if (t >= hoje.getTime() - 29 * DIA) return "Neste mês";
    return "Anteriores";
  }
  function contador(nome, n, rotulo, classe) {
    const li = el("li", "pt-cont" + (classe ? " " + classe : "") + (n ? "" : " pt-cont-zero"));
    li.title = rotulo;
    li.append(svg(nome), el("span", "pt-cont-n", String(n)), el("span", "pt-cont-rot", rotulo));
    return li;
  }

  function cartaoTarefa(t, agora) {
    const c = t.contagens || {};
    const li = el("li", "pt-cartao-item");
    const a = link("tarefa.html?t=" + encodeURIComponent(t.tarefa), null);
    a.className = "pt-cartao";
    a.dataset.estado = t.estado || "sem-registro";
    const topo = el("div", "pt-cartao-topo");
    topo.append(el("span", "pt-cartao-id", t.tarefa));
    const estado = el("span", "pt-estado pt-estado-" + (t.estado || "sem-registro"), t.estado || "sem registro");
    topo.append(estado);
    a.append(topo);
    a.append(el("p", "pt-cartao-destaque" + (t.destaque ? "" : " pt-cartao-vazio"), t.destaque || "Sem nós registrados ainda."));
    const pe = el("div", "pt-cartao-pe");
    const tempo = el("time", "pt-cartao-quando", quando(t.periodo && t.periodo.ate, agora));
    if (t.periodo && t.periodo.ate) { tempo.dateTime = t.periodo.ate; tempo.title = fmt(t.periodo.ate); }
    pe.append(tempo);
    const conts = el("ul", "pt-conts");
    conts.setAttribute("aria-label", "Conteúdo da tarefa");
    conts.append(contador("atomo", c.nos || 0, (c.nos || 0) === 1 ? "nó" : "nós"),
      contador("camadas", c.canvases || 0, (c.canvases || 0) === 1 ? "canvas" : "canvases"),
      contador("documento", c.specs || 0, (c.specs || 0) === 1 ? "spec" : "specs"));
    if (c.pendentes) conts.append(contador("alerta", c.pendentes, c.pendentes === 1 ? "pendente" : "pendentes", "pt-cont-alerta"));
    pe.append(conts);
    a.append(pe);
    if ((t.projetos || []).length > 1) a.append(el("p", "pt-cartao-projetos", "Projetos: " + t.projetos.join(", ")));
    a.setAttribute("aria-label", `Tarefa ${t.tarefa}, ${t.estado || "sem registro"}, ${quando(t.periodo && t.periodo.ate, agora)}: `
      + `${plural(c.nos || 0, "nó", "nós")}, ${plural(c.canvases || 0, "canvas", "canvases")}, ${plural(c.specs || 0, "spec", "specs")}`
      + (c.pendentes ? `, ${plural(c.pendentes, "pendente", "pendentes")}` : ""));
    li.append(a);
    return li;
  }

  function montarIndice(itens) {
    const agora = Date.now();
    const status = $("#pt-status");
    const n = (est) => itens.filter((t) => t.estado === est).length;
    const total = (k) => itens.reduce((s, t) => s + ((t.contagens && t.contagens[k]) || 0), 0);
    const cab = el("div", "pt-indice-cab");
    cab.append(el("h1", "pt-titulo", "Tarefas"));
    cab.append(el("p", "pt-lede", itens.length
      ? `${plural(itens.length, "tarefa", "tarefas")} · ${plural(n("aberta"), "aberta", "abertas")} · ${plural(n("encerrada"), "encerrada", "encerradas")}`
      : "Nenhuma tarefa registrada neste projeto."));
    if (itens.length) {
      const resumo = el("ul", "pt-conts pt-conts-resumo");
      resumo.setAttribute("aria-label", "Totais do projeto");
      resumo.append(contador("atomo", total("nos"), "nós"), contador("camadas", total("canvases"), "canvases"),
        contador("documento", total("specs"), "specs"));
      if (total("pendentes")) resumo.append(contador("alerta", total("pendentes"), "pendentes", "pt-cont-alerta"));
      cab.append(resumo);
    }
    conteudo.append(cab);
    status.textContent = "";
    if (!itens.length) return;

    const barra = el("div", "pt-barra");
    const busca = el("input", "pt-busca");
    Object.assign(busca, { type: "search", placeholder: "Buscar tarefa…", autocomplete: "off", spellcheck: false });
    busca.setAttribute("aria-label", "Buscar tarefa por id ou assunto");
    const filtros = el("div", "pt-filtros");
    filtros.setAttribute("role", "group");
    filtros.setAttribute("aria-label", "Filtrar por estado");
    let estado = "todas";
    const botoes = [["todas", "Todas", itens.length], ["aberta", "Abertas", n("aberta")], ["encerrada", "Encerradas", n("encerrada")]]
      .map(([v, rot, q]) => {
        const b = el("button", "pt-filtro");
        b.type = "button";
        b.dataset.valor = v;
        b.append(el("span", null, rot), el("span", "pt-filtro-n", String(q)));
        b.setAttribute("aria-pressed", String(v === estado));
        b.addEventListener("click", () => { estado = v; botoes.forEach((x) => x.setAttribute("aria-pressed", String(x === b))); render(); });
        filtros.append(b);
        return b;
      });
    barra.append(busca, filtros);
    conteudo.append(barra);
    const lista = el("div", "pt-grupos");
    conteudo.append(lista);

    function render() {
      const q = busca.value.trim().toLowerCase();
      const vis = itens.filter((t) => (estado === "todas" || t.estado === estado)
        && (!q || t.tarefa.toLowerCase().includes(q) || (t.destaque || "").toLowerCase().includes(q)));
      lista.replaceChildren();
      if (!vis.length) {
        lista.append(el("p", "pt-vazio pt-vazio-busca", "Nenhuma tarefa corresponde ao filtro."));
        status.textContent = "Nenhuma tarefa encontrada.";
        return;
      }
      status.textContent = vis.length === itens.length ? "" : `${plural(vis.length, "tarefa exibida", "tarefas exibidas")} de ${itens.length}.`;
      let grupo = null, ul = null;
      for (const t of vis) {
        const f = faixa(t.periodo && t.periodo.ate, agora);
        if (f !== grupo) {
          grupo = f;
          const sec = el("section", "pt-grupo");
          const h = el("h2", "pt-grupo-titulo", f);
          sec.append(h);
          ul = el("ul", "pt-cartoes");
          sec.append(ul);
          lista.append(sec);
        }
        ul.append(cartaoTarefa(t, agora));
      }
    }
    busca.addEventListener("input", render);
    render();
  }

  const TIPOS_CONHECIDOS = new Set(["servico", "modulo", "arquivo", "conceito", "regra-negocio", "fluxo", "endpoint", "evento",
    "tabela", "decisao", "pesquisa", "runbook"]);
  const ROTULO_TIPO = { "regra-negocio": "regra de negócio", decisao: "decisão", servico: "serviço", modulo: "módulo" };
  const dataCurta = (iso) => {
    const t = Date.parse(iso || "");
    return Number.isFinite(t) ? new Date(t).toLocaleDateString("pt-BR", { day: "numeric", month: "short" }).replace(".", "") : "?";
  };

  function chipTipo(tipo) {
    const t = TIPOS_CONHECIDOS.has(tipo) ? tipo : "outro";
    const c = el("span", "pt-tipo");
    c.style.setProperty("--cor-tipo", `var(--tipo-${t})`);
    c.append(svg((window.KG && KG.ICONE_TIPO && KG.ICONE_TIPO[tipo]) || "atomo"), el("span", null, ROTULO_TIPO[tipo] || tipo || "nó"));
    return c;
  }

  function cartaoNo(n) {
    const li = el("li", "pt-no");
    const topo = el("div", "pt-no-topo");
    topo.append(chipTipo(n.tipo));
    if (n.status && n.status !== "ativo") topo.append(el("span", "pt-status pt-status-" + n.status, n.status));
    const h = el("h3");
    h.append(link(caminhoProjeto(n.projeto, "index.html") + "#sel=" + encodeURIComponent(n.id), n.titulo || n.id));
    li.append(topo, h);
    if (n.resumo) li.append(el("p", "pt-no-resumo", n.resumo));
    li.append(el("small", "pt-id", n.id));
    return li;
  }

  function cartaoCanvas(c) {
    const li = el("li", "pt-no pt-no-canvas");
    const topo = el("div", "pt-no-topo");
    const chip = el("span", "pt-tipo");
    chip.style.setProperty("--cor-tipo", "var(--est-canvas, var(--azul))");
    chip.append(svg("camadas"), el("span", null, "canvas"));
    topo.append(chip);
    if (c.revisao != null) topo.append(el("span", "pt-rev", "r" + c.revisao));
    const h = el("h3");
    h.append(link(caminhoProjeto(c.projeto, "index.html") + "#c=" + encodeURIComponent(c.id), c.titulo || c.id));
    const acoes = el("div", "pt-acoes");
    acoes.append(link(caminhoProjeto(c.projeto, "index.html") + "#c=" + encodeURIComponent(c.id), "Abrir no espaço de trabalho"));
    li.append(topo, h, el("small", "pt-id", c.id), acoes);
    return li;
  }

  function cartaoSpec(sp) {
    const li = el("li", "pt-no pt-no-spec");
    const topo = el("div", "pt-no-topo");
    const chip = el("span", "pt-tipo");
    chip.style.setProperty("--cor-tipo", "var(--cyan)");
    chip.append(svg("documento"), el("span", null, sp.vinculada ? "spec vinculada" : "spec citada"));
    topo.append(chip);
    if (sp.revisao != null) topo.append(el("span", "pt-rev", "r" + sp.revisao));
    if (!sp.existe) topo.append(el("span", "pt-status pt-status-suspeito", "não existe mais"));
    const h = el("h3");
    h.append(link(caminhoProjeto(sp.projeto, "changes.html") + "#spec=" + encodeURIComponent(sp.capacidade), sp.capacidade));
    li.append(topo, h);
    if (sp.proposito) li.append(el("p", "pt-no-resumo", sp.proposito));
    const meta = [];
    if (sp.requisitos) meta.push(plural(sp.requisitos, "requisito", "requisitos"));
    if ((sp.citam || []).length) meta.push(plural(sp.citam.length, "requisito cita", "requisitos citam") + " nós desta tarefa");
    if (meta.length) li.append(el("small", "pt-id", meta.join(" · ")));
    return li;
  }

  function secaoDetalhe(chave, titulo, itens, criar, vazio, max = 50) {
    const s = el("section", "pt-secao");
    s.id = "sec-" + chave;
    const h = el("h2");
    h.append(el("span", null, titulo), el("span", "pt-secao-n", String(itens.length)));
    s.append(h);
    if (!itens.length) { s.append(el("p", "pt-vazio", vazio)); return s; }
    const ul = el("ul", "pt-nos");
    itens.slice(0, max).forEach((i) => ul.append(criar(i)));
    s.append(ul);
    if (itens.length > max) {
      const todos = link("index.html#tags=" + encodeURIComponent("tarefa-" + id), `Ver todos no grafo (${itens.length})`);
      todos.className = "pt-ver-todos";
      s.append(todos);
    }
    return s;
  }

  function montar(d) {
    projetoDaPagina = d.projeto || "";
    document.body.classList.add("pt-detalhe");
    $("#pt-projeto").replaceChildren(link("tarefa.html", "Tarefas"));
    $("#pt-projeto").firstChild.className = "pt-migalha";
    document.title = `Tarefa ${d.tarefa} — Grafo de conhecimento`;
    const c = d.contagens || {};
    const reg = d.registro || {};
    const estado = reg.estado || "sem-registro";

    const hero = el("div", "pt-hero");
    hero.dataset.estado = estado;
    const topo = el("div", "pt-hero-topo");
    topo.append(el("span", "pt-hero-rotulo", "Tarefa"), el("span", "pt-estado pt-estado-" + estado, reg.estado || "sem registro"));
    hero.append(topo, el("h1", "pt-titulo", d.tarefa));
    const destaque = (() => {
      const sint = new Set(reg.sinteses || []);
      const nos = [...(d.decisoes || []), ...(d.regrasEFluxos || []), ...(d.conhecimento || [])];
      return (nos.find((n) => sint.has(n.id)) || (d.decisoes || [])[0] || nos[0] || {}).titulo || "";
    })();
    if (destaque) hero.append(el("p", "pt-lede", destaque));
    const meta = el("div", "pt-metadados");
    const periodo = el("span", "pt-meta");
    periodo.append(svg("relogio"), el("span", null, d.periodo && d.periodo.desde
      ? `${dataCurta(d.periodo.desde)} → ${dataCurta(d.periodo.ate)}` : "período não registrado"));
    periodo.title = "Período: " + fmt(d.periodo && d.periodo.desde) + " — " + fmt(d.periodo && d.periodo.ate);
    const autores = el("span", "pt-meta");
    autores.append(svg("rede"), el("span", null, (d.autores || []).join(", ") || "autores não registrados"));
    meta.append(periodo, autores);
    hero.append(meta);
    const conts = el("ul", "pt-conts pt-contagens");
    conts.setAttribute("aria-label", "Conteúdo da tarefa");
    conts.append(contador("atomo", c.nos || 0, (c.nos || 0) === 1 ? "nó" : "nós"),
      contador("camadas", c.canvases || 0, (c.canvases || 0) === 1 ? "canvas" : "canvases"),
      contador("documento", c.specs || 0, (c.specs || 0) === 1 ? "spec" : "specs"),
      contador("rede", c.arestas || 0, (c.arestas || 0) === 1 ? "relação" : "relações"));
    if (c.pendentes || (d.pendentes || []).length) {
      const np = c.pendentes || d.pendentes.length;
      conts.append(contador("alerta", np, np === 1 ? "pendente" : "pendentes", "pt-cont-alerta"));
    }
    if (c.obsoletos) conts.append(contador("redefinir", c.obsoletos, c.obsoletos === 1 ? "obsoleto" : "obsoletos"));
    hero.append(conts);
    if ((reg.sinteses || []).length) hero.append(el("p", "pt-hero-sinteses", "Sínteses: " + reg.sinteses.join(", ")));
    conteudo.append(hero);

    const recorte = d.recorte || { nos: [], arestas: [] };
    const nosGrupos = [["decisoes", "Decisões"], ["regrasEFluxos", "Regras e fluxos"], ["conhecimento", "Conhecimento"]]
      .filter(([k]) => (d[k] || []).length);
    const secoes = [];
    for (const [k, t] of nosGrupos) secoes.push(secaoDetalhe(k, t, d[k], cartaoNo));
    if (!nosGrupos.length) secoes.push(secaoDetalhe("nos", "Nós", [], cartaoNo, "Nenhum nó nesta tarefa ainda."));
    secoes.push(secaoDetalhe("canvases", "Canvases", d.canvases || [], cartaoCanvas, "Nenhum canvas nesta tarefa."));
    secoes.push(secaoDetalhe("specs", "Specs", d.specs || [], cartaoSpec,
      "Nenhuma spec vinculada ou citada. Um agente vincula com kg_tarefa_vincular."));
    if ((d.pendentes || []).length) secoes.push(secaoDetalhe("pendentes", "Pendentes", d.pendentes, cartaoNo));

    const rede = el("section", "pt-secao pt-largo");
    rede.id = "sec-recorte";
    const hr = el("h2");
    hr.append(el("span", null, "Relações"), el("span", "pt-secao-n", String(recorte.arestas.length)));
    rede.append(hr);
    if (!recorte.arestas.length) rede.append(el("p", "pt-vazio", recorte.nos.length ? "Não há relações entre os nós desta tarefa." : "Sem nós para mostrar."));
    else {
      const chaveNo = (projeto, id) => `${projeto || ""}:${id}`;
      const nomes = new Map(recorte.nos.map((n) => [chaveNo(n.projeto, n.id), n.titulo || n.id]));
      const lista = el("ul", "pt-arestas");
      for (const a of recorte.arestas) {
        const li = el("li", "pt-aresta");
        li.append(link(caminhoProjeto(a.projeto, "index.html") + "#sel=" + encodeURIComponent(a.origem),
            nomes.get(chaveNo(a.projeto, a.origem)) || a.origem),
          el("span", "pt-aresta-tipo", a.tipo),
          link(caminhoProjeto(a.projeto, "index.html") + "#sel=" + encodeURIComponent(a.destino),
            nomes.get(chaveNo(a.projeto, a.destino)) || a.destino));
        lista.append(li);
      }
      rede.append(lista);
    }
    secoes.push(rede);

    const nav = el("nav", "pt-indice-secoes");
    nav.setAttribute("aria-label", "Seções da tarefa");
    for (const s of secoes) {
      const [rot, n] = [...s.querySelector("h2").children].map((x) => x.textContent);
      const a = link("#" + s.id, null);
      a.append(el("span", null, rot), el("span", "pt-filtro-n", n));
      nav.append(a);
    }
    conteudo.append(nav);
    const grupos = el("div", "pt-secoes");
    secoes.forEach((s) => grupos.append(s));
    conteudo.append(grupos);

    const copiar = $("#pt-copiar");
    copiar.hidden = false;
    const rotCopiar = copiar.querySelector(".rot") || copiar;
    copiar.addEventListener("click", async () => {
      copiar.disabled = true;
      try {
        const r = await fetch("tarefa/" + encodeURIComponent(d.tarefa) + ".md", { cache: "no-store" });
        if (!r.ok) throw new Error("Não foi possível carregar o Markdown.");
        await copiarTexto(await r.text());
        rotCopiar.textContent = "Copiado";
        copiar.dataset.copiado = "1";
        setTimeout(() => { rotCopiar.textContent = "Markdown"; delete copiar.dataset.copiado; }, 1500);
      } catch (e) {
        $("#pt-status").textContent = "Não foi possível copiar o Markdown. " + e.message;
      } finally {
        copiar.disabled = false;
      }
    });
    $("#pt-status").textContent = "";
  }

  async function iniciar() {
    const json = async (url) => {
      const r = await fetch(url, { cache: "no-store" });
      if (!r.ok) throw new Error(`Erro HTTP ${r.status}`);
      return r.json();
    };
    try {
      if (!id) return montarIndice(await json("tarefas.json"));
      return montar(await json("tarefa/" + encodeURIComponent(id) + ".json"));
    } catch (e) {
      $("#pt-status").textContent = "Não foi possível carregar as tarefas: " + e.message;
    }
  }
  const seletor = window.KGTemas.seletor((idTema) => {
    document.documentElement.dataset.tema = idTema;
    try { localStorage.setItem(document.documentElement.dataset.temaChave, JSON.stringify(idTema)); } catch (e) { /* sem armazenamento */ }
  });
  for (const e of document.querySelectorAll("[data-ico]")) e.replaceWith(svg(e.dataset.ico));
  $("#pt-tema").addEventListener("click", () => seletor.abrir());
  iniciar();
})();
