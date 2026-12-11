// Leitura contínua: seções como unidades, posição, Foco e vizinhas (leitura.js do viewer). Puro.
import type { CanvasDoc } from "../api";

export interface ReadingUnit {
  id: string;
  titulo: string;
  lead: string;
  pergunta?: string;
  /** o documento inteiro como uma unidade (canvas sem seções) */
  unica?: boolean;
}

/** Unidades de leitura: as seções ou, sem seções, o documento inteiro como uma unidade. */
export function readingUnits(doc: CanvasDoc | undefined): ReadingUnit[] {
  const s = doc?.secoes ?? [];
  if (!s.length) return [{ id: "documento", titulo: doc?.titulo ?? "", lead: doc?.descricao ?? "", unica: true }];
  return s.map((x) => ({ id: x.id ?? "", titulo: x.titulo ?? "", lead: x.lead ?? "", pergunta: x.pergunta ?? "" }));
}

/** Preferência do documento: `apresentacao.foco`, ou o legado `apresentacao.perfil` convertido. */
export function docPreference(doc: CanvasDoc | undefined): { foco: boolean; indiceAberto: boolean } {
  const a = (doc?.apresentacao ?? {}) as { foco?: unknown; perfil?: string };
  if (typeof a.foco === "boolean") return { foco: a.foco, indiceAberto: false };
  return { foco: a.perfil === "guiado", indiceAberto: a.perfil === "visao-geral" };
}

export interface Neighbors {
  position: number;
  total: number;
  previous: string | null;
  next: string | null;
}

export function neighbors(doc: CanvasDoc | undefined, sectionId: string): Neighbors {
  const us = readingUnits(doc);
  const i = Math.max(
    0,
    us.findIndex((u) => u.id === sectionId),
  );
  return { position: i + 1, total: us.length, previous: i > 0 ? us[i - 1].id : null, next: i < us.length - 1 ? us[i + 1].id : null };
}

/** A seção pedida na URL se existir; senão a primeira. */
export function validSection(doc: CanvasDoc | undefined, wanted: string): string {
  const us = readingUnits(doc);
  return us.find((u) => u.id === wanted)?.id ?? us[0].id;
}

/** Data como o viewer a mostra: `2026-05-01 10:30Z`. */
export const stamp = (iso?: string | null) => (iso ? iso.replace("T", " ").replace(/:\d\dZ$/, "Z") : "—");
