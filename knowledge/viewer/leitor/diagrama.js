/* Diagramas em SVG com layout automático (spec conhecimento-canvas/padroes-visuais, "Diagrama com layout automático" e
 * "Interações locais e alternativa textual"). Usado pelo bloco `diagrama`, pelo recorte do grafo e pelos padrões em
 * forma de grafo. A fonte nunca diminui: o que não cabe rola dentro de uma região nomeada. */
(function () {
  "use strict";
  const KGC = window.KGC;
  const { el, anunciar } = KGC;
  const NS = "http://www.w3.org/2000/svg";
  const NOME_PROC = { verificado: "verificado", inferido: "inferido", hipotetico: "hipotético" };
  const svg = (tag, attrs, ...filhos) => {
    const e = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs || {})) if (v != null && v !== false) e.setAttribute(k, String(v));
    for (const f of filhos.flat()) if (f != null) e.append(f instanceof Node ? f : document.createTextNode(String(f)));
    return e;
  };
  KGC.svg = svg;
  KGC.NOME_PROC = NOME_PROC;

  let medidor = null;
  function medir(texto, peso) {
    if (!medidor) medidor = document.createElement("canvas").getContext("2d");
    const fonte = getComputedStyle(document.body).fontFamily;
    medidor.font = `${peso || 500} 14px ${fonte}`;
    return medidor.measureText(texto).width;
  }
  KGC.medirTexto = medir;

  /** Quebra o rótulo em até 3 linhas de no máximo `max` px, por palavras; a última leva reticências se faltar espaço. */
  function quebrar(texto, max) {
    const palavras = String(texto).split(/\s+/);
    const linhas = [];
    let atual = "";
    for (const p of palavras) {
      const t = atual ? atual + " " + p : p;
      if (medir(t) <= max || !atual) atual = t; else { linhas.push(atual); atual = p; }
    }
    if (atual) linhas.push(atual);
    if (linhas.length > 3) { linhas.length = 3; linhas[2] = linhas[2].replace(/\s*\S*$/, "") + "…"; }
    return linhas;
  }

  /* Rótulo de aresta (12px, peso 400): quebra em até 3 linhas de no máximo ROT_MAX px, para a caixa sempre caber o
   * texto e o layout saber o tamanho real; a última linha leva reticências se faltar espaço. */
  const ROT_MAX = 180, ROT_LINHA = 15;
  const medirRotulo = (t) => medir(t, 400) * 0.86;
  function quebrarRotulo(texto) {
    const linhas = [];
    let atual = "";
    for (const p of String(texto).split(/\s+/)) {
      const t = atual ? atual + " " + p : p;
      if (medirRotulo(t) <= ROT_MAX || !atual) atual = t; else { linhas.push(atual); atual = p; }
    }
    if (atual) linhas.push(atual);
    if (linhas.length > 3) { linhas.length = 3; linhas[2] = linhas[2] + "…"; }
    // palavra única maior que o limite: corta com reticências
    const cabe = (l) => { while (l.length > 1 && medirRotulo(l) > ROT_MAX) l = l.slice(0, -2) + "…"; return l; };
    const ls = linhas.map(cabe);
    const largura = Math.ceil(Math.max(...ls.map(medirRotulo)) + 12);
    return { linhas: ls, largura, altura: ls.length * ROT_LINHA + 5 };
  }

  function seloProc(proc) {
    return proc ? el("span", { class: "selo-proc proc-" + proc }, NOME_PROC[proc]) : null;
  }
  KGC.seloProc = seloProc;

  /**
   * @param {{id, nos: {id, rotulo, natureza?, classe?, procedencia?, no?, selo?, detalhes?, importancia?, grupo?}[],
   *          arestas: {id, de, para, rotulo?, procedencia?, classe?, detalhes?}[], direcao?, distribuicao?, titulo?,
   *          linkGrafo?: boolean, rotuloLista?: string}} d
   */
  function desenhar(d, ctx) {
    const wrap = el("div", { class: "diagrama", "data-diagrama": d.id });
    const barra = el("div", { class: "dg-barra", role: "toolbar", "aria-label": "Controles do diagrama" });
    const regiao = el("div", { class: "dg-regiao", role: "region", tabindex: "0", "aria-label": (d.titulo || "Diagrama") + " (role para ver tudo)" });
    const info = el("p", { class: "dg-info", "aria-live": "polite" });
    wrap.append(barra, regiao, info);
    const api = { wrap, d, zoom: 1, selecionado: null };
    wrap._diagrama = api;

    const botao = (rotulo, texto, fn, classe) => { const b = el("button", { type: "button", "aria-label": rotulo, title: rotulo, class: classe }, texto); b.addEventListener("click", fn); barra.append(b); return b; };
    botao("Aproximar", "+", () => definirZoom(api.zoom * 1.25));
    botao("Afastar", "−", () => definirZoom(api.zoom / 1.25));
    botao("Ajustar à largura", "Ajustar", () => definirZoom(zoomAjustado()));
    botao("Tamanho real", "100%", () => definirZoom(1), "dg-100");
    const bTela = botao("Tela cheia", "Tela cheia", () => alternarTela());
    const compacto = () => document.documentElement.classList.contains("compacto");
    const dica = el("p", { class: "dg-dica" }, "Pince para ampliar · toque duplo: ajustar ou 100%");
    barra.after(dica);

    /** Zoom que cabe na largura (ou, em tela cheia, na tela inteira), sem passar de 100% nem ficar ilegível. */
    function zoomAjustado(naTela) {
      if (!api.layout) return 1;
      const L = api.layout;
      const w = (regiao.clientWidth || wrap.clientWidth) - 4;
      const h = naTela ? regiao.clientHeight - 4 : Infinity;
      return Math.max(0.55, Math.min(1, w / L.largura, h / L.altura));
    }

    /* Tela cheia: no desktop, a API do navegador; no celular (o Safari do iPhone não põe um elemento qualquer em tela
     * cheia), uma camada própria por cima do leitor, com Fechar, o diagrama ajustado à tela e o cabeçalho da folha recolhido. */
    let zoomAntes = null;
    function alternarTela() {
      const ativo = document.fullscreenElement === wrap || wrap.classList.contains("tela-cheia");
      if (ativo) {
        if (document.fullscreenElement) document.exitFullscreen();
        sairCamada();
      } else if (wrap.requestFullscreen && !compacto()) {
        wrap.requestFullscreen().catch(() => entrarCamada());
      } else entrarCamada();
      bTela.setAttribute("aria-pressed", String(!ativo));
    }
    function entrarCamada() {
      zoomAntes = api.zoom;
      wrap.classList.add("tela-cheia");
      document.documentElement.classList.add("dg-tela-cheia");
      wrap.setAttribute("role", "dialog");
      wrap.setAttribute("aria-modal", "true");
      wrap.setAttribute("aria-label", (d.titulo || "Diagrama") + " em tela cheia");
      bTela.textContent = "Fechar";
      bTela.setAttribute("aria-label", "Fechar a tela cheia");
      if (KGC.avisarBarras) KGC.avisarBarras(true);
      requestAnimationFrame(() => requestAnimationFrame(() => { definirZoom(zoomAjustado(true)); regiao.scrollTo(0, 0); bTela.focus(); }));
      document.addEventListener("keydown", escCamada);
    }
    function sairCamada() {
      if (!wrap.classList.contains("tela-cheia")) return;
      wrap.classList.remove("tela-cheia");
      document.documentElement.classList.remove("dg-tela-cheia");
      wrap.removeAttribute("role"); wrap.removeAttribute("aria-modal"); wrap.removeAttribute("aria-label");
      bTela.textContent = "Tela cheia";
      bTela.setAttribute("aria-label", "Tela cheia");
      bTela.setAttribute("aria-pressed", "false");
      document.removeEventListener("keydown", escCamada);
      if (zoomAntes != null) definirZoom(zoomAntes);
      zoomAntes = null;
      if (KGC.avisarBarras) KGC.avisarBarras(false);
      bTela.focus();
    }
    function escCamada(e) { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); sairCamada(); } }
    api.sairTelaCheia = sairCamada;

    /* Gestos no toque: pinça amplia em torno dos dedos, toque duplo alterna ajustar/100%. Arrastar com um dedo é a
     * rolagem nativa (lateral na região; vertical segue para a página, pois a região não rola na vertical fora da tela cheia). */
    let pinca = null, ultimoToque = 0;
    const dist = (t) => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
    regiao.addEventListener("touchstart", (e) => {
      if (e.touches.length !== 2 || !api.layout) return;
      const r = regiao.getBoundingClientRect();
      const mx = (e.touches[0].clientX + e.touches[1].clientX) / 2 - r.left, my = (e.touches[0].clientY + e.touches[1].clientY) / 2 - r.top;
      pinca = { d0: dist(e.touches), z0: api.zoom, fx: (regiao.scrollLeft + mx) / api.zoom, fy: (regiao.scrollTop + my) / api.zoom, mx, my };
    }, { passive: true });
    regiao.addEventListener("touchmove", (e) => {
      if (!pinca || e.touches.length !== 2) return;
      e.preventDefault();
      definirZoom(pinca.z0 * dist(e.touches) / pinca.d0);
      regiao.scrollLeft = pinca.fx * api.zoom - pinca.mx;
      regiao.scrollTop = pinca.fy * api.zoom - pinca.my;
    }, { passive: false });
    regiao.addEventListener("touchend", (e) => {
      if (pinca) { if (e.touches.length < 2) pinca = null; ultimoToque = 0; return; }
      if (e.touches.length || e.changedTouches.length !== 1) return;
      const agora = Date.now();
      if (agora - ultimoToque < 300) {
        ultimoToque = 0;
        const ajuste = zoomAjustado(wrap.classList.contains("tela-cheia"));
        definirZoom(Math.abs(api.zoom - ajuste) < 0.02 ? 1 : ajuste);
        anunciar(Math.abs(api.zoom - 1) < 0.02 ? "Diagrama em tamanho real" : "Diagrama ajustado");
      } else ultimoToque = agora;
    });
    regiao.addEventListener("touchcancel", () => { pinca = null; });

    function definirZoom(z) {
      api.zoom = Math.max(0.3, Math.min(3, z));
      aplicarVista();
    }

    /* Vista do roteiro (câmera): {x, y, w, h} em unidades do layout e {largura, altura} em px no zoom em que foi
     * calculada; null = diagrama completo. O zoom manual multiplica a vista atual. */
    function aplicarVista() {
      if (!api.el) return;
      const L = api.layout, v = api.vista;
      const f = v ? api.zoom / (v.zoomBase || 1) : api.zoom;
      api.el.setAttribute("viewBox", v ? `${v.x} ${v.y} ${v.w} ${v.h}` : `0 0 ${L.largura} ${L.altura}`);
      api.el.setAttribute("width", Math.round((v ? v.largura : L.largura) * f));
      api.el.setAttribute("height", Math.round((v ? v.altura : L.altura) * f));
    }
    api.definirVista = (v) => { api.vista = v ? { ...v, zoomBase: v.zoomBase || api.zoom } : null; aplicarVista(); };
    api.regiao = regiao;

    function desenharSvg() {
      const largura = regiao.clientWidth || wrap.clientWidth || 800;
      const direcao = (d.direcao || "LR") === "LR" && largura < 640 ? "TB" : (d.direcao || "LR");
      api.direcao = direcao;
      const nos = d.nos.map((n) => {
        const max = 196;
        const linhas = quebrar(n.rotulo, max);
        const sub = [n.natureza, n.procedencia ? NOME_PROC[n.procedencia] : null, n.selo].filter(Boolean).join(" · ");
        const w = Math.max(96, Math.min(220, Math.max(...linhas.map((l) => medir(l)), sub ? medir(sub, 400) * 0.86 : 0) + 28));
        return { ...n, linhas, sub, largura: Math.ceil(w), altura: 20 + linhas.length * 18 + (sub ? 16 : 0) };
      });
      const textoRotulo = (a) => [a.rotulo, a.procedencia && a.procedencia !== "verificado" ? "(" + NOME_PROC[a.procedencia] + ")" : null].filter(Boolean).join(" ");
      // cada vão entre camadas cresce até caber o rótulo das arestas que o cruzam (ver KGC.layout)
      const rotulos = d.arestas.map((a) => { const t = textoRotulo(a); return t ? quebrarRotulo(t) : null; });
      const temRotulo = rotulos.some(Boolean);
      const L = KGC.layout({ nos, arestas: d.arestas, direcao, distribuicao: d.distribuicao, rotulos,
        espacoCamada: direcao === "LR" ? 64 : 56, espacoNo: temRotulo ? (direcao === "TB" ? 40 : 32) : 24 });
      api.layout = L;
      const s = svg("svg", { class: "dg-svg", viewBox: `0 0 ${L.largura} ${L.altura}`, role: "group",
        "aria-label": `${d.titulo || "Diagrama"}: ${nos.length} elementos e ${d.arestas.length} conexões; a lista textual vem a seguir` });
      const mid = "seta-" + d.id;
      s.append(svg("defs", null, svg("marker", { id: mid, viewBox: "0 0 10 10", refX: 9, refY: 5, markerWidth: 7, markerHeight: 7, orient: "auto-start-reverse" },
        svg("path", { d: "M 0 0 L 10 5 L 0 10 z", class: "dg-ponta" }))));
      for (const f of L.faixas) {
        s.append(svg("g", { class: "dg-faixa" }, svg("rect", { x: f.x, y: f.y, width: f.largura, height: f.altura, rx: 8 }),
          svg("text", { x: f.x + 8, y: f.y + 16, class: "dg-faixa-rotulo" }, f.grupo)));
      }
      const gA = svg("g", { class: "dg-arestas" });
      const gR = svg("g", { class: "dg-rotulos" });
      api.arestasEl = new Map();
      // rótulos fora de cima dos nós, uns dos outros e das demais arestas
      const posRotulos = KGC.posicionarRotulos(L, rotulos, { direcao });
      L.arestas.forEach((r, k) => {
        const a = d.arestas[k];
        const path = svg("path", { d: r.d, class: ["dg-aresta", a.classe, a.procedencia ? "proc-" + a.procedencia : ""].filter(Boolean).join(" "),
          "marker-end": `url(#${mid})`, "data-aresta": a.id, "data-de": a.de, "data-para": a.para });
        gA.append(path);
        let rot = null;
        const q = rotulos[k];
        if (q) {
          const pr = posRotulos[k] || r.rotulo;
          const topo = -q.altura / 2;
          rot = svg("g", { class: "dg-rotulo", "data-aresta": a.id, transform: `translate(${pr.x} ${pr.y})` },
            svg("title", null, textoRotulo(a)),
            svg("rect", { x: -q.largura / 2, y: topo, width: q.largura, height: q.altura, rx: 4 }),
            svg("text", { "text-anchor": "middle" }, q.linhas.map((l, i) => svg("tspan", { x: 0, y: topo + 14 + i * ROT_LINHA }, l))));
          gR.append(rot);
        }
        api.arestasEl.set(a.id, { path, rot, a });
      });
      const gN = svg("g", { class: "dg-nos" });
      api.nosEl = new Map();
      for (const n of nos) {
        const p = L.posicoes[n.id];
        const g = svg("g", { class: ["dg-no", n.classe, n.importancia === "primaria" ? "primario" : "", n.procedencia ? "proc-" + n.procedencia : ""].filter(Boolean).join(" "),
          transform: `translate(${p.x} ${p.y})`, tabindex: "0", role: "button", "data-no": n.id,
          "aria-label": `${n.rotulo}${n.sub ? " (" + n.sub + ")" : ""}` });
        g.append(svg("rect", { width: n.largura, height: n.altura, rx: n.forma === "pilula" ? n.altura / 2 : 8, class: "dg-caixa" }));
        n.linhas.forEach((l, i) => g.append(svg("text", { x: n.largura / 2, y: 22 + i * 18, "text-anchor": "middle", class: "dg-texto" }, l)));
        if (n.sub) g.append(svg("text", { x: n.largura / 2, y: 22 + n.linhas.length * 18, "text-anchor": "middle", class: "dg-sub" }, n.sub));
        g.append(svg("text", { x: n.largura - 4, y: -5, "text-anchor": "end", class: "dg-estado" })); // acima da caixa: não cobre o rótulo
        g.addEventListener("click", (e) => { e.stopPropagation(); selecionar(n.id); });
        g.addEventListener("keydown", (e) => {
          if (e.key === "Enter" || e.key === " ") { e.preventDefault(); selecionar(n.id); }
          if (e.key === "Escape") selecionar(null);
        });
        gN.append(g);
        api.nosEl.set(n.id, { g, n });
      }
      s.append(gA, gN, gR);
      s.addEventListener("click", () => selecionar(null));
      regiao.replaceChildren(s);
      api.el = s;
      api.vista = null; // o layout mudou: o roteiro recalcula a câmera a partir da nova geometria
      // celular: abre o diagrama inteiro na largura (o que não cabe nem a 50% rola de lado)
      if (!api.desenhado && compacto()) api.zoom = zoomAjustado();
      api.desenhado = true;
      definirZoom(api.zoom);
      if (api.selecionado) selecionar(api.selecionado, true);
      if (api.estadoRoteiro && KGC.aplicarRoteiro) KGC.aplicarRoteiro(api, api.blocoRoteiro, api.estadoRoteiro);
    }

    function selecionar(id, silencioso) {
      if (id && api.selecionado === id && !silencioso) id = null;
      api.selecionado = id;
      const ligados = new Set(id ? [id] : []);
      for (const { path, rot, a } of api.arestasEl.values()) {
        const on = id && (a.de === id || a.para === id);
        if (on) { ligados.add(a.de); ligados.add(a.para); }
        path.classList.toggle("conectada", !!on);
        path.classList.toggle("atenuada", !!id && !on);
        if (rot) rot.classList.toggle("atenuada", !!id && !on);
      }
      for (const [nid, { g }] of api.nosEl) {
        g.classList.toggle("selecionado", nid === id);
        g.classList.toggle("atenuada", !!id && !ligados.has(nid));
        g.setAttribute("aria-pressed", String(nid === id));
      }
      info.replaceChildren();
      if (!id) return;
      const { n } = api.nosEl.get(id);
      const k = [...api.arestasEl.values()].filter(({ a }) => a.de === id || a.para === id).length;
      info.append(el("strong", null, n.rotulo), ` — ${k} ${k === 1 ? "conexão" : "conexões"}`,
        n.detalhes ? el("span", null, ". " + n.detalhes) : null,
        n.no ? el("span", null, " · ", el("a", { href: "index.html#sel=" + encodeURIComponent(n.no) }, "abrir no grafo")) : null);
      if (!silencioso) anunciar(`${n.rotulo}: ${k} ${k === 1 ? "conexão" : "conexões"}`);
      if (!silencioso && n.no && KGC.focarNoGrafo) KGC.focarNoGrafo(n.no);
    }
    api.selecionar = selecionar;

    const rotuloDe = new Map(d.nos.map((n) => [n.id, n.rotulo]));
    const lista = el("details", { class: "dg-lista" }, el("summary", null, d.rotuloLista || "Lista de elementos e conexões"),
      el("ul", null, d.nos.map((n) => {
        const saem = d.arestas.filter((a) => a.de === n.id);
        return el("li", null, el("strong", null, n.rotulo),
          n.natureza ? ` (${n.natureza})` : "", n.selo ? ` — ${n.selo}` : "", n.procedencia ? " — " : "", seloProc(n.procedencia),
          n.detalhes ? el("div", null, n.detalhes) : null,
          n.no ? el("div", null, KGC.linkNo(n.no, ctx && ctx.grafo ? ctx.grafo.nos.get(n.no) : null, ctx && ctx.agora)) : null,
          saem.length ? el("ul", null, saem.map((a) => el("li", null, `→ ${rotuloDe.get(a.para)}`, a.rotulo ? `: ${a.rotulo}` : "",
            a.procedencia ? " — " : "", seloProc(a.procedencia)))) : null);
      })));
    wrap.append(lista);

    let ultimaLargura = 0, espera = null;
    const ro = new ResizeObserver(() => {
      const w = regiao.clientWidth;
      if (Math.abs(w - ultimaLargura) < 2) return;
      const cruzou = (w < 640) !== (ultimaLargura < 640);
      ultimaLargura = w;
      clearTimeout(espera);
      if (!api.el || cruzou) espera = setTimeout(desenharSvg, api.el ? 120 : 0);
      else if (api.aoRedimensionar) { espera = setTimeout(() => api.aoRedimensionar(), 120); }
    });
    ro.observe(regiao);
    requestAnimationFrame(() => { if (!api.el) { ultimaLargura = regiao.clientWidth; desenharSvg(); } });
    api.redesenhar = desenharSvg;
    return wrap;
  }
  KGC.desenharDiagrama = desenhar;

  KGC.renderers.diagrama = (b, ctx) => desenhar({
    id: b.id, titulo: b.titulo, direcao: b.direcao, distribuicao: b.distribuicao,
    nos: b.nos.map((n) => ({ ...n })),
    arestas: (b.arestas || []).map((a) => ({ ...a, id: a.id || `${a.de}->${a.para}` })),
  }, ctx);

  KGC.desenharRecorte = (b, r, g, ctx) => {
    const nos = r.ids.map((id) => {
      const no = g.nos.get(id);
      const st = KGC.statusNo(no, ctx.agora);
      return { id, rotulo: no ? no.titulo : id, natureza: no ? no.tipo : "ausente", no: no ? id : null,
        classe: "st-" + st + (r.citados.has(id) ? " citado" : ""), selo: st === "ativo" ? null : st, detalhes: no ? no.resumo : "nó ausente do grafo" };
    });
    const arestas = r.arestas.map((a) => ({ id: a.id, de: a.origem, para: a.destino, rotulo: a.tipo, detalhes: a.descricao,
      classe: "st-" + KGC.statusNo(a, ctx.agora) }));
    const wrap = desenhar({ id: b.id, titulo: b.titulo || "Recorte do grafo", nos, arestas, direcao: "LR", rotuloLista: "Nós e relações do grafo" }, ctx);
    wrap.prepend(el("div", { class: "ligados" }, r.ids.map((id) => KGC.linkNo(id, g.nos.get(id), ctx.agora))));
    return wrap;
  };
})();
