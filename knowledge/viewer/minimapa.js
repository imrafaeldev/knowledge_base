/* Minimapa próprio em canvas: nós visíveis como pontos e o retângulo da área visível (design.md D11).
 * Redesenha só por eventos; clique/arraste centraliza sem mudar o zoom; setas movem 10% da área. */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, estado, TEMA, lerFiltros, prefLer, prefEscrever } = KG;

  let caixa = null, canvas = null, ctx = null, escala = null;

  function visivel() { return !!caixa && !caixa.hidden; }

  function dimensionar() {
    const dpr = window.devicePixelRatio || 1;
    const r = canvas.getBoundingClientRect();
    canvas.width = Math.max(1, Math.round(r.width * dpr));
    canvas.height = Math.max(1, Math.round(r.height * dpr));
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  }

  function desenhar() {
    if (!visivel() || !estado.cy) return;
    KG.movimento.medir("minimapa", () => {
      const cy = estado.cy;
      const w = canvas.width / (window.devicePixelRatio || 1), h = canvas.height / (window.devicePixelRatio || 1);
      ctx.clearRect(0, 0, w, h);
      const nos = cy.nodes(":childless");
      if (!nos.length) return;
      const bb = nos.boundingBox({ includeLabels: false });
      const ext = cy.extent();
      const x1 = Math.min(bb.x1, ext.x1), y1 = Math.min(bb.y1, ext.y1), x2 = Math.max(bb.x2, ext.x2), y2 = Math.max(bb.y2, ext.y2);
      const pad = 6;
      const s = Math.min((w - 2 * pad) / Math.max(1, x2 - x1), (h - 2 * pad) / Math.max(1, y2 - y1));
      const ox = pad + ((w - 2 * pad) - (x2 - x1) * s) / 2 - x1 * s, oy = pad + ((h - 2 * pad) - (y2 - y1) * s) / 2 - y1 * s;
      escala = { s, ox, oy };
      const porDominio = lerFiltros().cor === "dominio";
      nos.forEach((n) => {
        const p = n.position();
        const no = estado.nosPorId.get(n.id());
        ctx.fillStyle = no ? (porDominio ? estado.corDominio(no.dominio) : TEMA.tipo[no.tipo] || TEMA.tipo.outro) : TEMA.texto3;
        ctx.globalAlpha = n.hasClass("esmaecido") ? 0.25 : 0.9;
        const r = n.selected() ? 3 : 1.6;
        ctx.fillRect(p.x * s + ox - r, p.y * s + oy - r, r * 2, r * 2);
      });
      ctx.globalAlpha = 1;
      ctx.strokeStyle = TEMA.cyan;
      ctx.lineWidth = 1.5;
      ctx.strokeRect(ext.x1 * s + ox, ext.y1 * s + oy, (ext.x2 - ext.x1) * s, (ext.y2 - ext.y1) * s);
    });
  }

  function agendar() { if (visivel()) KG.movimento.quadro("minimapa", desenhar); }

  function paraModelo(ev) {
    const r = canvas.getBoundingClientRect();
    return { x: (ev.clientX - r.left - escala.ox) / escala.s, y: (ev.clientY - r.top - escala.oy) / escala.s };
  }

  function mostrar(sim) {
    caixa.hidden = !sim;
    $("#c-minimapa").checked = sim;
    prefEscrever("minimapa", sim);
    if (sim) { dimensionar(); desenhar(); }
  }

  function alternar() { mostrar(caixa.hidden); }

  function montar() {
    caixa = $("#minimapa");
    canvas = caixa.querySelector("canvas");
    ctx = canvas.getContext("2d");
    const cy = estado.cy;
    cy.on("viewport position add remove select unselect", agendar);
    let arrastando = false;
    const mover = (ev) => { if (escala) KG.camera.centralizarEm(paraModelo(ev)); };
    canvas.addEventListener("pointerdown", (ev) => { arrastando = true; canvas.setPointerCapture(ev.pointerId); mover(ev); });
    canvas.addEventListener("pointermove", (ev) => { if (arrastando) mover(ev); });
    canvas.addEventListener("pointerup", () => { arrastando = false; });
    caixa.addEventListener("keydown", (e) => {
      const d = { ArrowRight: [1, 0], ArrowLeft: [-1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
      if (!d) return;
      e.preventDefault();
      cy.panBy({ x: -d[0] * cy.width() * 0.1, y: -d[1] * cy.height() * 0.1 });
    });
    $("#c-minimapa").addEventListener("change", () => mostrar($("#c-minimapa").checked));
    mostrar(prefLer("minimapa", true) !== false);
  }

  KG.minimapa = { montar, alternar, mostrar, redesenhar: agendar, escala: () => escala };
})();
