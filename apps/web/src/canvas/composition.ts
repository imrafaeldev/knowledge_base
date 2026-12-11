// Motor de composição: número de colunas a partir da quantidade de itens e da largura medida (composicao.js do viewer).

/** Melhor número de colunas (1..máximo) para `n` itens: cabe na largura, evita órfão e buracos, e depois menos linhas. */
export function columns(n: number, width: number, min = 220, max = 4, gap = 16): number {
  if (!(n > 1)) return 1;
  let best = 1;
  let bestCost = Infinity;
  for (let c = 1; c <= Math.min(max, n); c++) {
    if (c > 1 && c * min + (c - 1) * gap > width) break;
    const rest = n % c;
    let cost = Math.ceil(n / c);
    if (rest === 1 && c > 1) cost += 10;
    if (rest) cost += (c - rest) * 2;
    if (cost < bestCost) {
      bestCost = cost;
      best = c;
    }
  }
  return best;
}
