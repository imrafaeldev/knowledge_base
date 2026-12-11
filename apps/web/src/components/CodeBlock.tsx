// Bloco de código do canvas: realce local, números de linha, cópia e quebra de linhas (preferência única, lembrada).
import { useState } from "react";
import { prefRead, prefWrite } from "../canvas/storage";
import { highlightLine } from "../canvas/highlight";
import { T } from "../i18n";
import { CopyButton } from "./ui";

/** No celular o código quebra linhas por padrão; a escolha vale para todos os blocos e fica no navegador. */
export function useWrapCode(): [boolean, (v: boolean) => void] {
  const [wrap, set] = useState(() => prefRead("quebrar-codigo", true));
  return [wrap, (v) => (prefWrite("quebrar-codigo", v), set(v), document.documentElement.classList.toggle("sem-quebra", !v))];
}

export function CodeActions({ text, label }: { text: string; label?: string }) {
  const [wrap, setWrap] = useWrapCode();
  return (
    <span className="cod-acoes" role="toolbar" aria-label={T.reader.code.actions}>
      <button type="button" className="cod-quebrar" aria-pressed={wrap} title={T.reader.code.wrapHint} onClick={() => setWrap(!wrap)}>
        {T.reader.code.wrap}
      </button>
      <CopyButton text={text} label={T.reader.code.copy} className="cod-copiar" />
      <span className="vh">{label}</span>
    </span>
  );
}

export interface CodeBlockProps {
  code: string;
  language?: string;
  file?: string;
  /** linhas marcadas (código anotado) e quem responde ao clique numa linha */
  marked?: (n: number) => boolean;
  noteOf?: (n: number) => string | undefined;
  onLine?: (n: number) => void;
}

export function CodeBlock({ code, language, file, marked, noteOf, onLine }: CodeBlockProps) {
  const lines = String(code ?? "").split("\n");
  const cut = file ? Math.max(file.lastIndexOf("/") + 1, 0) : 0;
  return (
    <div className="codigo">
      <div className="cab-codigo">
        {file ? (
          <span className="cab-arquivo" title={file}>
            {cut > 0 && <span className="cab-pasta">{file.slice(0, cut)}</span>}
            <span className="cab-nome">{file.slice(cut)}</span>
          </span>
        ) : (
          <span />
        )}
        {language && <span className="cab-ling">{language}</span>}
        <CodeActions text={String(code ?? "")} label={file} />
      </div>
      <pre tabIndex={0} aria-label={file ? T.reader.code.ofFile(file) : T.reader.code.label}>
        <code>
          {lines.map((l, i) => {
            const n = i + 1;
            const note = noteOf?.(n);
            return (
              <span
                key={i}
                className={`linha${note ? " anotada" : ""}${marked?.(n) ? " marcada" : ""}`}
                data-n={n}
                data-linha={n}
                data-anot={note}
                onClick={note && onLine ? () => onLine(n) : undefined}
              >
                {highlightLine(l, language).map((p, k) => (p.cls ? <span key={k} className={p.cls}>{p.text}</span> : p.text))}
              </span>
            );
          })}
        </code>
      </pre>
    </div>
  );
}
