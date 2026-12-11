/* Reprodução do roteiro sobre os diagramas (spec conhecimento-canvas/narrativas). O estado de cada passo vem da função
 * pura estadoNoPasso e é aplicado por inteiro; a animação só interpola, a partir do estado anterior, as transições do
 * passo atual (transferência, fade, câmera e comentários). Saltos, voltas e movimento reduzido aplicam o estado final.
 * Trocar de passo, sair ou redesenhar finaliza as transições pendentes no estado do passo, sem quadros obsoletos. */
(function () {
  "use strict";
  const KGC = window.KGC;
  const { el, anunciar, prefLer, prefEscrever, seloProc } = KGC;
  const NOME_ESTADO = { ocioso: "ocioso", ativo: "ativo", sucesso: "sucesso", atencao: "atenção", erro: "erro", concluido: "concluído" };
  const INTERVALO_MS = 2600;
  const MARGEM_CAMERA = 28;
  const ESCALA_MAXIMA = 2.5;

  function movimentoReduzido() {
    const pref = prefLer("movimento-reduzido", null);
    if (pref != null) return pref;
    return window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  }
  KGC.movimentoReduzido = movimentoReduzido;

  // ------------------------------------------------------------------ transições (pausáveis e com velocidade)

  /** Finaliza tudo o que está em curso no diagrama: o que fica na tela é o estado final já aplicado. */
  function finalizarTransicoes(api) {
    for (const a of api.animacoes || []) { try { a.finish(); } catch (e) { a.cancel(); } }
    api.animacoes = new Set();
    if (api.tweenCamera) api.tweenCamera.finalizar();
  }

  /** Fade por Web Animations: não altera classes; ao terminar vale o estilo do estado final. */
  function fade(api, alvo, de, para, duracao, aoTerminar) {
    if (!alvo || !alvo.animate) { if (aoTerminar) aoTerminar(); return; }
    const vis = { visibility: "visible" };
    const a = alvo.animate([{ opacity: de, ...vis }, { opacity: para, ...vis }], { duration: duracao, easing: "ease-in-out" });
    a.playbackRate = api.velocidade || 1;
    if (api.pausado) a.pause();
    api.animacoes.add(a);
    a.onfinish = () => { api.animacoes.delete(a); if (aoTerminar) aoTerminar(); };
    a.oncancel = a.onfinish;
  }

  /** Interpolação de câmera com relógio próprio: respeita pausa e velocidade do player. */
  function animarCamera(api, de, para, duracao) {
    const t = { decorrido: 0, ultimo: null, fim: false };
    const passo = (f) => {
      const e = f < 0.5 ? 2 * f * f : 1 - Math.pow(-2 * f + 2, 2) / 2;
      const mix = (k) => de[k] + (para[k] - de[k]) * e;
      api.definirVista({ x: mix("x"), y: mix("y"), w: mix("w"), h: mix("h"), largura: mix("largura"), altura: mix("altura"), zoomBase: para.zoomBase });
    };
    t.finalizar = () => { if (t.fim) return; t.fim = true; cancelAnimationFrame(t.raf); api.tweenCamera = null; api.definirVista(para.cheia ? null : para); };
    const quadro = (agora) => {
      if (t.fim) return;
      if (t.ultimo != null && !api.pausado) t.decorrido += (agora - t.ultimo) * (api.velocidade || 1);
      t.ultimo = agora;
      const f = Math.min(1, t.decorrido / duracao);
      if (f >= 1 || !api.el || !api.el.isConnected) return t.finalizar();
      passo(f);
      t.raf = requestAnimationFrame(quadro);
    };
    api.tweenCamera = t;
    passo(0);
    t.raf = requestAnimationFrame(quadro);
  }

  // ------------------------------------------------------------------ câmera

  function caixaAlvos(api, alvos) {
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (const a of alvos) {
      let c = null;
      if (a.no != null) { const p = api.layout.posicoes[a.no]; if (p) c = { x: p.x, y: p.y, w: p.largura, h: p.altura }; }
      else {
        const ar = api.arestasEl.get(a.aresta);
        try { const b = ar && ar.path.getBBox(); if (b && (b.width || b.height)) c = { x: b.x, y: b.y, w: b.width, h: b.height }; } catch (e) { c = null; }
      }
      if (!c) continue;
      x0 = Math.min(x0, c.x); y0 = Math.min(y0, c.y); x1 = Math.max(x1, c.x + c.w); y1 = Math.max(y1, c.y + c.h);
    }
    return x0 === Infinity ? null : { x: x0, y: y0, w: x1 - x0, h: y1 - y0 };
  }

  function vistaCheia(api) {
    const L = api.layout;
    return { x: 0, y: 0, w: L.largura, h: L.altura, largura: L.largura * api.zoom, altura: L.altura * api.zoom, zoomBase: api.zoom, cheia: true };
  }

  /** Enquadra a caixa na largura visível da região: escala limitada, sem afastar além da visão completa.
   * `opcoes.inteiro`: a caixa é o diagrama todo, que deve caber na tela sem ampliar além do tamanho real. */
  function vistaEnquadrada(api, caixa, opcoes) {
    const L = api.layout;
    const inteiro = !!(opcoes && opcoes.inteiro);
    const margem = inteiro ? 4 : MARGEM_CAMERA;
    const larguraVisivel = Math.max(160, (api.regiao ? api.regiao.clientWidth : 800) - 4);
    const alturaMaxima = Math.max(220, Math.round((window.innerHeight || 800) * 0.7));
    const bw = caixa.w + 2 * margem, bh = caixa.h + 2 * margem;
    const ajusteTotal = Math.min(larguraVisivel / L.largura, alturaMaxima / L.altura);
    const s = inteiro ? Math.min(larguraVisivel / bw, alturaMaxima / bh, 1)
      : Math.max(Math.min(larguraVisivel / bw, alturaMaxima / bh, ESCALA_MAXIMA), Math.min(ajusteTotal, ESCALA_MAXIMA));
    const largura = Math.min(larguraVisivel, Math.max(bw, Math.min(L.largura, larguraVisivel / s)) * s);
    const altura = Math.min(alturaMaxima, bh * s);
    const w = largura / s, h = altura / s;
    const cx = caixa.x + caixa.w / 2, cy = caixa.y + caixa.h / 2;
    // centrada nos alvos: perto das bordas a sobra é fundo vazio, não outra parte do diagrama
    return { x: cx - w / 2, y: cy - h / 2, w, h, largura, altura, zoomBase: api.zoom };
  }

  function vistaAtual(api) {
    return api.vista ? { ...api.vista } : vistaCheia(api);
  }

  /** Vista que o estado pede para o bloco; null quando os alvos não têm geometria (mantém a visão anterior). */
  function destinoCamera(api, bloco, st) {
    const cam = st && st.camera.get(bloco);
    if (!cam) return vistaCheia(api);
    if (cam.tudo) return vistaEnquadrada(api, { x: 0, y: 0, w: api.layout.largura, h: api.layout.altura }, { inteiro: true });
    let caixa = caixaAlvos(api, cam.alvos);
    if (!caixa) return null;
    // comentários vivos no passo do enquadramento e ancorados na região entram no quadro, para não ficarem cortados
    const M = MARGEM_CAMERA;
    for (const p of posicionarComentarios(api, (cam.comentarios || []).map((c) => ({ c })))) {
      if (p.ancora.x < caixa.x - M || p.ancora.x > caixa.x + caixa.w + M || p.ancora.y < caixa.y - M || p.ancora.y > caixa.y + caixa.h + M) continue;
      const x0 = Math.min(caixa.x, p.x), y0 = Math.min(caixa.y, p.y);
      caixa = { x: x0, y: y0, w: Math.max(caixa.x + caixa.w, p.x + p.largura) - x0, h: Math.max(caixa.y + caixa.h, p.y + p.altura) - y0 };
    }
    return vistaEnquadrada(api, caixa);
  }

  function aplicarCamera(api, bloco, st, animar, destino) {
    if (destino === undefined) destino = destinoCamera(api, bloco, st);
    if (!destino) {
      // sem geometria: mantém a visão anterior e avisa, sem quebrar a leitura
      anunciar("Não foi possível enquadrar os elementos deste passo; a visão anterior foi mantida.");
      return;
    }
    const dur = st && st.animacaoCamera.get(bloco);
    const de = vistaAtual(api);
    const igual = ["x", "y", "w", "h", "largura", "altura"].every((k) => Math.abs(de[k] - destino[k]) < 0.5);
    if (animar && dur && !igual) animarCamera(api, de, destino, dur);
    else api.definirVista(destino.cheia ? null : destino);
  }

  // ------------------------------------------------------------------ comentários

  function quebrarComentario(texto, max) {
    const linhas = [];
    let atual = "";
    for (const p of String(texto).split(/\s+/).filter(Boolean)) {
      const t = atual ? atual + " " + p : p;
      if (!atual || KGC.medirTexto(t, 400) * 0.93 <= max) atual = t; else { linhas.push(atual); atual = p; }
    }
    if (atual) linhas.push(atual);
    return linhas;
  }

  function ancoraComentario(api, alvo) {
    if (alvo.no != null) {
      const p = api.layout.posicoes[alvo.no];
      return p ? { x: p.x + p.largura / 2, topo: p.y, base: p.y + p.altura, largura: p.largura } : null;
    }
    const ar = api.arestasEl.get(alvo.aresta);
    if (!ar) return null;
    try { const m = ar.path.getPointAtLength(ar.path.getTotalLength() / 2); return { x: m.x, topo: m.y - 6, base: m.y + 6 }; } catch (e) { return null; }
  }

  /** Posiciona comentários no layout: acima do alvo, abaixo ou ao lado, sem cobrir nós nem outros comentários.
   * Todos os nós do layout contam como obstáculo (visíveis ou não), para a posição não depender do passo. */
  function posicionarComentarios(api, lista) {
    const L = api.layout;
    const nos = Object.values(L.posicoes).map((p) => ({ x: p.x, y: p.y, largura: p.largura, altura: p.altura }));
    const postos = [];
    const sobrepoe = (r, o, folga) => r.x < o.x + o.largura + folga && o.x < r.x + r.largura + folga && r.y < o.y + o.altura + folga && o.y < r.y + r.altura + folga;
    const livre = (r) => !postos.some((o) => sobrepoe(r, o, 4)) && !nos.some((o) => sobrepoe(r, o, 2));
    const livreDeComentarios = (r) => !postos.some((o) => sobrepoe(r, o, 4));
    const dentro = (r) => r.x >= 2 && r.y >= 2 && r.x + r.largura <= L.largura - 2 && r.y + r.altura <= L.altura - 2;
    for (const item of lista) {
      const a = ancoraComentario(api, item.c.alvo);
      if (!a) continue;
      const linhas = quebrarComentario(item.c.texto, 200);
      const largura = Math.ceil(Math.min(216, Math.max(...linhas.map((l) => KGC.medirTexto(l, 400) * 0.93)) + 16));
      const altura = 10 + linhas.length * 17;
      const cx = Math.max(2, Math.min(L.largura - largura - 2, a.x - largura / 2));
      const meio = (a.topo + a.base) / 2 - altura / 2;
      const meiaLargura = a.largura != null ? a.largura / 2 : 6;
      const candidatos = [];
      for (let k = 0; k < 4; k++) {
        const d = k * (altura + 6);
        candidatos.push({ x: cx, y: a.topo - altura - 10 - d }, { x: cx, y: a.base + 10 + d },
          { x: a.x + meiaLargura + 10 + k * 8, y: meio - k * (altura + 6) }, { x: a.x - meiaLargura - 10 - largura - k * 8, y: meio - k * (altura + 6) });
      }
      const caixa = (c) => ({ x: c.x, y: c.y, largura, altura });
      const escolhido = candidatos.find((c) => dentro(caixa(c)) && livre(caixa(c)))
        || candidatos.find((c) => livre(caixa(c)))
        || candidatos.find((c) => livreDeComentarios(caixa(c)))
        || candidatos[0];
      postos.push({ ...item, x: escolhido.x, y: escolhido.y, largura, altura, linhas, ancora: { x: a.x, y: (a.topo + a.base) / 2 } });
    }
    return postos;
  }

  /** Comentário em SVG (texto inerte, nunca HTML); o texto acessível fica na lista do player. */
  function desenharComentario(p) {
    const svg = KGC.svg;
    return svg("g", { class: "rt-comentario", "data-comentario": p.c.id, "aria-hidden": "true", transform: `translate(${p.x} ${p.y})` },
      svg("rect", { width: p.largura, height: p.altura, rx: 6 }),
      p.linhas.map((l, i) => svg("text", { x: 8, y: 18 + i * 17 }, l)));
  }

  // ------------------------------------------------------------------ aplicação do estado

  /** Aplica (ou limpa, com st null) o estado de um passo a um diagrama. `animar` interpola a partir do que está na tela. */
  function aplicar(api, bloco, st, opcoes) {
    const animar = !!(opcoes && opcoes.animar) && !movimentoReduzido();
    finalizarTransicoes(api);
    api.pausado = false; // a pausa congela o passo em curso; um novo estado começa a correr
    api.estadoRoteiro = st;
    api.blocoRoteiro = bloco;
    if (!api.nosEl) return;
    const k = (tipo, id) => `${bloco}:${tipo}:${id}`;
    const arestas = [...api.arestasEl.values()].map(({ a }) => a);
    const vis = KGC.visibilidadeDiagrama(st, bloco, [...api.nosEl.keys()], arestas);
    const transicao = (tipo, id) => (st && st.transicoes.get(k(tipo, id))) || null;
    const duracaoNo = (id) => { const t = transicao("no", id); return t ? t.duracao : 0; };

    const mudarVisibilidade = (elementos, escondido, duracao) => {
      const antes = elementos[0].classList.contains("rt-escondido");
      for (const x of elementos) {
        x.classList.toggle("rt-escondido", escondido);
        if (escondido) x.setAttribute("aria-hidden", "true"); else x.removeAttribute("aria-hidden");
      }
      if (animar && duracao && antes !== escondido) for (const x of elementos) fade(api, x, escondido ? 1 : 0, escondido ? 0 : 1, duracao);
    };

    for (const [id, { g }] of api.nosEl) {
      const v = vis.nos.get(id);
      g.classList.toggle("rt-oculto", v === "esmaecido");
      mudarVisibilidade([g], v === "escondido", duracaoNo(id));
      g.setAttribute("tabindex", v === "escondido" ? "-1" : "0");
      g.classList.toggle("rt-foco", !!st && st.foco.has(k("no", id)));
      const estado = st && st.estados.get(k("no", id));
      for (const e of Object.keys(NOME_ESTADO)) g.classList.toggle("rt-" + e, estado === e);
      g.querySelector(".dg-estado").textContent = estado ? "● " + NOME_ESTADO[estado] : "";
      g.setAttribute("data-estado", estado || "");
    }
    for (const [id, { path, rot, a }] of api.arestasEl) {
      const v = vis.arestas.get(id);
      const transf = !!st && st.transferencias.some((t) => t.de.bloco === bloco && t.de.no === a.de && t.para.no === a.para);
      // a aresta acompanha a própria transição ou, se mudou por causa de uma extremidade, a dela
      const t = transicao("aresta", id);
      const dur = t ? t.duracao : Math.max(duracaoNo(a.de), duracaoNo(a.para));
      const els = [path, rot].filter(Boolean);
      mudarVisibilidade(els, v === "escondido", dur);
      for (const x of els) {
        x.classList.toggle("rt-oculto", v === "esmaecido");
        x.classList.toggle("rt-foco", !!st && st.foco.has(k("aresta", id)));
        x.classList.toggle("rt-transfere", transf);
      }
    }

    // comentários: os vivos de alvo visível; os que saem neste passo com fade somem animados
    for (const m of api.el.querySelectorAll(".rt-comentarios")) m.remove();
    const camada = KGC.svg("g", { class: "rt-comentarios", "aria-hidden": "true" });
    api.el.append(camada);
    const visivel = (c) => c.alvo.bloco === bloco && (c.alvo.no != null ? vis.nos.get(c.alvo.no) : vis.arestas.get(c.alvo.aresta)) !== "escondido";
    const postos = st ? posicionarComentarios(api, [
      ...[...st.comentarios.values()].filter(visivel).map((c) => ({ c, de: 0, para: 1, dur: c.entrada })),
      ...st.comentariosSaindo.filter(visivel).map((c) => ({ c, de: 1, para: 0, dur: c.saida, sai: true }))]) : [];
    for (const p of postos) {
      const g = desenharComentario(p);
      camada.append(g);
      if (animar && p.dur) fade(api, g, p.de, p.para, p.dur, p.sai ? () => g.remove() : null);
      else if (p.sai) g.remove();
    }
    const destino = destinoCamera(api, bloco, st);

    aplicarCamera(api, bloco, st, animar, destino);

    for (const m of api.el.querySelectorAll(".rt-marcador")) m.remove();
    if (!st) return;
    for (const t of st.transferencias.filter((x) => x.de.bloco === bloco)) {
      const ar = [...api.arestasEl.values()].find(({ a }) => a.de === t.de.no && a.para === t.para.no);
      if (!ar) continue;
      const comp = ar.path.getTotalLength();
      const ponto = KGC.svg("circle", { r: 6, class: "rt-marcador" });
      api.el.append(ponto);
      const pos = (f) => { const p = ar.path.getPointAtLength(comp * f); ponto.setAttribute("cx", p.x); ponto.setAttribute("cy", p.y); };
      if (movimentoReduzido() || !comp) { pos(1); continue; }
      const dur = 900 / (api.velocidade || 1), ini = performance.now();
      const quadro = (agora) => {
        const f = Math.min(1, (agora - ini) / dur);
        pos(f);
        if (f < 1 && ponto.isConnected) requestAnimationFrame(quadro);
      };
      pos(0);
      requestAnimationFrame(quadro);
    }
  }
  KGC.aplicarRoteiro = aplicar;

  /** Pausa ou retoma as transições em curso de um diagrama. */
  function pausarTransicoes(api, pausado) {
    api.pausado = pausado;
    for (const a of api.animacoes || []) { if (pausado) a.pause(); else a.play(); }
  }

  function mudarVelocidade(api, v) {
    api.velocidade = v;
    for (const a of api.animacoes || []) { if (a.updatePlaybackRate) a.updatePlaybackRate(v); else a.playbackRate = v; }
  }

  // ------------------------------------------------------------------ player

  function descreverOp(op, rotulos, comentarios) {
    const nome = (alvo) => (alvo.no ? rotulos.get(alvo.bloco + ":" + alvo.no) || alvo.no : alvo.aresta);
    switch (op.op) {
      case "revelar": return "aparece: " + nome(op.alvo);
      case "ocultar": return "sai de cena: " + nome(op.alvo);
      case "enquadrar": return "aproxima: " + op.alvos.map(nome).join(", ");
      case "enquadrar-tudo": return "volta à visão completa do diagrama";
      case "comentar": return `comentário em ${nome(op.alvo)}: “${op.texto}”`;
      case "remover-comentario": {
        const c = comentarios.get(op.id);
        return c ? `sai o comentário em ${nome(c.alvo)}: “${c.texto}”` : "sai o comentário " + op.id;
      }
      case "focar": return "foco em: " + nome(op.alvo);
      case "transferir": return `${nome(op.de)} → ${nome(op.para)}${op.rotulo ? ": " + op.rotulo : ""}`;
      case "transformar": return `${nome(op.alvo)} fica ${NOME_ESTADO[op.estado]}`;
      case "ramificar": return "escolha: " + op.opcoes.map((o) => o.rotulo).join(" ou ");
      case "explicar": return op.texto;
      default: return op.op;
    }
  }

  function montarPlayer(ctx, area) {
    const roteiro = ctx.doc.roteiro;
    const diagramas = new Map();
    for (const w of area.querySelectorAll(".diagrama")) {
      const bloco = w.closest("[data-bloco]");
      if (bloco && w._diagrama) diagramas.set(bloco.dataset.bloco, w._diagrama);
    }
    const alvos = new Set();
    const comentarios = new Map();
    for (const c of roteiro.cenas) for (const p of c.passos) for (const op of p.operacoes || []) {
      for (const a of [op.alvo, op.de, op.para, ...(op.alvos || [])]) if (a) alvos.add(a.bloco);
      if (op.bloco) alvos.add(op.bloco);
      if (op.op === "comentar") comentarios.set(op.id, op);
    }
    const primeiro = [...alvos].find((b) => diagramas.has(b));
    if (!primeiro) return;
    const rotulos = new Map();
    for (const b of [...(ctx.doc.blocos || []), ...(ctx.doc.secoes || []).flatMap((s) => s.blocos || [])]) {
      if (b.tipo === "diagrama") for (const n of b.nos) rotulos.set(b.id + ":" + n.id, n.rotulo);
    }
    const nomeAlvo = (a) => (a.no != null ? rotulos.get(a.bloco + ":" + a.no) || a.no : a.aresta);

    const est = { cena: 0, passo: 0, ativo: false, tocando: false, timer: null, velocidade: 1 };
    const sec = el("section", { class: "roteiro", "aria-label": "Roteiro do diagrama", id: "roteiro" });
    const pos = el("p", { class: "rt-pos", "aria-live": "polite" });
    const expl = el("div", { class: "rt-explicacoes" });
    const notas = el("ul", { class: "rt-notas", "aria-label": "Comentários no diagrama" });
    const opcoes = el("div", { class: "rt-opcoes", role: "group", "aria-label": "Escolha um caminho" });
    const passos = el("ol", { class: "rt-passos", "aria-label": "Passos" });
    const b = (rotulo, texto, fn, attrs) => { const x = el("button", { type: "button", "aria-label": rotulo, title: rotulo, ...(attrs || {}) }, texto); x.addEventListener("click", fn); return x; };
    const bTocar = b("Tocar", "▶ Tocar", () => (est.tocando ? pausar() : tocar()), { "data-rt": "tocar" });
    const vel = el("select", { "aria-label": "Velocidade", "data-rt": "velocidade" }, [["0.5", "0,5×"], ["1", "1×"], ["2", "2×"]].map(([v, t]) => el("option", { value: v }, t)));
    vel.value = "1";
    vel.addEventListener("change", () => { est.velocidade = +vel.value; for (const api of diagramas.values()) mudarVelocidade(api, est.velocidade); });
    const bMov = b("Reduzir movimento", "Reduzir movimento", () => {
      const v = !movimentoReduzido();
      prefEscrever("movimento-reduzido", v);
      bMov.setAttribute("aria-pressed", String(v));
      if (v) for (const api of diagramas.values()) finalizarTransicoes(api);
    }, { "aria-pressed": String(movimentoReduzido()), "data-rt": "movimento" });
    const cenaSel = roteiro.cenas.length > 1 ? el("select", { "aria-label": "Cena" }, roteiro.cenas.map((c, i) => el("option", { value: i }, c.titulo || "Cena " + (i + 1)))) : null;
    if (cenaSel) cenaSel.addEventListener("change", () => ir(+cenaSel.value, 0));
    const controles = el("div", { class: "rt-controles", role: "toolbar", "aria-label": "Controles do roteiro" },
      b("Reiniciar", "⟲ Reiniciar", () => ir(est.cena, 0), { "data-rt": "reiniciar" }),
      b("Passo anterior", "◀ Voltar", () => voltar(), { "data-rt": "voltar" }),
      bTocar,
      b("Próximo passo", "Avançar ▶", () => avancar(), { "data-rt": "avancar" }),
      vel, bMov, cenaSel,
      KGC.criarBotaoVideo ? KGC.criarBotaoVideo({ sec, est, ir, tocar, pausar, sair, roteiro, titulo: ctx.doc.titulo }) : null,
      b("Mostrar o diagrama completo", "Ver completo", () => sair(), { "data-rt": "sair" }));

    const textual = el("details", { class: "dg-lista rt-texto" }, el("summary", null, "Roteiro em texto"),
      roteiro.cenas.map((c) => el("div", null, el("h4", null, c.titulo || c.id), el("ol", null, c.passos.map((p) =>
        el("li", null, el("strong", null, p.explicacao), el("ul", null, (p.operacoes || []).map((op) =>
          el("li", null, descreverOp(op, rotulos, comentarios), op.procedencia ? " — " : "", seloProc(op.procedencia))))))))));
    sec.append(el("div", { class: "rt-cab" }, el("strong", null, "Roteiro"), el("span", { class: "meta" }, " · passo a passo sobre o diagrama")),
      controles, pos, expl, notas, opcoes, passos, textual);

    function desenharPassos() {
      const cena = roteiro.cenas[est.cena];
      passos.replaceChildren(...cena.passos.map((p, i) => {
        const x = b(`Ir para o passo ${i + 1}`, `${i + 1}. ${p.explicacao}`, () => ir(est.cena, i), { "data-passo": p.id });
        if (est.ativo && i === est.passo) x.setAttribute("aria-current", "true");
        return el("li", null, x);
      }));
    }

    function mostrar(animar) {
      const cena = roteiro.cenas[est.cena];
      const st = est.ativo ? KGC.estadoNoPasso(roteiro, est.cena, est.passo) : null;
      est.st = st;
      for (const [bloco, api] of diagramas) aplicar(api, bloco, st, { animar });
      sec.dataset.passo = st ? cena.passos[est.passo].id : "";
      desenharPassos();
      expl.replaceChildren();
      notas.replaceChildren();
      opcoes.replaceChildren();
      if (!st) { pos.textContent = "Diagrama completo. Use Tocar ou Avançar para seguir o roteiro."; return; }
      const p = cena.passos[est.passo];
      pos.textContent = `Passo ${est.passo + 1} de ${cena.passos.length}: ${p.explicacao}`;
      for (const e of st.explicacoes) expl.append(el("p", null, e.texto, e.procedencia ? " " : "", seloProc(e.procedencia)));
      // texto dos comentários visíveis, para leitura sem depender do desenho
      for (const c of st.comentarios.values()) {
        const api = diagramas.get(c.alvo.bloco);
        const v = api && api.nosEl ? KGC.visibilidadeDiagrama(st, c.alvo.bloco, [...api.nosEl.keys()], [...api.arestasEl.values()].map(({ a }) => a)) : null;
        const oculto = v && (c.alvo.no != null ? v.nos.get(c.alvo.no) : v.arestas.get(c.alvo.aresta)) === "escondido";
        if (!oculto) notas.append(el("li", { "data-comentario": c.id }, el("strong", null, nomeAlvo(c.alvo) + ": "), c.texto));
      }
      for (const o of st.opcoes) opcoes.append(b("Caminho: " + o.rotulo, o.rotulo, () => {
        const alvo = KGC.indicePasso(roteiro, o.passo);
        if (alvo) ir(alvo.cena, alvo.passo, true);
      }, { "data-opcao": o.passo }));
    }

    /** O player fica junto do diagrama da cena: cenas sobre diagramas de outras seções levam os controles com elas. */
    function posicionar(c) {
      let bloco = primeiro;
      for (const p of roteiro.cenas[c].passos) for (const op of p.operacoes || []) {
        const a = op.alvo || op.de || (op.alvos && op.alvos[0]);
        const b = a ? a.bloco : op.bloco;
        if (b && diagramas.has(b)) { bloco = b; break; }
        if (bloco !== primeiro) break;
      }
      const ancora = diagramas.get(bloco).wrap.closest("[data-bloco]");
      if (ancora.nextElementSibling === sec) return;
      const focado = sec.contains(document.activeElement) ? document.activeElement : null;
      ancora.after(sec);
      if (focado) focado.focus();
    }

    function ir(c, i, animar) {
      if (c !== est.cena) posicionar(c);
      if (cenaSel) cenaSel.value = String(c);
      est.cena = c; est.passo = i; est.ativo = true;
      mostrar(!!animar);
      if (est.tocando) agendar();
    }
    function avancar() {
      if (!est.ativo) { ir(est.cena, 0, true); return true; }
      const st = KGC.estadoNoPasso(roteiro, est.cena, est.passo);
      if (st.proximo != null) ir(est.cena, st.proximo, true); else pausar();
      return st.proximo != null;
    }
    function voltar() {
      if (!est.ativo) return;
      const st = KGC.estadoNoPasso(roteiro, est.cena, est.passo);
      if (st.anterior != null && st.anterior >= 0) ir(est.cena, st.anterior);
    }
    /** O intervalo automático espera a transição mais longa do passo, sem encurtar o intervalo de leitura. */
    function agendar() {
      clearTimeout(est.timer);
      const espera = Math.max(INTERVALO_MS, est.st ? est.st.duracaoMaxima : 0) / est.velocidade;
      est.timer = setTimeout(() => { if (est.tocando && sec.isConnected) avancar(); }, espera);
    }
    function tocar() {
      est.tocando = true;
      bTocar.textContent = "❚❚ Pausar";
      bTocar.setAttribute("aria-label", "Pausar");
      for (const api of diagramas.values()) pausarTransicoes(api, false);
      if (!est.ativo) ir(est.cena, 0, true); else agendar();
      anunciar("Reprodução iniciada");
    }
    function pausar() {
      const tocava = est.tocando;
      est.tocando = false;
      clearTimeout(est.timer);
      bTocar.textContent = "▶ Tocar";
      bTocar.setAttribute("aria-label", "Tocar");
      if (tocava) for (const api of diagramas.values()) pausarTransicoes(api, true);
    }
    function sair() {
      pausar();
      for (const api of diagramas.values()) pausarTransicoes(api, false);
      est.ativo = false;
      mostrar(false);
    }

    for (const [bloco, api] of diagramas) {
      api.velocidade = est.velocidade;
      // no redimensionamento a câmera e os comentários são recalculados da geometria, sem animação
      api.aoRedimensionar = () => { if (api.estadoRoteiro && api.estadoRoteiro.camera.has(bloco)) aplicar(api, bloco, api.estadoRoteiro); };
    }
    const destino = diagramas.get(primeiro).wrap.closest("[data-bloco]");
    destino.after(sec);
    mostrar(false);
    KGC.roteiroAtivo = { ir, avancar, voltar, tocar, pausar, sair, est };
  }

  KGC.extensoes.depois.push((ctx, area) => { if (ctx.doc.roteiro) requestAnimationFrame(() => requestAnimationFrame(() => montarPlayer(ctx, area))); });
})();
