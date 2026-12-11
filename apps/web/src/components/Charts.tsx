// Gráficos estatísticos do canvas e do inspector do grafo (graficos.js do viewer): barras, linhas, área, pizza,
// dispersão e histograma, em SVG e sem biblioteca. Cada gráfico traz o resumo por aria-label, a legenda em texto e os
// dados numa tabela. Celular: barras deitadas e desenho na largura da tela, para o texto sair no tamanho real.
import type { ReactNode } from "react";
import { fmtNum, fmtPct, histogram, niceScale, percentages } from "../canvas/charts-math";
import { T } from "../i18n";
import { useMobile } from "../layers";

/* eslint-disable @typescript-eslint/no-explicit-any */
type Block = Record<string, any>;

const R = T.reader.charts;
const PROC = T.blocks.provenance;
const cls = (i: number) => `g-c${(i % 8) + 1}`;
const short = (t: string, max: number) => (t.length > max ? `${t.slice(0, Math.max(1, max - 1))}…` : t);
const mark = (p?: string) => (p === "inferido" || p === "hipotetico" ? ` proc-${p}` : "");

interface NSeries {
  rotulo: string;
  procedencia?: string;
  valores: (number | null)[];
}
interface Normalized {
  categorias: string[];
  series: NSeries[];
  unidade: string;
}

/** Normaliza categorias/séries; `null` num valor = sem medição naquela categoria (o desenho pula o buraco). */
function normalize(d: Block): Normalized | null {
  const categorias = Array.isArray(d.categorias) ? d.categorias.map(String) : [];
  if (!categorias.length) return null;
  const series = (Array.isArray(d.series) ? d.series : [])
    .map((s: Block, i: number) => ({
      rotulo: String(s?.rotulo || R.series(i + 1)),
      procedencia: s?.procedencia as string | undefined,
      valores: (Array.isArray(s?.valores) ? s.valores : []).map((v: unknown) => (v == null || v === "" ? null : Number(v))) as (number | null)[],
    }))
    .filter((s: NSeries) => s.valores.length === categorias.length && s.valores.some((v) => v != null && Number.isFinite(v)));
  if (!series.length) return null;
  return { categorias, series, unidade: d.unidade ? String(d.unidade) : "" };
}

const finite = (vs: (number | null)[]) => vs.filter((v): v is number => v != null && Number.isFinite(v));
const summary = (label: string | undefined, kind: string, cats: number, series: number) => R.summary(label, kind, cats, series);

interface LegendItem {
  label: string;
  cls: string;
  value?: string;
  provenance?: string;
}

function Legend({ items }: { items: LegendItem[] }) {
  if (!items.length) return null;
  return (
    <ul className="g-legenda">
      {items.map((it, i) => (
        <li key={i}>
          <span className={`g-amostra ${it.cls}`} aria-hidden />
          <span>{it.label}</span>
          {it.value && <span className="g-valor-legenda"> {it.value}</span>}
          {it.provenance && <span className="g-proc"> — {PROC[it.provenance] ?? it.provenance}</span>}
        </li>
      ))}
    </ul>
  );
}

