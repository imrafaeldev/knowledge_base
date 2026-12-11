/* Documentação profunda no leitor (spec conhecimento-canvas/documentacao-profunda, "Navegação no leitor"): índice com
 * pedido, estado efetivo, capítulos, níveis, cobertura e alegações; páginas com trilha, nível, anterior/próxima,
 * aprofundar/fundamentos e evidências por seção. Os modos de leitura continuam independentes do nível. */
(function () {
  "use strict";
  const KGC = window.KGC;
  const { el } = KGC;
  const NIVEL = { 1: "N1 · fundamentos", 2: "N2 · funcionamento", 3: "N3 · implementação" };
  const NATUREZA = { observada: "fato observado", inferida: "inferência", incerta: "incerteza", hipotetica: "hipótese" };
  const ESTADO = { rascunho: "rascunho", revisado: "revisada", "revisao-desatualizada": "revisão desatualizada" };
  const LIGACAO = { aprofundar: "Aprofundar", resumir: "Resumo", relacionado: "Relacionado", prerequisito: "Fundamentos" };

  const cache = new Map();
  function obter(id) {
    if (!cache.has(id)) cache.set(id, KGC.obterJSON("canvas/" + encodeURIComponent(id) + ".json").catch(() => null));
    return cache.get(id);
  }
  const indiceResumo = () => KGC.obterJSON("canvas/indice.json").catch(() => []);
  const link = (canvasId, texto, attrs) => el("a", { href: KGC.montarHash({ c: canvasId, agora: KGC.estado.url.agora }), "data-canvas": canvasId, ...(attrs || {}) }, texto);
  const seloNatureza = (n) => el("span", { class: "selo natureza nat-" + n }, NATUREZA[n]);

  function alegacao(a, dd, g, agora) {
    const fontes = new Map((dd.fontes || []).map((f) => [f.id, f]));
    const desc = (f) => { const x = f.fonte || {}; return x.url || x.referencia || `${x.repo || "workspace"}:${x.caminho || ""}`; };
    return el("li", { class: "alegacao", "data-alegacao": a.id }, seloNatureza(a.natureza), " ", el("span", null, a.texto),
      (a.fontes || []).length ? el("div", { class: "meta" }, "fontes: ", (a.fontes || []).map((f) => el("code", null,
        desc(fontes.get(f) || {}) + (fontes.get(f) && !fontes.get(f).examinada ? " (não examinada)" : "")))) : null,
      (a.nos || []).length ? el("div", { class: "ligados" }, a.nos.map((n) => KGC.linkNo(n, g && g.nos.get(n), agora))) : null,
      a.justificativa ? el("div", { class: "v-detalhes" }, "por quê: " + a.justificativa) : null,
      a.lacuna ? el("div", { class: "v-detalhes" }, "lacuna: " + a.lacuna) : null);
  }

  // ---------------------------------------------------------------- índice

  async function painelIndice(ctx, alvo) {
    const dd = ctx.doc.documentacao;
    const resumo = await indiceResumo();
    const porId = new Map(resumo.map((r) => [r.id, r]));
    const estado = (porId.get(ctx.doc.id) || {}).estadoDeep || "rascunho";
    const paginas = new Map(dd.paginas.map((p) => [p.id, p]));
    const destinos = (lista) => (lista || []).map((d) => (d.indice ? el("span", null, "este índice")
      : paginas.get(d.pagina) ? link(paginas.get(d.pagina).canvas, paginas.get(d.pagina).titulo) : null));
    const caps = dd.capitulos.map((c) => el("section", { class: "deep-capitulo", "aria-labelledby": "cap-" + c.id },
      el("h3", { id: "cap-" + c.id }, c.titulo), c.objetivo ? el("p", { class: "lead" }, c.objetivo) : null,
      el("div", { class: "deep-niveis" }, [1, 2, 3].map((n) => {
        const ps = dd.paginas.filter((p) => p.capitulo === c.id && p.nivel === n);
        if (!ps.length) return null;
        return el("div", { class: "deep-nivel nivel-" + n }, el("h4", null, NIVEL[n]), el("ul", null, ps.map((p) => {
          const r = porId.get(p.canvas);
          return el("li", { "data-pagina": p.id }, r ? link(p.canvas, p.titulo) : el("span", null, p.titulo),
            r ? null : el("span", { class: "selo ausente" }, "ainda não criada"),
            r && r.estado === "desatualizado" ? el("span", { class: "selo desatualizado" }, "desatualizada") : null,
            p.objetivo ? el("div", { class: "v-detalhes" }, p.objetivo) : null);
        })));
      }))));
    const naturezas = Object.keys(NATUREZA).map((n) => [n, (dd.alegacoes || []).filter((a) => a.natureza === n).length]);
    alvo.replaceChildren(
      el("div", { class: "deep-cab" }, el("span", { class: "selo" }, "coleção deep"), el("span", { class: "selo " + estado, id: "estado-deep" }, ESTADO[estado] || estado),
        el("span", { class: "meta" }, `${dd.paginas.length} páginas · ${dd.capitulos.length} capítulos`)),
      el("div", { class: "deep-pedido" }, el("h2", null, "O pedido"), el("p", null, dd.pedido.resumo),
        el("div", { class: "meta" }, dd.pedido.publico ? el("span", null, "público: " + dd.pedido.publico) : null,
          dd.pedido.escopo ? el("span", null, "escopo: " + dd.pedido.escopo) : null),
        el("h3", null, "Perguntas e cobertura"), el("ul", { class: "deep-cobertura" }, dd.pedido.perguntas.map((q) => {
          const cob = (dd.cobertura || []).find((c) => c.pergunta === q.id);
          return el("li", { "data-pergunta": q.id }, el("strong", null, q.texto), " ",
            cob && cob.destinos.length ? el("span", null, "→ ", ...destinos(cob.destinos)) : el("span", { class: "selo ausente" }, "sem cobertura"),
            cob && cob.lacuna ? el("div", { class: "v-detalhes" }, "lacuna: " + cob.lacuna) : null);
        }))),
      el("div", { class: "deep-capitulos" }, el("h2", null, "Capítulos e níveis"), caps),
      el("details", { class: "deep-alegacoes" }, el("summary", null, "Alegações (" + naturezas.map(([n, k]) => `${k} ${NATUREZA[n]}`).join(", ") + ")"),
        el("ul", null, (dd.alegacoes || []).map((a) => alegacao(a, dd, ctx.grafo, ctx.agora)))),
      el("details", { class: "deep-etapas" }, el("summary", null, "Etapas e revisão"),
        el("ul", null, dd.etapas.map((e) => el("li", null, el("strong", null, e.id), `: ${e.estado}`, e.resumo ? " — " + e.resumo : "",
          ...(e.lacunas || []).map((l) => el("div", { class: "v-detalhes" }, "lacuna: " + l))))),
        el("ul", null, ((dd.revisao || {}).verificacoes || []).map((v) => el("li", null, `verificação ${v.tipo}: ${v.estado}`, v.por ? ` (${v.por})` : ""))),
        el("ul", null, ((dd.revisao || {}).achados || []).filter((a) => a.estado === "aberto").map((a) =>
          el("li", null, `achado ${a.severidade}: ${a.motivo}`)))));
  }

  // ---------------------------------------------------------------- página

  async function painelPagina(ctx, alvo) {
    const dp = ctx.doc.documentacao;
    const idx = await obter(dp.indice);
    if (!idx || !idx.documentacao) {
      alvo.replaceChildren(el("p", { class: "vazio" }, "Índice da coleção não encontrado: " + dp.indice));
      return;
    }
    const dd = idx.documentacao;
    const plano = dd.paginas.find((p) => p.id === dp.pagina) || {};
    const cap = dd.capitulos.find((c) => c.id === plano.capitulo) || {};
    const i = dd.paginas.findIndex((p) => p.id === dp.pagina);
    const ant = dd.paginas[i - 1], prox = dd.paginas[i + 1];
    const porId = new Map(dd.paginas.map((p) => [p.id, p]));
    const ligacoes = [];
    for (const l of dd.ligacoes || []) {
      if (l.de.pagina === dp.pagina && l.para.pagina && porId.get(l.para.pagina)) ligacoes.push([LIGACAO[l.tipo], porId.get(l.para.pagina), l.tipo]);
      if (l.para.pagina === dp.pagina && l.tipo === "aprofundar" && porId.get(l.de.pagina)) ligacoes.push(["Fundamentos", porId.get(l.de.pagina), "fundamentos"]);
    }
    const proprias = (dd.alegacoes || []).filter((a) => (a.destinos || []).some((d) => d.pagina === dp.pagina && !d.secao));
    alvo.replaceChildren(
      el("nav", { class: "deep-trilha meta", "aria-label": "Trilha da coleção" }, link(idx.id, idx.titulo), el("span", { "aria-hidden": "true" }, "›"),
        el("span", null, cap.titulo || plano.capitulo || ""), el("span", { "aria-hidden": "true" }, "›"), el("span", { "aria-current": "page" }, plano.titulo || ctx.doc.titulo)),
      el("div", { class: "deep-cab" }, el("span", { class: "selo nivel nivel-" + dp.nivel, id: "nivel-deep" }, NIVEL[dp.nivel])),
      ligacoes.length ? el("div", { class: "deep-ligacoes", role: "group", "aria-label": "Outros níveis" }, ligacoes.map(([rotulo, p, tipo]) =>
        link(p.canvas, `${rotulo}: ${p.titulo} (N${p.nivel})`, { class: "deep-link", "data-ligacao": tipo }))) : null,
      el("nav", { class: "guia deep-pager", "aria-label": "Páginas da coleção" },
        ant ? link(ant.canvas, "← " + ant.titulo, { "data-pager": "anterior" }) : el("span"),
        el("span", { class: "pos" }, `página ${i + 1} de ${dd.paginas.length}`),
        prox ? link(prox.canvas, prox.titulo + " →", { "data-pager": "proxima" }) : el("span")),
      proprias.length ? el("details", { class: "deep-evidencias" }, el("summary", null, `Evidências da página (${proprias.length})`),
        el("ul", null, proprias.map((a) => alegacao(a, dd, ctx.grafo, ctx.agora)))) : null);
  }

  KGC.extensoes.topo.push((ctx) => {
    const dd = ctx.doc.documentacao;
    if (!dd) return null;
    const alvo = el("section", { class: "deep", id: "deep", "aria-label": dd.papel === "indice" ? "Coleção deep" : "Navegação da coleção" },
      el("p", { class: "vazio" }, "Carregando a coleção…"));
    (dd.papel === "indice" ? painelIndice : painelPagina)(ctx, alvo).catch((e) => { console.error(e); });
    return alvo;
  });

  KGC.extensoes.secao.push((ctx, s) => {
    const dp = ctx.doc.documentacao;
    if (!dp) return null;
    const corpo = el("ul");
    const det = el("details", { class: "deep-evidencias", "data-evidencias": s.id, hidden: true }, el("summary", null, "Evidências"), corpo);
    const preencher = (dd) => {
      const alvoOk = (d) => (dp.papel === "indice" ? d.indice : d.pagina === dp.pagina) && d.secao === s.id;
      const lista = (dd.alegacoes || []).filter((a) => (a.destinos || []).some(alvoOk));
      if (!lista.length) return;
      det.querySelector("summary").textContent = `Evidências desta seção (${lista.length})`;
      corpo.replaceChildren(...lista.map((a) => alegacao(a, dd, ctx.grafo, ctx.agora)));
      det.hidden = false;
    };
    if (dp.papel === "indice") preencher(dp);
    else obter(dp.indice).then((idx) => idx && idx.documentacao && preencher(idx.documentacao));
    return det;
  });
})();
