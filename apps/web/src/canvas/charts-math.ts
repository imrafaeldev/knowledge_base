// Matemática dos gráficos: escalas, faixas do histograma e formatação. Funções puras, testadas em charts-math.test.ts.

export interface Scale {
  min: number;
  max: number;
  ticks: number[];
}

/** Escala "bonita": limites e marcas em 1, 2 ou 5 × 10^n. Sempre `min < max`. */
export function niceScale(lo: number, hi: number, count = 5): Scale {
  if (!isFinite(lo) || !isFinite(hi)) return { min: 0, max: 1, ticks: [0, 1] };
  if (lo === hi) {
    if (lo === 0) return { min: 0, max: 1, ticks: [0, 0.5, 1] };
    const pad = Math.abs(lo) * 0.1;
    lo -= pad;
    hi += pad;
  }
  const raw = (hi - lo) / Math.max(1, count);
  const pow = 10 ** Math.floor(Math.log10(raw));
  const f = raw / pow;
  const step = (f <= 1 ? 1 : f <= 2 ? 2 : f <= 5 ? 5 : 10) * pow;
  const min = Math.floor(lo / step) * step;
  const max = Math.ceil(hi / step) * step;
  const ticks: number[] = [];
  for (let v = min; v <= max + step / 2; v += step) ticks.push(Math.round(v / step) * step);
  return { min, max, ticks };
}

export interface Bin {
  from: number;
  to: number;
  count: number;
}

/** Faixas de igual largura; sem `bins` usa a raiz do total (limitada a 1..20), como o visualizador original. */
export function histogram(values: number[], bins?: number): Bin[] {
  const nums = values.filter((v) => typeof v === "number" && isFinite(v));
  if (!nums.length) return [];
  const n = Math.max(1, Math.min(20, bins || Math.ceil(Math.sqrt(nums.length))));
  const lo = Math.min(...nums);
  const hi = Math.max(...nums);
  if (lo === hi) return [{ from: lo, to: hi, count: nums.length }];
  const width = (hi - lo) / n;
  const out: Bin[] = Array.from({ length: n }, (_, i) => ({ from: lo + i * width, to: lo + (i + 1) * width, count: 0 }));
  for (const v of nums) out[Math.min(n - 1, Math.floor((v - lo) / width))].count++;
  return out;
}

export function formatNumber(v: number, max = 2): string {
  return v.toLocaleString("pt-BR", { maximumFractionDigits: max });
}

/** Cor da série `i`: variáveis CSS `--serie-1…6`, que mudam com o tema. */
export const seriesColor = (i: number) => `var(--serie-${(i % 6) + 1})`;

const NUM = new Intl.NumberFormat("pt-BR", { maximumFractionDigits: 2 });
const PCT = new Intl.NumberFormat("pt-BR", { style: "percent", maximumFractionDigits: 1 });

/** Número em pt-BR; `null` (buraco de medição) vira "—". */
export const fmtNum = (v: number | null | undefined) => (v == null ? "—" : NUM.format(Number(v) || 0));
export const fmtPct = (v: number) => PCT.format(v);

/** Fração de cada valor no total positivo (0 quando o total é zero). */
export function percentages(values: number[]): number[] {
  const total = values.reduce((sum, v) => sum + Math.max(0, Number(v) || 0), 0);
  return values.map((v) => (total > 0 ? Math.max(0, Number(v) || 0) / total : 0));
}
