// Escritas por dia (graficoDias de inicio.js): uma barra por dia, valor no maior dia e no de hoje, detalhe por
// natureza na dica de cada barra e na tabela de dados.
import { useEffect, useRef, useState } from "react";
import type { HomeData } from "../../api";
import { fmt, T } from "../../i18n";
import { dayName, shortDay } from "./model";

const H = T.home;
const HEIGHT = 176;
const BASE = HEIGHT - 26;
const TOP = 18;
const SIDE = 4;

/** Barra com só o topo arredondado, presa à linha de base. */
function barPath(x: number, y: number, w: number, h: number, r: number) {
  r = Math.min(r, h);
  return `M${x},${y + h}V${y + r}Q${x},${y} ${x + r},${y}H${x + w - r}Q${x + w},${y} ${x + w},${y + r}V${y + h}Z`;
}

export function DaysChart({ days, today }: { days: HomeData["byDay"]; today: string }) {
  const ref = useRef<HTMLElement>(null);
  const [width, setWidth] = useState(360);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const observer = new ResizeObserver(() => setWidth(Math.max(280, el.clientWidth)));
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const max = Math.max(1, ...days.map((x) => x.events));
  const band = (width - 2 * SIDE) / Math.max(1, days.length);
  const bar = Math.max(4, band - 4);
  const peak = days.reduce((m, x, i) => (x.events > days[m].events ? i : m), 0);
  const total = days.reduce((t, x) => t + x.events, 0);
  return (
    <figure className="in-figura" ref={ref}>
      <svg
        className="in-dias"
        viewBox={`0 0 ${width} ${HEIGHT}`}
        role="img"
        aria-label={H.daysSummary(days.length, total, days[peak]?.events ?? 0, shortDay(days[peak]?.day ?? today))}
      >
        <line className="in-base" x1={0} x2={width} y1={BASE} y2={BASE} />
        {days.map((x, i) => {
          const cx = SIDE + band * i + band / 2;
          const h = x.events ? Math.max(3, ((BASE - TOP) * x.events) / max) : 0;
          return (
            <g key={x.day} className={`in-barra${x.day === today ? " in-hoje" : ""}`}>
              <title>{H.dayTip(dayName(x.day, today), x.events, x.byNature)}</title>
              <rect className="in-alvo" x={SIDE + band * i} y={TOP - 14} width={band} height={BASE - TOP + 14} />
              {h > 0 && <path className="in-marca" d={barPath(cx - bar / 2, BASE - h, bar, h, Math.min(4, bar / 2))} />}
              {x.events > 0 && (i === peak || x.day === today) && (
                <text className="in-valor" x={cx} y={BASE - h - 5} textAnchor="middle">
                  {fmt(x.events)}
                </text>
              )}
              {(band >= 44 || i % 2 === (days.length - 1) % 2) && (
                <text className="in-cat" x={cx} y={HEIGHT - 8} textAnchor="middle">
                  {x.day === today ? H.today.toLowerCase() : shortDay(x.day)}
                </text>
              )}
            </g>
          );
        })}
      </svg>
      <details className="g-dados">
        <summary>{T.reader.charts.seeTable}</summary>
        <div className="tabela" role="region" tabIndex={0} aria-label={H.byDayLabel(days.length)}>
          <table>
            <thead>
              <tr>
                {H.dayColumns.map((h) => (
                  <th scope="col" key={h}>
                    {h}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {[...days].reverse().map((x) => (
                <tr key={x.day}>
                  <th scope="row">{dayName(x.day, today)}</th>
                  {[x.events, x.byNature.node, x.byNature.edge, x.byNature.canvas].map((v, i) => (
                    <td key={i}>{fmt(v)}</td>
                  ))}
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </figure>
  );
}
