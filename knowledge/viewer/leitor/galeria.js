/* Galeria de canvases: busca (regras da busca do grafo), filtros por nó e tag na URL, estado vazio. */
(function () {
  "use strict";
  const KGC = window.KGC;
  const { el, B } = KGC;

  function passa(r, filtro) {
    if (filtro.no && !(r.nos || []).includes(filtro.no)) return false;
    if (filtro.tag && !(r.tags || []).includes(filtro.tag)) return false;
    const ts = B.termos(filtro.q || "");
    if (!ts.length) return true;
    const alvo = B.normalizar([r.titulo, r.descricao, (r.tags || []).join(" "), (r.nos || []).join(" "), r.id].join(" "));
    return ts.every((t) => alvo.includes(t));
  }

  function data(iso) { return iso ? iso.replace("T", " ").replace(/:\d\dZ$/, "Z") : ""; }

  function cartao(r) {
    const estado = r.estadoDeep || r.estado;
    const selos = [];
    if (r.estado === "desatualizado") selos.push(el("span", { class: "selo desatualizado" }, "desatualizado"));
    if (r.papelDeep) selos.push(el("span", { class: "selo" }, r.papelDeep === "indice" ? "coleção deep" : "página N" + r.nivelDeep));
    if (r.estadoDeep) selos.push(el("span", { class: "selo " + r.estadoDeep }, { rascunho: "rascunho", revisado: "revisada",
      "revisao-desatualizada": "revisão desatualizada" }[r.estadoDeep] || r.estadoDeep));
    return el("li", null, el("a", { class: "cartao-canvas", href: "#c=" + encodeURIComponent(r.id), "data-canvas": r.id,
      "data-estado": estado },
      el("h2", null, r.titulo),
      r.descricao ? el("p", null, r.descricao) : null,
      el("div", { class: "meta" }, ...selos, el("span", null, "revisão " + r.revisao),
        el("span", null, "atualizado " + data(r.atualizadoEm) + " por " + r.atualizadoPor),
        el("span", null, (r.nos || []).length + " nós ligados"),
        ...(r.tags || []).map((t) => el("span", { class: "selo" }, "#" + t)))));
  }

  async function montar(raiz, url, navegar, vigente) {
    let indice;
    try { indice = await KGC.obterJSON("canvas/indice.json"); } catch (e) { indice = []; }
    if (vigente && !vigente()) return;
    raiz.replaceChildren();
    const filtro = { q: url.q || "", no: url.no || "", tag: url.tag || "" };
    const busca = el("input", { type: "search", id: "busca-canvas", placeholder: "Buscar canvases (sem acento)…",
      "aria-describedby": "contagem-canvas", value: filtro.q, autocomplete: "off" });
    const contagem = el("span", { id: "contagem-canvas", class: "meta", "aria-live": "polite" });
    const chips = el("div", { class: "chips", role: "group", "aria-label": "Filtros ativos" });
    const lista = el("ul", { class: "lista-canvas", "aria-label": "Canvases" });
    raiz.append(
      el("div", { class: "galeria-topo" }, el("h1", null, "Canvases"),
        el("div", { class: "busca" }, el("label", { for: "busca-canvas" }, "Buscar"), busca, contagem)),
      chips, lista);

    const desenhar = () => {
      chips.replaceChildren();
      for (const k of ["no", "tag"]) {
        if (!filtro[k]) continue;
        const b = el("button", { type: "button", class: "chip", "aria-label": `Remover filtro ${k}: ${filtro[k]}` },
          `${k === "no" ? "nó" : "tag"}: ${filtro[k]}`, el("span", { "aria-hidden": "true" }, "×"));
        b.addEventListener("click", () => { filtro[k] = ""; sincronizar(); desenhar(); busca.focus(); });
        chips.append(b);
      }
      chips.hidden = !chips.children.length;
      const res = indice.filter((r) => passa(r, filtro));
      lista.replaceChildren(...res.map(cartao));
      if (!indice.length) {
        lista.replaceChildren(el("li", { class: "vazio" }, "Nenhum canvas ainda. Crie um com ",
          el("code", null, "kg canvas criar --de-json doc.json"), " ou pela ferramenta MCP canvas_criar."));
      } else if (!res.length) {
        lista.replaceChildren(el("li", { class: "vazio" }, "Nenhum canvas corresponde aos filtros."));
      }
      contagem.textContent = `${res.length} de ${indice.length} canvases`;
    };
    const sincronizar = () => navegar({ q: filtro.q, no: filtro.no, tag: filtro.tag, agora: url.agora }, true);
    busca.addEventListener("input", () => { filtro.q = busca.value; sincronizar(); desenhar(); });
    desenhar();
    document.title = "Canvases — kg";
  }

  KGC.galeria = { montar, passa };
})();
