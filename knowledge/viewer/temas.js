/* Temas compartilhados pelo visualizador do grafo (app.css) e pelo leitor de canvases (canvas.css): a lista e o seletor.
 * Sem literais de cor: cada cartão do seletor carrega [data-tema] e se pinta com os tokens do tema que representa (temas.css).
 * grafite e papel são os temas de origem; os outros seis vieram do CRM (frontend-pwa-mobile/src/app/themes.ts). */
(function (raiz) {
  "use strict";

  const TEMAS = [
    { id: "grafite", nome: "Grafite", dica: "Padrão", esquema: "escuro" },
    { id: "forja", nome: "Forja", dica: "Ouro e cobre", esquema: "escuro" },
    { id: "ultravioleta", nome: "Ultravioleta", dica: "Magenta e ciano", esquema: "escuro" },
    { id: "acido", nome: "Ácido", dica: "Carbono e lima", esquema: "escuro" },
    { id: "papel", nome: "Papel", dica: "Padrão", esquema: "claro" },
    { id: "pergaminho", nome: "Pergaminho", dica: "Sépia e musgo", esquema: "claro" },
    { id: "algodao-doce", nome: "Algodão-doce", dica: "Lilás e violeta", esquema: "claro" },
    { id: "maresia", nome: "Maresia", dica: "Menta e coral", esquema: "claro" },
  ];
  const PADRAO = "grafite";
  const conhecido = (t) => (TEMAS.some((x) => x.id === t) ? t : null);
  const nome = (t) => (TEMAS.find((x) => x.id === t) || TEMAS[0]).nome;

  function el(tag, attrs, ...filhos) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) e.setAttribute(k, v);
    e.append(...filhos);
    return e;
  }

  /** Diálogo com um cartão por tema. aoEscolher(id) aplica; o diálogo fica aberto para comparar e fecha por botão, Escape ou fundo. */
  function seletor(aoEscolher) {
    const antigo = document.getElementById("seletor-tema");
    if (antigo) antigo.remove();
    const d = el("dialog", { id: "seletor-tema", class: "seletor-tema", "aria-labelledby": "seletor-tema-titulo" });
    const marcar = () => {
      const atual = document.documentElement.dataset.tema || PADRAO;
      for (const c of d.querySelectorAll(".tema-cartao")) c.setAttribute("aria-pressed", String(c.dataset.tema === atual));
    };
    const cartao = (t) => {
      const b = el("button", { type: "button", class: "tema-cartao", "data-tema": t.id },
        el("span", { class: "tema-amostra", "aria-hidden": "true" },
          el("span", { class: "tema-linhas" }, el("i"), el("i")),
          el("span", { class: "tema-pontos" }, el("i"), el("i"), el("i"), el("i"), el("i"))),
        el("span", { class: "tema-meta" }, el("strong", null, t.nome), el("small", null, t.dica)));
      b.addEventListener("click", () => { aoEscolher(t.id); marcar(); });
      return b;
    };
    const fechar = el("button", { type: "button", class: "tema-fechar", "aria-label": "Fechar seletor de tema" }, "Fechar");
    fechar.addEventListener("click", () => d.close());
    d.append(el("div", { class: "tema-topo" }, el("h2", { id: "seletor-tema-titulo" }, "Tema"), fechar),
      ...[["escuro", "Escuros"], ["claro", "Claros"]].map(([esquema, rotulo]) =>
        el("div", { class: "tema-grupo", role: "group", "aria-label": "Temas " + rotulo.toLowerCase() },
          el("h3", null, rotulo), el("div", { class: "tema-grade" }, ...TEMAS.filter((t) => t.esquema === esquema).map(cartao)))));
    d.addEventListener("click", (e) => { if (e.target === d) d.close(); });
    document.body.append(d);
    return { abrir() { marcar(); d.showModal(); const c = d.querySelector('[aria-pressed="true"]'); if (c) c.focus(); } };
  }

  const api = { TEMAS, PADRAO, conhecido, nome, seletor };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGTemas = api;

  // <html data-tema-chave="…">: a página lembra um tema só; aplica antes da primeira pintura
  if (typeof document !== "undefined" && document.documentElement && document.documentElement.dataset.temaChave) {
    let t = null;
    try { t = JSON.parse(localStorage.getItem(document.documentElement.dataset.temaChave)); } catch (e) { /* sem armazenamento */ }
    document.documentElement.dataset.tema = conhecido(t) || PADRAO;
  }
})(typeof window !== "undefined" ? window : globalThis);
