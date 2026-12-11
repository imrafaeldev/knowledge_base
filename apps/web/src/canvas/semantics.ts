// Destaques semânticos: correspondência literal, sem acento e sem diferenciar maiúsculas, frase mais longa primeiro,
// respeitando limites de palavra (semantica.js do viewer). Puro.
import type { SemanticTerm } from "./context";

export const ROLES: SemanticTerm["papel"][] = ["conceito", "mecanismo", "evidencia", "risco", "conclusao"];
const WORD = /[\p{L}\p{N}_]/u;

/** Texto normalizado e, para cada caractere normalizado, o índice do caractere original. */
function normalizeWithMap(text: string): { norm: string; map: number[] } {
  let norm = "";
  const map: number[] = [];
  let i = 0;
  for (const ch of text) {
    const n = ch.normalize("NFKD").replace(/\p{M}/gu, "").toLowerCase();
    for (const c of n) {
      norm += c;
      map.push(i);
    }
    i += ch.length;
  }
  map.push(text.length);
  return { norm, map };
}

export const normalizeText = (t: string) => normalizeWithMap(t).norm.replace(/\s+/g, " ").trim();

export interface PreparedTerm {
  text: string;
  role: SemanticTerm["papel"];
  norm: string;
}

export function prepareTerms(terms?: SemanticTerm[]): PreparedTerm[] {
  return (terms ?? [])
    .filter((t) => t && t.texto && ROLES.includes(t.papel))
    .map((t) => ({ text: t.texto, role: t.papel, norm: normalizeText(t.texto) }))
    .filter((t) => t.norm.length >= 2)
    .sort((a, b) => b.norm.length - a.norm.length || (a.norm < b.norm ? -1 : 1));
}

export interface TermMatch {
  start: number;
  end: number;
  role: SemanticTerm["papel"];
  term: string;
}

/** Ocorrências em `text` (índices do texto original), sem sobreposição. */
export function findTerms(text: string, prepared: PreparedTerm[]): TermMatch[] {
  if (!text || !prepared.length) return [];
  const { norm, map } = normalizeWithMap(text);
  const taken = new Uint8Array(norm.length);
  const found: TermMatch[] = [];
  for (const t of prepared) {
    let from = 0;
    for (;;) {
      const k = norm.indexOf(t.norm, from);
      if (k < 0) break;
      const f = k + t.norm.length;
      from = k + 1;
      if ((k > 0 && WORD.test(norm[k - 1])) || (f < norm.length && WORD.test(norm[f]))) continue;
      let free = true;
      for (let j = k; j < f; j++)
        if (taken[j]) {
          free = false;
          break;
        }
      if (!free) continue;
      for (let j = k; j < f; j++) taken[j] = 1;
      found.push({ start: map[k], end: map[f], role: t.role, term: t.text });
    }
  }
  return found.sort((a, b) => a.start - b.start);
}
