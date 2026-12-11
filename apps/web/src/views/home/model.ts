// Partes puras da tela Início (inicio.js do viewer): variação semanal, nome do dia, agrupamento e verbos.
import type { HomeData } from "../../api";
import { operationLabel, T } from "../../i18n";

export type Recent = HomeData["recent"][number];

export interface Variation {
  text: string;
  /** sentido da seta: sobe, desce, igual ou "" (sem base de comparação) */
  tone: "up" | "down" | "same" | "";
}

/** Variação da semana contra a anterior. */
export function variation(current: number, previous: number): Variation {
  if (!previous) return { text: current ? T.home.noBase : "", tone: "" };
  const pct = Math.round(((current - previous) / previous) * 100);
  if (pct === 0) return { text: T.home.same, tone: "same" };
  return { text: T.home.delta(pct), tone: pct > 0 ? "up" : "down" };
}

/** "AAAA-MM-DD" → "dd/mm". */
export const shortDay = (day: string) => `${day.slice(8, 10)}/${day.slice(5, 7)}`;

const DAY_MS = 86_400_000;

/** Nome do dia relativo a `today` (AAAA-MM-DD, UTC): "Hoje", "Ontem" ou "seg, 24/11". */
export function dayName(day: string, today: string): string {
  if (day === today) return T.home.today;
  const yesterday = new Date(Date.parse(`${today}T00:00:00Z`) - DAY_MS).toISOString().slice(0, 10);
  if (day === yesterday) return T.home.yesterday;
  return `${T.home.weekdays[new Date(`${day}T00:00:00Z`).getUTCDay()]}, ${shortDay(day)}`;
}

/** Itens recentes agrupados por dia (UTC), na ordem recebida (mais recentes primeiro). */
export function groupByDay(items: Recent[]): { day: string; items: Recent[] }[] {
  const days = new Map<string, Recent[]>();
  for (const item of items) {
    const day = item.last.slice(0, 10);
    days.set(day, [...(days.get(day) ?? []), item]);
  }
  return [...days].map(([day, list]) => ({ day, items: list }));
}

/** Frase do que aconteceu com o item: "criou e atualizou" (a manutenção só aparece sozinha). */
export function verbs(operations: string[]): string {
  const ops = operations.length > 1 ? operations.filter((o) => o !== "manutencao" && o !== "maintenance") : operations;
  const v = ops.map(operationLabel);
  return v.length <= 1 ? v.join("") : `${v.slice(0, -1).join(", ")} e ${v[v.length - 1]}`;
}
