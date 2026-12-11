/* Os 12 padrões e os 6 gráficos estatísticos do bloco `visual` (spec conhecimento-canvas/padroes-visuais,
 * "Renderização de todos os padrões").
 * Padrões em forma de grafo usam o motor de diagramas; os demais são HTML/SVG com alternativa textual completa.
 * Procedência sempre como texto (selo) e traço, nunca só como cor. */
(function () {
  "use strict";
  const KGC = window.KGC;
  const { el, svg, seloProc, NOME_PROC } = KGC;
  const R = {};

  const detalhes = (x) => (x.detalhes ? el("div", { class: "v-detalhes" }, x.detalhes) : null);
  const item = (x, extra) => el("div", { class: "v-item" + (x.procedencia ? " proc-" + x.procedencia : ""), "data-ent": x.id },
    el("strong", null, x.rotulo), extra || null, x.procedencia ? " " : null, seloProc(x.procedencia), detalhes(x));

  // ---------------------------------------------------------------- estrutura

  R.anatomia = (dd) => {
    const filhos = new Map();
    for (const p of dd.partes) { const k = p.pai || ""; if (!filhos.has(k)) filhos.set(k, []); filhos.get(k).push(p); }
    const regiao = (p) => {
      const fs = filhos.get(p.id) || [];
      return el("div", { class: "v-regiao" + (fs.length ? " com-filhos" : "") + (p.procedencia ? " proc-" + p.procedencia : ""), "data-ent": p.id, role: "group",
        "aria-label": p.rotulo },
        el("div", { class: "v-regiao-cab" }, el("strong", null, p.rotulo), p.procedencia ? " " : null, seloProc(p.procedencia)),
        detalhes(p), fs.length ? el("div", { class: "v-regiao-filhos" }, fs.map(regiao)) : null);
    };
    return el("div", { class: "v-anatomia" }, (filhos.get("") || []).map(regiao));
  };

  R["vista-explodida"] = (dd) => el("ol", { class: "v-explodida", "aria-label": "Camadas, da primeira à última" }, dd.camadas.map((c, i) =>
    el("li", { class: "v-camada" + (c.procedencia ? " proc-" + c.procedencia : ""), "data-ent": c.id },
      el("div", { class: "v-camada-cab" }, el("span", { class: "v-num" }, "camada " + (i + 1)), el("strong", null, c.rotulo), " ", seloProc(c.procedencia)),
      detalhes(c),
      el("ul", { class: "v-partes" }, c.partes.map((p) => el("li", null, item(p)))))));

  // ---------------------------------------------------------------- grafos (motor de diagramas)

  function grafo(b, ctx, nos, arestas, opcoes) {
    return KGC.desenharDiagrama({ id: b.id, titulo: b.titulo, nos, arestas, ...opcoes }, ctx);
  }

  R["maquina-estados"] = (dd, b, ctx) => grafo(b, ctx,
    dd.estados.map((e) => ({ ...e, natureza: e.inicial ? "estado inicial" : "estado", classe: "estado" + (e.inicial ? " inicial" : ""), forma: "pilula" })),
    dd.transicoes.map((t) => ({ ...t, rotulo: t.condicao ? `${t.rotulo} [${t.condicao}]` : t.rotulo })),
    { rotuloLista: "Estados e transições" });

  R["causa-efeito"] = (dd, b, ctx) => grafo(b, ctx,
    dd.fatores.map((f) => ({ ...f, classe: f.natureza, natureza: f.natureza === "causa" ? "causa" : "efeito" })),
    dd.ligacoes, { rotuloLista: "Causas e efeitos" });

  R["arvore-decisao"] = (dd, b, ctx) => grafo(b, ctx,
    dd.nos.map((n) => ({ ...n, classe: n.natureza, natureza: n.natureza === "decisao" ? "decisão" : "resultado", forma: n.natureza === "resultado" ? "pilula" : null,
      importancia: n.id === dd.raiz ? "primaria" : null })),
    dd.ramos, { direcao: "TB", rotuloLista: "Decisões e ramos" });

  R["fluxo-dados"] = (dd, b, ctx) => grafo(b, ctx,
    dd.etapas.map((e) => ({ ...e, classe: "nat-" + e.natureza, natureza: { origem: "origem", transformacao: "transformação", destino: "destino" }[e.natureza],
      forma: e.natureza === "origem" ? "pilula" : null })),
    dd.fluxos, { rotuloLista: "Etapas e fluxos de dados" });

  // ---------------------------------------------------------------- gráficos estatísticos

  // celular: barras deitadas e desenho na largura da tela, para o texto do gráfico sair no tamanho real
  const grafico = (tipo) => (dd, b) => {
    const compacto = document.documentElement.classList.contains("compacto");
    const o = { rotulo: b.titulo };
    if (compacto) Object.assign(o, tipo === "barras" ? { deitado: true, largura: 340 } : { largura: 380, altura: tipo === "pizza" ? 240 : 260 });
    return window.KGGraficos.criar(tipo, dd, o);
  };
  for (const tipo of ["barras", "linhas", "area", "pizza", "dispersao", "histograma"]) R[tipo] = grafico(tipo);

  // ---------------------------------------------------------------- sequência

  R.sequencia = (dd, b) => {
    const col = 170, topo = 44, passo = 46;
    const idx = new Map(dd.participantes.map((p, i) => [p.id, i]));
    const largura = dd.participantes.length * col, altura = topo + dd.mensagens.length * passo + 30;
    const s = svg("svg", { class: "v-seq-svg", viewBox: `0 0 ${largura} ${altura}`, width: largura, height: altura, role: "img",
      "aria-label": `Sequência com ${dd.participantes.length} participantes e ${dd.mensagens.length} mensagens; a lista em ordem vem a seguir` });
    const mid = "seq-" + b.id;
    s.append(svg("defs", null, svg("marker", { id: mid, viewBox: "0 0 10 10", refX: 9, refY: 5, markerWidth: 7, markerHeight: 7, orient: "auto-start-reverse" },
      svg("path", { d: "M 0 0 L 10 5 L 0 10 z", class: "dg-ponta" }))));
    dd.participantes.forEach((p, i) => {
      const x = i * col + col / 2;
      s.append(svg("line", { x1: x, y1: topo - 8, x2: x, y2: altura - 8, class: "v-seq-vida" }),
        svg("rect", { x: x - col / 2 + 10, y: 4, width: col - 20, height: 30, rx: 6, class: "dg-caixa" }),
        svg("text", { x, y: 24, "text-anchor": "middle", class: "dg-texto" }, p.rotulo));
    });
    dd.mensagens.forEach((m, k) => {
      const y = topo + 18 + k * passo;
      const x1 = idx.get(m.de) * col + col / 2, x2 = idx.get(m.para) * col + col / 2;
      const cls = ["v-seq-msg", m.natureza || "pedido", m.procedencia ? "proc-" + m.procedencia : ""].join(" ");
      if (x1 === x2) s.append(svg("path", { d: `M ${x1} ${y - 6} h 34 v 14 h -32`, class: cls, "marker-end": `url(#${mid})` }));
      else s.append(svg("line", { x1, y1: y, x2: x2 + (x2 > x1 ? -4 : 4), y2: y, class: cls, "marker-end": `url(#${mid})` }));
      const texto = `${k + 1}. ${m.rotulo}` + (m.procedencia && m.procedencia !== "verificado" ? ` (${NOME_PROC[m.procedencia]})` : "");
      s.append(svg("text", { x: x1 === x2 ? x1 + 40 : (x1 + x2) / 2, y: y - 8, "text-anchor": x1 === x2 ? "start" : "middle", class: "v-seq-rotulo" }, texto));
    });
    const nome = new Map(dd.participantes.map((p) => [p.id, p.rotulo]));
    return el("div", { class: "v-sequencia" },
      el("div", { class: "dg-regiao", role: "region", tabindex: "0", "aria-label": "Diagrama de sequência (role para ver tudo)" }, s),
      el("details", { class: "dg-lista" }, el("summary", null, "Mensagens em ordem"), el("ol", null, dd.mensagens.map((m) =>
        el("li", null, `${nome.get(m.de)} → ${nome.get(m.para)}: ${m.rotulo}`, m.natureza ? ` (${m.natureza})` : "", m.procedencia ? " — " : "", seloProc(m.procedencia),
          m.detalhes ? el("div", null, m.detalhes) : null)))));
  };

  // ---------------------------------------------------------------- posições

  R.matriz = (dd, b) => {
    const L = 480, M = 56;
    const s = svg("svg", { class: "v-matriz-svg", viewBox: `0 0 ${L + M + 16} ${L + M}`, role: "img",
      "aria-label": `Matriz: ${dd.eixos.x.rotulo} por ${dd.eixos.y.rotulo}; a tabela de posições vem a seguir` });
    s.append(svg("rect", { x: M, y: 8, width: L, height: L - M + 8, class: "v-plano" }),
      svg("line", { x1: M + L / 2, y1: 8, x2: M + L / 2, y2: L - M + 16, class: "v-quadrante" }),
      svg("line", { x1: M, y1: (L - M) / 2 + 12, x2: M + L, y2: (L - M) / 2 + 12, class: "v-quadrante" }),
      svg("text", { x: M + L / 2, y: L - 6, "text-anchor": "middle", class: "v-eixo" }, `${dd.eixos.x.rotulo} →`),
      svg("text", { x: M, y: L - M + 34, class: "v-eixo-ext" }, dd.eixos.x.baixo),
      svg("text", { x: M + L, y: L - M + 34, "text-anchor": "end", class: "v-eixo-ext" }, dd.eixos.x.alto),
      svg("text", { x: 16, y: (L - M) / 2, transform: `rotate(-90 16 ${(L - M) / 2})`, "text-anchor": "middle", class: "v-eixo" }, `${dd.eixos.y.rotulo} →`),
      svg("text", { x: M - 6, y: L - M + 12, "text-anchor": "end", class: "v-eixo-ext" }, dd.eixos.y.baixo),
      svg("text", { x: M - 6, y: 22, "text-anchor": "end", class: "v-eixo-ext" }, dd.eixos.y.alto));
    const usados = [];
    dd.itens.forEach((it) => {
      const x = M + it.x * L, y = 8 + (1 - it.y) * (L - M + 8);
      const perto = usados.filter((u) => Math.hypot(u.x - x, u.y - y) < 26).length;
      usados.push({ x, y });
      s.append(svg("circle", { cx: x, cy: y, r: 7, class: "v-ponto" + (it.procedencia ? " proc-" + it.procedencia : "") }),
        svg("text", { x: x + 11, y: y + 4 + perto * 16, class: "v-ponto-rotulo" }, it.rotulo + (it.procedencia && it.procedencia !== "verificado" ? ` (${NOME_PROC[it.procedencia]})` : "")));
    });
    const fmt = (v) => v.toFixed(2).replace(".", ",");
    return el("div", { class: "v-matriz" },
      el("div", { class: "dg-regiao v-matriz-area", role: "region", tabindex: "0", "aria-label": "Matriz" }, s),
      el("div", { class: "tabela", role: "region", tabindex: "0", "aria-label": "Posições na matriz" }, el("table", null,
        el("caption", null, "Posições conceituais entre 0 e 1, não medidas."),
        el("thead", null, el("tr", null, ["Item", dd.eixos.x.rotulo, dd.eixos.y.rotulo, "Procedência"].map((h) => el("th", { scope: "col" }, h)))),
        el("tbody", null, dd.itens.map((it) => el("tr", null, el("th", { scope: "row" }, it.rotulo), el("td", { class: "num" }, fmt(it.x)),
          el("td", { class: "num" }, fmt(it.y)), el("td", null, it.procedencia ? NOME_PROC[it.procedencia] : "não declarada")))))));
  };

  R.espectro = (dd) => el("div", { class: "v-espectro" },
    el("div", { class: "v-espectro-eixo" }, el("span", null, dd.eixo.baixo), el("strong", null, dd.eixo.rotulo), el("span", null, dd.eixo.alto)),
    el("ul", { class: "v-trilhos" }, dd.itens.map((it) => el("li", { class: "v-trilho", "data-ent": it.id },
      el("div", { class: "v-trilho-rotulo" }, el("strong", null, it.rotulo), " ", seloProc(it.procedencia),
        el("span", { class: "v-valor" }, ` ${Math.round(it.posicao * 100)}% rumo a “${dd.eixo.alto}”`)),
      el("div", { class: "v-trilho-barra", "aria-hidden": "true" },
        el("span", { class: "v-marcador" + (it.procedencia ? " proc-" + it.procedencia : ""), style: `left:${(it.posicao * 100).toFixed(1)}%` })),
      detalhes(it)))));

  // ---------------------------------------------------------------- mudanças e tempo

  R["antes-depois"] = (dd) => {
    const rot = new Map([...dd.antes.itens, ...dd.depois.itens].map((x) => [x.id, x.rotulo]));
    const lado = (l, cls) => el("div", { class: "v-lado " + cls }, el("h4", null, l.rotulo), el("ul", null, l.itens.map((x) => el("li", null, item(x)))));
    return el("div", { class: "v-antes-depois" }, lado(dd.antes, "antes"),
      el("div", { class: "v-mudancas" }, el("h4", null, "Mudanças"), dd.mudancas.length ? el("ul", null, dd.mudancas.map((m) =>
        el("li", { class: m.procedencia ? "proc-" + m.procedencia : null }, el("span", null, rot.get(m.de)), el("span", { class: "v-seta", "aria-label": "vira" }, " → "),
          el("span", null, rot.get(m.para)), m.rotulo ? el("div", { class: "v-detalhes" }, m.rotulo) : null, seloProc(m.procedencia)))) : el("p", { class: "vazio" }, "Nenhuma correspondência declarada.")),
      lado(dd.depois, "depois"));
  };

  R["linha-tempo"] = (dd) => el("ol", { class: "v-tempo" }, dd.eventos.map((e) => el("li", { class: "v-evento" + (e.procedencia ? " proc-" + e.procedencia : ""), "data-ent": e.id },
    el("span", { class: "v-quando" }, e.quando), el("div", null, el("strong", null, e.rotulo), " ", seloProc(e.procedencia), detalhes(e)))));

  R["codigo-anotado"] = (dd, b) => {
    const cod = KGC.blocoCodigo(dd.codigo, dd.linguagem, dd.arquivo);
    const linhas = [...cod.querySelectorAll(".linha")];
    const notas = el("ol", { class: "v-notas" });
    const ativar = (a) => {
      for (const l of linhas) { const n = +l.dataset.linha; l.classList.toggle("marcada", !!a && n >= a.inicio && n <= a.fim); }
      for (const li of notas.children) li.classList.toggle("ativa", !!a && li.dataset.anot === a.id);
    };
    for (const a of dd.anotacoes) {
      const bt = el("button", { type: "button", class: "v-nota", "aria-label": `Linhas ${a.inicio} a ${a.fim}: ${a.texto}` },
        el("span", { class: "v-linhas" }, a.inicio === a.fim ? `linha ${a.inicio}` : `linhas ${a.inicio}–${a.fim}`), el("span", null, a.texto));
      bt.addEventListener("click", () => ativar(a));
      notas.append(el("li", { "data-anot": a.id }, bt, " ", seloProc(a.procedencia), detalhes(a)));
      for (let n = a.inicio; n <= a.fim; n++) {
        const l = linhas[n - 1];
        if (!l || l.dataset.anot) continue;
        l.dataset.anot = a.id;
        l.classList.add("anotada");
        l.addEventListener("click", () => ativar(a));
      }
    }
    return el("div", { class: "v-codigo-anotado" }, cod, notas);
  };

  // gráfico alimentado por medições do grafo (spec "Gráfico alimentado por medições"): o leitor resolve a consulta
  const fonteCurta = (f) => {
    if (!f || !f.tipo) return "sem fonte";
    const resto = f.repo ? `${f.repo}:${f.caminho || ""}${f.linhas ? ":" + f.linhas : ""}` : (f.caminho || f.url || f.referencia || "");
    return `${f.tipo}:${resto}`;
  };

  R.medicoes = (consulta, _b, ctx) => {
    const g = ctx && ctx.grafo ? ctx.grafo : { bruto: { nos: [] } };
    const r = window.KGCMedicoes.resolver(consulta, g, (ctx && ctx.schema) || {});
    if (r.vazio) return el("div", { class: "vazio", role: "note" },
      "Gráfico sem medições: ", el("strong", null, r.motivo), ". ",
      "Registre medições com 'kg medir' (ou kg_medir); a próxima leitura deste canvas já as mostra.");
    const dados = { categorias: r.categorias, series: r.series, unidade: r.metrica.unidade };
    const fig = window.KGGraficos.criar(_b.padrao, dados, { rotulo: _b.titulo });
    const pontos = r.series.flatMap((s) => s.pontos.map((p) => ({ ...p, serie: s.rotulo })));
    const tabela = el("table", null,
      el("caption", null, `Procedência ${NOME_PROC.verificado}: cada valor vem da fonte citada.`),
      el("thead", null, el("tr", null, ["Quando", "Alvo", "Valor", "Fonte"].map((h) => el("th", { scope: "col" }, h)))),
      el("tbody", null, pontos.map((p) => el("tr", null,
        el("th", { scope: "row" }, String(p.em).slice(0, 10)),
        el("td", null, p.serie),
        el("td", { class: "num" }, `${p.valor}${r.metrica.unidade ? " " + r.metrica.unidade : ""}`
          + (p.ambiente ? ` (${p.ambiente})` : "")),
        el("td", { class: "g-fonte" }, fonteCurta(p.fonte))))));
    const detalhe = el("details", { class: "g-dados" }, el("summary", null, "Medições e fontes"),
      el("div", { class: "tabela", role: "region", tabindex: "0", "aria-label": "Medições que alimentam o gráfico" }, tabela));
    return el("div", { class: "v-medicoes" }, fig, detalhe);
  };

  KGC.renderers.visual = (b, ctx) => {
    const fn = b.medicoes ? R.medicoes : R[b.padrao];
    if (!fn) return el("div", { class: "nao-suportado", role: "note" }, "padrão não suportado: " + b.padrao);
    const corpo = fn(b.medicoes || b.dados, b, ctx);
    corpo.classList.add("v", "v-" + b.padrao);
    if (b.apresentacao && b.apresentacao.enfase === "foco") corpo.classList.add("enfase-foco");
    return corpo;
  };
  KGC.padroesVisuais = Object.keys(R).filter((k) => k !== "medicoes");
})();