function DataTable({ head, rows, label }: { head: string[]; rows: ReactNode[][]; label: string }) {
  return (
    <details className="g-dados">
      <summary>{R.seeTable}</summary>
      <div className="tabela" role="region" tabIndex={0} aria-label={label}>
        <table>
          <thead>
            <tr>
              {head.map((h, i) => (
                <th scope="col" key={i}>
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {rows.map((r, i) => (
              <tr key={i}>
                {r.map((c, j) => (j === 0 ? <th scope="row" key={j}>{c}</th> : <td key={j}>{c}</td>))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </details>
  );
}

function Figure({ kind, label, children, legend, table }: { kind: string; label?: string; children: ReactNode; legend?: LegendItem[]; table?: ReactNode }) {
  return (
    <figure className={`grafico grafico-${kind}`}>
      <div className="g-regiao" role="region" tabIndex={0} aria-label={R.regionLabel(label)}>
        {children}
      </div>
      {legend && <Legend items={legend} />}
      {table}
    </figure>
  );
}

const Empty = ({ text }: { text?: string }) => (
  <p className="g-vazio" role="note">
    {text ?? R.noData}
  </p>
);

// ------------------------------------------------------------------ eixos

interface Box {
  top: number;
  left: number;
  width: number;
  height: number;
}

function AxisY({ esc, box, unit }: { esc: ReturnType<typeof niceScale>; box: Box; unit?: string }) {
  const y = (v: number) => box.top + box.height * (1 - (v - esc.min) / (esc.max - esc.min || 1));
  return (
    <>
      {esc.ticks.map((v) => (
        <g key={v}>
          <line className="g-grade" x1={box.left} x2={box.left + box.width} y1={y(v)} y2={y(v)} />
          <text className="g-eixo" x={box.left - 8} y={y(v) + 4} textAnchor="end">
            {fmtNum(v)}
          </text>
        </g>
      ))}
      <line className="g-eixo-linha" x1={box.left} x2={box.left} y1={box.top} y2={box.top + box.height} />
      {unit && (
        <text className="g-unidade" x={box.left} y={box.top - 8}>
          {unit}
        </text>
      )}
    </>
  );
}

function AxisX({ cats, xs, y }: { cats: string[]; xs: number[]; y: number }) {
  const rotate = cats.some((c) => c.length > 10) || cats.length > 5;
  return (
    <>
      {cats.map((c, i) => (
        <text key={i} className="g-cat" x={xs[i]} y={y + (rotate ? 12 : 14)} textAnchor={rotate ? "end" : "middle"} transform={rotate ? `rotate(-28 ${xs[i]} ${y + 12})` : undefined}>
          <title>{c}</title>
          {short(c, rotate ? 20 : 14)}
        </text>
      ))}
    </>
  );
}

const withUnit = (u: string, v: string) => (u ? `${v} ${u}` : v);
const seriesTable = (d: Normalized, label: string) => (
  <DataTable
    head={[R.category, ...d.series.map((s) => s.rotulo + (d.unidade ? ` (${d.unidade})` : ""))]}
    rows={d.categorias.map((c, i) => [c, ...d.series.map((s) => fmtNum(s.valores[i]))])}
    label={label}
  />
);
const seriesLegend = (d: Normalized): LegendItem[] => d.series.map((s, i) => ({ label: s.rotulo, cls: cls(i), provenance: s.procedencia }));

interface ChartProps {
  data: Block;
  label?: string;
  /** força o desenho de celular (padrão: tela estreita) */
  compact?: boolean;
}

// ------------------------------------------------------------------ barras

export function BarsChart({ data, label, compact }: ChartProps) {
  const mobile = useMobile();
  const d = normalize(data ?? {});
  if (!d) return <Empty />;
  const values = finite(d.series.flatMap((s) => s.valores));
  if (!values.length) return <Empty text={R.noValues} />;
  const esc = niceScale(Math.min(0, ...values), Math.max(0, ...values), 4);
  const tableLabel = R.dataOf(R.kinds.barras);
  if (compact ?? mobile) {
    const W = 340;
    const valueLabel = (v: number) => withUnit(d.unidade, fmtNum(v));
    const reserve = Math.min(110, Math.max(...values.map((v) => valueLabel(v).length)) * 7.6 + 10);
    const util = Math.max(80, W - reserve - 4);
    const x = (v: number) => 2 + (util * (v - esc.min)) / (esc.max - esc.min || 1);
    const barH = 16;
    const step = barH + 4;
    const head = 20;
    const tail = 12;
    const blockH = head + d.series.length * step + tail;
    const H = d.categorias.length * blockH;
    return (
      <Figure kind="barras" label={label} legend={seriesLegend(d)} table={seriesTable(d, tableLabel)}>
        <svg className="g-svg g-deitado" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={summary(label, R.kinds.barras, d.categorias.length, d.series.length)}>
          {esc.min < 0 && <line className="g-eixo-linha" x1={x(0)} x2={x(0)} y1={0} y2={H} />}
          {d.categorias.map((cat, i) => {
            const y0 = i * blockH;
            return (
              <g key={i}>
                <text className="g-cat" x={2} y={y0 + 14}>
                  <title>{cat}</title>
                  {short(cat, Math.floor(W / 8))}
                </text>
                {d.series.map((s, j) => {
                  const v = s.valores[i];
                  const y = y0 + head + j * step;
                  if (v == null)
                    return (
                      <text key={j} className="g-valor" x={x(0) + 4} y={y + 12}>
                        —
                      </text>
                    );
                  const a = x(Math.min(0, v));
                  const b = x(Math.max(0, v));
                  return (
                    <g key={j}>
                      <rect className={`g-barra ${cls(j)}${mark(s.procedencia)}`} x={a} y={y} width={Math.max(v === 0 ? 0 : 2, b - a)} height={barH} rx={2}>
                        <title>{`${cat} · ${s.rotulo}: ${valueLabel(v)}`}</title>
                      </rect>
                      <text className="g-valor" x={b + 6} y={y + 12}>
                        {valueLabel(v)}
                      </text>
                    </g>
                  );
                })}
              </g>
            );
          })}
        </svg>
      </Figure>
    );
  }
  const W = 560;
  const H = 280;
  const box: Box = { top: 24, left: 56, width: W - 72, height: H - 76 };
  const y = (v: number) => box.top + box.height * (1 - (v - esc.min) / (esc.max - esc.min || 1));
  const band = box.width / d.categorias.length;
  const group = band * 0.74;
  const bw = group / d.series.length;
  return (
    <Figure kind="barras" label={label} legend={seriesLegend(d)} table={seriesTable(d, tableLabel)}>
      <svg className="g-svg" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={summary(label, R.kinds.barras, d.categorias.length, d.series.length)}>
        <AxisY esc={esc} box={box} unit={d.unidade} />
        {d.categorias.map((cat, i) =>
          d.series.map((s, j) => {
            const v = s.valores[i];
            if (v == null) return null;
            const zero = y(0);
            const top = y(v);
            return (
              <rect
                key={`${i}-${j}`}
                className={`g-barra ${cls(j)}${mark(s.procedencia)}`}
                x={box.left + band * i + (band - group) / 2 + bw * j + 1}
                y={Math.min(zero, top)}
                width={Math.max(1, bw - 2)}
                height={v === 0 ? 0 : Math.max(1, Math.abs(top - zero))}
                rx={2}
              >
                <title>{`${cat} · ${s.rotulo}: ${withUnit(d.unidade, fmtNum(v))}`}</title>
              </rect>
            );
          }),
        )}
        <AxisX cats={d.categorias} xs={d.categorias.map((_, i) => box.left + band * i + band / 2)} y={box.top + box.height} />
      </svg>
    </Figure>
  );
}

// ------------------------------------------------------------------ linhas e área

export function LinesChart({ data, label, area = false, compact }: ChartProps & { area?: boolean }) {
  const mobile = useMobile();
  const d = normalize(data ?? {});
  if (!d) return <Empty />;
  const kind = area ? "area" : "linhas";
  const values = finite(d.series.flatMap((s) => s.valores));
  if (!values.length) return <Empty text={R.noValues} />;
  const small = compact ?? mobile;
  const W = small ? 380 : 560;
  const H = small ? 260 : 280;
  const box: Box = { top: 24, left: 56, width: W - 72, height: H - 76 };
  const esc = area ? niceScale(Math.min(0, ...values), Math.max(0, ...values), 4) : niceScale(Math.min(...values), Math.max(...values), 4);
  const y = (v: number) => box.top + box.height * (1 - (v - esc.min) / (esc.max - esc.min || 1));
  const xs = d.categorias.map((_, i) => box.left + (d.categorias.length === 1 ? box.width / 2 : (box.width * i) / (d.categorias.length - 1)));
  const base = y(Math.max(esc.min, Math.min(0, esc.max)));
  return (
    <Figure kind={kind} label={label} legend={seriesLegend(d)} table={seriesTable(d, R.dataOf(R.kinds[kind]))}>
      <svg className="g-svg" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={summary(label, R.kinds[kind], d.categorias.length, d.series.length)}>
        <AxisY esc={esc} box={box} unit={d.unidade} />
        {d.series.map((s, j) => {
          // segmentos contíguos: um buraco (null) interrompe a linha e a área, em vez de ligar os pontos
          const segments: { i: number; v: number }[][] = [];
          let cur: { i: number; v: number }[] = [];
          s.valores.forEach((v, i) => {
            if (v == null) {
              if (cur.length) segments.push(cur);
              cur = [];
              return;
            }
            cur.push({ i, v });
          });
          if (cur.length) segments.push(cur);
          return (
            <g key={j}>
              {segments.map((seg, k) => {
                const pts = seg.map((p) => `${xs[p.i]} ${y(p.v)}`);
                return (
                  <g key={k}>
                    {area && <path className={`g-area ${cls(j)}${mark(s.procedencia)}`} d={`M ${xs[seg[0].i]} ${base} L ${pts.join(" L ")} L ${xs[seg[seg.length - 1].i]} ${base} Z`} />}
                    {seg.length > 1 && <path className={`g-linha ${cls(j)}${mark(s.procedencia)}`} d={`M ${pts.join(" L ")}`} />}
                    {seg.map((p) => (
                      <circle key={p.i} className={`g-marca ${cls(j)}${mark(s.procedencia)}`} cx={xs[p.i]} cy={y(p.v)} r={3.2}>
                        <title>{`${d.categorias[p.i]} · ${s.rotulo}: ${withUnit(d.unidade, fmtNum(p.v))}`}</title>
                      </circle>
                    ))}
                  </g>
                );
              })}
            </g>
          );
        })}
        <AxisX cats={d.categorias} xs={xs} y={box.top + box.height} />
      </svg>
    </Figure>
  );
}

// ------------------------------------------------------------------ pizza

export function PieChart({ data, label, compact }: ChartProps) {
  const mobile = useMobile();
  const d = normalize(data ?? {});
  if (!d || d.series.length !== 1) return <Empty text={R.pieOneSeries} />;
  const values = d.series[0].valores.map((v) => v ?? 0);
  if (!(values.reduce((s, v) => s + v, 0) > 0)) return <Empty text={R.pieSum} />;
  const pcts = percentages(values);
  const small = compact ?? mobile;
  const W = small ? 380 : 560;
  const H = small ? 240 : 260;
  const r = Math.min(W, H) / 2 - 18;
  const cx = W / 2;
  const cy = H / 2;
  let ang = -Math.PI / 2;
  const slices = values.map((v, i) => {
    const step = pcts[i] * Math.PI * 2;
    let shape: ReactNode;
    if (step >= Math.PI * 2 - 1e-9) shape = <circle className={`g-fatia ${cls(i)}`} cx={cx} cy={cy} r={r} />;
    else {
      const x1 = cx + r * Math.cos(ang);
      const y1 = cy + r * Math.sin(ang);
      const x2 = cx + r * Math.cos(ang + step);
      const y2 = cy + r * Math.sin(ang + step);
      shape = <path className={`g-fatia ${cls(i)}`} d={`M ${cx} ${cy} L ${x1} ${y1} A ${r} ${r} 0 ${step > Math.PI ? 1 : 0} 1 ${x2} ${y2} Z`} />;
    }
    ang += step;
    return (
      <g key={i}>
        {shape}
        <title>{`${d.categorias[i]}: ${withUnit(d.unidade, fmtNum(v))} (${fmtPct(pcts[i])})`}</title>
      </g>
    );
  });
  return (
    <Figure
      kind="pizza"
      label={label}
      legend={d.categorias.map((c, i) => ({ label: c, cls: cls(i), value: `${withUnit(d.unidade, fmtNum(values[i]))} · ${fmtPct(pcts[i])}`, provenance: d.series[0].procedencia }))}
      table={
        <DataTable
          head={[R.category, d.series[0].rotulo + (d.unidade ? ` (${d.unidade})` : ""), R.share]}
          rows={d.categorias.map((c, i) => [c, fmtNum(values[i]), fmtPct(pcts[i])])}
          label={R.dataOf(R.kinds.pizza)}
        />
      }
    >
      <svg className="g-svg" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={summary(label, R.kinds.pizza, d.categorias.length, 1)}>
        {slices}
      </svg>
    </Figure>
  );
}

// ------------------------------------------------------------------ dispersão

export function ScatterChart({ data, label, compact }: ChartProps) {
  const mobile = useMobile();
  const pts = (Array.isArray(data?.pontos) ? data.pontos : [])
    .map((p: Block, i: number) => ({ rotulo: String(p?.rotulo || R.point(i + 1)), x: Number(p?.x), y: Number(p?.y), procedencia: p?.procedencia as string | undefined }))
    .filter((p: { x: number; y: number }) => Number.isFinite(p.x) && Number.isFinite(p.y));
  if (!pts.length) return <Empty />;
  const small = compact ?? mobile;
  const W = small ? 380 : 560;
  const H = small ? 280 : 300;
  const box: Box = { top: 24, left: 58, width: W - 74, height: H - 82 };
  const ex = niceScale(Math.min(...pts.map((p: { x: number }) => p.x)), Math.max(...pts.map((p: { x: number }) => p.x)), 4);
  const ey = niceScale(Math.min(...pts.map((p: { y: number }) => p.y)), Math.max(...pts.map((p: { y: number }) => p.y)), 4);
  const px = (v: number) => box.left + (box.width * (v - ex.min)) / (ex.max - ex.min || 1);
  const py = (v: number) => box.top + box.height * (1 - (v - ey.min) / (ey.max - ey.min || 1));
  return (
    <Figure
      kind="dispersao"
      label={label}
      table={
        <DataTable
          head={[data.eixoX || "X", data.eixoY || "Y", R.columns.point, T.blocks.columns.provenance]}
          rows={pts.map((p: Block) => [fmtNum(p.x), fmtNum(p.y), p.rotulo, PROC[p.procedencia] ?? T.blocks.undeclared])}
          label={R.dataOf(R.kinds.dispersao)}
        />
      }
    >
      <svg className="g-svg" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={R.scatterSummary(label, pts.length)}>
        {ey.ticks.map((v) => (
          <g key={`y${v}`}>
            <line className="g-grade" x1={box.left} x2={box.left + box.width} y1={py(v)} y2={py(v)} />
            <text className="g-eixo" x={box.left - 8} y={py(v) + 4} textAnchor="end">
              {fmtNum(v)}
            </text>
          </g>
        ))}
        {ex.ticks.map((v) => (
          <g key={`x${v}`}>
            <line className="g-grade" x1={px(v)} x2={px(v)} y1={box.top} y2={box.top + box.height} />
            <text className="g-eixo" x={px(v)} y={box.top + box.height + 16} textAnchor="middle">
              {fmtNum(v)}
            </text>
          </g>
        ))}
        <line className="g-eixo-linha" x1={box.left} x2={box.left} y1={box.top} y2={box.top + box.height} />
        <line className="g-eixo-linha" x1={box.left} x2={box.left + box.width} y1={box.top + box.height} y2={box.top + box.height} />
        {data.eixoX && (
          <text className="g-unidade" x={box.left + box.width} y={box.top + box.height + 34} textAnchor="end">
            {data.eixoX}
          </text>
        )}
        {data.eixoY && (
          <text className="g-unidade" x={box.left} y={box.top - 8}>
            {data.eixoY}
          </text>
        )}
        {pts.map((p: Block, i: number) => (
          <circle key={i} className={`g-ponto ${cls(0)}${p.procedencia ? ` proc-${p.procedencia}` : ""}`} cx={px(p.x)} cy={py(p.y)} r={5}>
            <title>{`${p.rotulo}: ${fmtNum(p.x)} × ${fmtNum(p.y)}`}</title>
          </circle>
        ))}
      </svg>
    </Figure>
  );
}

// ------------------------------------------------------------------ histograma

export function HistogramChart({ data, label, compact }: ChartProps) {
  const mobile = useMobile();
  const values = (Array.isArray(data?.valores) ? data.valores : []).map(Number).filter(Number.isFinite) as number[];
  const bins = histogram(values, data?.bins);
  if (!bins.length) return <Empty />;
  const small = compact ?? mobile;
  const W = small ? 380 : 560;
  const H = small ? 260 : 280;
  const box: Box = { top: 24, left: 56, width: W - 72, height: H - 76 };
  const esc = niceScale(0, Math.max(...bins.map((b) => b.count)), 4);
  const y = (v: number) => box.top + box.height * (1 - (v - esc.min) / (esc.max - esc.min || 1));
  const band = box.width / bins.length;
  const labels = bins.map((b) => `${fmtNum(b.from)}–${fmtNum(b.to)}`);
  return (
    <Figure
      kind="histograma"
      label={label}
      legend={[{ label: R.frequency + (data.unidade ? ` (${data.unidade})` : ""), cls: cls(0), provenance: data.procedencia }]}
      table={<DataTable head={[R.columns.bin, R.columns.count]} rows={bins.map((b, i) => [labels[i], String(b.count)])} label={R.histogramData} />}
    >
      <svg className="g-svg" viewBox={`0 0 ${W} ${H}`} role="img" aria-label={R.histogramSummary(label, values.length, bins.length)}>
        <AxisY esc={esc} box={box} unit={data.unidade} />
        {bins.map((b, i) => (
          <rect key={i} className={`g-barra ${cls(0)}`} x={box.left + band * i + 0.5} y={Math.min(y(b.count), y(0))} width={Math.max(1, band - 1)} height={b.count === 0 ? 0 : Math.max(1, Math.abs(y(0) - y(b.count)))}>
            <title>{`${labels[i]}: ${b.count}`}</title>
          </rect>
        ))}
        <AxisX cats={labels} xs={labels.map((_, i) => box.left + band * i + band / 2)} y={box.top + box.height} />
      </svg>
    </Figure>
  );
}
