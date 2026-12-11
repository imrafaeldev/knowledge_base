// Resolve a consulta `medicoes` de um bloco visual contra as medições dos nós do grafo (campo `measurements`).
// Espelha `KGCMedicoes.resolver` do visualizador original e `kg_core::measurements::query`, só leitura.
import type { Graph, Measurement, Metric, Schema } from "../api";
import { currentId } from "./ids";
import { T as TXT } from "../i18n";

export interface MeasurementQuery {
  metrica: string;
  alvos?: string[];
  tarefa?: string;
  ambiente?: string[];
  desde?: string;
  ate?: string;
  agrupar?: "alvo" | "data";
}

export interface ResolvedPoint extends Measurement {
  node: string;
}

export interface ResolvedSeries {
  id: string;
  rotulo: string;
  valores: (number | null)[];
  pontos: ResolvedPoint[];
}

export type Resolved =
  | { empty: true; metric: Metric; reason: string }
  | { empty: false; metric: Metric; group: "alvo" | "data"; categorias: string[]; series: ResolvedSeries[] };

const day = (at: string) => String(at).slice(0, 10);
const slug = (t: string) =>
  t
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");

function describe(q: MeasurementQuery): string {
  const filters = Object.entries(q)
    .filter(([k, v]) => k !== "metrica" && v)
    .map(([k, v]) => `${k}=${Array.isArray(v) ? v.join(",") : v}`)
    .join(", ");
  return TXT.blocks.metric(q.metrica, filters);
}

export function resolveMeasurements(q: MeasurementQuery, graph: Graph, schema: Pick<Schema, "metrics">, idMap: Record<string, string> = {}): Resolved {
  const metric = schema.metrics?.find((m) => m.id === q.metrica) ?? { id: q.metrica, name: q.metrica, unit: "", direction: "lower-better" as const };
  const targets = q.alvos ? new Set(q.alvos.map((a) => currentId(a, idMap))) : undefined;
  const envs = q.ambiente ? new Set(q.ambiente) : undefined;
  const task = q.tarefa?.trim().toLowerCase();
  const byTarget = new Map<string, ResolvedPoint[]>();
  for (const node of graph.nodes) {
    if (node.cycle.status === "obsolete") continue;
    if (task && !node.tags.some((t) => t === `task-${task}` || t === `tarefa-${task}`)) continue;
    for (const m of node.measurements ?? []) {
      if (m.metric !== q.metrica) continue;
      if (targets && !targets.has(m.target)) continue;
      if (envs && !envs.has(m.environment)) continue;
      const d = day(m.at);
      if (q.desde && d < q.desde) continue;
      if (q.ate && d > q.ate) continue;
      byTarget.set(m.target, [...(byTarget.get(m.target) ?? []), { ...m, node: node.id }]);
    }
  }
  if (!byTarget.size) return { empty: true, metric, reason: TXT.blocks.queryEmpty(describe(q)) };
  const sorted = [...byTarget.entries()]
    .sort((a, b) => (a[0] < b[0] ? -1 : 1))
    .map(([target, points]) => [target, points.sort((x, y) => (x.at < y.at ? -1 : 1))] as const);
  if ((q.agrupar ?? "data") === "alvo") {
    const last = sorted.map(([, points]) => points[points.length - 1]);
    return {
      empty: false,
      metric,
      group: "alvo",
      categorias: sorted.map(([t]) => t),
      series: [{ id: "ultimo", rotulo: TXT.blocks.lastValue, valores: last.map((p) => p.value), pontos: last }],
    };
  }
  const perDay = sorted.map(([target, points]) => [target, new Map(points.map((p) => [day(p.at), p] as const))] as const);
  const categorias = [...new Set(perDay.flatMap(([, days]) => [...days.keys()]))].sort();
  return {
    empty: false,
    metric,
    group: "data",
    categorias,
    series: perDay.map(([target, days]) => ({
      id: slug(target) || "serie",
      rotulo: target,
      valores: categorias.map((d) => days.get(d)?.value ?? null),
      pontos: categorias.filter((d) => days.has(d)).map((d) => days.get(d)!),
    })),
  };
}
