/* Rótulos inteligentes e dicas (design.md D4). */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, estado, B } = KG;

  const FONTE = 10; // igual ao font-size dos nós em render.js
  const LARG_MAX = 120; // largura máxima do rótulo, em px do modelo
  const CELULA = 64;
  const LIMITE_SOBREPOSICAO = 0.05;
  const ZOOM_ROTULO_GERAL = 0.9; // abaixo disso só rótulos sob demanda (seleção, hover, vizinhos, busca) e hubs
  const GRAU_HUB_ROTULO = 10;
  const LIMITE_CANDIDATOS = 1500;
  const FAMILIA = () => KG.familiaFonte();

  let ctx = null;
  const cacheMedida = new Map();

  function medir(texto) {
    if (cacheMedida.has(texto)) return cacheMedida.get(texto);
    if (!ctx) ctx = document.createElement("canvas").getContext("2d");
    ctx.font = `${FONTE}px ${FAMILIA()}`;
    const w = ctx.measureText(texto).width;
    if (cacheMedida.size > 20000) cacheMedida.clear();
    cacheMedida.set(texto, w);
    return w;
  }

  /** Encurta com reticências na fronteira de palavra quando houver espaço para ao menos uma palavra inteira. */
  function rotuloCurto(texto) {
    if (medir(texto) <= LARG_MAX) return texto;
    const palavras = texto.split(/\s+/);
    let atual = "";
    for (const p of palavras) {
      const t = atual ? atual + " " + p : p;
      if (medir(t + "…") > LARG_MAX) break;
      atual = t;
    }
    if (atual) return atual + "…";
    let s = texto;
    while (s.length > 1 && medir(s + "…") > LARG_MAX) s = s.slice(0, -1);
    return s + "…";
  }

  function prioridade(n, f) {
    if (n.selected()) return 0;
    if (estado.hover === n.id()) return 1;
    if (n.hasClass("busca-hit")) return 2;
    if (n.hasClass("viz-saida") || n.hasClass("viz-entrada") || n.hasClass("impacto-direto") ||
        n.hasClass("impacto-transitivo") || n.hasClass("caminho") || n.hasClass("grupo-colapsado") ||
        n.hasClass("mud-criado") || n.hasClass("mud-alterado") || n.hasClass("mud-revalidado")) return 3;
    return 4;
  }

  /** Caixa de tela do rótulo de um nó (abaixo do nó). */
  function caixa(n, zoom) {
    const rp = n.renderedPosition();
    const r = (n.renderedHeight() || 0) / 2;
    // caixa medida no Cytoscape: texto + pílula (padding 2) + expansão; começa rente à borda do nó
    const w = (Math.min(medir(n.data("rotulo") || ""), LARG_MAX) + 12) * zoom;
    const h = (FONTE + 9) * zoom;
    return { x1: rp.x - w / 2, x2: rp.x + w / 2, y1: rp.y + r - zoom, y2: rp.y + r - zoom + h, w, h };
  }

  function sobreposicao(a, b) {
    const iw = Math.min(a.x2, b.x2) - Math.max(a.x1, b.x1);
    const ih = Math.min(a.y2, b.y2) - Math.max(a.y1, b.y1);
    if (iw <= 0 || ih <= 0) return 0;
    return (iw * ih) / Math.max(1, Math.min(a.w * a.h, b.w * b.h));
  }

  /** Decide quais rótulos ficam visíveis. Devolve { mostrar: [{id, caixa}], ocultar: Set }. */
  function calcular() {
    const cy = estado.cy;
    const zoom = cy.zoom();
    const ext = cy.extent();
    const cand = [];
    const foraDaTela = [];
    cy.nodes(":childless").forEach((n) => {
      const p = n.position();
      if (p.x < ext.x1 - 40 || p.x > ext.x2 + 40 || p.y < ext.y1 - 40 || p.y > ext.y2 + 40) { foraDaTela.push(n); return; }
      cand.push({ n, pr: prioridade(n), g: estado.grau.get(n.id()) || 0 });
    });
    cand.sort((a, b) => a.pr - b.pr || b.g - a.g || (a.n.id() < b.n.id() ? -1 : 1));
    const aceitos = [];
    const ocultar = new Set();
    const grade = new Map();
    // fora da tela: sem rótulo (exceto o selecionado), para não reaparecerem sem checagem de colisão
    for (const n of foraDaTela) if (!n.selected()) ocultar.add(n.id());
    const legivel = zoom * FONTE >= 6;
    const registrar = (item) => {
      const x0 = Math.floor(item.x1 / CELULA), x1 = Math.floor(item.x2 / CELULA);
      const y0 = Math.floor(item.y1 / CELULA), y1 = Math.floor(item.y2 / CELULA);
      for (let gx = x0; gx <= x1; gx++) for (let gy = y0; gy <= y1; gy++) {
        const k = gx + "," + gy;
        if (!grade.has(k)) grade.set(k, []);
        grade.get(k).push(item);
      }
    };
    // corpos dos nós ocupam espaço: um rótulo nunca cobre o ícone de outro nó
    for (const c of cand) {
      const rp = c.n.renderedPosition();
      const r = (c.n.renderedHeight() || 0) / 2;
      registrar({ corpo: c.n.id(), x1: rp.x - r, x2: rp.x + r, y1: rp.y - r, y2: rp.y + r, w: 2 * r, h: 2 * r });
    }
    let n = 0;
    for (const c of cand) {
      const id = c.n.id();
      if (c.pr > 1 && (zoom * FONTE < (c.g >= GRAU_HUB_ROTULO ? 3.5 : 6))) { ocultar.add(id); continue; }
      // sob demanda: com pouco zoom, nós comuns ficam sem rótulo (aparecem no hover, seleção, vizinhança ou ao aproximar)
      if (c.pr > 3 && zoom < ZOOM_ROTULO_GERAL && c.g < GRAU_HUB_ROTULO) { ocultar.add(id); continue; }
      if (++n > LIMITE_CANDIDATOS) { ocultar.add(id); continue; }
      const cx = caixa(c.n, zoom);
      const x0 = Math.floor(cx.x1 / CELULA), x1 = Math.floor(cx.x2 / CELULA);
      const y0 = Math.floor(cx.y1 / CELULA), y1 = Math.floor(cx.y2 / CELULA);
      let colide = false;
      if (c.pr > 0) {
        for (let gx = x0; gx <= x1 && !colide; gx++) {
          for (let gy = y0; gy <= y1 && !colide; gy++) {
            for (const o of grade.get(gx + "," + gy) || []) {
              if (o.corpo === id) continue;
              if (sobreposicao(cx, o) > LIMITE_SOBREPOSICAO) { colide = true; break; }
            }
          }
        }
      }
      if (colide) { ocultar.add(id); continue; }
      const item = { id, ...cx };
      aceitos.push(item);
      registrar(item);
    }
    return { aceitos, ocultar };
  }

  function atualizarAgora() {
    const cy = estado.cy;
    if (!cy) return;
    const { aceitos, ocultar } = calcular();
    estado.rotulosAceitos = aceitos;
    cy.batch(() => {
      cy.nodes(".sem-rotulo").forEach((n) => { if (!ocultar.has(n.id())) n.removeClass("sem-rotulo"); });
      for (const id of ocultar) {
        const n = cy.getElementById(id);
        if (n.length && !n.hasClass("sem-rotulo")) n.addClass("sem-rotulo");
      }
      // ícone e selo somem quando o nó fica com menos de 14 px na tela (D3); calculado só com a visão parada
      const z = cy.zoom();
      cy.nodes(":childless").forEach((n) => {
        const pequeno = (n.data("tamanho") || 24) * z < 14;
        if (pequeno !== n.hasClass("sem-icone")) n.toggleClass("sem-icone", pequeno);
      });
      // rótulo de tipo nas arestas: zoom alto, até 200 do viewport por proximidade
      const alvo = new Set();
      if (cy.zoom() >= 1.6) {
        const ext = cy.extent();
        const lista = [];
        cy.edges().forEach((e) => {
          if (e.hasClass("esmaecido") || e.style("display") === "none") return;
          const m = e.midpoint();
          if (!m) return;
          if (m.x >= ext.x1 && m.x <= ext.x2 && m.y >= ext.y1 && m.y <= ext.y2) lista.push(e);
        });
        lista.sort((a, b) => (b.data("prox") || 0) - (a.data("prox") || 0) || (a.id() < b.id() ? -1 : 1));
        for (const e of lista.slice(0, 200)) alvo.add(e.id());
      }
      cy.edges(".rot-tipo").forEach((e) => { if (!alvo.has(e.id())) e.removeClass("rot-tipo"); });
      for (const id of alvo) { const e = cy.getElementById(id); if (!e.hasClass("rot-tipo")) e.addClass("rot-tipo"); }
    });
  }

  let agendado = null;
  function atualizar(imediato) {
    clearTimeout(agendado);
    agendado = setTimeout(atualizarAgora, imediato ? 0 : 120);
  }

  /** Caixas de tela dos rótulos atualmente visíveis (para testes e métricas). */
  function rotulosVisiveis() {
    const cy = estado.cy;
    const { aceitos } = calcular();
    const sem = new Set(cy.nodes(".sem-rotulo").map((n) => n.id()));
    return aceitos.filter((a) => !sem.has(a.id));
  }

  // ---------------------------------------------------------------- hover cards (D15)

  const ATRASO = 300;
  let timer = null;
  let arrastando = false;

  function dica() { return $("#dica"); }

  function esconderDica() {
    clearTimeout(timer);
    timer = null;
    const d = dica();
    if (d && !d.hidden) d.hidden = true;
  }

  /** Cria um elemento com texto literal (nunca innerHTML com dados do grafo). */
  function el(tag, classe, texto) {
    const e = document.createElement(tag);
    if (classe) e.className = classe;
    if (texto != null) e.textContent = texto;
    return e;
  }

  function seloEl(classe, texto, cor) {
    const s = el("span", "selo " + classe);
    if (cor) { const c = el("span", "cor"); c.style.background = cor; s.appendChild(c); }
    s.appendChild(document.createTextNode(texto));
    return s;
  }

  function cartaoNo(n) {
    const frag = document.createDocumentFragment();
    const no = estado.nosPorId.get(n.id());
    if (!no) {
      frag.appendChild(el("strong", "", n.data("titulo") || n.id()));
      if (n.data("grupo")) frag.appendChild(el("div", "", `grupo · ${n.data("n")} nós`));
      return frag;
    }
    const s = KG.saudeNo(no);
    const cab = el("div", "cab");
    const ic = el("span", "ic-tipo");
    ic.style.color = `var(--tipo-${KG.FORMA_TIPO[no.tipo] ? no.tipo : "outro"})`;
    ic.innerHTML = KG.icone(KG.ICONE_TIPO[no.tipo] || "atomo");
    cab.appendChild(ic);
    const tit = el("div");
    tit.appendChild(el("strong", "", no.titulo));
    tit.appendChild(el("div", "", `${no.tipo} · ${s.st}`));
    cab.appendChild(tit);
    frag.appendChild(cab);
    const meta = el("div", "meta");
    meta.appendChild(seloEl("dominio", estado.nomeDominio(B.dominioDe(no)), estado.corDominio(no.dominio)));
    meta.appendChild(seloEl(s.st, s.st));
    meta.appendChild(seloEl("", "nível " + no.ciclo.nivel));
    if (s.critico) meta.appendChild(seloEl("critico", "crítico"));
    else if (s.alto) meta.appendChild(seloEl("", "altamente conectado"));
    const nc = (estado.canvasesPorNo && estado.canvasesPorNo.get(no.id) || []).length;
    if (nc) meta.appendChild(seloEl("canvas", nc === 1 ? "explicado em 1 canvas" : `explicado em ${nc} canvases`));
    frag.appendChild(meta);
    const r = no.resumo || "";
    frag.appendChild(el("p", "resumo", r.length > 160 ? r.slice(0, 159).trimEnd() + "…" : r));
    const arestas = estado.arestasPorNo.get(no.id) || [];
    const sai = arestas.filter((a) => a.origem === no.id).length;
    const ent = arestas.length - sai;
    const rod = el("div", "rodape");
    rod.appendChild(el("span", "", `← ${ent} entrada · ${sai} saída →`));
    rod.appendChild(el("code", "", no.id));
    frag.appendChild(rod);
    return frag;
  }

  function cartaoAresta(e) {
    const frag = document.createDocumentFragment();
    const titulo = (id) => (estado.nosPorId.get(id) ? estado.nosPorId.get(id).titulo : (estado.grupoInfo.get(id) || {}).rotulo || id);
    const o = titulo(e.data("source"));
    const d = titulo(e.data("target"));
    if (e.hasClass("agregada")) {
      frag.appendChild(el("strong", "", `${e.data("n")} relações agregadas`));
      frag.appendChild(el("div", "", `${o} → ${d}`));
      frag.appendChild(el("div", "", "tipos: " + (e.data("tipos") || []).join(", ")));
      return frag;
    }
    const a = estado.grafo.arestas.find((x) => x.id === e.id());
    frag.appendChild(el("strong", "", e.data("tipo")));
    frag.appendChild(el("div", "", `categoria ${KG.NOME_CAT[e.data("cat")] || ""}`));
    frag.appendChild(el("div", "", `${o} → ${d}`));
    if (a) frag.appendChild(el("p", "resumo", a.descricao));
    frag.appendChild(el("div", "rodape", `proximidade ${e.data("prox")} · ${a ? B.statusEfetivo(a, estado.agora) : ""}`));
    return frag;
  }

  function mostrarDica(alvo) {
    const d = dica();
    if (!d || alvo.removed()) return;
    KG.movimento.medir("hover", () => {
      d.textContent = "";
      d.appendChild(alvo.isNode() ? cartaoNo(alvo) : cartaoAresta(alvo));
      d.hidden = false;
      // dentro do palco: à direita e abaixo do elemento, trocando de lado quando não couber
      const palco = $("#palco").getBoundingClientRect();
      const rp = alvo.isNode() ? alvo.renderedPosition() : alvo.renderedMidpoint();
      const r = alvo.isNode() ? (alvo.renderedHeight() || 20) / 2 : 6;
      const w = d.offsetWidth, h = d.offsetHeight;
      let x = rp.x + r + 10, y = rp.y + r + 6;
      if (x + w > palco.width - 8) x = rp.x - r - 10 - w;
      if (y + h > palco.height - 8) y = rp.y - r - 6 - h;
      d.style.left = Math.max(8, Math.min(palco.width - w - 8, x)) + "px";
      d.style.top = Math.max(8, Math.min(palco.height - h - 8, y)) + "px";
    });
  }

  function agendarDica(alvo) {
    clearTimeout(timer);
    if (arrastando) return;
    timer = setTimeout(() => { timer = null; if (!arrastando) mostrarDica(alvo); }, ATRASO);
  }

  function ligarEventos() {
    const cy = estado.cy;
    cy.on("viewport", () => { esconderDica(); atualizar(false); });
    cy.on("mouseover", "node", (e) => {
      estado.hover = e.target.id();
      agendarDica(e.target);
      atualizar(true);
    });
    cy.on("mouseout", "node", () => { estado.hover = ""; esconderDica(); atualizar(true); });
    cy.on("mouseover", "edge", (e) => agendarDica(e.target));
    cy.on("mouseout", "edge", esconderDica);
    cy.on("grab", () => { arrastando = true; esconderDica(); });
    cy.on("free", () => { arrastando = false; });
    cy.on("drag tapstart", esconderDica);
    // sair do canvas pela borda não gera "mouseout" no Cytoscape: cancela o cartão pendente
    $("#cy").addEventListener("mouseleave", () => { estado.hover = ""; esconderDica(); });
  }

  Object.assign(KG, { rotuloCurto, atualizarRotulos: atualizar, rotulosVisiveis, esconderDica, ligarEventosRotulos: ligarEventos });
})();
