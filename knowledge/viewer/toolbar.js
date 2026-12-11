/* Toolbar flutuante contextual junto ao elemento selecionado (design.md D15).
 * Ações vêm do registro de comandos; acompanha pan e zoom só enquanto há seleção; some durante o arraste. */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, esc, estado } = KG;

  let alvoId = "";
  let arrastando = false;

  function barra() { return $("#toolbar"); }

  function montarBotoes() {
    const ctx = KG.comandos.contexto();
    const cmds = KG.comandos.lista.filter((c) => c.toolbar && (!c.disponivel || c.disponivel(ctx)));
    barra().innerHTML = cmds.map((c, i) => {
      const rot = c.rotuloCtx ? c.rotuloCtx(ctx) : c.rotulo;
      return `<button type="button" data-cmd="${esc(c.id)}" aria-label="${esc(rot)}" title="${esc(rot)}${c.atalho ? " (" + esc(c.atalho) + ")" : ""}" tabindex="${i === 0 ? 0 : -1}">${KG.icone(c.icone)}<span>${esc(rot.split(" ")[0])}</span></button>`;
    }).join("");
  }

  function posicionar() {
    const tb = barra();
    const cy = estado.cy;
    const el = alvoId && cy.getElementById(alvoId);
    if (!el || !el.length || arrastando) { tb.hidden = true; return; }
    tb.hidden = false;
    // caixa do elemento já com o halo de seleção (underlay de 11 + folga), em coordenadas de tela
    const b0 = el.renderedBoundingBox({ includeLabels: false, includeOverlays: false });
    const halo = el.isNode() ? 14 * cy.zoom() : 4;
    const bb = { x1: b0.x1 - halo, x2: b0.x2 + halo, y1: b0.y1 - halo, y2: b0.y2 + halo };
    const palco = $("#palco").getBoundingClientRect();
    const w = tb.offsetWidth, h = tb.offsetHeight;
    const cx = (bb.x1 + bb.x2) / 2;
    let y = bb.y1 - h - 12;
    if (y < 8) y = bb.y2 + 12; // não cabe acima: vai para baixo do elemento
    tb.style.left = Math.max(8, Math.min(palco.width - w - 8, cx - w / 2)) + "px";
    tb.style.top = Math.max(8, Math.min(palco.height - h - 8, y)) + "px";
    tb.dataset.lado = y > bb.y2 ? "abaixo" : "acima";
  }

  function agendar() { if (alvoId) KG.movimento.quadro("toolbar", posicionar); }

  /** Atualiza a toolbar para a seleção atual (chamada após cada seleção ou renderização). */
  function atualizar() {
    const sel = KG.lerFiltros().sel;
    const cy = estado.cy;
    alvoId = sel && cy.getElementById(sel).length ? sel : "";
    if (!alvoId) { barra().hidden = true; return; }
    montarBotoes();
    posicionar();
  }

  function montar() {
    const cy = estado.cy;
    cy.on("viewport position", agendar);
    cy.on("grab", () => { arrastando = true; barra().hidden = true; });
    cy.on("free", () => { arrastando = false; agendar(); });
    barra().addEventListener("click", (e) => {
      const b = e.target.closest("[data-cmd]");
      if (b) KG.comandos.executar(b.dataset.cmd);
    });
    barra().addEventListener("keydown", (e) => {
      const bs = [...barra().querySelectorAll("button")];
      const i = bs.indexOf(document.activeElement);
      const j = { ArrowRight: i + 1, ArrowLeft: i - 1, Home: 0, End: bs.length - 1 }[e.key];
      if (j == null || i < 0) return;
      e.preventDefault();
      const alvo = bs[(j + bs.length) % bs.length];
      bs.forEach((b) => { b.tabIndex = b === alvo ? 0 : -1; });
      alvo.focus();
    });
  }

  KG.toolbar = { montar, atualizar };
  KG.atualizarToolbar = atualizar;
})();
