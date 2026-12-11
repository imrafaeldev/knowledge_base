/* Destaques semânticos: correspondência literal, sem acento e sem diferenciar maiúsculas, frase mais longa primeiro,
 * respeitando limites de palavra (spec conhecimento-canvas/destaques-semanticos). Puro. */
(function (raiz) {
  "use strict";

  const PAPEIS = ["conceito", "mecanismo", "evidencia", "risco", "conclusao"];
  const NOME = { conceito: "conceito", mecanismo: "mecanismo", evidencia: "evidência", risco: "risco", conclusao: "conclusão" };
  const PALAVRA = /[\p{L}\p{N}_]/u;

  /** Texto normalizado e, para cada caractere normalizado, o índice do caractere original. */
  function normalizarComMapa(texto) {
    let norm = "";
    const mapa = [];
    let i = 0;
    for (const ch of texto) {
      const n = ch.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
      for (const c of n) { norm += c; mapa.push(i); }
      i += ch.length;
    }
    mapa.push(texto.length);
    return { norm, mapa };
  }

  function normalizar(t) { return normalizarComMapa(t).norm.replace(/\s+/g, " ").trim(); }

  function preparar(termos) {
    return (termos || []).filter((t) => t && t.texto && PAPEIS.includes(t.papel))
      .map((t) => ({ texto: t.texto, papel: t.papel, norm: normalizar(t.texto) }))
      .filter((t) => t.norm.length >= 2)
      .sort((a, b) => b.norm.length - a.norm.length || (a.norm < b.norm ? -1 : 1));
  }

  /** Ocorrências [{inicio, fim, papel, termo}] em `texto` (índices do texto original), sem sobreposição. */
  function encontrar(texto, preparados) {
    if (!texto || !preparados || !preparados.length) return [];
    const { norm, mapa } = normalizarComMapa(texto);
    const ocupado = new Uint8Array(norm.length);
    const achados = [];
    for (const t of preparados) {
      let de = 0;
      for (;;) {
        const k = norm.indexOf(t.norm, de);
        if (k < 0) break;
        const f = k + t.norm.length;
        de = k + 1;
        if ((k > 0 && PALAVRA.test(norm[k - 1])) || (f < norm.length && PALAVRA.test(norm[f]))) continue;
        let livre = true;
        for (let j = k; j < f; j++) if (ocupado[j]) { livre = false; break; }
        if (!livre) continue;
        for (let j = k; j < f; j++) ocupado[j] = 1;
        achados.push({ inicio: mapa[k], fim: mapa[f], papel: t.papel, termo: t.texto });
      }
    }
    return achados.sort((a, b) => a.inicio - b.inicio);
  }

  const api = { PAPEIS, NOME_PAPEL: NOME, preparar, encontrar, normalizarComMapa };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGC = raiz.KGC || {};
  Object.assign(raiz.KGC, api);
})(typeof window !== "undefined" ? window : globalThis);
