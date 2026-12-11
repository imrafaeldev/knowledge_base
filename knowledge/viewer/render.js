/* Renderização incremental, layout determinístico, hubs, grupos e estados de exploração (design.md D2, D3, D5, D6, D7, D8, D9). */
(function () {
  "use strict";
  const KG = window.KG;
  const { COR_STATUS, COR_CAT, SETA_CAT, FOLHAS_COLAPSO, TEMA, FORMA_TIPO, $, estado, B, lerFiltros, escreverFiltros } = KG;
  const delegar = (nome) => (...a) => KG[nome](...a);
  const mostrarNo = delegar("mostrarNo");
  const mostrarAresta = delegar("mostrarAresta");
  const mostrarPainelVazio = delegar("mostrarPainelVazio");
  const calcularVisiveis = delegar("calcularVisiveis");

  const MUITOS = 800;
  const ESPACO = 64;

  // ---------------------------------------------------------------- utilidades determinísticas

  function hash32(s) {
    let h = 2166136261;
    for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); }
    return h >>> 0;
  }
  function prng(semente) {
    let a = semente >>> 0;
    return function () {
      a = (a + 0x6D2B79F5) >>> 0;
      let t = a;
      t = Math.imul(t ^ (t >>> 15), t | 1);
      t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
      return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
    };
  }

  // ---------------------------------------------------------------- estilo

  function estilo() {
    const muitos = estado.grafo.nos.length > MUITOS;
    const fam = KG.familiaFonte();
    const T = TEMA;
    // transições só com poucos nós e sem redução de movimento (D5)
    const trans = !KG.movimento.reduzido() && estado.grafo.nos.length <= MUITOS;
    const tn = trans ? { "transition-property": "opacity, underlay-opacity, underlay-padding, outline-opacity, text-opacity", "transition-duration": 200 } : {};
    const te = trans ? { "transition-property": "opacity, underlay-opacity, line-color", "transition-duration": 200 } : {};
    estado.transicoes = trans;
    // A ordem dos seletores define a precedência dos estados (D4): do menos ao mais prioritário.
    return [
      { selector: "node", style: {
        shape: "data(forma)", "background-color": "data(cor)", "background-image": "data(img)",
        "background-width": "100%", "background-height": "100%", "background-clip": "none", "background-image-containment": "over",
        "bounds-expansion": 6, "background-image-smoothing": "yes",
        "border-color": "data(borda)", "border-width": "data(largura)", "border-style": "data(estilo)",
        width: "data(tamanho)", height: "data(tamanho)", opacity: "data(opacidade)",
        label: "data(rotulo)", "font-size": 10, "font-family": fam, color: T.texto,
        "text-valign": "bottom", "text-margin-y": 4, "min-zoomed-font-size": 0,
        "text-background-color": T.sup[0], "text-background-opacity": 0.85, "text-background-padding": 2,
        "text-background-shape": "round-rectangle",
        "underlay-opacity": 0, "underlay-shape": "ellipse", "outline-opacity": 0,
        "overlay-color": T.est.hover, "overlay-opacity": 0, "overlay-padding": 5, ...tn,
      } },
      { selector: "node.sem-icone", style: { "background-image": "none" } },
      // grupo: moldura discreta (sem tracejado); o rótulo é um título, não compete com os nós
      { selector: ":parent", style: {
        "background-color": T.sup[2], "background-opacity": 0.4, "background-image": "none", "border-width": 1, "border-style": "solid",
        "border-color": T.bordaForte, "border-opacity": 0.7, shape: "round-rectangle", padding: 26, "text-valign": "top", "text-halign": "center",
        // título grande no modelo: continua legível com o zoom afastado em que os blocos costumam ser vistos
        "text-margin-y": -10, "font-size": 20, "font-weight": "bold", color: T.texto2, opacity: 1, "text-background-opacity": 0,
      } },
      { selector: ":parent.hover-grupo", style: { "border-color": T.texto3, "border-opacity": 1, color: T.texto } },
      { selector: "node.grupo-colapsado", style: {
        shape: "round-rectangle", width: 64, height: 34, "background-color": T.sup[3], "background-image": "none", "border-color": T.bordaForte,
        "border-width": 1.5, "border-style": "solid", "text-valign": "center", "text-margin-y": 0, "font-weight": "bold",
        "text-background-opacity": 0, "text-wrap": "none",
      } },
      { selector: "node.sem-rotulo", style: { label: "" } },
      // aresta em repouso: fina, neutra e translúcida; categoria (cor) e status (tracejado) só quando importam:
      // vizinhança destacada, hover, seleção, caminho e impacto
      { selector: "edge", style: {
        width: "data(largura)", "line-color": T.aresta, "target-arrow-color": T.aresta,
        "target-arrow-shape": "data(seta)", "arrow-scale": 0.6, "curve-style": muitos ? "straight" : "bezier",
        opacity: 0.5, "font-size": 9, "font-family": fam, color: T.texto2, "text-rotation": "autorotate",
        "text-background-color": T.sup[0], "text-background-opacity": 0.9, "text-background-padding": 2,
        "text-background-shape": "round-rectangle",
        "underlay-color": T.est.selecao, "underlay-opacity": 0, "underlay-padding": 3, ...te,
      } },
      { selector: "edge.temporaria", style: { opacity: 0, events: "no" } },
      // rótulo do tipo nas arestas: aplicado pelo rotulos.js quando o zoom >= 1.6 (até 200 por proximidade)
      { selector: "edge.rot-tipo", style: { label: "data(tipoLabel)" } },
      { selector: "edge.agregada", style: {
        "line-color": T.cat.agregada, "target-arrow-color": T.cat.agregada, "target-arrow-shape": "triangle", label: "data(rotuloAgg)",
        "curve-style": "bezier", opacity: 0.7,
      } },
      { selector: "edge.obsoleto", style: { "line-style": "dotted", opacity: 0.3 } },
      { selector: "edge.inter-grupo", style: { opacity: 0.2 } },
      { selector: "edge.hover-aresta, edge.destaque, edge.caminho, edge:selected", style: {
        "line-color": "data(cor)", "target-arrow-color": "data(cor)", width: "data(larguraDest)", "arrow-scale": 0.9,
      } },
      { selector: "edge.hover-aresta", style: { opacity: 0.95, "z-index": 9 } },
      { selector: "edge.vencido.destaque, edge.suspeito.destaque, edge.vencido.hover-aresta, edge.suspeito.hover-aresta, edge.vencido:selected, edge.suspeito:selected",
        style: { "line-style": "dashed" } },
      // relevância e saúde (D18)
      { selector: "node.alto-grau", style: { "outline-color": T.bordaForte, "outline-width": 1, "outline-offset": 3, "outline-opacity": 1, "outline-style": "solid" } },
      // faixa de risco de uma lente de qualidade: contorno duplo na cor da faixa (além da marca no ícone); o status segue na borda
      { selector: "node.risco-lente", style: { "outline-color": "data(corRisco)", "outline-width": 3.5, "outline-offset": 2, "outline-opacity": 1, "outline-style": "double" } },
      // modo Mudanças (mudancas.js): a forma do contorno diz a operação (anel contínuo criado, tracejado alterado, pontilhado
      // revalidado); o que não mudou no período é atenuado. Estados explícitos (seleção, foco, canvas) vêm depois e prevalecem.
      { selector: "node.mud-criado", style: { "outline-color": T.est.canvas, "outline-width": 4, "outline-offset": 3, "outline-opacity": 1, "outline-style": "solid",
        "underlay-color": T.est.canvas, "underlay-opacity": 0.22, "underlay-padding": 6 } },
      { selector: "node.mud-alterado", style: { "outline-color": T.est.impacto, "outline-width": 3.5, "outline-offset": 3, "outline-opacity": 1, "outline-style": "dashed",
        "underlay-color": T.est.impacto, "underlay-opacity": 0.22, "underlay-padding": 6 } },
      { selector: "node.mud-revalidado", style: { "outline-color": T.est.saida, "outline-width": 3.5, "outline-offset": 3, "outline-opacity": 1, "outline-style": "dotted",
        "underlay-color": T.est.saida, "underlay-opacity": 0.22, "underlay-padding": 6 } },
      { selector: "node.mud-fora", style: { opacity: 0.3, "text-opacity": 0.35 } },
      { selector: "edge.mud-fora", style: { opacity: 0.08 } },
      { selector: "node.obsoleto", style: { "background-opacity": 0.5 } },
      // estados de exploração, do menos ao mais prioritário (D4)
      { selector: "node.hover", style: { "overlay-opacity": 0.08 } },
      // o rótulo de tipo só aparece na aresta clicada (edge:selected); destaque apenas reforça a linha
      { selector: "edge.destaque", style: { opacity: 1, "z-index": 10 } },
      { selector: "node.viz-saida", style: { "underlay-color": T.est.saida, "underlay-opacity": 0.3, "underlay-padding": 7 } },
      { selector: "node.viz-entrada", style: { "underlay-color": T.est.entrada, "underlay-opacity": 0.3, "underlay-padding": 7 } },
      { selector: "node.busca-hit", style: { "underlay-color": T.est.busca, "underlay-opacity": 0.3, "underlay-padding": 8 } },
      { selector: "node.impacto-transitivo", style: { "underlay-color": T.est.impacto, "underlay-opacity": 0.25, "underlay-padding": 7 } },
      { selector: "node.impacto-direto", style: { "underlay-color": T.est.impacto, "underlay-opacity": 0.45, "underlay-padding": 8 } },
      { selector: "node.caminho", style: { "underlay-color": T.est.caminho, "underlay-opacity": 0.45, "underlay-padding": 8 } },
      { selector: "edge.caminho", style: { width: 4, "z-index": 12, opacity: 1, "underlay-color": T.est.caminho, "underlay-opacity": 0.35, "underlay-padding": 4 } },
      { selector: "edge.contramao", style: { "underlay-color": T.status.vencido, "underlay-opacity": 0.45, "underlay-padding": 4, "line-style": "dashed" } },
      { selector: "node.forcado", style: { "outline-width": 1.5, "outline-color": T.violeta, "outline-style": "dotted", "outline-offset": 4, "outline-opacity": 0.9 } },
      { selector: "node.canvas-no", style: { "outline-width": 2.5, "outline-color": T.est.canvas, "outline-style": "dashed", "outline-offset": 6, "outline-opacity": 1 } },
      { selector: "node.canvas-no.forcado", style: { "outline-style": "dotted" } },
      // risco da lente também nos estados que tomam o contorno (selecionado, trazido à visão, citado pelo canvas): fica como halo
      { selector: "node.risco-lente.forcado, node.risco-lente.canvas-no", style: { "underlay-color": "data(corRisco)", "underlay-opacity": 0.35, "underlay-padding": 7 } },
      { selector: "edge:selected", style: { "underlay-color": T.est.selecao, "underlay-opacity": 0.35, "underlay-padding": 4, label: "data(tipoLabel)", opacity: 1 } },
      { selector: "node:selected", style: {
        "outline-color": T.est.selecao, "outline-width": 2.5, "outline-offset": 3, "outline-opacity": 1, "outline-style": "solid",
        "underlay-color": T.est.selecao, "underlay-opacity": 0.35, "underlay-padding": 11,
      } },
      { selector: "node.risco-lente:selected", style: { "underlay-color": "data(corRisco)", "underlay-opacity": 0.4, "underlay-padding": 11 } },
      { selector: ".esmaecido", style: { opacity: 0.18, "text-opacity": 0.18 } },
      // arestas fora do foco quase somem: o que sobra legível é só a vizinhança
      { selector: "edge.esmaecido", style: { opacity: 0.06 } },
    ];
  }

  /** Recria o estilo (ex.: ao ligar ou desligar a redução de movimento). */
  function reestilizar() { if (estado.cy) estado.cy.style(estilo()); }

  // troca de tema: as cores gravadas nos dados dos elementos mudam; a época entra na assinatura para a sincronização regravá-las
  let epocaTema = 0;
  function retematizar() { epocaTema++; cachePreench.clear(); reestilizar(); }

  function criarCy() {
    const muitos = estado.grafo.nos.length > MUITOS;
    estado.cy = cytoscape({
      container: $("#cy"),
      minZoom: 0.05,
      maxZoom: 4,
      wheelSensitivity: 0.3,
      hideEdgesOnViewport: muitos,
      textureOnViewport: muitos,
      pixelRatio: muitos ? 1 : "auto",
      style: estilo(),
    });
    const cy = estado.cy;
    cy.on("tap", "node", (e) => { if (!(KG.movel && KG.movel.toqueProximo(e, true))) selecionar(e.target.id(), false); });
    cy.on("tap", "edge", (e) => selecionar(e.target.id(), false));
    // no celular, um toque "quase em cima" de um nó o seleciona (ou aproxima num aglomerado ilegível)
    cy.on("tap", (e) => { if (e.target === cy && !(KG.movel && KG.movel.toqueProximo(e))) limparSelecao(); });
    // duplo clique: hub expande/recolhe; grupo recolhe/expande; outro nó entra no foco (D19)
    cy.on("dbltap", "node", (e) => {
      const id = e.target.id();
      if (estado.hubInfo.has(id)) KG.alternarHub(id);
      else if (estado.grupoInfo.has(id)) KG.alternarGrupo(id);
      else focar(id);
    });
    // hover acende as relações do nó (cor da categoria) sem mudar a seleção; grupo realça a moldura
    cy.on("mouseover", "node", (e) => {
      const n = e.target;
      if (n.isParent()) { n.addClass("hover-grupo"); return; }
      n.addClass("hover");
      if (cy.nodes().length <= MUITOS) n.connectedEdges().addClass("hover-aresta");
    });
    cy.on("mouseout", "node", (e) => {
      const n = e.target;
      n.removeClass("hover hover-grupo");
      cy.edges(".hover-aresta").removeClass("hover-aresta");
    });
    // qualquer interação direta interrompe a câmera (D10)
    cy.on("tapstart grab", () => cy.stop());
    $("#cy").addEventListener("wheel", () => cy.stop(), { passive: true, capture: true });
    cy.on("dragfree", "node", (e) => {
      const n = e.target;
      if (n.isParent()) return;
      estado.posicoes.set(n.id(), { ...n.position() });
      estado.fixados.add(n.id());
    });
    KG.ligarEventosRotulos();
  }

  // ---------------------------------------------------------------- visão (o que deveria estar no canvas)

  const cachePreench = new Map();
  function preenchimento(base, forte) {
    const k = base + (forte ? "d" : "t");
    if (!cachePreench.has(k)) cachePreench.set(k, KG.misturar(TEMA.sup[2], base, forte ? 0.42 : 0.24));
    return cachePreench.get(k);
  }

  /** Dados visuais do nó (D3): forma, ícone e tonalidade por tipo (ou domínio), anel de status, tamanho por grau. */
  function dadosNo(id, extra, f) {
    const n = estado.nosPorId.get(id);
    const s = KG.saudeNo(n);
    const st = s.st;
    // lente de qualidade (lentes.js): a cor (e o ícone) passam a representar a faixa do nó; o status segue na borda
    const lente = KG.lenteAtiva(f) ? f.lente : null;
    const fx = lente ? KG.faixaDoNo(n, lente) : null;
    const corLente = fx ? KG.corDoNo(n, lente) : null;
    const acento = corLente || TEMA.tipo[n.tipo] || TEMA.tipo.outro;
    const porDominio = !lente && f && f.cor === "dominio";
    const base = corLente || (porDominio ? estado.corDominio(n.dominio) : acento);
    const corSelo = s.selo === "vencido" ? TEMA.status.vencido : TEMA.status.suspeito;
    return {
      id, titulo: n.titulo, rotulo: KG.rotuloCurto(n.titulo) + (extra ? ` (+${extra})` : ""), extra: extra || 0,
      forma: FORMA_TIPO[n.tipo] || "ellipse", tipo: n.tipo, dominio: n.dominio || "",
      cor: preenchimento(base, porDominio || !!lente),
      img: KG.imagemNo(n.tipo, acento, s.selo, corSelo, TEMA.sup[0], estado.canvasesPorNo && estado.canvasesPorNo.has(id) ? TEMA.est.canvas : null, fx && fx.risco ? corLente : null),
      faixa: fx ? fx.id : "", risco: fx && fx.risco ? 1 : 0, corRisco: fx && fx.risco ? corLente : TEMA.sup[0], imgCor: acento,
      borda: COR_STATUS[st], largura: 1.5 + n.ciclo.nivel * 1.3,
      tamanho: 22 + Math.min(estado.grau.get(id), 24) * 1.2,
      estilo: st === "suspeito" ? "dashed" : st === "obsoleto" ? "dotted" : "solid", opacidade: st === "obsoleto" ? 0.45 : 1, st,
      alto: s.alto, critico: s.critico, selo: s.selo || "",
    };
  }

  function construirVisao(f, vis) {
    // hubs e folhas (design D5)
    const grau = new Map([...vis.visiveis].map((id) => [id, 0]));
    for (const a of vis.arestas) {
      if (a.origem === a.destino) continue;
      grau.set(a.origem, grau.get(a.origem) + 1);
      grau.set(a.destino, grau.get(a.destino) + 1);
    }
    const unico = new Map();
    for (const a of vis.arestas) {
      if (a.origem === a.destino) continue;
      if (grau.get(a.origem) === 1) unico.set(a.origem, a.destino);
      if (grau.get(a.destino) === 1) unico.set(a.destino, a.origem);
    }
    const folhasDe = new Map();
    for (const [folha, hub] of [...unico].sort()) {
      if (grau.get(hub) >= f.hub && grau.get(folha) === 1) {
        if (!folhasDe.has(hub)) folhasDe.set(hub, []);
        folhasDe.get(hub).push(folha);
      }
    }
    const protegidos = new Set([...estado.forcados, f.sel].filter(Boolean));
    const colapsadoHub = new Map();
    const extra = new Map();
    estado.hubInfo = new Map();
    for (const [hub, folhas] of [...folhasDe].sort()) {
      const manual = f.recolhidos.includes(hub);
      const auto = folhas.length > FOLHAS_COLAPSO && !f.expandidos.includes(hub);
      let n = 0;
      if (manual || auto) {
        for (const fo of folhas) if (!protegidos.has(fo)) { colapsadoHub.set(fo, hub); n++; }
      }
      if (n) extra.set(hub, n);
      estado.hubInfo.set(hub, { folhas: folhas.length, colapsado: n > 0 });
    }
    estado.ocultos = new Map();
    for (const [fo, hub] of colapsadoHub) estado.ocultos.set(fo, { tipo: "hub", id: hub });
    const ids = [...vis.visiveis].filter((id) => !colapsadoHub.has(id)).sort();
    const idSet = new Set(ids);
    let arestas = vis.arestas.filter((a) => idSet.has(a.origem) && idSet.has(a.destino));
    const folhasVisiveis = new Map();
    for (const [hub, folhas] of folhasDe) {
      const v = folhas.filter((x) => idSet.has(x));
      if (v.length >= 3 && idSet.has(hub)) folhasVisiveis.set(hub, v);
    }

    // grupos (design D6)
    const grupoDe = new Map();
    const gInfo = new Map();
    const colapsados = new Set();
    let agregadas = [];
    if (f.grupo !== "nenhum") {
      const att = KG.atribuirGrupo(f.grupo, ids, { nosPorId: estado.nosPorId, freqTags: estado.freqTags, arestas, nomeDominio: estado.nomeDominio });
      for (const id of ids) {
        const g = att.get(id);
        const gid = `__grupo__:${f.grupo}:${g.chave}`;
        grupoDe.set(id, gid);
        if (!gInfo.has(gid)) gInfo.set(gid, { rotulo: g.rotulo, membros: [] });
        gInfo.get(gid).membros.push(id);
      }
      for (const gid of f.gcol) if (gInfo.has(gid)) colapsados.add(gid);
      const r = KG.agregar(arestas, grupoDe, colapsados);
      arestas = r.reais;
      agregadas = r.agregadas;
      for (const [gid, info] of gInfo) if (colapsados.has(gid)) for (const m of info.membros) estado.ocultos.set(m, { tipo: "grupo", id: gid });
    }
    estado.grupoInfo = gInfo;
    estado.membrosGrupo = new Map([...gInfo].map(([g, i]) => [g, i.membros]));

    const el = new Map();
    for (const [gid, info] of gInfo) {
      const col = colapsados.has(gid);
      const texto = `${info.rotulo} (${info.membros.length})`;
      el.set(gid, { group: "nodes", classes: col ? "grupo-colapsado" : "grupo", estr: col ? "gc" : "g",
        // grupo aberto mostra o nome inteiro (o bloco é largo); só o recolhido, que é um nó pequeno, encurta
        data: { id: gid, rotulo: col ? KG.rotuloCurto(texto) : texto, titulo: info.rotulo, grupo: true, n: info.membros.length },
        parent: null, sig: texto });
    }
    for (const id of ids) {
      const gid = grupoDe.get(id);
      if (gid && colapsados.has(gid)) continue;
      const d = dadosNo(id, extra.get(id), f);
      const classes = [d.st, d.alto ? "alto-grau" : "", d.critico ? "critico" : "", d.risco ? "risco-lente" : ""].filter(Boolean).join(" ");
      el.set(id, { group: "nodes", classes, estr: "n", data: d, parent: gid || null,
        // assinatura curta: o ícone entra pela chave (tipo + selo), não pela URI longa
        sig: [d.rotulo, d.cor, d.tipo, d.selo, d.borda, d.largura, d.tamanho, d.estilo, d.opacidade, d.imgCor, d.faixa, classes, epocaTema].join("\u0001") });
    }
    for (const a of arestas) {
      const st = B.statusEfetivo(a, estado.agora);
      const cat = KG.CATEGORIA[a.tipo] || "contextual";
      const d = { id: a.id, source: a.origem, target: a.destino, tipo: a.tipo, tipoLabel: a.tipo, cat,
        cor: COR_CAT[cat], seta: SETA_CAT[cat], largura: 0.6 + a.proximidade * 1.6, larguraDest: 1.2 + a.proximidade * 2.6, prox: a.proximidade };
      // agrupado: relação que cruza grupos fica em segundo plano (a estrutura interna de cada bloco é o que se lê)
      const inter = grupoDe.size && grupoDe.get(a.origem) !== grupoDe.get(a.destino);
      const classes = st + (inter ? " inter-grupo" : "");
      el.set(a.id, { group: "edges", classes, estr: "e", data: d, parent: null, sig: JSON.stringify([d.largura, d.cor, classes, epocaTema]) });
    }
    for (const e of agregadas) {
      const d = { id: e.id, source: e.origem, target: e.destino, tipo: "agregada", tipoLabel: "agregada", cat: "contextual",
        cor: TEMA.cat.agregada, seta: "triangle", largura: 1 + Math.min(4, Math.log2(1 + e.reais.length)),
        larguraDest: 1.5 + Math.min(4, Math.log2(1 + e.reais.length)),
        prox: 0.5, n: e.reais.length, reais: e.reais, tipos: [...e.tipos].sort(), rotuloAgg: `${e.reais.length}×` };
      el.set(e.id, { group: "edges", classes: "agregada", estr: "e", data: d, parent: null, sig: JSON.stringify([e.reais.length, e.reais[0], epocaTema]) });
    }
    return { el, ids, arestas, grupoDe, colapsados, folhasVisiveis, vis, f };
  }

  // ---------------------------------------------------------------- sincronização incremental (D2)

  function sincronizar(visao) {
    const cy = estado.cy;
    const pos = estado.posicoes;
    const des = visao.el;
    cy.batch(() => {
      const remover = cy.collection();
      cy.elements().forEach((e) => {
        const d = des.get(e.id());
        if (!d || (e.isNode() && e.scratch("_estr") !== d.estr)) remover.merge(e);
      });
      remover.merge(remover.nodes().connectedEdges());
      remover.nodes(":parent").forEach((p) => p.children().forEach((c) => { if (!remover.contains(c)) c.move({ parent: null }); }));
      estado.contagemRecriacoes += remover.length;
      cy.remove(remover);

      const existentes = new Set(cy.elements().map((e) => e.id()));
      // ícone já nasce oculto quando o nó ficaria com menos de 14 px (evita desenhar SVGs no primeiro quadro)
      const z = cy.zoom();
      const comIcone = (d) => (d.group === "nodes" && d.estr === "n" && (d.data.tamanho || 24) * z < 14 ? d.classes + " sem-icone" : d.classes);
      const ordenados = [...des].sort((a, b) => (a[0] < b[0] ? -1 : 1));
      const defs = (filtro) => ordenados.filter(([id, d]) => !existentes.has(id) && filtro(d)).map(([id, d]) => {
        const o = { group: d.group, data: { ...d.data }, classes: comIcone(d) };
        if (d.parent) o.data.parent = d.parent;
        if (d.group === "nodes" && pos.has(id)) o.position = { ...pos.get(id) };
        return o;
      });
      const marcar = (adds) => { adds.forEach((e) => { const d = des.get(e.id()); e.scratch("_estr", d.estr); e.scratch("_sig", d.sig); }); estado.contagemRecriacoes += adds.length; };
      const grupos = defs((d) => d.estr === "g" || d.estr === "gc");
      if (grupos.length) marcar(cy.add(grupos));
      const nos = defs((d) => d.estr === "n");
      if (nos.length) marcar(cy.add(nos));
      // atualiza existentes (dados e pai)
      cy.nodes().forEach((e) => {
        const d = des.get(e.id());
        if (!d) return;
        const paiAtual = e.parent().length ? e.parent().id() : null;
        if (d.estr === "n" && paiAtual !== d.parent) e.move({ parent: d.parent });
        if (e.scratch("_sig") !== d.sig) {
          e.data({ ...d.data });
          e.classes(comIcone(d));
          e.scratch("_sig", d.sig);
        }
      });
      const arestas = defs((d) => d.group === "edges");
      if (arestas.length) marcar(cy.add(arestas));
      cy.edges().forEach((e) => {
        const d = des.get(e.id());
        if (d && e.scratch("_sig") !== d.sig) { e.data({ ...d.data }); e.classes(d.classes); e.scratch("_sig", d.sig); }
      });
    });
  }

  // ---------------------------------------------------------------- layout (D3, D5)

  function raio(n) { return (n.data("tamanho") || 24) / 2 + 22; } // folga para o rótulo

  // Pós-passe determinístico: garante distância mínima entre cada par próximo. Quando chaveGrupo e
  // repInter (> 1) são dados, a distância mínima entre nós de grupos diferentes é multiplicada por repInter.
  function removerSobreposicao(nos, moveis, folga, opcoes) {
    const lista = nos.toArray().sort((a, b) => (a.id() < b.id() ? -1 : 1));
    const f = folga || 1;
    const repInter = (opcoes && opcoes.repInter) || 1;
    const chave = (opcoes && opcoes.chaveGrupo) || null;
    const g = chave && repInter > 1 ? new Map(lista.map((n) => [n.id(), chave(n.id())])) : null;
    const p = new Map(lista.map((n) => [n.id(), { ...n.position() }]));
    const r = new Map(lista.map((n) => [n.id(), (n.hasClass("grupo-colapsado") ? 28 : raio(n)) * f]));
    const cel = 64 * Math.max(f, repInter);
    for (let it = 0; it < 120; it++) {
      const grade = new Map();
      for (const n of lista) {
        const q = p.get(n.id());
        const k = Math.floor(q.x / cel) + "," + Math.floor(q.y / cel);
        if (!grade.has(k)) grade.set(k, []);
        grade.get(k).push(n.id());
      }
      let moveu = false;
      for (const n of lista) {
        const a = p.get(n.id());
        const cx = Math.floor(a.x / cel), cyy = Math.floor(a.y / cel);
        for (let gx = cx - 1; gx <= cx + 1; gx++) for (let gy = cyy - 1; gy <= cyy + 1; gy++) {
          for (const oid of grade.get(gx + "," + gy) || []) {
            if (oid <= n.id()) continue;
            const b = p.get(oid);
            const minimo = (r.get(n.id()) + r.get(oid)) * (g && g.get(n.id()) !== g.get(oid) ? repInter : 1);
            let dx = b.x - a.x, dy = b.y - a.y;
            let d = Math.hypot(dx, dy);
            if (d >= minimo) continue;
            const ma = !moveis || moveis.has(n.id());
            const mb = !moveis || moveis.has(oid);
            if (!ma && !mb) continue;
            if (d < 0.01) { const ang = (hash32(n.id() + oid) % 360) * Math.PI / 180; dx = Math.cos(ang); dy = Math.sin(ang); d = 1; }
            const empurra = (minimo - d) + 0.5;
            const ux = dx / d, uy = dy / d;
            if (ma && mb) { a.x -= ux * empurra / 2; a.y -= uy * empurra / 2; b.x += ux * empurra / 2; b.y += uy * empurra / 2; }
            else if (ma) { a.x -= ux * empurra; a.y -= uy * empurra; }
            else { b.x += ux * empurra; b.y += uy * empurra; }
            moveu = true;
          }
        }
      }
      if (!moveu) break;
    }
    nos.forEach((n) => { if (!moveis || moveis.has(n.id())) n.position(p.get(n.id())); });
  }

  function aneisDeHubs(visao, moveis) {
    const cy = estado.cy;
    for (const [hub, folhas] of visao.folhasVisiveis) {
      const h = cy.getElementById(hub);
      if (!h.length) continue;
      const c = h.position();
      // folhas ordenadas por domínio (setores contíguos no anel, regiões coesas), depois tipo e id
      const ordemDom = new Map(estado.dominios.map((d, i) => [d.id, i]));
      const od = (x) => { const d = estado.nosPorId.get(x).dominio; return d && ordemDom.has(d) ? ordemDom.get(d) : 99; };
      const ordenadas = folhas.filter((x) => !moveis || moveis.has(x)).sort((a, b) => {
        const ta = estado.nosPorId.get(a).tipo, tb = estado.nosPorId.get(b).tipo;
        return od(a) - od(b) || (ta < tb ? -1 : ta > tb ? 1 : a < b ? -1 : 1);
      });
      if (!ordenadas.length) continue;
      let i = 0, anel = 0;
      while (i < ordenadas.length) {
        const rr = 200 + anel * 90;
        const cap = Math.max(6, Math.floor((2 * Math.PI * rr) / ESPACO));
        const qtd = Math.min(cap, ordenadas.length - i);
        for (let k = 0; k < qtd; k++) {
          const ang = (2 * Math.PI * k) / qtd + anel * 0.35;
          const n = cy.getElementById(ordenadas[i + k]);
          if (n.length && !estado.fixados.has(n.id())) n.position({ x: c.x + rr * Math.cos(ang), y: c.y + rr * Math.sin(ang) });
        }
        i += qtd; anel++;
      }
    }
  }

  function coseSemeado(eles, caixa, semente, opcoes) {
    const cy = estado.cy;
    const o = opcoes || {};
    const rep = o.rep || 1;
    const PR = prng(semente);
    const aleat = prng(semente ^ 0x9e3779b9);
    const nos = eles.nodes(":childless").toArray().sort((a, b) => (a.id() < b.id() ? -1 : 1));
    const folga = 1 + (rep - 1) * 0.45;
    const lado = (caixa ? Math.max(caixa.w, caixa.h) : Math.sqrt(nos.length) * 200) * (!caixa ? folga : 1);
    const ox = caixa ? caixa.x1 : -lado / 2, oy = caixa ? caixa.y1 : -lado / 2;
    // layout completo: sementes agrupadas por setor de domínio, para regiões coesas (D12)
    const ordemDom = new Map(estado.dominios.map((d, i) => [d.id, i]));
    const k = estado.dominios.length + 1;
    for (const n of nos) {
      const no = estado.nosPorId.get(n.id());
      if (caixa || !no) { n.position({ x: ox + PR() * lado, y: oy + PR() * lado }); continue; }
      const i = no.dominio && ordemDom.has(no.dominio) ? ordemDom.get(no.dominio) : k - 1;
      const ang = (2 * Math.PI * i) / k;
      const cx = Math.cos(ang) * lado * 0.32, cyy = Math.sin(ang) * lado * 0.32;
      n.position({ x: cx + (PR() - 0.5) * lado * 0.36, y: cyy + (PR() - 0.5) * lado * 0.36 });
    }
    // atração por domínio (só no layout completo): arestas temporárias até o nó de maior grau do domínio,
    // removidas logo após o layout; não passam por sincronizar nem entram na visão
    let temporarias = cy.collection();
    if (!caixa) {
      const lider = new Map();
      for (const n of nos) {
        const no = estado.nosPorId.get(n.id());
        if (!no || !no.dominio) continue;
        const l = lider.get(no.dominio);
        if (!l || (estado.grau.get(n.id()) || 0) > (estado.grau.get(l) || 0)) lider.set(no.dominio, n.id());
      }
      const defs = [];
      for (const n of nos) {
        const no = estado.nosPorId.get(n.id());
        const l = no && no.dominio && lider.get(no.dominio);
        if (l && l !== n.id()) defs.push({ group: "edges", data: { id: "__dom__:" + n.id(), source: l, target: n.id(), prox: 0.85, largura: 0.1, cor: TEMA.sup[0], seta: "none" }, classes: "temporaria" });
      }
      if (defs.length) { temporarias = cy.add(defs); eles = eles.union(temporarias); }
    }
    const ehHub = (e) => !e.hasClass("temporaria") && (e.source().degree() >= 12 || e.target().degree() >= 12);
    const original = Math.random;
    Math.random = aleat;
    try {
      const n = nos.length;
      const repBase = (x) => 45000 + 3000 * Math.min(x.degree(), 20);
      cy.layout({
        name: "cose", eles, animate: false, randomize: false, fit: false, padding: 30,
        numIter: n > 1200 ? 150 : n > 400 ? 400 : 1000,
        nodeRepulsion: (x) => repBase(x) * rep,
        // arestas de hubs (grau ≥ 12) ficam mais longas e frouxas: o hub não comprime os domínios no centro
        idealEdgeLength: (e) => (ehHub(e) ? 320 : 110 + (1 - (e.data("prox") == null ? 0.5 : e.data("prox"))) * 200) * folga,
        edgeElasticity: (e) => (ehHub(e) ? 25 : 40 + (e.data("prox") == null ? 0.5 : e.data("prox")) * 160),
        nodeOverlap: 40 * rep, componentSpacing: 160 * rep, gravity: 0.25 / rep, nestingFactor: 1.2,
        ...(caixa ? { boundingBox: { x1: caixa.x1, y1: caixa.y1, w: caixa.w, h: caixa.h } } : {}),
      }).run();
    } finally { Math.random = original; if (temporarias.length) cy.remove(temporarias); }
  }

  function layoutCompleto(visao) {
    const cy = estado.cy;
    const lay = visao.f.layout || "forcas";
    const rep = visao.f.rep || 1;
    const repInter = visao.f.repInter || 1;
    const folga = 1 + (rep - 1) * 0.45;
    const nos = cy.nodes(":childless");
    const chaveGrupo = (id) => {
      const g = visao.grupoDe && visao.grupoDe.get(id);
      if (g) return g;
      const no = estado.nosPorId.get(id);
      return (no && no.dominio) || "sem-dominio";
    };
    if (lay === "concentrico") {
      cy.layout({ name: "concentric", eles: cy.elements(), animate: false, fit: false, avoidOverlap: true, minNodeSpacing: 14 * rep,
        concentric: (n) => estado.grau.get(n.id()) || 0, levelWidth: () => 2, startAngle: Math.PI * 1.5, sweep: undefined,
        spacingFactor: 0.9 * folga }).run();
    } else if (lay === "hierarquico") {
      const raiz = estado.raizHier && cy.getElementById(estado.raizHier).length ? [estado.raizHier] : null;
      let raizes = raiz;
      if (!raizes) {
        raizes = nos.filter((n) => n.incomers("edge").length === 0).map((n) => n.id()).sort();
        if (!raizes.length && nos.length) raizes = [nos.toArray().sort((a, b) => b.degree() - a.degree() || (a.id() < b.id() ? -1 : 1))[0].id()];
      }
      cy.layout({ name: "breadthfirst", eles: cy.elements(), directed: true, roots: raizes.map((r) => "#" + CSS.escape(r)).join(","),
        animate: false, fit: false, avoidOverlap: true, spacingFactor: 1.15 * folga, grid: false, circle: false }).run();
    } else if (lay === "dominio") {
      layoutPorDominio(nos, rep);
    } else if (agrupadoForcas(visao.f)) {
      // o espaçamento entre grupos já vem do empacotamento (repInter multiplica a folga entre blocos)
      layoutAgrupado(nos, visao);
      return;
    } else {
      const semente = hash32(visao.ids.join("|") + "|" + visao.f.grupo + "|" + rep + "|" + repInter);
      coseSemeado(cy.elements(), null, semente, { rep });
      aneisDeHubs(visao);
    }
    // o multiplicador inter-grupos vive aqui: distância mínima entre nós de grupos diferentes × repInter
    removerSobreposicao(nos, null, folga, repInter > 1 ? { chaveGrupo, repInter } : null);
  }

  const agrupadoForcas = (f) => f.grupo !== "nenhum" && (f.layout || "forcas") === "forcas";

  /**
   * Agrupado + forças: cada grupo vira um bloco compacto (forças locais só com as arestas internas) e os blocos
   * são empacotados em fileiras, sem sobreposição. Evita o cose com nós compostos, que diverge em grafos reais
   * (grupos com dezenas de milhares de px). Nós soltos (grupos recolhidos) são blocos de um nó.
   */
  function layoutAgrupado(nos, visao) {
    const cy = estado.cy;
    const rep = visao.f.rep || 1;
    const folga = 1 + (rep - 1) * 0.45;
    const porBloco = new Map();
    nos.forEach((n) => {
      const g = n.parent().length ? n.parent().id() : n.id();
      if (!porBloco.has(g)) porBloco.set(g, []);
      porBloco.get(g).push(n);
    });
    const caixas = [];
    const blocos = [];
    for (const [g, membros] of [...porBloco].sort((a, b) => (a[0] < b[0] ? -1 : 1))) {
      const ids = membros.map((n) => n.id());
      const set = new Set(ids);
      const internas = visao.arestas.filter((a) => set.has(a.origem) && set.has(a.destino));
      const pos = KG.forcasLocais(ids, internas, { distancia: 80 * folga });
      const col = cy.collection(membros);
      col.forEach((n) => n.position(pos.get(n.id())));
      if (membros.length > 1) removerSobreposicao(col, null, folga);
      let x1 = Infinity, y1 = Infinity, x2 = -Infinity, y2 = -Infinity;
      col.forEach((n) => {
        const p = n.position();
        const r = n.hasClass("grupo-colapsado") ? 34 : raio(n);
        x1 = Math.min(x1, p.x - r); y1 = Math.min(y1, p.y - r); x2 = Math.max(x2, p.x + r); y2 = Math.max(y2, p.y + r);
      });
      // moldura do grupo: padding do composto e espaço do título no topo
      if (estado.grupoInfo.has(g) && membros[0].parent().length) { x1 -= 26; x2 += 26; y1 -= 44; y2 += 26; }
      caixas.push({ id: g, w: x2 - x1, h: y2 - y1 });
      blocos.push({ g, col, x1, y1 });
    }
    const proporcao = cy.width() / Math.max(1, cy.height()) || 1.6;
    const lugar = KG.empacotar(caixas, { folga: 70 * (visao.f.repInter || 1), proporcao });
    for (const b of blocos) {
      const l = lugar.get(b.g);
      const dx = l.x - b.x1, dy = l.y - b.y1;
      b.col.forEach((n) => { const p = n.position(); n.position({ x: p.x + dx, y: p.y + dy }); });
    }
  }

  /** "Por domínio": uma célula de grade por domínio (ordem do vocabulário, "sem domínio" por último), anéis por grau dentro. */
  function layoutPorDominio(nos, rep) {
    const folga = 1 + ((rep || 1) - 1) * 0.45;
    const ordem = estado.dominios.map((d) => d.id).concat(["sem-dominio"]);
    const por = new Map(ordem.map((d) => [d, []]));
    nos.forEach((n) => {
      const no = estado.nosPorId.get(n.id());
      const d = no && no.dominio && por.has(no.dominio) ? no.dominio : "sem-dominio";
      por.get(d).push(n);
    });
    const celulas = ordem.filter((d) => por.get(d).length);
    const cols = Math.max(1, Math.ceil(Math.sqrt(celulas.length)));
    const raioDe = (q) => 60 + Math.sqrt(q) * 70;
    const tam = (Math.max(...celulas.map((d) => raioDe(por.get(d).length))) * 2 + 90) * folga;
    celulas.forEach((d, i) => {
      const cx = (i % cols) * tam, cyy = Math.floor(i / cols) * tam;
      const lista = por.get(d).sort((a, b) => (estado.grau.get(b.id()) || 0) - (estado.grau.get(a.id()) || 0) || (a.id() < b.id() ? -1 : 1));
      lista[0].position({ x: cx, y: cyy });
      let idx = 1, anel = 1;
      while (idx < lista.length) {
        const r = anel * 90 * folga;
        const cap = Math.max(6, Math.floor((2 * Math.PI * r) / 80));
        const q = Math.min(cap, lista.length - idx);
        for (let k = 0; k < q; k++) {
          const a = (2 * Math.PI * k) / q + anel * 0.4;
          lista[idx + k].position({ x: cx + r * Math.cos(a), y: cyy + r * Math.sin(a) });
        }
        idx += q; anel++;
      }
    });
  }

  /** Chave do cache de posições: agrupamento + layout (+ raiz do hierárquico) + repulsão, D12. */
  function chaveLayout(f) {
    return f.grupo + "|" + f.layout + (f.layout === "hierarquico" ? "|" + (estado.raizHier || "") : "") +
      (f.rep !== 1 ? "|rep" + f.rep : "") + (f.repInter !== 1 ? "|repi" + f.repInter : "");
  }

  function layoutParcial(faltando, posicionados, visao) {
    const cy = estado.cy;
    const rep = visao.f.rep || 1;
    const bb = posicionados.boundingBox();
    const lado = Math.sqrt(faltando.length) * 200 * (1 + (rep - 1) * 0.45);
    const caixa = { x1: bb.x2 + 100, y1: bb.y1, w: lado, h: lado };
    const eles = faltando.union(faltando.connectedEdges().filter((e) => faltando.contains(e.source()) && faltando.contains(e.target())));
    const moveis = new Set(faltando.map((n) => n.id()));
    coseSemeado(eles, caixa, hash32([...moveis].sort().join("|")), { rep });
    aneisDeHubs(visao, moveis);
    removerSobreposicao(cy.nodes(":childless"), moveis, 1 + (rep - 1) * 0.45);
  }

  function posicionarIncremental(faltando, nos, visao) {
    const cy = estado.cy;
    const pos = estado.posicoes;
    const ocupado = new Map();
    const reg = (x, y, r) => { const k = Math.floor(x / 64) + "," + Math.floor(y / 64); if (!ocupado.has(k)) ocupado.set(k, []); ocupado.get(k).push({ x, y, r }); };
    const livre = (x, y, r) => {
      for (let gx = Math.floor((x - 80) / 64); gx <= Math.floor((x + 80) / 64); gx++)
        for (let gy = Math.floor((y - 80) / 64); gy <= Math.floor((y + 80) / 64); gy++)
          for (const o of ocupado.get(gx + "," + gy) || []) if (Math.hypot(o.x - x, o.y - y) < o.r + r) return false;
      return true;
    };
    const faltSet = new Set(faltando.map((n) => n.id()));
    nos.forEach((n) => { if (!faltSet.has(n.id()) && pos.has(n.id())) reg(pos.get(n.id()).x, pos.get(n.id()).y, raio(n)); });
    const bb = nos.filter((n) => !faltSet.has(n.id())).boundingBox();
    const centro = { x: (bb.x1 + bb.x2) / 2, y: (bb.y1 + bb.y2) / 2 };
    for (const n of faltando.toArray().sort((a, b) => (a.id() < b.id() ? -1 : 1))) {
      let base = null;
      const membros = estado.membrosGrupo.get(n.id());
      const cand = membros ? membros : n.neighborhood("node").map((v) => v.id());
      const ps = cand.filter((id) => pos.has(id)).map((id) => pos.get(id));
      if (ps.length) base = { x: ps.reduce((s, q) => s + q.x, 0) / ps.length, y: ps.reduce((s, q) => s + q.y, 0) / ps.length };
      else base = centro;
      const r = n.hasClass("grupo-colapsado") ? 28 : raio(n);
      let p = base;
      for (let k = 0; k < 400; k++) {
        const ang = k * 2.399963;
        const rad = k === 0 ? 0 : 22 * Math.sqrt(k);
        const c = { x: base.x + rad * Math.cos(ang), y: base.y + rad * Math.sin(ang) };
        if (livre(c.x, c.y, r)) { p = c; break; }
        p = c;
      }
      n.position(p);
      pos.set(n.id(), { ...p });
      reg(p.x, p.y, r);
    }
  }

  function executarLayout(forcar, visao) {
    const cy = estado.cy;
    const pos = estado.posicoes;
    const nos = cy.nodes(":childless");
    if (!nos.length) return false;
    if (forcar) { pos.clear(); estado.fixados.clear(); }
    const faltando = nos.filter((n) => !pos.has(n.id()));
    if (!faltando.length) return false;
    const primeira = faltando.length === nos.length;
    if (primeira) layoutCompleto(visao);
    // agrupado: muitos nós novos (ex.: expandir um grupo grande) reempacota os blocos em vez de abrir uma área ao lado
    else if (faltando.length >= 20 && faltando.length > nos.length * 0.3 && agrupadoForcas(visao.f)) layoutAgrupado(nos, visao);
    else if (faltando.length >= 20 && faltando.length > nos.length * 0.3) layoutParcial(faltando, nos.not(faltando), visao);
    else posicionarIncremental(faltando, nos, visao);
    nos.forEach((n) => pos.set(n.id(), { ...n.position() }));
    return primeira;
  }

  // ---------------------------------------------------------------- exploração: resultado do modo ativo

  function resultadoModo(f) {
    if (f.modo === "impacto" && f.sel && estado.nosPorId.has(f.sel)) {
      const incl = f.status.includes("obsoleto");
      const chave = ["i", f.sel, f.sentido, f.prof, (f.relImpacto || []).join(","), incl].join("|");
      if (estado.cacheModo && estado.cacheModo.chave === chave) return estado.cacheModo.res;
      const t0 = performance.now();
      const res = KG.impacto(estado.idx, f.sel, { sentido: f.sentido, prof: f.prof, tipos: f.relImpacto, incluirObsoletos: incl });
      res.tipoModo = "impacto";
      res.ms = performance.now() - t0;
      estado.cacheModo = { chave, res };
      return res;
    }
    if (f.modo === "caminho" && f.de && f.para && estado.nosPorId.has(f.de) && estado.nosPorId.has(f.para)) {
      const incl = f.status.includes("obsoleto");
      const chave = ["c", f.de, f.para, incl].join("|");
      if (estado.cacheModo && estado.cacheModo.chave === chave) return estado.cacheModo.res;
      const t0 = performance.now();
      const res = KG.caminho(estado.idx, f.de, f.para, { incluirObsoletos: incl });
      res.tipoModo = "caminho";
      res.ms = performance.now() - t0;
      estado.cacheModo = { chave, res };
      return res;
    }
    return null;
  }

  // ---------------------------------------------------------------- classes de estado (por diferença)

  function diffClasse(classe, ids) {
    const cy = estado.cy;
    cy.elements("." + classe).forEach((e) => { if (!ids.has(e.id())) e.removeClass(classe); });
    for (const id of ids) {
      const e = cy.getElementById(id);
      if (e.length && !e.hasClass(classe)) e.addClass(classe);
    }
  }

  function aplicarClasses(f) {
    const cy = estado.cy;
    const cls = { "viz-saida": new Set(), "viz-entrada": new Set(), destaque: new Set(), "busca-hit": new Set(),
      "impacto-direto": new Set(), "impacto-transitivo": new Set(), caminho: new Set(), contramao: new Set(), forcado: new Set(), "canvas-no": new Set() };
    if (estado.canvasAberto) for (const id of estado.canvasAberto.nos) if (cy.getElementById(id).length) cls["canvas-no"].add(id);
    Object.assign(cls, KG.mudancas ? KG.mudancas.classesDoGrafo(cy) : {});
    let manter = null;
    const modo = resultadoModo(f);
    if (modo && modo.tipoModo === "impacto") {
      let k = cy.collection().merge(cy.getElementById(f.sel));
      for (const [id, info] of modo.nos) {
        const n = cy.getElementById(id);
        if (!n.length) continue;
        (info.prof === 1 ? cls["impacto-direto"] : cls["impacto-transitivo"]).add(id);
        k = k.merge(n);
        const e = cy.getElementById(info.aresta.id);
        if (e.length) { cls.destaque.add(e.id()); k = k.merge(e); }
      }
      manter = k;
    } else if (modo && modo.tipoModo === "caminho") {
      let k = cy.collection();
      for (const id of modo.nos) { const n = cy.getElementById(id); if (n.length) { cls.caminho.add(id); k = k.merge(n); } }
      for (const p of modo.passos) {
        const e = cy.getElementById(p.aresta.id);
        if (e.length) { cls.caminho.add(e.id()); if (p.contramao) cls.contramao.add(e.id()); k = k.merge(e); }
      }
      manter = k;
    } else if (f.sel) {
      const el = cy.getElementById(f.sel);
      if (el.length && el.isNode()) {
        let k = el.closedNeighborhood();
        if (el.isParent()) k = k.merge(el.children());
        el.connectedEdges().forEach((e) => {
          cls.destaque.add(e.id());
          if (e.source().id() === el.id()) cls["viz-saida"].add(e.target().id());
          if (e.target().id() === el.id()) cls["viz-entrada"].add(e.source().id());
        });
        manter = k;
      } else if (el.length) {
        manter = el.union(el.connectedNodes());
        cls.destaque.add(el.id());
      }
    }
    if (estado.busca) for (const id of estado.busca.ids) if (cy.getElementById(id).length) cls["busca-hit"].add(id);
    for (const id of estado.forcados) {
      const no = estado.nosPorId.get(id);
      if (no && cy.getElementById(id).length && !KG.passaNo(no, f)) cls.forcado.add(id);
    }
    cy.batch(() => {
      for (const c of Object.keys(cls)) diffClasse(c, cls[c]);
      const novo = manter ? cy.elements().not(manter).not(":parent") : cy.collection();
      cy.elements(".esmaecido").not(novo).removeClass("esmaecido");
      novo.not(".esmaecido").addClass("esmaecido");
    });
    // pulso único ao destacar um caminho novo, escalonado por salto (D5)
    if (modo && modo.tipoModo === "caminho" && modo.passos && modo.passos.length) {
      const chave = modo.nos.join(">");
      if (estado.ultimoPulsoCaminho !== chave) {
        estado.ultimoPulsoCaminho = chave;
        const arestas = cy.collection();
        modo.passos.forEach((p, i) => { const e = cy.getElementById(p.aresta.id); if (e.length) { e.scratch("_salto", i); arestas.merge(e); } });
        if (cy.nodes().length <= MUITOS) KG.movimento.pulso(arestas, "underlay-opacity", 0.75, 450 - 60 * Math.min(arestas.length, 4), 60);
      }
    } else estado.ultimoPulsoCaminho = null;
    estado.classesAtivas = { foco: !!(manter && !modo && f.sel), impacto: !!(modo && modo.tipoModo === "impacto"),
      caminho: !!(modo && modo.tipoModo === "caminho"), busca: cls["busca-hit"].size > 0, sel: !!f.sel };
  }

  // ---------------------------------------------------------------- renderização

  function renderizar(forcarLayout) {
    const f = lerFiltros();
    const cy = estado.cy;
    const modo = resultadoModo(f);
    if (modo && modo.tipoModo === "impacto") for (const id of modo.nos.keys()) estado.forcados.add(id);
    if (modo && modo.tipoModo === "caminho") for (const id of modo.nos) estado.forcados.add(id);
    if (estado.canvasAberto) for (const id of estado.canvasAberto.nos) if (estado.nosPorId.has(id)) estado.forcados.add(id);
    if (f.layout === "hierarquico" && estado.raizHier == null) estado.raizHier = f.sel || "";
    const chave = chaveLayout(f);
    const mudouChave = estado.chaveLayout != null && estado.chaveLayout !== chave;
    estado.chaveLayout = chave;
    if (!estado.posModo.has(chave)) estado.posModo.set(chave, new Map());
    estado.posicoes = estado.posModo.get(chave);
    const vis = calcularVisiveis(f);
    const visao = construirVisao(f, vis);
    estado.ultima = { f, vis, visao };
    // posições antes da troca de chave, para animar a transição de layout (D12)
    const antes = mudouChave ? new Map(cy.nodes(":childless").map((n) => [n.id(), { ...n.position() }])) : null;
    sincronizar(visao);
    if (mudouChave) {
      // volta exatamente às posições em cache desta chave (ida e volta entre layouts e agrupamentos)
      cy.batch(() => cy.nodes(":childless").forEach((n) => { const p = estado.posicoes.get(n.id()); if (p) n.position({ ...p }); }));
    }
    const primeira = executarLayout(forcarLayout, visao);
    estado.ajustados = estado.ajustados || new Set();
    const ajustar = (primeira && !estado.ajustados.has(chave)) || (forcarLayout && cy.nodes().length > 0);
    if (ajustar) {
      // no celular, o ajuste desconta a barra inferior e, na primeira vez, não deixa o grafo ilegível
      if (KG.movel && KG.movel.ativo()) KG.movel.enquadrar(cy.elements(), { legivel: !estado.ajustados.size, animar: false });
      else cy.fit(cy.elements(), 30);
      estado.ajustados.add(chave);
    }
    if (antes && !KG.movimento.reduzido() && cy.nodes().length <= MUITOS) {
      const alvo = cy.nodes(":childless").filter((n) => antes.has(n.id()));
      const destino = new Map(alvo.map((n) => [n.id(), { ...n.position() }]));
      cy.batch(() => alvo.forEach((n) => n.position(antes.get(n.id()))));
      KG.movimento.animar(alvo, { position: (n) => destino.get(n.id()) }, 500);
    }
    $("#contagem").textContent =
      `${visao.ids.length} de ${estado.grafo.nos.length} nós · ${visao.arestas.length} de ${estado.grafo.arestas.length} relações`;
    const aviso = $("#aviso");
    if (vis.cortado) {
      aviso.hidden = false;
      aviso.textContent = `${vis.total} nós atendem aos filtros; exibindo os ${f.limite} de maior grau. ` +
        "Refine com filtros ou com a busca para ver o restante.";
    } else {
      aviso.hidden = true;
    }
    cy.elements().unselect();
    const selOk = f.sel && cy.getElementById(f.sel).length;
    if (selOk) cy.getElementById(f.sel).select();
    aplicarClasses(f);
    KG.atualizarRotulos(true);
    KG.atualizarInterface(f);
    const centralizar = !!estado.centralizarProx;
    estado.centralizarProx = false;
    if (f.sel && (estado.nosPorId.has(f.sel) || selOk)) {
      selecionar(f.sel, centralizar, { renderizado: true });
    } else if (f.sel && estado.grafo.arestas.some((a) => a.id === f.sel)) {
      selecionar(f.sel, centralizar, { renderizado: true });
    } else {
      mostrarPainelVazio();
    }
    if (KG.movel) KG.movel.aposRenderizar();
  }

  // ---------------------------------------------------------------- seleção

  function reescrever(mod) {
    const f = lerFiltros();
    mod(f);
    escreverFiltros(f);
    return f;
  }

  function selecionar(id, centralizar, opcoes) {
    const o = opcoes || {};
    const cy = estado.cy;
    let f = lerFiltros();
    let el = cy.getElementById(id);
    if (!el.length && estado.nosPorId.has(id) && !o.renderizado) {
      const m = KG.motivoOculto(id, f);
      f = reescrever((x) => {
        x.sel = id;
        if (!o.manterModo) x.modo = "foco";
        if (m && m.tipo === "hub") {
          x.recolhidos = x.recolhidos.filter((h) => h !== m.id);
          if (!x.expandidos.includes(m.id)) x.expandidos.push(m.id);
        } else if (m && m.tipo === "grupo") {
          x.gcol = x.gcol.filter((g) => g !== m.id);
        }
      });
      if (!m || (m.tipo !== "hub" && m.tipo !== "grupo")) {
        estado.forcados.add(id);
        for (const a of estado.arestasPorNo.get(id)) estado.forcados.add(a.origem === id ? a.destino : a.origem);
      }
      estado.centralizarProx = !!centralizar;
      renderizar(false);
      return;
    }
    if (!o.manterModo && f.modo !== "foco" && !o.renderizado) {
      f = reescrever((x) => { x.modo = "foco"; });
    }
    if (f.sel !== id && !o.manterModo) { f = reescrever((x) => { x.sel = id; }); }
    el = cy.getElementById(id);
    cy.elements().unselect();
    if (el.length) {
      el.select();
      aplicarClasses(f);
      KG.atualizarRotulos(true);
      KG.atualizarLegenda(f);
      if (centralizar) {
        // no celular, o elemento vai para o centro da área livre (acima da prévia ou da folha em meia altura)
        if (KG.movel && KG.movel.ativo()) requestAnimationFrame(() => KG.movel.centralizarNaArea(el));
        else irPara(el);
      }
      if (!o.renderizado && f.modo === "foco" && el.isNode()) pulsoFoco(el);
      KG.atualizarModos(f);
      KG.atualizarStatus(f);
      if (KG.toolbar) KG.toolbar.atualizar();
    }
    const no = estado.nosPorId.get(id);
    if (KG.espaco) KG.espaco.aoSelecionar();
    if (KG.movel) KG.movel.atualizarPrevia();
    if (no) mostrarNo(no);
    else if (el.length && el.hasClass("agregada")) KG.mostrarAgregada(el);
    else if (estado.grupoInfo.has(id)) KG.mostrarGrupo(id);
    else {
      const a = estado.grafo.arestas.find((x) => x.id === id);
      if (a) mostrarAresta(a);
    }
  }

  // ---------------------------------------------------------------- câmera (D10)

  /** Leva a câmera até os elementos, com transição suave (instantânea com movimento reduzido). */
  function irPara(eles, opcoes) {
    const o = opcoes || {};
    const cy = estado.cy;
    if (!eles || !eles.length) return;
    cy.stop(true, false);
    const zoom = o.fit ? null : Math.max(cy.zoom(), o.zoomMin == null ? 1.1 : o.zoomMin);
    if (KG.movimento.reduzido()) {
      if (o.fit) cy.fit(eles, o.padding || 70);
      else { cy.zoom(zoom); cy.center(eles); }
      return;
    }
    const alvo = o.fit ? { fit: { eles, padding: o.padding || 70 } } : { center: { eles }, zoom };
    cy.animate(alvo, { duration: 350, easing: "ease-in-out-cubic" });
  }

  /** Centraliza num ponto do modelo sem mudar o zoom (minimap). */
  function centralizarEm(p) {
    const cy = estado.cy;
    cy.stop(true, false);
    const z = cy.zoom();
    cy.pan({ x: cy.width() / 2 - p.x * z, y: cy.height() / 2 - p.y * z });
  }

  /** Duplo clique ou atalho "f": seleciona e entra no foco, com pulso nas conexões (sem mover nós nem zoom). */
  function focar(id) {
    reescrever((x) => { x.modo = "foco"; });
    selecionar(id, false);
  }

  function pulsoFoco(el) {
    if (!el || !el.length || !el.isNode() || estado.cy.nodes().length > MUITOS) return;
    KG.movimento.pulso(el.connectedEdges(), "underlay-opacity", 0.6, 450, 0);
  }

  function limparSelecao() {
    estado.cy.elements().unselect();
    const f = reescrever((x) => { x.sel = ""; x.modo = "foco"; });
    aplicarClasses(f);
    KG.atualizarRotulos(true);
    KG.atualizarInterface(f);
    mostrarPainelVazio();
    if (KG.movel) KG.movel.atualizarPrevia();
  }

  // ---------------------------------------------------------------- expansão e recolhimento animados (D17)

  const LIMITE_ANIMACAO = 150;

  /**
   * Aplica uma mudança que expande ou recolhe um subgrafo, animando os nós que entram a partir de `origem`
   * (ou que saem até ela). As posições finais são as do cache, idênticas às do caminho sem animação.
   */
  function comAnimacaoDeSubgrafo(origem, saindo, aplicar) {
    const cy = estado.cy;
    const pode = !KG.movimento.reduzido() && origem && saindo.length <= LIMITE_ANIMACAO;
    if (pode && saindo.length) {
      const cache = new Map(saindo.map((n) => [n.id(), { ...(estado.posicoes.get(n.id()) || n.position()) }]));
      KG.movimento.animar(saindo, { position: origem }, 280).then(() => {
        for (const [id, p] of cache) estado.posicoes.set(id, p);
        aplicar();
      });
      return;
    }
    const antes = new Set(cy.nodes().map((n) => n.id()));
    aplicar();
    if (!pode) return;
    const novos = cy.nodes(":childless").filter((n) => !antes.has(n.id()));
    if (!novos.length || novos.length > LIMITE_ANIMACAO) return;
    const destino = new Map(novos.map((n) => [n.id(), { ...n.position() }]));
    cy.batch(() => novos.forEach((n) => n.position({ ...origem })));
    KG.movimento.animar(novos, { position: (n) => destino.get(n.id()) }, 320);
  }

  function alternarHub(id) {
    const info = estado.hubInfo.get(id);
    if (!info) return;
    const cy = estado.cy;
    const hub = cy.getElementById(id);
    const origem = hub.length ? { ...hub.position() } : null;
    const folhas = !info.colapsado && hub.length ? hub.neighborhood("node").filter((n) => !n.isParent() && n.degree(false) === 1) : cy.collection();
    comAnimacaoDeSubgrafo(origem, folhas, () => {
      const f = reescrever((x) => {
        if (info.colapsado) {
          x.recolhidos = x.recolhidos.filter((h) => h !== id);
          if (!x.expandidos.includes(id)) x.expandidos.push(id);
        } else {
          x.expandidos = x.expandidos.filter((h) => h !== id);
          if (!x.recolhidos.includes(id)) x.recolhidos.push(id);
        }
      });
      renderizar(false);
      if (f.sel) selecionar(f.sel, false, { renderizado: true });
    });
  }

  Object.assign(KG, { criarCy, renderizar, selecionar, limparSelecao, alternarHub, aplicarClasses, resultadoModo, reescrever, hash32,
    reestilizar, retematizar, focar, chaveLayout, comAnimacaoDeSubgrafo, camera: { irPara, centralizarEm } });
})();
