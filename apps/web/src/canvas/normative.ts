// Semântica normativa sobre o conteúdo de uma Change ou spec (changes.js do viewer): palavras de força (SHALL, MUST,
// DEVE…) marcadas pela gravidade, passos de cenário (WHEN/THEN…) com o papel de cada um, estados de tabela como selos e
// o título dos deltas ("Novo requisito · nome · capacidade"). Trabalha sobre HTML já sanitizado (texto → HTML) e sobre
// texto puro, nunca sobre o DOM vivo do React. Só vale dentro de `NormativeContext` (Change e spec).
import { createContext } from "react";

export const NormativeContext = createContext(false);

export type Force = "proibido" | "obrigatorio" | "desaconselhado" | "recomendado" | "opcional";

const FORCE: [RegExp, Force][] = [
  [/^(MUST NOT|SHALL NOT|NÃO DEVE|NÃO DEVEM|NÃO PODE|NÃO PODEM)$/, "proibido"],
  [/^(MUST|SHALL|REQUIRED|DEVE|DEVEM|OBRIGATÓRIO)$/, "obrigatorio"],
  [/^(SHOULD NOT|NÃO DEVERIA)$/, "desaconselhado"],
  [/^(SHOULD|RECOMMENDED|DEVERIA|DEVERIAM)$/, "recomendado"],
  [/^(MAY|OPTIONAL|PODE|PODEM|OPCIONAL)$/, "opcional"],
];
const RE_NORM =
  /(?<![\p{L}\p{N}_`])(MUST NOT|SHALL NOT|SHOULD NOT|NÃO DEVE|NÃO DEVEM|NÃO PODE|NÃO PODEM|NÃO DEVERIA|MUST|SHALL|SHOULD|MAY|REQUIRED|RECOMMENDED|OPTIONAL|DEVE|DEVEM|DEVERIA|DEVERIAM|PODE|PODEM|OBRIGATÓRIO|OPCIONAL)(?![\p{L}\p{N}_])/gu;
const STEP: Record<string, string> = { WHEN: "quando", QUANDO: "quando", THEN: "entao", ENTÃO: "entao", ENTAO: "entao", AND: "e", E: "e", GIVEN: "dado", DADO: "dado", DADOS: "dado", BUT: "mas", MAS: "mas" };
const RE_STEP = /^\s*(WHEN|THEN|AND|GIVEN|BUT|QUANDO|ENTÃO|ENTAO|DADOS?|MAS|E)(?=[\s:,])/;

export const forceOf = (word: string): Force => (FORCE.find(([re]) => re.test(word)) ?? [0, "obrigatorio"])[1] as Force;

/** Passo de cenário: o papel (`data-passo`) e o texto sem a palavra de papel; `undefined` se a linha não é um passo. */
export function parseStep(line: string): { word: string; role: string; rest: string } | undefined {
  const m = RE_STEP.exec(line);
  if (!m) return undefined;
  return { word: m[1], role: STEP[m[1].toUpperCase()] ?? "e", rest: line.slice(m[0].length).replace(/^[\s:,]+/, "") };
}

/** Partes de um texto com as palavras normativas separadas: `[texto, força?]`. */
export function splitNorms(text: string): { text: string; force?: Force }[] {
  const out: { text: string; force?: Force }[] = [];
  let last = 0;
  for (const m of text.matchAll(RE_NORM)) {
    const at = m.index ?? 0;
    if (at > last) out.push({ text: text.slice(last, at) });
    out.push({ text: m[0], force: forceOf(m[0]) });
    last = at + m[0].length;
  }
  if (last < text.length) out.push({ text: text.slice(last) });
  return out;
}

const SKIP = "code, pre, a, .ch-rfc, .ch-passo, svg";

/** HTML sanitizado de um Markdown de Change/spec → o mesmo com passos de cenário e palavras normativas marcados. */
export function normativeHtml(html: string): string {
  if (typeof DOMParser === "undefined") return html;
  const doc = new DOMParser().parseFromString(`<body>${html}</body>`, "text/html");
  for (const list of Array.from(doc.body.querySelectorAll("ul, ol"))) {
    const items = Array.from(list.children).filter((x) => x.tagName === "LI");
    if (!items.length || !items.every((li) => li.firstChild?.nodeType === 3 && RE_STEP.test((li.firstChild as Text).data))) continue;
    for (const li of items) {
      const first = li.firstChild as Text;
      const step = parseStep(first.data)!;
      first.data = step.rest;
      const text = doc.createElement("span");
      text.className = "md-inline";
      text.append(...Array.from(li.childNodes));
      const tag = doc.createElement("span");
      tag.className = "ch-passo";
      tag.dataset.passo = step.role;
      tag.textContent = step.word;
      li.replaceChildren(tag, " ", text);
      li.classList.add("ch-passo-li");
    }
    list.classList.add("ch-passos");
    // "Cenário: nome" logo antes vira o cabeçalho do cartão do cenário
    const prev = list.previousElementSibling;
    const box = doc.createElement("div");
    box.className = "ch-cenario-md";
    list.replaceWith(box);
    if (prev && prev.tagName === "P" && /^\s*Cenário:/.test(prev.textContent ?? "")) {
      prev.classList.add("ch-cenario-nome");
      box.append(prev);
    }
    box.append(list);
  }
  const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT, {
    acceptNode: (n) => (n.parentElement?.closest(SKIP) ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT),
  });
  const targets: Text[] = [];
  for (let n = walker.nextNode(); n; n = walker.nextNode()) {
    RE_NORM.lastIndex = 0;
    if (RE_NORM.test((n as Text).data)) targets.push(n as Text);
  }
  for (const node of targets) {
    const frag = doc.createDocumentFragment();
    for (const part of splitNorms(node.data)) {
      if (!part.force) {
        frag.append(part.text);
        continue;
      }
      const strong = doc.createElement("strong");
      strong.className = "ch-rfc";
      strong.dataset.forca = part.force;
      strong.textContent = part.text;
      frag.append(strong);
    }
    node.replaceWith(frag);
  }
  return doc.body.innerHTML;
}

// ------------------------------------------------------------------ tabelas e deltas

export type Tone = "ok" | "perigo" | "atencao" | "info" | "neutro";

const TONES: [RegExp, Tone][] = [
  [/^(concluída|concluida|aprovado|aprovada|verificada|resolvido|ok|passou|sucesso)/i, "ok"],
  [/^(falhou|bloqueia|bloqueada|bloqueante|reprovado|erro|alta|crítico|critico)/i, "perigo"],
  [/^(desatualizad|aviso|reconciliar|média|media|parcial)/i, "atencao"],
  [/^(em andamento|despachada|em implementação|direto|complexo)/i, "info"],
];
/** Colunas de tabela cujo valor vira selo de estado. */
const STATE_COLUMNS = new Set(["Estado", "Situação", "Gravidade", "Grau", "Nível"]);

/** Tom do selo de uma célula; `undefined` quando a coluna não é de estado ou o valor tem código ou link. */
export function cellTone(column: string, value: string): Tone | undefined {
  if (!STATE_COLUMNS.has(column) || /`|https?:\/\//.test(value)) return undefined;
  return (TONES.find(([re]) => re.test(value.trim())) ?? [0, "neutro"])[1] as Tone;
}

const DELTA_OPS: Record<string, string> = {
  "Novo requisito": "adicionar",
  "Requisito alterado": "modificar",
  "Requisito renomeado": "renomear",
  "Requisito removido": "remover",
};

/** "Novo requisito · Nome · capacidade" (título de cada delta do canvas da Change). */
export function parseDelta(text: unknown): { label: string; op: string; name: string; capability: string } | undefined {
  const m = /^(Novo requisito|Requisito alterado|Requisito renomeado|Requisito removido) · (.+?) · ([^·]+)$/.exec(String(text ?? ""));
  return m ? { label: m[1], op: DELTA_OPS[m[1]], name: m[2], capability: m[3].trim() } : undefined;
}
