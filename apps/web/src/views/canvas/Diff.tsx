// Diferenças entre duas revisões de um canvas e comparação lado a lado de dois canvases (diferencas.js do viewer).
// O servidor calcula o diff (`api.canvasDiff`); aqui só se exibe. As marcas nunca dependem de cor: rótulo textual e
// atributos ARIA em cada mudança. A comparação alinha as seções por id (ou título) e, no celular, alterna por abas.
import { Fragment, useEffect, useRef, useState } from "react";
import { api, type CanvasDiff, type CanvasDoc, type DiffField, type DiffItem } from "../../api";
import { Async, Notice } from "../../components/ui";
import { useQuery } from "../../data";
import { T } from "../../i18n";
import { useMobile } from "../../layers";

const D = T.reader.diff;

const stateLabel = (s?: string) => D.states[s || "alterado"] ?? s ?? "";
const fmtValue = (v: unknown) => (typeof v === "string" ? v : (JSON.stringify(v) ?? "—"));

function StateSeal({ state }: { state?: string }) {
  if (state === "igual") return null;
  return (
    <span className={`diff-selo ${state || "alterado"}`} aria-label={D.contentIs(stateLabel(state))}>
      {stateLabel(state)}
    </span>
  );
}

function Field({ c }: { c: DiffField }) {
  return (
    <li className="diff-campo">
      <strong>{c.campo}</strong>{" "}
      <del className="diff-de" aria-label={D.before}>
        {fmtValue(c.de)}
      </del>{" "}
      →{" "}
      <ins className="diff-para" aria-label={D.after}>
        {fmtValue(c.para)}
      </ins>
      {c.palavras && c.palavras.length > 0 && (
        <>
          {" "}
          <span className="diff-palavras" aria-label={D.words}>
            {c.palavras.map((w, i) => (w.op === "+" ? <ins key={i}>{w.texto}</ins> : <del key={i}>{w.texto}</del>))}
          </span>
        </>
      )}
    </li>
  );
}

function Item({ label, item, title, children }: { label: string; item: DiffItem; title?: string | null; children?: React.ReactNode }) {
  const moved = item.movido ?? item.movida;
  return (
    <li className={`diff-item ${item.estado || "alterado"}`}>
      {title && <span className="diff-titulo">{title} </span>}
      <strong>{`${label} ${item.id}`}</strong> <StateSeal state={item.estado} />
      {moved && (
        <span className="diff-selo movido" aria-label={D.moved}>
          {D.movedTo(moved.de, moved.para)}
        </span>
      )}
      {item.campos && item.campos.length > 0 && (
        <ul className="diff-campos">
          {item.campos.map((c, i) => (
            <Field key={i} c={c} />
          ))}
        </ul>
      )}
      {children}
    </li>
  );
}

/** Painel com as diferenças entre duas revisões (o corpo do documento não é renderizado de novo: o diff lista). */
export function DiffPanel({ project, id, from, to }: { project: string; id: string; from: number; to: number }) {
  const res = useQuery<CanvasDiff>(["canvas-diff", project, id, from, to], () => api.canvasDiff(project, id, from, to));
  return (
    <Async of={res} loading={D.loading}>
      {(diff) => {
        const by = (diff.para as { por?: string } | null)?.por;
        const empty = !diff.topo.length && !diff.blocos.length && !diff.secoes.length;
        return (
          <section className="diff" aria-label={D.between(from, to)}>
            <h2>{D.whatChanged(from, to)}</h2>
            {by && <p className="meta">{D.lastEdit(by)}</p>}
            {empty ? (
              <p className="vazio" role="note">
                {D.nothing}
              </p>
            ) : (
              <ol className="diff-lista">
                {diff.topo.length > 0 && (
                  <li className="diff-item topo">
                    {D.topFields}
                    <ul className="diff-campos">
                      {diff.topo.map((c, i) => (
                        <Field key={i} c={c} />
                      ))}
                    </ul>
                  </li>
                )}
                {diff.blocos.map((b) => (
                  <Item key={`b${b.id}`} label={D.block} item={b} />
                ))}
                {diff.secoes.map((s) => (
                  <Item key={`s${s.id}`} label={D.section} item={s} title={s.titulo}>
                    {s.blocos && s.blocos.length > 0 && (
                      <ul className="diff-blocos">
                        {s.blocos.map((b) => (
                          <Item key={b.id} label={D.block} item={b} />
                        ))}
                      </ul>
                    )}
                  </Item>
                ))}
              </ol>
            )}
          </section>
        );
      }}
    </Async>
  );
}

// ------------------------------------------------------------------ comparação lado a lado

interface Row {
  id?: string;
  titulo: string;
  lead: string;
  key: string;
}

