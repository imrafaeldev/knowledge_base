/* Motor de composição: número de colunas a partir da quantidade de itens e da largura medida (design.md D3).
 * Puro; roda no navegador e no Node (testes). */
(function (raiz) {
  "use strict";

  /** Melhor número de colunas (1..maximo) para n itens: cabe na largura, evita órfão e buracos, e depois menos linhas. */
  function colunas(n, largura, minimo, maximo, gap) {
    minimo = minimo || 220; maximo = maximo || 4; gap = gap == null ? 16 : gap;
    if (!(n > 1)) return 1;
    let melhor = 1, custoMelhor = Infinity;
    for (let c = 1; c <= Math.min(maximo, n); c++) {
      if (c > 1 && c * minimo + (c - 1) * gap > largura) break;
      const resto = n % c;
      let custo = Math.ceil(n / c);
      if (resto === 1 && c > 1) custo += 10;
      if (resto) custo += (c - resto) * 2;
      if (custo < custoMelhor) { custoMelhor = custo; melhor = c; }
    }
    return melhor;
  }

  const api = { colunas };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  raiz.KGC = raiz.KGC || {};
  Object.assign(raiz.KGC, api);
})(typeof window !== "undefined" ? window : globalThis);
