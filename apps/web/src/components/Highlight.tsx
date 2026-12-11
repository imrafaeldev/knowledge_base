// Destaques semânticos em texto corrido: marca os termos do autor (`semantica.termos`) com `<mark class="sem sem-<papel>">`.
// Só texto corrido: código, links, botões e desenhos ficam de fora (quem renderiza esses não chama `Hl`).
import { type ReactNode, useContext, useMemo } from "react";
import { SemanticsContext } from "../canvas/context";
import { findTerms, prepareTerms } from "../canvas/semantics";
import { ROLE_LABEL } from "../i18n";

export function usePreparedTerms() {
  const terms = useContext(SemanticsContext);
  return useMemo(() => prepareTerms(terms), [terms]);
}

/** Texto com os termos marcados. */
export function Hl({ text }: { text: unknown }): ReactNode {
  const prepared = usePreparedTerms();
  const t = typeof text === "string" ? text : text == null ? "" : String(text);
  return useMemo(() => {
    const found = findTerms(t, prepared);
    if (!found.length) return t;
    const out: ReactNode[] = [];
    let i = 0;
    found.forEach((m, k) => {
      if (m.start > i) out.push(t.slice(i, m.start));
      out.push(
        <mark key={k} className={`sem sem-${m.role}`} data-papel={m.role} title={ROLE_LABEL[m.role]}>
          {t.slice(m.start, m.end)}
        </mark>,
      );
      i = m.end;
    });
    if (i < t.length) out.push(t.slice(i));
    return <>{out}</>;
  }, [t, prepared]);
}