function rowsOf(doc: CanvasDoc): Row[] {
  const secs = doc.secoes?.length ? doc.secoes : [{ id: "documento", titulo: doc.titulo, lead: doc.descricao }];
  return secs.map((s) => ({ id: s.id, titulo: s.titulo ?? "", lead: s.lead ?? "", key: (s.titulo || "").toLowerCase() }));
}

/** Alinhamento por id exato, senão por título normalizado; o que sobra vira "só deste canvas". */
export function alignSections(a: CanvasDoc, b: CanvasDoc): [Row | null, Row | null][] {
  const la = rowsOf(a);
  const lb = rowsOf(b);
  const byId = new Map(lb.map((x) => [x.id || x.key, x]));
  const used = new Set<Row>();
  const pairs: [Row | null, Row | null][] = [];
  for (const x of la) {
    const y = byId.get(x.id ?? "") ?? lb.find((z) => z.key === x.key && !used.has(z));
    if (y) {
      used.add(y);
      pairs.push([x, y]);
    } else pairs.push([x, null]);
  }
  for (const y of lb) if (!used.has(y)) pairs.push([null, y]);
  return pairs;
}

export function CompareView({ project, a, b, back }: { project: string; a: string; b: string; back: () => void }) {
  const res = useQuery(["canvas-compare", project, a, b], () => Promise.all([api.canvas(project, a), api.canvas(project, b)]));
  return (
    <Async of={res} loading={D.loading}>
      {([da, db]) => <Compare a={da} b={db} idA={a} idB={b} back={back} />}
    </Async>
  );
}

function Compare({ a, b, idA, idB, back }: { a: CanvasDoc; b: CanvasDoc; idA: string; idB: string; back: () => void }) {
  const mobile = useMobile();
  const [tab, setTab] = useState(0);
  const pairs = alignSections(a, b);
  const left = useRef<HTMLDivElement>(null);
  const right = useRef<HTMLDivElement>(null);
  // rolagem sincronizada: as duas colunas compartilham o deslocamento
  useEffect(() => {
    const l = left.current;
    const r = right.current;
    if (!l || !r || mobile) return;
    let lock = false;
    const sync = (from: HTMLElement, to: HTMLElement) => () => {
      if (lock) return;
      lock = true;
      to.scrollTop = from.scrollTop;
      requestAnimationFrame(() => (lock = false));
    };
    const f1 = sync(l, r);
    const f2 = sync(r, l);
    l.addEventListener("scroll", f1);
    r.addEventListener("scroll", f2);
    return () => {
      l.removeEventListener("scroll", f1);
      r.removeEventListener("scroll", f2);
    };
  }, [mobile]);
  const column = (doc: CanvasDoc, side: "esq" | "dir", id: string, ref: React.RefObject<HTMLDivElement | null>) => (
    <div ref={ref} className={`cmp-col cmp-${side}${mobile && tab !== (side === "esq" ? 0 : 1) ? " oculta" : ""}`} aria-label={id}>
      <div className="cmp-sumario">
        <h2>{doc.titulo}</h2>
        <p className="meta">{D.summary(doc.revisao ?? 1, (doc.secoes ?? doc.blocos ?? []).length)}</p>
      </div>
      {pairs.map(([x, y], i) => {
        const item = side === "esq" ? x : y;
        if (!item)
          return (
            <div key={i} className="cmp-linha cmp-so outro" aria-label={D.onlyOther}>
              —
            </div>
          );
        const only = (side === "esq" && !y) || (side === "dir" && !x);
        return (
          <div key={i} className={`cmp-linha${only ? " cmp-so" : ""}`}>
            <h3>
              {item.titulo}
              {only && (
                <Fragment>
                  {" "}
                  <span className="diff-selo adicionado">{side === "esq" ? D.onlyHere : D.onlyThere}</span>
                </Fragment>
              )}
            </h3>
            {item.lead && <p className="meta">{item.lead}</p>}
          </div>
        );
      })}
    </div>
  );
  return (
    <section className="cmp leitor" aria-label={D.compareBetween(idA, idB)}>
      <header className="cmp-topo">
        <div className="cmp-abas" role="tablist">
          {[a, b].map((d, i) => (
            <button key={i} type="button" role="tab" className={tab === i ? "ativa" : ""} aria-selected={tab === i} title={d.titulo} onClick={() => setTab(i)}>
              <span className="cmp-aba-txt">{d.titulo}</span>
            </button>
          ))}
        </div>
        <button type="button" className="cmp-voltar" onClick={back}>
          {D.backToCanvas}
        </button>
      </header>
      <div className="cmp-corpo" style={{ "--n": pairs.length + 1 } as React.CSSProperties}>
        {column(a, "esq", idA, left)}
        {column(b, "dir", idB, right)}
      </div>
    </section>
  );
}

export function CompareInvalid() {
  return <Notice tone="atencao">{D.invalid}</Notice>;
}
