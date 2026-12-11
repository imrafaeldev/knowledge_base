// Realce simples de código (blocos.js do viewer): comentários, textos, números e palavras-chave. Inerte: só produz classes.

const KEYWORDS = new Set(
  ("func function return if else for while do switch case break continue const let var def class import from export package type interface struct " +
    "public private protected static new try catch finally throw async await yield nil null None true false True False self this select insert update " +
    "delete where join create table go defer range map chan fn pub mut impl use enum match in of not and or is lambda with as").split(" "),
);
const TOKEN = /(\/\/.*$|#.*$|--\s.*$|\/\*.*?\*\/)|("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|`[^`]*`)|(\b\d+(?:\.\d+)?\b)|([A-Za-z_][A-Za-z0-9_]*)/g;
const NO_HASH_COMMENT = /^(go|js|javascript|ts|typescript|java|c|cpp|rust|kotlin|swift|json)$/i;

export interface CodePart {
  text: string;
  cls?: "tk-comentario" | "tk-texto" | "tk-numero" | "tk-chave";
}

/** Uma linha de código em trechos, cada um com a classe de realce (ou nenhuma). */
export function highlightLine(line: string, language?: string): CodePart[] {
  const parts: CodePart[] = [];
  let last = 0;
  const hashComment = !NO_HASH_COMMENT.test(language || "");
  for (const m of line.matchAll(TOKEN)) {
    let cls: CodePart["cls"];
    if (m[1]) cls = m[1].startsWith("#") && !hashComment ? undefined : "tk-comentario";
    else if (m[2]) cls = "tk-texto";
    else if (m[3]) cls = "tk-numero";
    else if (m[4] && KEYWORDS.has(m[4])) cls = "tk-chave";
    if (!cls) continue;
    const at = m.index ?? 0;
    if (at > last) parts.push({ text: line.slice(last, at) });
    parts.push({ text: m[0], cls });
    last = at + m[0].length;
  }
  if (last < line.length) parts.push({ text: line.slice(last) });
  return parts;
}
