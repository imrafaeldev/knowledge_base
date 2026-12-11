/* Tela inicial do projeto: a atividade recente do grafo (escritas do diário), pensada primeiro para o celular.
 * Só leitura: a única requisição é GET inicio.json (relativa, serve a raiz e /<projeto>/), um resumo de poucos KB
 * montado no servidor (scripts/kglib/inicio.py). O grafo continua em index.html.
 * As partes puras (formatação, variação semanal, agrupamento) rodam no Node em tests/viewer/test_inicio.mjs. */
(function (raiz) {
  "use strict";

  const NUM = new Intl.NumberFormat("pt-BR");
  const NATUREZA = { no: "nó", aresta: "relação", canvas: "canvas" };
  const ROTULO_OP = (raiz.KGMudancas && raiz.KGMudancas.ROTULO_OP) ||
    { criar: "criou", atualizar: "atualizou", ligar: "ligou", revalidar: "revalidou", obsoletar: "obsoletou", remover: "removeu", manutencao: "manutenção em" };
  const EXTRA_OP = { registrar: "registrou" };  // operações antigas do diário, fora de OPERACOES
  const DIAS_SEMANA = ["dom", "seg", "ter", "qua", "qui", "sex", "sáb"];

  const fmt = (n) => NUM.format(Number(n) || 0);

  /** Variação da semana contra a anterior: { texto, sentido } (sentido: "sobe", "desce", "igual" ou "" sem base). */
  function variacao(atual, anterior) {
    if (!anterior) return { texto: atual ? "sem escritas na semana anterior" : "", sentido: "" };
    const pct = Math.round(((atual - anterior) / anterior) * 100);
    if (pct === 0) return { texto: "igual à semana anterior", sentido: "igual" };
    return { texto: `${pct > 0 ? "+" : "−"}${Math.abs(pct)}% vs. semana anterior`, sentido: pct > 0 ? "sobe" : "desce" };
  }

  /** "AAAA-MM-DD" → "dd/mm". */
  const diaCurto = (dia) => `${dia.slice(8, 10)}/${dia.slice(5, 7)}`;

  /** Nome do dia relativo a `hoje` (AAAA-MM-DD): "Hoje", "Ontem" ou "seg, 24/11". */
  function nomeDia(dia, hoje) {
    if (dia === hoje) return "Hoje";
    const ontem = new Date(Date.parse(hoje + "T00:00:00Z") - 86400000).toISOString().slice(0, 10);
    if (dia === ontem) return "Ontem";
    return `${DIAS_SEMANA[new Date(dia + "T00:00:00Z").getUTCDay()]}, ${diaCurto(dia)}`;
  }

  /** Itens recentes agrupados por dia (UTC), na ordem recebida (mais recentes primeiro). */
  function agruparPorDia(itens) {
    const dias = new Map();
    for (const it of itens || []) {
      const dia = String(it.ultimo).slice(0, 10);
      if (!dias.has(dia)) dias.set(dia, []);
      dias.get(dia).push(it);
    }
    return [...dias].map(([dia, lista]) => ({ dia, itens: lista }));
  }

  /** Frase do que aconteceu com o item: "criou e atualizou". */
  function verbos(operacoes) {
    const ops = (operacoes || []).length > 1 ? operacoes.filter((o) => o !== "manutencao") : operacoes || [];
    const v = ops.map((o) => (o === "manutencao" ? "manutenção" : ROTULO_OP[o] || EXTRA_OP[o] || o));
    return v.length <= 1 ? v.join("") : v.slice(0, -1).join(", ") + " e " + v[v.length - 1];
  }

  const api = { variacao, diaCurto, nomeDia, agruparPorDia, verbos };
  if (typeof module !== "undefined" && module.exports) { module.exports = api; return; }
  raiz.KGInicio = api;
  if (typeof document === "undefined") return;

  // ------------------------------------------------------------------ DOM

  const $ = (s) => document.querySelector(s);
  function el(tag, attrs, ...filhos) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v == null || v === false) continue;
      if (k === "class") e.className = v; else e.setAttribute(k, v === true ? "" : v);
    }
    for (const f of filhos.flat()) if (f != null && f !== false) e.append(f.nodeType ? f : String(f));
    return e;
  }
  const NS = "http://www.w3.org/2000/svg";
  function svg(tag, attrs, ...filhos) {
    const e = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs || {})) if (v != null) e.setAttribute(k, v);
    for (const f of filhos) e.append(f.nodeType ? f : document.createTextNode(String(f)));
    return e;
  }
  const icone = (nome) => {
    const t = document.createElement("template");
    t.innerHTML = raiz.KG && raiz.KG.icone ? raiz.KG.icone(nome, "ico") : "";  // SVG fixo do tema.js, sem dados
    return t.content.firstElementChild || el("span");
  };

  function cartao(titulo, ...filhos) {
    const id = "in-t-" + titulo.toLowerCase().normalize("NFD").replace(/[^a-z0-9]+/g, "-");
    return el("section", { class: "in-cartao", "aria-labelledby": id }, el("h2", { id }, titulo), ...filhos);
  }

  function kpis(d) {
    const s = d.semana;
    const v = variacao(s.eventos, s.anterior);
    const kpi = (rotulo, valor, extra) => el("li", null, el("span", { class: "in-kpi-rot" }, rotulo),
      el("strong", { class: "in-kpi-num" }, fmt(valor)), extra || null);
    return el("ul", { class: "in-kpis", "aria-label": "Últimos 7 dias" },
      kpi("Escritas em 7 dias", s.eventos, v.texto ? el("span", { class: "in-delta" + (v.sentido ? " in-" + v.sentido : "") }, v.texto) : null),
      kpi("Itens tocados", s.itens),
      kpi("Itens criados", s.criados),
      kpi("Agentes ativos", s.agentes));
  }

  /** Barras verticais por dia: uma série só (sem legenda), valor no maior dia e no dia de hoje, dica por barra. */
  function graficoDias(porDia, hoje, W) {
    const H = 176, base = H - 26, topo = 18, esq = 4, dir = 4;
    const max = Math.max(1, ...porDia.map((x) => x.eventos));
    const banda = (W - esq - dir) / porDia.length, bw = Math.max(4, banda - 4);
    const iMax = porDia.reduce((m, x, i) => (x.eventos > porDia[m].eventos ? i : m), 0);
    const total = porDia.reduce((t, x) => t + x.eventos, 0);
    const g = svg("svg", { class: "in-dias", viewBox: `0 0 ${W} ${H}`, role: "img",
      "aria-label": `Escritas por dia nos últimos ${porDia.length} dias: ${fmt(total)} no total, pico de ${fmt(porDia[iMax].eventos)} em ${diaCurto(porDia[iMax].dia)}.` });
    g.append(svg("line", { class: "in-base", x1: 0, x2: W, y1: base, y2: base }));
    porDia.forEach((x, i) => {
      const cx = esq + banda * i + banda / 2;
      const h = x.eventos ? Math.max(3, ((base - topo) * x.eventos) / max) : 0;
      const n = x.porNatureza || {};
      const dica = `${nomeDia(x.dia, hoje)}: ${fmt(x.eventos)} escrita${x.eventos === 1 ? "" : "s"}` +
        ` (${fmt(n.no)} em nós, ${fmt(n.aresta)} em relações, ${fmt(n.canvas)} em canvases)`;
      const alvo = svg("g", { class: "in-barra" + (x.dia === hoje ? " in-hoje" : "") });
      alvo.append(svg("title", null, dica));
      alvo.append(svg("rect", { class: "in-alvo", x: esq + banda * i, y: topo - 14, width: banda, height: base - topo + 14 }));
      if (h) alvo.append(svg("path", { class: "in-marca", d: barraArredondada(cx - bw / 2, base - h, bw, h, Math.min(4, bw / 2)) }));
      g.append(alvo);
      if ((i === iMax && x.eventos) || (x.dia === hoje && x.eventos)) {
        g.append(svg("text", { class: "in-valor", x: cx, y: base - h - 5, "text-anchor": "middle" }, fmt(x.eventos)));
      }
      if (banda >= 44 || i % 2 === (porDia.length - 1) % 2) {
        g.append(svg("text", { class: "in-cat", x: cx, y: H - 8, "text-anchor": "middle" }, x.dia === hoje ? "hoje" : diaCurto(x.dia)));
      }
    });
    const tabela = el("details", { class: "g-dados" }, el("summary", null, "Ver dados em tabela"),
      el("div", { class: "tabela", role: "region", tabindex: "0", "aria-label": "Escritas por dia" },
        el("table", null,
          el("thead", null, el("tr", null, ["Dia", "Total", "Nós", "Relações", "Canvases"].map((t) => el("th", { scope: "col" }, t)))),
          el("tbody", null, porDia.slice().reverse().map((x) => el("tr", null, el("th", { scope: "row" }, nomeDia(x.dia, hoje)),
            [x.eventos, x.porNatureza.no, x.porNatureza.aresta, x.porNatureza.canvas].map((v) => el("td", null, fmt(v)))))))));
    return el("figure", { class: "in-figura" }, g, tabela);
  }

  /** Barra com só o topo arredondado (a ponta do dado), presa à linha de base. */
  function barraArredondada(x, y, w, h, r) {
    r = Math.min(r, h);
    return `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`;
  }

  function dominios(lista, largura) {
    if (!lista.length) return el("p", { class: "in-vazio" }, "Nenhuma escrita com domínio nesta semana.");
    const G = raiz.KGGraficos;
    return el("div", { class: "compacto" }, G.criar("barras", {
      categorias: lista.map((x) => x.nome),
      series: [{ rotulo: "Escritas", valores: lista.map((x) => x.eventos) }],
    }, { deitado: true, rotulo: "Escritas por domínio em 7 dias", largura }));
  }

  function ranking(lista, vazio, link) {
    if (!lista.length) return el("p", { class: "in-vazio" }, vazio);
    const max = Math.max(...lista.map((x) => x.eventos));
    return el("ol", { class: "in-ranking" }, lista.map((x) => el("li", null,
      link ? el("a", { href: link(x.nome) }, x.nome) : el("span", null, x.nome),
      el("span", { class: "in-trilho", "aria-hidden": "true" }, el("i", { style: `width:${Math.max(4, Math.round((x.eventos / max) * 100))}%` })),
      el("span", { class: "in-n" }, fmt(x.eventos)))));
  }

  function recentes(itens, hoje) {
    if (!itens.length) return el("p", { class: "in-vazio" }, "Nenhuma escrita nos últimos dias.");
    return el("div", { class: "in-recentes" }, agruparPorDia(itens).map(({ dia, itens: lista }) => el("div", { class: "in-dia" },
      el("h3", null, nomeDia(dia, hoje)),
      el("ul", null, lista.map((it) => {
        const meta = [verbos(it.operacoes), NATUREZA[it.natureza] + (it.tipo && it.natureza !== "canvas" ? " · " + it.tipo : ""),
          it.por, String(it.ultimo).slice(11, 16) + "Z"].filter(Boolean).join(" · ");
        const titulo = it.link ? el("a", { href: it.link }, it.titulo) : el("span", { class: "in-removido" }, it.titulo + " (removido)");
        return el("li", { class: "in-item in-" + it.natureza }, titulo, el("small", null, meta));
      })))));
  }

  /** Largura útil de um cartão (os SVGs são desenhados nela: texto em tamanho real em qualquer tela). */
  function larguras() {
    const corpo = $("#in-conteudo").clientWidth || 360;
    const util = Math.max(280, corpo - 34);  // padding + borda do cartão
    return { cheio: util, metade: window.matchMedia("(min-width: 768px)").matches ? Math.max(280, (corpo - 16) / 2 - 34) : util };
  }

  let dados = null, larguraDesenhada = 0;
  function montar(d) {
    dados = d;
    const L = larguras();
    larguraDesenhada = L.cheio;
    const hoje = d.geradoEm.slice(0, 10);
    $("#in-totais").textContent = `${fmt(d.totais.nos)} nós · ${fmt(d.totais.arestas)} relações · ${fmt(d.totais.canvases)} canvases`;
    const status = $("#in-status");
    const total = d.porDia.reduce((t, x) => t + x.eventos, 0);
    status.textContent = total ? "" : `Nenhuma escrita no grafo nos últimos ${d.dias} dias.`;
    $("#in-conteudo").replaceChildren(
      kpis(d),
      cartao(`Escritas por dia · ${d.dias} dias`, graficoDias(d.porDia, hoje, L.cheio)),
      el("div", { class: "in-duas" },
        cartao("Onde mudou · 7 dias", dominios(d.porDominio, L.metade)),
        cartao("Quem escreveu · 7 dias", ranking(d.porAgente, "Nenhum agente escreveu nesta semana."),
          el("h3", { class: "in-sub-h" }, "Tarefas"),
          ranking(d.porTarefa, "Nenhuma escrita ligada a tarefa nesta semana.", (t) => "tarefa.html?t=" + encodeURIComponent(t)))),
      cartao("Últimas mudanças", recentes(d.recentes, hoje),
        el("a", { class: "in-ver-todas", href: "index.html#mud=7d" }, "Ver as mudanças da semana no grafo")));
    $("#in-conteudo").removeAttribute("aria-busy");
  }

  async function iniciar() {
    try {
      const r = await fetch("inicio.json", { cache: "no-store" });
      if (!r.ok) throw new Error(`Erro HTTP ${r.status}`);
      montar(await r.json());
    } catch (e) {
      $("#in-status").textContent = "Não foi possível carregar a atividade: " + e.message;
      $("#in-conteudo").replaceChildren();
      $("#in-conteudo").removeAttribute("aria-busy");
    }
  }

  let tempoRedesenho = 0;
  window.addEventListener("resize", () => {
    clearTimeout(tempoRedesenho);
    tempoRedesenho = setTimeout(() => { if (dados && Math.abs(larguras().cheio - larguraDesenhada) > 24) montar(dados); }, 150);
  });
  if (!document.body.hasAttribute("data-lista-projetos")) $("#in-todos").remove();
  for (const e of document.querySelectorAll("[data-ico]")) e.replaceWith(icone(e.dataset.ico));
  const seletor = raiz.KGTemas.seletor((idTema) => {
    document.documentElement.dataset.tema = idTema;
    try { localStorage.setItem(document.documentElement.dataset.temaChave, JSON.stringify(idTema)); } catch (e) { /* sem armazenamento */ }
  });
  $("#in-tema").addEventListener("click", () => seletor.abrir());
  iniciar();
})(typeof window !== "undefined" ? window : globalThis);
