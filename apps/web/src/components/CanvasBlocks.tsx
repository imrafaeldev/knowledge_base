// Desenha a DSL de canvas (`canvas/<id>.json`) em React, só leitura (blocos.js do viewer): texto sempre escapado,
// Markdown sanitizado, código inerte com realce local. Todos os tipos da DSL têm desenho; o que não é conhecido vira um
// aviso curto, nunca JSON cru. O mesmo renderizador serve ao leitor avulso e ao canvas embutido no grafo.
import { Component, type ReactNode, useContext, useEffect, useId, useMemo, useRef, useState } from "react";
import { columns } from "../canvas/composition";
import { CanvasCtx, type CanvasContext } from "../canvas/context";
import { cellTone, NormativeContext, parseDelta } from "../canvas/normative";
import { currentId } from "../canvas/ids";
import { prefRead, prefWrite } from "../canvas/storage";
import { RELATION_LABEL, T, statusLabel, typeLabel } from "../i18n";
import { effectiveStatus } from "../views/graph/model";
import { CodeBlock } from "./CodeBlock";
import { type DEdge, type DNode, Diagram } from "./Diagram";
import { BlockExport } from "./ExportMenu";
import { Hl } from "./Highlight";
import { Icon } from "./Icon";
import { NodeRef } from "./NodeRef";
import { Markdown } from "./common";
import { Visual } from "./Visuals";

/* eslint-disable @typescript-eslint/no-explicit-any */
export type Block = Record<string, any>;
export type { CanvasContext } from "../canvas/context";

const B = T.reader.blocks;
const asText = (v: unknown) => (typeof v === "string" ? v : v == null ? "" : typeof v === "object" ? JSON.stringify(v) : String(v));

// ------------------------------------------------------------------ pilha de blocos

export function Blocks({ blocks, ctx }: { blocks: Block[]; ctx: CanvasContext }) {
  return (
    <CanvasCtx.Provider value={ctx}>
      <BlockStack blocks={blocks} />
    </CanvasCtx.Provider>
  );
}

function BlockStack({ blocks }: { blocks: Block[] | undefined }) {
  return (
    <div className="pilha">
      {(blocks ?? []).map((b, i) => (
        <BlockFrame key={b.id ?? i} block={b} />
      ))}
    </div>
  );
}

class Boundary extends Component<{ id: string; children: ReactNode }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(e: unknown) {
    console.error(e);
  }
  render() {
    return this.state.failed ? (
      <div className="nao-suportado" role="note">
        {B.failed(this.props.id)}
      </div>
    ) : (
      this.props.children
    );
  }
}

const IMAGE_BLOCKS = new Set(["diagrama", "visual", "grafo"]);

function BlockFrame({ block: b }: { block: Block }) {
  const ctx = useCtx();
  const delta = useContext(NormativeContext) && b.tipo === "cabecalho" && parseDelta(b.texto);
  return (
    <>
    <section
      className={`bloco bloco-${b.tipo}${delta ? " ch-delta" : ""}`}
      id={`bloco-${b.id}`}
      data-bloco={b.id}
      data-importancia={b.importancia}
      data-densidade={b.densidade}
      data-span={b.span}
      style={b.span ? ({ "--span": b.span } as React.CSSProperties) : undefined}
      aria-label={b.titulo || undefined}
    >
      {b.titulo && b.tipo !== "destaque" && <h3 className="titulo-bloco">{b.titulo}</h3>}
      <Boundary id={b.id}>
        <BlockBody b={b} />
      </Boundary>
      {ctx.standalone && IMAGE_BLOCKS.has(b.tipo) && b.id && <BlockExport id={b.id} label={b.titulo || b.id} />}
    </section>
    {ctx.scriptBlocks?.has(b.id) && <div className="roteiro-slot" data-roteiro-slot={b.id} />}
    </>
  );
}

function useCtx(): CanvasContext {
  return useCanvas();
}

