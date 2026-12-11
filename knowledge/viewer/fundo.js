/* Fundo do palco: grade técnica e regiões translúcidas de domínio num canvas sob o Cytoscape (design.md D6).
 * Redesenha só por eventos (viewport, posição, entrada e saída de elementos); nunca move nós. */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, estado, TEMA, lerFiltros } = KG;

  const PASSO = 32;
  const MIN_TELA = 8;
  const PAD = 24;
  let canvas = null, ctx = null, versao = 0, cache = { versao: -1, regioes: [] };

  function dimensionar() {
    const palco = $("#palco");
    const r = palco.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    canvas.width = Math.max(1, Math.round(r.width * dpr));
    canvas.height = Math.max(1, Math.round(r.height * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    agendar();
  }

  /**
   * Regiões por domínio em coordenadas do modelo (cache por versão das posições). Cada região é a união dos
   * círculos em volta dos seus nós (bolha), não o casco convexo: em layouts onde domínios se entremeiam, o casco
   * cobria quase todo o grafo e as regiões se sobrepunham. O rótulo fica sobre o nó de maior grau do domínio.
   */
  function calcularRegioes() {
    if (cache.versao === versao) return cache.regioes;
    const cy = estado.cy;
    const por = new Map();
    cy.nodes(":childless").forEach((n) => {
      const no = estado.nosPorId.get(n.id());
      if (!no || !no.dominio) return;
      if (!por.has(no.dominio)) por.set(no.dominio, []);
      por.get(no.dominio).push(n);
    });
    const regioes = [];
    for (const d of estado.dominios) {
      const nos = por.get(d.id);
      if (!nos || nos.length < 2) continue;
      const circulos = [];
      let lider = null;
      for (const n of nos) {
        const p = n.position();
        const r = (n.data("tamanho") || 24) / 2 + PAD;
        circulos.push([p.x, p.y, r]);
        const g = estado.grau.get(n.id()) || 0;
        if (!lider || g > lider.g || (g === lider.g && n.id() < lider.id)) lider = { g, id: n.id(), x: p.x, y: p.y - r };
      }
      regioes.push({ dominio: d.id, nome: d.nome, cor: d.cor, n: nos.length, circulos, rotulo: { x: lider.x, y: lider.y } });
    }
    cache = { versao, regioes };
    return regioes;
  }

  function caminhoSuave(c, pontos, z, pan) {
    const t = pontos.map(([x, y]) => [x * z + pan.x, y * z + pan.y]);
    const n = t.length;
    if (n < 3) return;
    const meio = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
    let m = meio(t[n - 1], t[0]);
    c.moveTo(m[0], m[1]);
    for (let i = 0; i < n; i++) {
      const p = t[i];
      const prox = meio(p, t[(i + 1) % n]);
      c.quadraticCurveTo(p[0], p[1], prox[0], prox[1]);
    }
    c.closePath();
  }

  function desenharGrade(c, w, h, z, pan) {
    const passo = PASSO * z;
    if (passo < MIN_TELA) return false;
    const x0 = Math.floor(-pan.x / passo), x1 = Math.ceil((w - pan.x) / passo);
    const y0 = Math.floor(-pan.y / passo), y1 = Math.ceil((h - pan.y) / passo);
    c.lineWidth = 1;
    for (const forte of [false, true]) {
      c.beginPath();
      c.strokeStyle = forte ? TEMA.gradeForte : TEMA.grade;
      for (let i = x0; i <= x1; i++) if ((i % 5 === 0) === forte) { const x = Math.round(i * passo + pan.x) + 0.5; c.moveTo(x, 0); c.lineTo(x, h); }
      for (let j = y0; j <= y1; j++) if ((j % 5 === 0) === forte) { const y = Math.round(j * passo + pan.y) + 0.5; c.moveTo(0, y); c.lineTo(w, y); }
      c.stroke();
    }
    return true;
  }

  function desenharRegioes(c, z, pan) {
    const cy = estado.cy;
    if (cy.nodes().length > 800 && z < 0.35) return 0;
    const regioes = calcularRegioes();
    c.save();
    for (const r of regioes) {
      // um único caminho com todos os círculos: o preenchimento (regra nonzero) cobre a união sem somar opacidade
      c.beginPath();
      for (const [x, y, raio] of r.circulos) {
        const sx = x * z + pan.x, sy = y * z + pan.y, sr = raio * z;
        c.moveTo(sx + sr, sy);
        c.arc(sx, sy, sr, 0, Math.PI * 2);
      }
      c.globalAlpha = 0.09; c.fillStyle = r.cor; c.fill("nonzero");
    }
    c.globalAlpha = 1;
    c.font = `600 11px ${TEMA.fonteUi || "sans-serif"}`;
    c.textAlign = "center"; c.textBaseline = "bottom";
    c.lineJoin = "round";
    // rótulos sem colisão: desloca para cima até achar espaço livre; halo da cor do fundo para ler sobre arestas
    const usados = [];
    for (const r of regioes) {
      const txt = `${r.nome} · ${r.n}`;
      const w = c.measureText(txt).width + 8, h = 15;
      const x = r.rotulo.x * z + pan.x;
      let y = r.rotulo.y * z + pan.y - 2;
      for (let k = 0; k < 12 && usados.some((u) => Math.abs(u.x - x) < (u.w + w) / 2 && Math.abs(u.y - y) < h); k++) y -= h;
      usados.push({ x, y, w });
      c.strokeStyle = TEMA.sup[0]; c.lineWidth = 4; c.globalAlpha = 0.85; c.strokeText(txt, x, y);
      c.globalAlpha = 0.95; c.fillStyle = r.cor; c.fillText(txt, x, y);
    }
    c.restore();
    return regioes.length;
  }

  function redesenhar() {
    const cy = estado.cy;
    if (!cy || !ctx) return;
    KG.movimento.medir("fundo", () => {
      const w = canvas.width / (window.devicePixelRatio || 1), h = canvas.height / (window.devicePixelRatio || 1);
      ctx.clearRect(0, 0, w, h);
      const f = lerFiltros();
      const z = cy.zoom(), pan = cy.pan();
      estado.fundoInfo = {
        grade: f.camadas.includes("grade") ? desenharGrade(ctx, w, h, z, pan) : false,
        // com agrupamento as molduras dos grupos já delimitam a estrutura; regiões por cima só repetiriam a informação
        regioes: f.camadas.includes("regioes") && f.grupo === "nenhum" ? desenharRegioes(ctx, z, pan) : 0,
      };
    });
  }

  function agendar() { KG.movimento.quadro("fundo", redesenhar); }
  function invalidar() { versao++; agendar(); }

  function montar() {
    canvas = $("#fundo");
    ctx = canvas.getContext("2d");
    const cy = estado.cy;
    cy.on("viewport", agendar);
    cy.on("position add remove data", invalidar);
    if (window.ResizeObserver) new ResizeObserver(dimensionar).observe($("#palco"));
    dimensionar();
  }

  KG.fundo = { montar, redesenhar: agendar, invalidar, regioes: () => calcularRegioes().map((r) => ({ dominio: r.dominio, n: r.n, nome: r.nome })) };
})();
