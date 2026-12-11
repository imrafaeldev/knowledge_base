/* Leitura única: posição (seção atual), Foco e índice, com a URL como fonte (spec conhecimento-canvas/leitor,
 * "Uma posição de leitura" e "Perfis legados convertidos"). Puro; roda no navegador e no Node. */
(function (raiz) {
  "use strict";

  // chaves aceitas no hash; "perfil" só é lido (legado) e nunca escrito
  const CHAVES = ["c", "secao", "foco", "perfil", "q", "no", "tag", "agora", "comparar", "diff"];
  const ESCRITAS = ["c", "secao", "foco", "q", "no", "tag", "agora"];
  // tabela única do legado: os três modos antigos viram estados da leitura única
  const LEGADO = { guiado: { foco: true }, "visao-geral": { indiceAberto: true }, explorar: {} };

  function lerHash(hash) {
    const p = new URLSearchParams(String(hash || "").replace(/^#/, ""));
    const out = {};
    for (const k of CHAVES) if (p.get(k)) out[k] = p.get(k);
    return out;
  }

  function montarHash(estado) {
    const p = new URLSearchParams();
    for (const k of ESCRITAS) {
      const v = estado[k];
      if (k === "foco") { if (v === true || v === "1") p.set("foco", "1"); continue; }
      if (v) p.set(k, v);
    }
    const s = p.toString();
    return s ? "#" + s : "";
  }

  function converterPerfil(perfil) {
    return Object.prototype.hasOwnProperty.call(LEGADO, perfil) ? LEGADO[perfil] : null;
  }

  /** Unidades de leitura: as seções ou, sem seções, o documento inteiro como uma unidade. */
  function unidades(doc) {
    const s = (doc && doc.secoes) || [];
    if (!s.length) return [{ id: "documento", titulo: (doc && doc.titulo) || "", lead: (doc && doc.descricao) || "", unica: true }];
    return s.map((x) => ({ id: x.id, titulo: x.titulo, lead: x.lead || "", pergunta: x.pergunta || "" }));
  }

  /** Preferência do documento: `apresentacao.foco`, ou o legado `apresentacao.perfil` convertido. */
  function preferenciaDoc(doc) {
    const a = (doc && doc.apresentacao) || {};
    if (typeof a.foco === "boolean") return { foco: a.foco, indiceAberto: false };
    const c = converterPerfil(a.perfil) || {};
    return { foco: !!c.foco, indiceAberto: !!c.indiceAberto };
  }

  /**
   * Estado efetivo da leitura. Ordem: URL nova (`foco`), URL legada (`perfil`), documento, padrão.
   * @param lembrado {ultima?: string} progresso guardado no navegador (para "Continuar em")
   * @returns {secao, indice, total, foco, indiceAberto, continuar, reescrever, temSecoes, secaoValida}
   */
  function resolver(doc, url, lembrado) {
    url = url || {};
    const us = unidades(doc);
    const temSecoes = !!((doc && doc.secoes) || []).length;
    let foco, indiceAberto = false;
    const legado = url.perfil ? converterPerfil(url.perfil) : null;
    if (url.foco) foco = url.foco === "1";
    else if (legado) { foco = !!legado.foco; indiceAberto = !!legado.indiceAberto; }
    else { const pref = preferenciaDoc(doc); foco = pref.foco; indiceAberto = pref.indiceAberto; }
    const i = url.secao ? us.findIndex((u) => u.id === url.secao) : -1;
    const secao = us[i >= 0 ? i : 0].id;
    let continuar = null;
    if (!url.secao && temSecoes && lembrado && lembrado.ultima && lembrado.ultima !== us[0].id && us.some((u) => u.id === lembrado.ultima)) {
      continuar = lembrado.ultima;
    }
    // URL com `perfil` é reescrita na forma nova (sem perder as demais chaves)
    let reescrever = null;
    if (url.perfil) {
      const novo = { ...url, foco: temSecoes && foco };
      delete novo.perfil;
      reescrever = montarHash(novo);
    }
    return { secao, indice: i >= 0 ? i : 0, total: us.length, foco: temSecoes && foco, indiceAberto: temSecoes && indiceAberto,
      continuar, reescrever, temSecoes, secaoValida: i >= 0 };
  }

  function vizinhas(doc, secaoId) {
    const us = unidades(doc);
    const i = Math.max(0, us.findIndex((u) => u.id === secaoId));
    return { posicao: i + 1, total: us.length, anterior: i > 0 ? us[i - 1].id : null, proxima: i < us.length - 1 ? us[i + 1].id : null };
  }

  const api = { LEGADO, lerHash, montarHash, converterPerfil, unidades, preferenciaDoc, resolver, vizinhas };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGC = raiz.KGC || {};
  Object.assign(raiz.KGC, api);
})(typeof window !== "undefined" ? window : globalThis);
