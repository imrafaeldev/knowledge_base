/* Trilhas são canvases normais; este módulo só conduz a navegação e guarda o progresso local. */
(function () {
  "use strict";
  const KG = window.KG;
  const { $, estado } = KG;
  const cache = new Map();
  const progresso = (id) => KG.prefLer("trilha:" + id, { passo: 1, vistos: [] });
  const trilhas = () => (estado.canvases || []).filter((c) => c.trilha);
  let ativa = null;

  async function obter(id) {
    if (cache.has(id)) return cache.get(id);
    const r = await fetch("canvas/" + encodeURIComponent(id) + ".json", { cache: "no-store" });
    if (!r.ok) throw new Error("trilha indisponível");
    const doc = await r.json();
    cache.set(id, doc);
    return doc;
  }

  function linkContinuar(doc) {
    const p = progresso(doc.id);
    const b = document.createElement("button");
    b.type = "button";
    b.className = "trilha-continuar";
    b.textContent = `Continuar no passo ${p.passo || 1}`;
    b.addEventListener("click", () => selecionar(doc.id, p.passo || 1, true));
    return b;
  }

  function montarLista() {
    const sec = $("#sec-trilhas");
    const ul = $("#trilhas-lista");
    const lista = trilhas();
    if (!sec || !ul) return;
    sec.hidden = !lista.length;
    if (!lista.length) return;
    $("#trilhas-resumo").textContent = String(lista.length);
    ul.replaceChildren();
    for (const resumo of lista) {
      const li = document.createElement("li");
      const b = document.createElement("button");
      b.type = "button";
      b.className = "canvas-item trilha-entrada";
      b.dataset.trilha = resumo.id;
      b.append(document.createElement("strong"));
      b.firstElementChild.textContent = resumo.titulo;
      const meta = document.createElement("small");
      const t = resumo.trilha;
      meta.textContent = `${t.dominio || "sem domínio"} · ${t.publico} · ${t.passos} passos · ${t.minutos} min` +
        (resumo.estado === "desatualizado" ? " · desatualizada" : "");
      b.append(meta);
      li.append(b, linkContinuar(resumo));
      ul.append(li);
    }
  }

  async function iniciar(id) {
    try {
      const doc = await obter(id);
      ativa = doc;
      KG.reescrever((f) => { f.t = id; f.passo = 1; });
      KG.espaco.abrir(id);
      guardarPasso(1);
      renderizar(doc);
    } catch (e) {
      KG.anunciar("Não foi possível abrir a trilha: " + e.message);
    }
  }

  async function selecionar(id, passo, abrirAlvo) {
    try {
      const doc = await obter(id);
      ativa = doc;
      const n = Math.max(1, Math.min(doc.trilha.passos.length, passo));
      KG.reescrever((f) => { f.t = id; f.passo = n; });
      if (abrirAlvo) abrirPasso(n);
      else renderizar(doc);
    } catch (e) {
      KG.anunciar("Não foi possível abrir a trilha: " + e.message);
    }
  }

  function guardarPasso(n) {
    const p = progresso(ativa.id);
    p.passo = n;
    p.vistos = [...new Set([...(p.vistos || []), n])].sort((a, b) => a - b);
    KG.prefEscrever("trilha:" + ativa.id, p);
  }

  function abrirPasso(n) {
    if (!ativa) return;
    const passo = ativa.trilha.passos[n - 1];
    if (!passo) return;
    KG.reescrever((f) => { f.t = ativa.id; f.passo = n; });
    guardarPasso(n);
    if (passo.canvas) KG.espaco.abrir(passo.canvas, { secao: passo.secao });
    else {
      KG.espaco.fechar();
      KG.reescrever((f) => { f.t = ativa.id; f.passo = n; f.sel = passo.no; });
      KG.selecionar(passo.no, true);
    }
    renderizar(ativa);
  }

  function renderizar(doc) {
    const trail = doc.trilha;
    const n = KG.lerFiltros().passo || 1;
    const p = trail.passos[n - 1];
    const summary = trilhas().find((t) => t.id === doc.id);
    $("#trilha-condutor").hidden = false;
    $("#trilha-contexto").textContent = `${trail.dominio || "sem domínio"} · ${trail.publico}`;
    $("#trilha-titulo").textContent = doc.titulo;
    $("#trilha-porque").textContent = `Passo ${n}: ${p.porque}`;
    $("#trilha-intro").textContent = doc.descricao || "A introdução completa está no canvas da trilha.";
    $("#trilha-intro").hidden = false;
    const avisos = summary && summary.divergencias || [];
    const canvasDesatualizado = summary && summary.passosCanvasDesatualizados || [];
    const aviso = $("#trilha-desatualizada");
    aviso.hidden = !(summary && summary.estado === "desatualizado") && !canvasDesatualizado.length;
    aviso.textContent = summary && summary.estado === "desatualizado"
      ? "Trilha desatualizada: " + avisos.join("; ")
      : canvasDesatualizado.length ? `Canvas desatualizado no passo ${canvasDesatualizado.map((x) => x.passo).join(", ")}` : "";
    const local = progresso(doc.id);
    $("#trilha-progresso").textContent = `${(local.vistos || []).length} de ${trail.passos.length} passos vistos · ${n} de ${trail.passos.length}`;
    $("#trilha-anterior").disabled = n <= 1;
    $("#trilha-proximo").disabled = n >= trail.passos.length;
  }

  function abrirIntroducao() {
    if (!ativa) return;
    KG.reescrever((f) => { f.t = ativa.id; });
    KG.espaco.abrir(ativa.id);
  }

  function montar(f) {
    montarLista();
    $("#trilhas-lista")?.addEventListener("click", (e) => {
      const b = e.target.closest("[data-trilha]");
      if (b) iniciar(b.dataset.trilha);
    });
    $("#trilha-anterior").addEventListener("click", () => { if (ativa) abrirPasso(KG.lerFiltros().passo - 1); });
    $("#trilha-proximo").addEventListener("click", () => { if (ativa) abrirPasso(KG.lerFiltros().passo + 1); });
    $("#trilha-abrir-passo").addEventListener("click", () => { if (ativa) abrirPasso(KG.lerFiltros().passo); });
    $("#trilha-introducao").addEventListener("click", abrirIntroducao);
    $("#trilha-fechar").addEventListener("click", () => {
      $("#trilha-condutor").hidden = true;
      KG.reescrever((x) => { x.t = ""; });
      ativa = null;
    });
    if (f.t) selecionar(f.t, f.passo || 1, !f.c && !f.sel);
  }

  KG.trilhas = { montar, abrirPasso, iniciar };
})();
