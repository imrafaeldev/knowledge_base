/* Movimento: redução de movimento, animações curtas e rastreáveis e agendador de quadros (design.md D5).
 * Nenhum laço permanente: cada quadro é pedido por um evento e a fila esvazia sozinha. */
(function () {
  "use strict";
  const KG = window.KG;
  const { estado, prefLer, prefEscrever } = KG;

  const consulta = window.matchMedia ? window.matchMedia("(prefers-reduced-motion: reduce)") : null;
  let ativas = 0;
  const ouvintes = [];

  /** Preferência do usuário ("sim"/"nao") prevalece sobre a do sistema. */
  function preferencia() { return prefLer("reduzir-movimento", null); }
  function reduzido() {
    const p = preferencia();
    if (p === true || p === false) return p;
    return !!(consulta && consulta.matches);
  }
  function definirReduzido(valor) {
    prefEscrever("reduzir-movimento", valor);
    aplicar();
  }
  function aplicar() {
    document.body.classList.toggle("movimento-reduzido", reduzido());
    for (const fn of ouvintes) fn(reduzido());
  }
  function aoMudar(fn) { ouvintes.push(fn); }
  if (consulta && consulta.addEventListener) consulta.addEventListener("change", aplicar);

  /** Anima elementos do Cytoscape; no modo reduzido, aplica o estado final direto. Devolve uma promessa. */
  function animar(eles, props, ms, opcoes) {
    const o = opcoes || {};
    if (!eles || !eles.length) return Promise.resolve();
    if (reduzido() || ms <= 0) {
      eles.forEach((e) => {
        if (props.position) e.position(typeof props.position === "function" ? props.position(e) : props.position);
        if (props.style) e.style(props.style);
      });
      if (o.limparEstilo) eles.removeStyle(o.limparEstilo);
      return Promise.resolve();
    }
    const promessas = [];
    eles.forEach((e) => {
      ativas++;
      const alvo = {};
      if (props.position) alvo.position = typeof props.position === "function" ? props.position(e) : props.position;
      if (props.style) alvo.style = props.style;
      const a = e.animation({ ...alvo, duration: ms, easing: o.easing || "ease-in-out-cubic" });
      promessas.push(a.play().promise("completed").catch(() => {}).then(() => {
        ativas--;
        if (o.limparEstilo) e.removeStyle(o.limparEstilo);
      }));
    });
    return Promise.all(promessas);
  }

  /** Sequência de passos de estilo (ex.: pulso 0 → 0,6 → 0), sempre terminando no estado limpo. */
  function pulso(eles, prop, pico, ms, atrasoPorItem) {
    if (!eles || !eles.length || reduzido()) return Promise.resolve();
    const lista = eles.toArray();
    return Promise.all(lista.map((e, i) => new Promise((ok) => {
      ativas++;
      const fim = () => { ativas--; e.removeStyle(prop); ok(); };
      setTimeout(() => {
        if (e.removed()) { fim(); return; }
        e.style(prop, 0);
        e.animation({ style: { [prop]: pico }, duration: ms / 2, easing: "ease-out-quad" }).play().promise("completed")
          .then(() => (e.removed() ? null : e.animation({ style: { [prop]: 0 }, duration: ms / 2, easing: "ease-in-quad" }).play().promise("completed")))
          .catch(() => {}).then(fim);
      }, (atrasoPorItem || 0) * (e.scratch("_salto") || 0));
    })));
  }

  // ---------------------------------------------------------------- agendador de quadros

  const fila = new Map();
  let pedido = 0;
  function quadro(chave, fn) {
    fila.set(chave, fn);
    if (!pedido) pedido = requestAnimationFrame(rodar);
  }
  function rodar() {
    pedido = 0;
    const lote = [...fila.values()];
    fila.clear();
    for (const fn of lote) {
      try { fn(); } catch (e) { console.error(e); }
    }
  }

  /** Métricas de desempenho (média móvel por chave), expostas em KGViewer.metricas(). */
  const metricas = {};
  function medir(chave, fn) {
    const t = performance.now();
    const r = fn();
    const ms = performance.now() - t;
    const m = metricas[chave] || (metricas[chave] = { n: 0, media: 0, ultimo: 0 });
    m.n++; m.ultimo = ms; m.media += (ms - m.media) / Math.min(m.n, 50);
    return r;
  }

  KG.movimento = {
    reduzido, definirReduzido, preferencia, aplicar, aoMudar, animar, pulso, quadro, medir,
    ativas: () => ativas + (estado.cy ? estado.cy.elements().filter((e) => e.animated()).length : 0),
    pendentes: () => fila.size + (pedido ? 1 : 0),
    metricas: () => Object.fromEntries(Object.entries(metricas).map(([k, v]) => [k + "Ms", +v.media.toFixed(3)])),
  };
})();