function useCanvas(): CanvasContext {
  const ctx = useContext(CanvasCtx);
  if (!ctx) throw new Error("CanvasCtx ausente");
  return ctx;
}

// ------------------------------------------------------------------ composição (colunas pela largura)

/** Liga o motor de composição a um contêiner de grade com `n` itens: `--cols` e `data-cols` seguem a largura medida. */
function useCompose(n: number, min: number, max = 4) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const apply = () => {
      const w = el.clientWidth || el.getBoundingClientRect().width || 960;
      const c = columns(n, w, min, max, 16);
      el.style.setProperty("--cols", String(c));
      el.dataset.cols = String(c);
    };
    apply();
    const ro = new ResizeObserver(apply);
    ro.observe(el);
    return () => ro.disconnect();
  }, [n, min, max]);
  return ref;
}

function Compose({ n, min, children, kind, composition }: { n: number; min: number; children: ReactNode; kind: string; composition?: string }) {
  const ref = useCompose(n, min);
  return (
    <div ref={ref} className={kind} data-composicao={composition}>
      {children}
    </div>
  );
}

// ------------------------------------------------------------------ células de tabela

const INLINE = /\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)|(https?:\/\/[^\s<>()]+[^\s<>().,;:!?])|`([^`]+)`/g;
const shortUrl = (u: string) => {
  const s = u.replace(/^https?:\/\//, "").replace(/\/$/, "");
  return s.length <= 40 ? s : `${s.slice(0, 18)}…${s.slice(-18)}`;
};

/** Identificador longo (id de nó, caminho, URL) ganha pontos de quebra após os separadores, sem mudar o texto. */
function breakable(s: string): ReactNode {
  return s.split(/(\S{25,})/).map((p, i) =>
    i % 2
      ? p.split(/(?<=[/:_#|.-])/).map((q, j) => (
          <span key={`${i}-${j}`}>
            {j > 0 && <wbr />}
            {q}
          </span>
        ))
      : p
        ? <Hl key={i} text={p} />
        : null,
  );
}

function Cell({ value }: { value: unknown }) {
  const text = asText(value);
  const out: ReactNode[] = [];
  let last = 0;
  let k = 0;
  for (const m of text.matchAll(INLINE)) {
    const at = m.index ?? 0;
    if (at > last) out.push(<span key={k++}>{breakable(text.slice(last, at))}</span>);
    if (m[4] != null) out.push(<code key={k++}>{m[4]}</code>);
    else {
      const href = m[2] || m[3];
      out.push(
        <a key={k++} href={href} target="_blank" rel="noopener noreferrer" title={href}>
          {m[1] || shortUrl(href)}
        </a>,
      );
    }
    last = at + m[0].length;
  }
  if (last < text.length) out.push(<span key={k++}>{breakable(text.slice(last))}</span>);
  return <>{out}</>;
}

const isNum = (v: unknown) => typeof v === "number" || /^-?\d+(?:[.,]\d+)?%?$/.test(String(v));

/** Célula de estado (Change e spec): o valor vira selo com o tom do estado. */
function StateCell({ column, value }: { column: string; value: unknown }) {
  const tone = useContext(NormativeContext) ? cellTone(column, asText(value)) : undefined;
  return tone ? (
    <span className="ch-valor-estado" data-tom={tone}>
      {asText(value).trim()}
    </span>
  ) : (
    <Cell value={value} />
  );
}

function Table({ b }: { b: Block }) {
  const cols: string[] = b.colunas ?? [];
  const rows: unknown[][] = b.linhas ?? [];
  const short = cols.map((_, i) => rows.every((l) => String(l[i] ?? "").length <= 18));
  const numeric = cols.map((_, i) => rows.every((l) => ["", "—"].includes(String(l[i] ?? "")) || isNum(l[i])));
  const box = useRef<HTMLDivElement>(null);
  const [cards, setCards] = useState(false);
  // 3+ colunas cujo corpo não cabe sem quebrar linhas: no celular cada linha vira um cartão (rótulo ao lado do valor)
  useEffect(() => {
    const el = box.current;
    if (!el || cols.length < 3) return;
    let width = -1;
    const ro = new ResizeObserver(() => {
      const w = el.clientWidth;
      if (!w || w === width) return;
      width = w;
      el.classList.remove("cartoes");
      el.classList.add("medindo");
      const overflow = (el.firstElementChild?.scrollWidth ?? 0) > el.clientWidth + 1;
      el.classList.remove("medindo");
      setCards(overflow);
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, [cols.length]);
  return (
    <div ref={box} className={`tabela${cards ? " cartoes" : ""}`} tabIndex={0} role="region" aria-label={b.legenda || b.titulo || B.table}>
      <table>
        {b.legenda && <caption>{b.legenda}</caption>}
        <thead>
          <tr>
            {cols.map((c, i) => (
              <th scope="col" key={i}>
                {c}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((l, r) => (
            <tr key={r}>
              {l.map((c, i) => {
                const cls = [i && numeric[i] && isNum(c) ? "num" : "", short[i] ? "curta" : ""].join(" ").trim() || undefined;
                return i === 0 ? (
                  <th scope="row" key={i} className={cls} data-col={cols[i] || ""}>
                    <StateCell column={cols[i] || ""} value={c} />
                  </th>
                ) : (
                  <td key={i} className={cls} data-col={cols[i] || ""}>
                    <StateCell column={cols[i] || ""} value={c} />
                  </td>
                );
              })}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

// ------------------------------------------------------------------ checklist

function Checklist({ b, ctx }: { b: Block; ctx: CanvasContext }) {
  const key = `check:${ctx.canvasId ?? "doc"}:${b.id}`;
  const items: Block[] = b.itens ?? [];
  const [done, setDone] = useState<string[]>(() => prefRead<string[]>(key, []));
  const set = new Set(done);
  const toggle = (id: string) => {
    const next = set.has(id) ? done.filter((x) => x !== id) : [...done, id];
    setDone(next);
    prefWrite(key, next);
  };
  return (
    <div>
      <ul className="checklist">
        {items.map((it, i) => {
          const id = String(it.id ?? i);
          return (
            <li key={id}>
              <label className={set.has(id) ? "feito" : ""}>
                <input type="checkbox" data-item={id} checked={set.has(id)} onChange={() => toggle(id)} />
                <span>
                  <Hl text={it.rotulo} />
                  {it.detalhes && <small>{it.detalhes}</small>}
                </span>
              </label>
            </li>
          );
        })}
      </ul>
      <p className="progresso" aria-live="polite">
        {B.progress(items.filter((it, i) => set.has(String(it.id ?? i))).length, items.length)}
      </p>
    </div>
  );
}

// ------------------------------------------------------------------ abas

function TabsBlock({ b }: { b: Block }) {
  const tabs: Block[] = b.abas ?? [];
  const [active, setActive] = useState(0);
  const uid = useId().replace(/:/g, "");
  const list = useRef<HTMLDivElement>(null);
  const go = (i: number, focus?: boolean) => {
    setActive(i);
    if (focus) requestAnimationFrame(() => list.current?.children[i] instanceof HTMLElement && (list.current.children[i] as HTMLElement).focus());
  };
  return (
    <div>
      <div ref={list} className="abas-lista" role="tablist" aria-label={b.titulo || B.tabs}>
        {tabs.map((a, i) => (
          <button
            key={a.id ?? i}
            type="button"
            role="tab"
            id={`${uid}-t-${i}`}
            aria-controls={`${uid}-p-${i}`}
            aria-selected={i === active}
            tabIndex={i === active ? 0 : -1}
            onClick={() => go(i)}
            onKeyDown={(e) => {
              if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
                e.preventDefault();
                go((i + (e.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length, true);
              }
            }}
          >
            {a.titulo ?? T.blocks.tab(i + 1)}
          </button>
        ))}
      </div>
      {tabs.map((a, i) => (
        <div key={a.id ?? i} role="tabpanel" id={`${uid}-p-${i}`} aria-labelledby={`${uid}-t-${i}`} tabIndex={0} hidden={i !== active} data-titulo={a.titulo}>
          <BlockStack blocks={a.blocos} />
        </div>
      ))}
    </div>
  );
}

// ------------------------------------------------------------------ árvore

function TreeNode({ n }: { n: Block }) {
  return (
    <li>
      <span>
        <Hl text={n.rotulo} />
      </span>
      {n.detalhes && <small>{n.detalhes}</small>}
      {n.filhos?.length > 0 && (
        <ul>
          {n.filhos.map((f: Block, i: number) => (
            <TreeNode key={i} n={f} />
          ))}
        </ul>
      )}
    </li>
  );
}

// ------------------------------------------------------------------ recorte vivo do grafo

/** Nós e arestas do recorte: os citados e vizinhos até a profundidade, pelas relações pedidas (sem obsoletos). */
export function graphCut(b: Block, ctx: CanvasContext) {
  const g = ctx.graph;
  if (!g) return undefined;
  const now = ctx.now ?? Date.now();
  const nodes = ctx.nodes ?? new Map(g.nodes.map((n) => [n.id, n]));
  const cited: string[] = (b.nos ?? []).map((id: string) => currentId(id, ctx.idMap));
  const rels = b.relacoes?.length ? new Set<string>(b.relacoes) : null;
  const alive = <T extends { cycle: { status: string; nextReviewAt: string } }>(x: T) => effectiveStatus(x, now) !== "obsolete";
  const adj = new Map<string, string[]>();
  for (const a of g.edges) {
    if ((rels && !rels.has(a.type)) || !alive(a)) continue;
    for (const [x, y] of [[a.from, a.to], [a.to, a.from]]) adj.set(x, [...(adj.get(x) ?? []), y]);
  }
  const ids = new Set(cited);
  let frontier = [...cited];
  for (let d = 0; d < (b.profundidade || 0); d++) {
    const next: string[] = [];
    for (const id of frontier)
      for (const v of adj.get(id) ?? []) {
        const n = nodes.get(v);
        if (!ids.has(v) && n && alive(n)) {
          ids.add(v);
          next.push(v);
        }
      }
    frontier = next;
  }
  const edges = g.edges.filter((a) => ids.has(a.from) && ids.has(a.to) && (!rels || rels.has(a.type)) && alive(a));
  return { ids: [...ids], cited: new Set(cited), edges, nodes, now };
}

function GraphBlock({ b, ctx }: { b: Block; ctx: CanvasContext }) {
  const cut = useMemo(() => graphCut(b, ctx), [b, ctx.graph, ctx.nodes, ctx.idMap, ctx.now]); // eslint-disable-line react-hooks/exhaustive-deps
  const data = useMemo(() => {
    if (!cut) return undefined;
    const nodes: DNode[] = cut.ids.map((id) => {
      const n = cut.nodes.get(id);
      const st = n ? effectiveStatus(n, cut.now) : "absent";
      return {
        id,
        rotulo: n ? n.title : id,
        natureza: n ? typeLabel(n.type) : B.absent,
        no: n ? id : null,
        classe: `st-${st}${cut.cited.has(id) ? " citado" : ""}`,
        selo: st === "active" ? null : statusLabel(st),
        detalhes: n ? n.summary : B.absentNode,
      };
    });
    const edges: DEdge[] = cut.edges.map((a) => ({ id: a.id, de: a.from, para: a.to, rotulo: RELATION_LABEL[a.type] ?? a.type, detalhes: a.description, classe: `st-${effectiveStatus(a, cut.now)}` }));
    return { id: b.id, titulo: b.titulo || B.graphCut, nos: nodes, arestas: edges, direcao: "LR" as const, rotuloLista: B.graphList };
  }, [cut, b.id, b.titulo]);
  if (!cut || !data) return <p className="vazio">{B.loadingGraph}</p>;
  return (
    <>
      <div className="ligados">
        {cut.ids.map((id) => (
          <NodeRef key={id} ctx={ctx} id={id} />
        ))}
      </div>
      <Diagram data={data} blockId={b.id} />
    </>
  );
}

// ------------------------------------------------------------------ diagrama

function DiagramBlock({ b }: { b: Block }) {
  const data = useMemo(
    () => ({
      id: b.id,
      titulo: b.titulo,
      direcao: b.direcao,
      distribuicao: b.distribuicao,
      nos: (b.nos ?? []).map((n: Block) => ({ ...n })),
      arestas: (b.arestas ?? []).map((a: Block) => ({ ...a, id: a.id || `${a.de}->${a.para}` })),
    }),
    [b],
  );
  return <Diagram data={data} blockId={b.id} />;
}

// ------------------------------------------------------------------ norma

/** Referências normativas de uma Change (visão + itens); itens podem vir só como referência ou já resolvidos. */
function NormBlock({ b }: { b: Block }) {
  const items: unknown[] = b.itens ?? [];
  return (
    <div className="norma">
      <p className="meta">
        {B.normView}: <strong>{asText(b.visao)}</strong>
      </p>
      {items.length ? (
        <ul className="lista">
          {items.map((it, i) =>
            typeof it === "string" ? (
              <li key={i}>
                <code>{it}</code>
              </li>
            ) : (
              <li key={i}>
                <strong>{asText((it as Block).titulo ?? (it as Block).rotulo ?? (it as Block).id)}</strong>
                {(it as Block).texto && <Markdown text={asText((it as Block).texto)} />}
              </li>
            ),
          )}
        </ul>
      ) : (
        <p className="vazio">{B.normEmpty}</p>
      )}
    </div>
  );
}

// ------------------------------------------------------------------ cada tipo de bloco

function BlockBody({ b }: { b: Block }): ReactNode {
  const ctx = useCanvas();
  const normative = useContext(NormativeContext);
  switch (b.tipo) {
    case "markdown":
      return <Markdown text={asText(b.texto)} />;
    case "cabecalho": {
      const H = `h${Math.min(6, (Number(b.nivel) || 2) + 1)}` as "h3";
      const delta = normative ? parseDelta(b.texto) : undefined;
      return delta ? (
        <H className="cabecalho ch-delta-titulo">
          <span className="ch-op" data-op={delta.op}>
            {delta.label}
          </span>
          <span className="ch-delta-nome">
            <Hl text={delta.name} />
          </span>
          <code className="ch-delta-cap">{delta.capability}</code>
        </H>
      ) : (
        <H className="cabecalho">
          <Hl text={b.texto} />
        </H>
      );
    }
    case "destaque":
      return (
        <div className="destaque">
          <h2>
            <Hl text={b.titulo} />
          </h2>
          {b.subtitulo && (
            <p className="subtitulo">
              <Hl text={b.subtitulo} />
            </p>
          )}
          {b.texto && <Markdown text={asText(b.texto)} />}
        </div>
      );
    case "aviso": {
      const v = (b.variante || "info") as "info" | "sucesso" | "atencao" | "perigo";
      return (
        <div className={`aviso ${v}`} role={v === "perigo" ? "alert" : "note"}>
          <span aria-hidden>
            <Icon name={v === "info" ? "ajuda" : v === "sucesso" ? "pulso" : "alerta"} />
          </span>
          <div>
            <span className="variante">{B.callout[v] ?? v}</span>
            <Markdown text={asText(b.texto)} />
          </div>
        </div>
      );
    }
    case "lista": {
      const L = b.ordenada ? "ol" : "ul";
      return (
        <L className="lista">
          {(b.itens ?? []).map((t: unknown, i: number) => (
            <li key={i}>
              <Hl text={asText(t)} />
            </li>
          ))}
        </L>
      );
    }
    case "checklist":
      return <Checklist b={b} ctx={ctx} />;
    case "tabela":
      return <Table b={b} />;
    case "codigo":
      return <CodeBlock code={b.codigo} language={b.linguagem} file={b.arquivo} />;
    case "metrica": {
      const trend = b.variacao || (b.tendencia ? B.trend[b.tendencia] : undefined);
      return (
        <div className="metrica">
          <div className="rotulo">
            <Hl text={b.rotulo} />
          </div>
          <div className="valor">{String(b.valor)}</div>
          {(b.variacao || b.tendencia) && (
            <div className="variacao" data-tendencia={b.tendencia}>
              {trend}
            </div>
          )}
          {b.contexto && <div className="variacao">{b.contexto}</div>}
        </div>
      );
    }
    case "cartoes":
      return (
        <Compose n={(b.itens ?? []).length} min={b.composicao === "assimetrica" ? 280 : 220} kind="grade-compor" composition={b.composicao}>
          {(b.itens ?? []).map((it: Block, i: number) => (
            <article className="cartao" key={i}>
              {it.rotulo && <div className="rotulo">{it.rotulo}</div>}
              <h3>
                <Hl text={it.titulo} />
              </h3>
              {it.texto && <Markdown text={asText(it.texto)} />}
              {it.no && (
                <div className="ligados">
                  <NodeRef ctx={ctx} id={it.no} />
                </div>
              )}
            </article>
          ))}
        </Compose>
      );
    case "etapas":
      return (
        <ol className="etapas">
          {(b.itens ?? []).map((it: Block, i: number) => (
            <li key={i}>
              <h3>
                <Hl text={it.titulo} />
              </h3>
              {it.texto && <Markdown text={asText(it.texto)} />}
            </li>
          ))}
        </ol>
      );
    case "comparacao":
      return (
        <Compose n={(b.colunas ?? []).length} min={200} kind="comparacao">
          {(b.colunas ?? []).map((c: Block, i: number) => (
            <article className="cartao" key={i} data-destaque={c.destaque ? "1" : undefined}>
              <h3>
                <Hl text={c.titulo} />
              </h3>
              {c.texto && <Markdown text={asText(c.texto)} />}
              {c.itens?.length > 0 && (
                <ul>
                  {c.itens.map((t: unknown, j: number) => (
                    <li key={j}>
                      <Hl text={asText(t)} />
                    </li>
                  ))}
                </ul>
              )}
            </article>
          ))}
        </Compose>
      );
    case "abas":
      return <TabsBlock b={b} />;
    case "sanfona":
      return (
        <div>
          {(b.itens ?? []).map((it: Block, i: number) => (
            <details className="sanfona" key={it.id ?? i}>
              <summary>
                <Hl text={it.titulo} />
              </summary>
              <BlockStack blocks={it.blocos} />
            </details>
          ))}
        </div>
      );
    case "arvore":
      return <ul className="arvore">{b.raiz && <TreeNode n={b.raiz} />}</ul>;
    case "grade": {
      const kids: Block[] = b.blocos ?? [];
      const onlyMetrics = kids.every((x) => x.tipo === "metrica");
      return (
        <Compose n={kids.length} min={onlyMetrics && ctx.compact ? 140 : 200} kind="grade-compor" composition={b.composicao}>
          {kids.map((x, i) => (
            <BlockFrame key={x.id ?? i} block={x} />
          ))}
        </Compose>
      );
    }
    case "grafo":
      return <GraphBlock b={b} ctx={ctx} />;
    case "diagrama":
      return <DiagramBlock b={b} />;
    case "visual":
      return <Visual block={b} ctx={ctx} />;
    case "norma":
      return <NormBlock b={b} />;
    default:
      return (
        <div className="nao-suportado" role="note">
          {B.unsupported(String(b.tipo))}
        </div>
      );
  }
}
