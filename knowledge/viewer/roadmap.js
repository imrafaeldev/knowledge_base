/* Roadmap do projeto: as Changes em raias por fase, coloridas pelo estado, com o selo "pronta" e as dependências.
 * Só leitura: a única requisição é GET roadmap.json (relativa: serve a raiz e /<projeto>/), montado no servidor por
 * scripts/kglib/roadmap.py sem o graph.json. Selecionar um cartão (clique, toque, Enter) realça as dependências e os
 * dependentes e mostra o detalhe; Esc limpa. As partes puras rodam no Node em tests/viewer/test_roadmap.mjs. */
(function (raiz) {
  "use strict";

  const ESTADOS = ["rascunho", "proposta", "aprovada", "em-implementacao", "verificada", "arquivada", "cancelada"];
  const ROTULO = { rascunho: "rascunho", proposta: "proposta", aprovada: "aprovada", "em-implementacao": "em implementação",
    verificada: "verificada", arquivada: "arquivada", cancelada: "cancelada" };
  const NUM = new Intl.NumberFormat("pt-BR");
  const fmt = (n) => NUM.format(Number(n) || 0);
  const plural = (n, um, varios) => `${fmt(n)} ${n === 1 ? um : varios}`;

  /** Fases com só as Changes que passam no filtro ({estados: Set|null, prontas: bool}); raias vazias saem. */
  function filtrar(fases, filtro) {
    const passa = (c) => (!filtro.estados || filtro.estados.has(c.estado)) && (!filtro.prontas || c.pronta);
    return (fases || []).map((f) => ({ ...f, changes: f.changes.filter(passa) })).filter((f) => f.changes.length);
  }

  /** {dependencias, dependentes} diretos de `id` (Sets de ids). */
  function relacionados(fases, id) {
    for (const f of fases || []) {
      const c = f.changes.find((x) => x.id === id);
      if (c) return { dependencias: new Set(c.dependencias), dependentes: new Set(c.dependentes) };
    }
    return { dependencias: new Set(), dependentes: new Set() };
  }

  /** Frase do andamento de uma raia: "3 de 8 arquivadas". */
  function andamento(changes) {
    const feitas = changes.filter((c) => c.estado === "arquivada").length;
    return { feitas, total: changes.length, texto: `${fmt(feitas)} de ${fmt(changes.length)} arquivada${changes.length === 1 ? "" : "s"}` };
  }

  /** Rótulo curto de uma Change: o prefixo "t-204" de "t-204-appointments", ou o id inteiro. */
  const curto = (id) => (/^([a-z]+-\d+)-/.exec(id) || [null, id])[1];

  const api = { filtrar, relacionados, andamento, curto, ESTADOS };
  if (typeof module !== "undefined" && module.exports) { module.exports = api; return; }
  raiz.KGRoadmap = api;
  if (typeof document === "undefined") return;

  // ------------------------------------------------------------------ DOM

  const $ = (s) => document.querySelector(s);
  function el(tag, attrs, ...filhos) {
    const e = document.createElement(tag);
    for (const [k, v] of Object.entries(attrs || {})) {
      if (v == null || v === false) continue;
      if (k === "class") e.className = v; else e.setAttribute(k, v === true ? "" : v);
    }
    for (const f of filhos.flat()) if (f != null && f !== false) e.append(f.nodeType ? f : String(f));
    return e;
  }
  const linkChange = (id) => "changes.html#m=" + encodeURIComponent(id);

  let dados = null, selecionada = null;
  const filtro = { estados: null, prontas: false };

  function filtros(d) {
    const presentes = ESTADOS.filter((e) => d.totais.porEstado[e]);
    const botao = (rotulo, attrs) => el("button", { type: "button", class: "rm-chip", "aria-pressed": "false", ...attrs }, rotulo);
    const caixa = $("#rm-filtros");
    caixa.replaceChildren(
      botao(`Prontas para começar (${fmt(d.totais.prontas)})`, { "data-prontas": "1", class: "rm-chip rm-chip-pronta" }),
      ...presentes.map((e) => botao(`${ROTULO[e]} (${fmt(d.totais.porEstado[e])})`, { "data-estado": e })));
    caixa.addEventListener("click", (ev) => {
      const b = ev.target.closest("button");
      if (!b) return;
      const ligado = b.getAttribute("aria-pressed") !== "true";
      b.setAttribute("aria-pressed", String(ligado));
      if (b.dataset.prontas) filtro.prontas = ligado;
      else {
        const marcados = [...caixa.querySelectorAll("[data-estado][aria-pressed=true]")].map((x) => x.dataset.estado);
        filtro.estados = marcados.length ? new Set(marcados) : null;
      }
      desenhar();
    });
  }

  function selos(c) {
    const s = [];
    if (c.pronta) s.push(el("span", { class: "rm-selo rm-pronta" }, "pronta"));
    if (c.dependenciasAusentes.length) s.push(el("span", { class: "rm-selo rm-ausente", title: "Dependência inexistente: " + c.dependenciasAusentes.join(", ") }, "dependência ausente"));
    else if (c.bloqueadaPor.length && !["arquivada", "cancelada", "verificada", "em-implementacao"].includes(c.estado)) {
      s.push(el("span", { class: "rm-selo rm-bloq", title: "Aguarda: " + c.bloqueadaPor.join(", ") }, `aguarda ${plural(c.bloqueadaPor.length, "Change", "Changes")}`));
    }
    return s;
  }

  function cartao(c) {
    const t = c.tarefas;
    const desc = [ROTULO[c.estado], t.total ? `${fmt(t.concluidas)} de ${fmt(t.total)} tarefas` : null,
      c.pronta ? "pronta para começar" : null].filter(Boolean).join(", ");
    return el("li", { class: "rm-item" },
      el("button", { type: "button", class: "rm-cartao", "data-id": c.id, "data-estado": c.estado, "aria-pressed": "false",
        "aria-label": `${c.titulo}: ${desc}` },
        el("span", { class: "rm-linha" }, el("span", { class: "rm-id" }, curto(c.id)), el("span", { class: "rm-estado" }, ROTULO[c.estado])),
        el("span", { class: "rm-titulo" }, c.titulo.replace(/^T-\d+\s*·\s*/, "")),
        el("span", { class: "rm-linha" },
          t.total ? el("span", { class: "rm-tarefas" }, `${fmt(t.concluidas)}/${fmt(t.total)} tarefas`) : el("span", { class: "rm-tarefas" }, "sem tarefas"),
          c.dependencias.length ? el("span", { class: "rm-deps", title: "Depende de " + c.dependencias.join(", ") }, `↳ ${fmt(c.dependencias.length)}`) : null),
        selos(c).length ? el("span", { class: "rm-selos" }, selos(c)) : null));
  }

  function raia(f) {
    const a = andamento(f.changes);
    const id = "rm-f-" + f.id;
    const pct = a.total ? Math.round((a.feitas / a.total) * 100) : 0;
    return el("section", { class: "rm-raia", "aria-labelledby": id },
      el("header", { class: "rm-raia-cab" },
        el("h2", { id }, f.id === "sem-fase" ? f.nome : f.id, f.id !== "sem-fase" && f.nome ? el("small", null, f.nome) : null),
        el("p", { class: "rm-andamento" }, a.texto),
        el("span", { class: "rm-trilho", role: "img", "aria-label": `${pct}% arquivadas` }, el("i", { style: `width:${pct}%` }))),
      el("ol", { class: "rm-lista" }, f.changes.map(cartao)));
  }

  function desenhar() {
    const fases = filtrar(dados.fases, filtro);
    const caixa = $("#rm-raias");
    caixa.replaceChildren(...fases.map(raia));
    const total = fases.reduce((t, f) => t + f.changes.length, 0);
    $("#rm-status").textContent = dados.totais.changes === 0 ? "Este projeto ainda não tem Changes."
      : total === 0 ? "Nenhuma Change passa nos filtros." : (filtro.estados || filtro.prontas) ? `${plural(total, "Change", "Changes")} nos filtros.` : "";
    if (selecionada && !caixa.querySelector(`[data-id="${CSS.escape(selecionada)}"]`)) selecionar(null);
    else realcar();
  }

  function realcar() {
    const caixa = $("#rm-raias");
    caixa.classList.toggle("rm-com-foco", !!selecionada);
    const rel = selecionada ? relacionados(dados.fases, selecionada) : null;
    for (const b of caixa.querySelectorAll(".rm-cartao")) {
      const id = b.dataset.id;
      const papel = !rel ? null : id === selecionada ? "atual" : rel.dependencias.has(id) ? "dependencia" : rel.dependentes.has(id) ? "dependente" : null;
      if (papel) b.dataset.papel = papel; else delete b.dataset.papel;
      b.setAttribute("aria-pressed", String(id === selecionada));
    }
  }

  function achar(id) {
    for (const f of dados.fases) { const c = f.changes.find((x) => x.id === id); if (c) return { c, f }; }
    return null;
  }

  function listaIds(rotulo, ids) {
    if (!ids.length) return null;
    return el("p", null, el("strong", null, rotulo + ": "), ...ids.flatMap((id, i) => {
      const alvo = achar(id);
      const item = alvo ? el("button", { type: "button", class: "rm-ir", "data-ir": id }, curto(id) + ` (${ROTULO[alvo.c.estado]})`)
        : el("span", { class: "rm-ausente-txt" }, id + " (inexistente)");
      return i ? [", ", item] : [item];
    }));
  }

  function detalhe() {
    const caixa = $("#rm-detalhe");
    const achado = selecionada && achar(selecionada);
    if (!achado) { caixa.hidden = true; caixa.replaceChildren(); return; }
    const { c, f } = achado;
    caixa.hidden = false;
    caixa.replaceChildren(
      el("div", { class: "rm-det-cab" },
        el("h2", null, c.titulo),
        el("button", { type: "button", class: "rm-fechar", "aria-label": "Fechar detalhe" }, "×")),
      el("p", { class: "rm-det-meta", "data-estado": c.estado }, el("span", { class: "rm-estado" }, ROTULO[c.estado]),
        ` · ${f.id === "sem-fase" ? "sem fase" : f.id} · revisão ${c.revisao}` + (c.tarefas.total ? ` · ${fmt(c.tarefas.concluidas)} de ${fmt(c.tarefas.total)} tarefas` : "")),
      c.pronta ? el("p", { class: "rm-det-ok" }, "Pronta para começar: todas as dependências estão arquivadas.")
        : c.bloqueadaPor.length && ["rascunho", "proposta", "aprovada"].includes(c.estado)
          ? el("p", null, `Aguarda ${fmt(c.bloqueadaPor.length)} de ${fmt(c.dependencias.length)} dependências serem arquivadas.`) : null,
      listaIds("Depende de", c.dependencias),
      listaIds("Dependentes", c.dependentes),
      el("a", { class: "rm-abrir", href: linkChange(c.id) }, "Abrir a Change"));
  }

  function selecionar(id, focar) {
    selecionada = id;
    realcar();
    detalhe();
    if (id && focar) {
      const b = $(`#rm-raias [data-id="${CSS.escape(id)}"]`);
      if (b) { b.focus(); b.scrollIntoView({ block: "nearest", inline: "nearest" }); }
    }
  }

  $("#rm-raias").addEventListener("click", (ev) => {
    const b = ev.target.closest(".rm-cartao");
    if (b) selecionar(selecionada === b.dataset.id ? null : b.dataset.id);
  });
  $("#rm-detalhe").addEventListener("click", (ev) => {
    if (ev.target.closest(".rm-fechar")) { const antes = selecionada; selecionar(null); const b = antes && $(`#rm-raias [data-id="${CSS.escape(antes)}"]`); if (b) b.focus(); return; }
    const ir = ev.target.closest("[data-ir]");
    if (ir) {
      if (!$(`#rm-raias [data-id="${CSS.escape(ir.dataset.ir)}"]`)) {  // escondida pelo filtro: limpa os filtros
        filtro.estados = null; filtro.prontas = false;
        for (const b of document.querySelectorAll("#rm-filtros button")) b.setAttribute("aria-pressed", "false");
        desenhar();
      }
      selecionar(ir.dataset.ir, true);
    }
  });
  document.addEventListener("keydown", (ev) => { if (ev.key === "Escape" && selecionada) selecionar(null); });

  async function iniciar() {
    try {
      const r = await fetch("roadmap.json", { cache: "no-store" });
      if (!r.ok) throw new Error(`Erro HTTP ${r.status}`);
      dados = await r.json();
      const t = dados.totais;
      $("#rm-totais").textContent = `${plural(t.changes, "Change", "Changes")} em ${plural(dados.fases.length, "raia", "raias")} · ${plural(t.prontas, "pronta", "prontas")} para começar`;
      filtros(dados);
      desenhar();
      const inicial = new URLSearchParams(location.hash.slice(1)).get("m");
      if (inicial && achar(inicial)) selecionar(inicial, true);
    } catch (e) {
      $("#rm-status").textContent = "Não foi possível carregar o roadmap: " + e.message;
    } finally {
      $("#rm-raias").removeAttribute("aria-busy");
    }
  }

  const logo = document.querySelector(".barra .logo");
  if (logo && raiz.KG && raiz.KG.icone) logo.innerHTML = raiz.KG.icone("logo");
  const seletor = raiz.KGTemas.seletor((idTema) => {
    document.documentElement.dataset.tema = idTema;
    try { localStorage.setItem(document.documentElement.dataset.temaChave, JSON.stringify(idTema)); } catch (e) { /* sem armazenamento */ }
  });
  $("#rm-tema").addEventListener("click", () => seletor.abrir());
  iniciar();
})(typeof window !== "undefined" ? window : globalThis);
