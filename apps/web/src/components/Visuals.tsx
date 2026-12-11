// Padrões do bloco `visual` do canvas (valores de `padrao`; lista em canvas/dsl.ts): os grafos usam o motor de diagramas,
// os gráficos são SVG (Charts.tsx) e os demais, HTML ou SVG com alternativa textual completa. A procedência é sempre
// texto (selo) e traço, nunca só cor.
import { type ReactNode, useMemo, useState } from "react";
import { type CanvasContext } from "../canvas/context";
import { resolveMeasurements } from "../canvas/measurements";
import { useProjectGraph } from "../data";
import { T as TXT } from "../i18n";
import {
  BarsChart,
  HistogramChart,
  LinesChart,
  PieChart,
  ScatterChart,
} from "./Charts";
import { CodeBlock } from "./CodeBlock";
import { type DEdge, type DNode, Diagram } from "./Diagram";
import { Hl } from "./Highlight";
import { Empty, Failure, Loading } from "./ui";

/* eslint-disable @typescript-eslint/no-explicit-any */
type Block = Record<string, any>;

const PROVENANCE = TXT.blocks.provenance;
const R = TXT.reader.visual;

/** Selo de procedência; o texto carrega o sentido (a cor sozinha não basta). */
export function Provenance({ value }: { value?: string }) {
  if (!value) return null;
  return (
    <span className={`selo-proc proc-${value}`}>
      {PROVENANCE[value] ?? value}
    </span>
  );
}

const Details = ({ text }: { text?: string }) =>
  text ? (
    <div className="v-detalhes">
      <Hl text={text} />
    </div>
  ) : null;

const Item = ({ x, extra }: { x: Block; extra?: ReactNode }) => (
  <div
    className={`v-item${x.procedencia ? ` proc-${x.procedencia}` : ""}`}
    data-ent={x.id}
  >
    <strong>
      <Hl text={x.rotulo} />
    </strong>
    {extra}
    {x.procedencia ? " " : null}
    <Provenance value={x.procedencia} />
    <Details text={x.detalhes} />
  </div>
);

/** O que cada padrão em forma de grafo desenha. */
function graphOf(
  pattern: string,
  d: Block,
):
  | { nodes: DNode[]; edges: DEdge[]; direction?: "LR" | "TB"; list: string }
  | undefined {
  const edges = (
    list: Block[] = [],
    label?: (e: Block) => string | undefined,
  ): DEdge[] =>
    list.map(
      (e) =>
        ({
          ...e,
          id: e.id || `${e.de}->${e.para}`,
          rotulo: label ? label(e) : e.rotulo,
        }) as DEdge,
    );
  switch (pattern) {
    case "maquina-estados":
      return {
        nodes: (d.estados ?? []).map((e: Block) => ({
          ...e,
          natureza: e.inicial ? R.initialState : R.state,
          classe: `estado${e.inicial ? " inicial" : ""}`,
          forma: "pilula",
        })),
        edges: edges(d.transicoes, (t) =>
          t.condicao ? `${t.rotulo} [${t.condicao}]` : t.rotulo,
        ),
        list: R.stateList,
      };
    case "causa-efeito":
      return {
        nodes: (d.fatores ?? []).map((f: Block) => ({
          ...f,
          classe: f.natureza,
          natureza: f.natureza === "causa" ? R.cause : R.effect,
        })),
        edges: edges(d.ligacoes),
        list: R.causeList,
      };
    case "arvore-decisao":
      return {
        nodes: (d.nos ?? []).map((n: Block) => ({
          ...n,
          classe: n.natureza,
          natureza: n.natureza === "decisao" ? R.decision : R.result,
          forma: n.natureza === "resultado" ? "pilula" : null,
          importancia: n.id === d.raiz ? "primaria" : null,
        })),
        edges: edges(d.ramos),
        direction: "TB",
        list: R.decisionList,
      };
    case "fluxo-dados":
      return {
        nodes: (d.etapas ?? []).map((e: Block) => ({
          ...e,
          classe: `nat-${e.natureza}`,
          natureza: R.dataNature[e.natureza] ?? e.natureza,
          forma: e.natureza === "origem" ? "pilula" : null,
        })),
        edges: edges(d.fluxos),
        list: R.flowList,
      };
    default:
      return undefined;
  }
}

export function Visual({ block, ctx }: { block: Block; ctx: CanvasContext }) {
  const pattern: string | undefined = block.padrao;
  const d: Block = block.dados ?? {};
  const label: string | undefined = block.titulo;
  const graph = useMemo(
    () => (pattern ? graphOf(pattern, d) : undefined),
    [pattern, d],
  );
  const data = useMemo(
    () =>
      graph
        ? {
            id: block.id,
            titulo: block.titulo,
            nos: graph.nodes,
            arestas: graph.edges,
            direcao: graph.direction,
            rotuloLista: graph.list,
          }
        : undefined,
    [graph, block.id, block.titulo],
  );
  let body: ReactNode;
  if (data) body = <Diagram data={data} blockId={block.id} />;
  else if (block.medicoes)
    body = (
      <MeasuredChart
        pattern={pattern}
        query={block.medicoes}
        label={label}
        ctx={ctx}
      />
    );
  else body = <Pattern pattern={pattern} d={d} block={block} label={label} />;
  return (
    <div
      className={`v v-p-${pattern}${block.apresentacao?.enfase === "foco" ? " enfase-foco" : ""}`}
    >
      {body}
    </div>
  );
}

function Pattern({
  pattern,
  d,
  block,
  label,
}: {
  pattern?: string;
  d: Block;
  block: Block;
  label?: string;
}) {
  switch (pattern) {
    case "barras":
      return <BarsChart data={d} label={label} />;
    case "linhas":
      return <LinesChart data={d} label={label} />;
    case "area":
      return <LinesChart data={d} area label={label} />;
    case "pizza":
      return <PieChart data={d} label={label} />;
    case "dispersao":
      return <ScatterChart data={d} label={label} />;
    case "histograma":
      return <HistogramChart data={d} label={label} />;
    case "matriz":
      return <Matrix d={d} />;
    case "espectro":
      return <Spectrum d={d} />;
    case "linha-tempo":
      return (
        <ol className="v-tempo">
          {(d.eventos ?? []).map((e: Block) => (
            <li
              key={e.id}
              className={`v-evento${e.procedencia ? ` proc-${e.procedencia}` : ""}`}
              data-ent={e.id}
            >
              <span className="v-quando">{e.quando}</span>
              <div>
                <strong>
                  <Hl text={e.rotulo} />
                </strong>{" "}
                <Provenance value={e.procedencia} />
                <Details text={e.detalhes} />
              </div>
            </li>
          ))}
        </ol>
      );
    case "antes-depois":
      return <BeforeAfter d={d} />;
    case "sequencia":
      return <Sequence d={d} id={block.id} />;
    case "codigo-anotado":
      return <AnnotatedCode d={d} />;
    case "anatomia":
      return <Anatomy parts={d.partes ?? []} />;
    case "vista-explodida":
      return (
        <ol className="v-explodida" aria-label={R.layersLabel}>
          {(d.camadas ?? []).map((c: Block, i: number) => (
            <li
              key={c.id}
              className={`v-camada${c.procedencia ? ` proc-${c.procedencia}` : ""}`}
              data-ent={c.id}
            >
              <div className="v-camada-cab">
                <span className="v-num">{TXT.blocks.layer(i + 1)}</span>
                <strong>
                  <Hl text={c.rotulo} />
                </strong>{" "}
                <Provenance value={c.procedencia} />
              </div>
              <Details text={c.detalhes} />
              <ul className="v-partes">
                {(c.partes ?? []).map((p: Block) => (
                  <li key={p.id}>
                    <Item x={p} />
                  </li>
                ))}
              </ul>
            </li>
          ))}
        </ol>
      );
    default:
      return (
        <div className="nao-suportado" role="note">
          {R.unsupported(String(pattern))}
        </div>
      );
  }
}

// ------------------------------------------------------------------ gráficos alimentados por medições

function MeasuredChart({
  pattern,
  query,
  label,
  ctx,
}: {
  pattern?: string;
  query: Block;
  label?: string;
  ctx: CanvasContext;
}) {
  const data = useProjectGraph(ctx.project);
  const resolved = useMemo(
    () =>
      data.data
        ? resolveMeasurements(
            query as never,
            data.data.graph,
            data.data.schema,
            ctx.idMap,
          )
        : undefined,
    [data.data, query, ctx.idMap],
  );
  if (data.error) return <Failure error={data.error} retry={data.reload} />;
  if (!resolved) return <Loading what={TXT.blocks.readingMeasurements} />;
  if (resolved.empty) {
    return (
      <Empty>
        {TXT.blocks.noMeasurements} <strong>{resolved.reason}</strong>.{" "}
        {TXT.blocks.noMeasurementsHint} <code>{TXT.blocks.measureCommand}</code>
        {TXT.blocks.noMeasurementsAfter}
      </Empty>
    );
  }
  const chart = {
    categorias: resolved.categorias,
    series: resolved.series.map(({ id, rotulo, valores }) => ({
      id,
      rotulo,
      valores,
    })),
    unidade: resolved.metric.unit,
  };
  const points = resolved.series.flatMap((s) =>
    s.pontos.map((p) => ({ ...p, serie: s.rotulo })),
  );
  return (
    <div className="v-medicoes">
      {pattern === "pizza" ? (
        <PieChart data={chart} label={label} />
      ) : pattern === "linhas" ? (
        <LinesChart data={chart} label={label} />
      ) : pattern === "area" ? (
        <LinesChart data={chart} area label={label} />
      ) : (
        <BarsChart data={chart} label={label} />
      )}
      <details className="g-dados">
        <summary>{TXT.blocks.measurementsAndSources}</summary>
        <div
          className="tabela"
          role="region"
          tabIndex={0}
          aria-label={TXT.blocks.measurementsRegion}
        >
          <table>
            <caption>{TXT.blocks.eachValueCited}</caption>
            <thead>
              <tr>
                <th scope="col">{TXT.blocks.columns.when}</th>
                <th scope="col">{TXT.blocks.columns.target}</th>
                <th scope="col">{TXT.blocks.columns.value}</th>
                <th scope="col">{TXT.blocks.columns.source}</th>
              </tr>
            </thead>
            <tbody>
              {points.map((p, i) => (
                <tr key={i}>
                  <th scope="row">{String(p.at).slice(0, 10)}</th>
                  <td>{p.serie}</td>
                  <td className="num">
                    {p.value} {resolved.metric.unit}{" "}
                    <span className="meta">({p.environment})</span>
                  </td>
                  <td className="g-fonte">{shortSource(p.source)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </div>
  );
}

function shortSource(s?: Block): string {
  if (!s || !s.kind) return TXT.blocks.noSource;
  const rest = s.repo
    ? `${s.repo}:${s.path ?? ""}${s.lines ? `:${s.lines.join("-")}` : ""}`
    : (s.path ?? s.url ?? s.reference ?? "");
  return `${s.kind}:${rest}`;
}

// ------------------------------------------------------------------ posições

const num2 = (v: number) => v.toFixed(2).replace(".", ",");

function Matrix({ d }: { d: Block }) {
  const items: Block[] = d.itens ?? [];
  const { x: ax = {}, y: ay = {} } = d.eixos ?? {};
  const L = 480;
  const M = 56;
  const used: { x: number; y: number }[] = [];
  return (
    <div className="v-matriz">
      <div
        className="dg-regiao v-matriz-area"
        role="region"
        tabIndex={0}
        aria-label={R.matrix}
      >
        <svg
          className="v-matriz-svg"
          viewBox={`0 0 ${L + M + 16} ${L + M}`}
          role="img"
          aria-label={TXT.blocks.matrix(items.length, ax.rotulo, ay.rotulo)}
        >
          <rect x={M} y={8} width={L} height={L - M + 8} className="v-plano" />
          <line
            x1={M + L / 2}
            y1={8}
            x2={M + L / 2}
            y2={L - M + 16}
            className="v-quadrante"
          />
          <line
            x1={M}
            y1={(L - M) / 2 + 12}
            x2={M + L}
            y2={(L - M) / 2 + 12}
            className="v-quadrante"
          />
          <text
            x={M + L / 2}
            y={L - 6}
            textAnchor="middle"
            className="v-eixo"
          >{`${ax.rotulo} →`}</text>
          <text x={M} y={L - M + 34} className="v-eixo-ext">
            {ax.baixo}
          </text>
          <text
            x={M + L}
            y={L - M + 34}
            textAnchor="end"
            className="v-eixo-ext"
          >
            {ax.alto}
          </text>
          <text
            x={16}
            y={(L - M) / 2}
            transform={`rotate(-90 16 ${(L - M) / 2})`}
            textAnchor="middle"
            className="v-eixo"
          >{`${ay.rotulo} →`}</text>
          <text
            x={M - 6}
            y={L - M + 12}
            textAnchor="end"
            className="v-eixo-ext"
          >
            {ay.baixo}
          </text>
          <text x={M - 6} y={22} textAnchor="end" className="v-eixo-ext">
            {ay.alto}
          </text>
          {items.map((it) => {
            const x = M + it.x * L;
            const y = 8 + (1 - it.y) * (L - M + 8);
            const near = used.filter(
              (u) => Math.hypot(u.x - x, u.y - y) < 26,
            ).length;
            used.push({ x, y });
            return (
              <g key={it.id}>
                <circle
                  cx={x}
                  cy={y}
                  r={7}
                  className={`v-ponto${it.procedencia ? ` proc-${it.procedencia}` : ""}`}
                />
                <text
                  x={x + 11}
                  y={y + 4 + near * 16}
                  className="v-ponto-rotulo"
                >
                  {it.rotulo +
                    (it.procedencia && it.procedencia !== "verificado"
                      ? ` (${PROVENANCE[it.procedencia]})`
                      : "")}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
      <div
        className="tabela"
        role="region"
        tabIndex={0}
        aria-label={TXT.blocks.matrixRegion}
      >
        <table>
          <caption>{TXT.blocks.matrixCaption}</caption>
          <thead>
            <tr>
              {[
                TXT.blocks.columns.item,
                ax.rotulo,
                ay.rotulo,
                TXT.blocks.columns.provenance,
              ].map((h, i) => (
                <th scope="col" key={i}>
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {items.map((it) => (
              <tr key={it.id}>
                <th scope="row">
                  <Hl text={it.rotulo} />
                </th>
                <td className="num">{num2(it.x)}</td>
                <td className="num">{num2(it.y)}</td>
                <td>{PROVENANCE[it.procedencia] ?? TXT.blocks.undeclared}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

function Spectrum({ d }: { d: Block }) {
  const axis = d.eixo ?? {};
  return (
    <div className="v-espectro">
      <div className="v-espectro-eixo">
        <span>{axis.baixo}</span>
        <strong>{axis.rotulo}</strong>
        <span>{axis.alto}</span>
      </div>
      <ul className="v-trilhos">
        {(d.itens ?? []).map((it: Block) => (
          <li key={it.id} className="v-trilho" data-ent={it.id}>
            <div className="v-trilho-rotulo">
              <strong>
                <Hl text={it.rotulo} />
              </strong>{" "}
              <Provenance value={it.procedencia} />
              <span className="v-valor">
                {" "}
                {Math.round(it.posicao * 100)}% {TXT.blocks.towards(axis.alto)}
              </span>
            </div>
            <div className="v-trilho-barra" aria-hidden>
              <span
                className={`v-marcador${it.procedencia ? ` proc-${it.procedencia}` : ""}`}
                style={{ left: `${(it.posicao * 100).toFixed(1)}%` }}
              />
            </div>
            <Details text={it.detalhes} />
          </li>
        ))}
      </ul>
    </div>
  );
}

// ------------------------------------------------------------------ mudanças e estrutura

function BeforeAfter({ d }: { d: Block }) {
  const antes: Block = d.antes ?? { itens: [] };
  const depois: Block = d.depois ?? { itens: [] };
  const label = new Map<string, string>(
    [...(antes.itens ?? []), ...(depois.itens ?? [])].map((x: Block) => [
      x.id,
      x.rotulo,
    ]),
  );
  const side = (l: Block, cls: string) => (
    <div className={`v-lado ${cls}`}>
      <h4>
        <Hl text={l.rotulo} />
      </h4>
      <ul>
        {(l.itens ?? []).map((x: Block) => (
          <li key={x.id}>
            <Item x={x} />
          </li>
        ))}
      </ul>
    </div>
  );
  const changes: Block[] = d.mudancas ?? [];
  return (
    <div className="v-antes-depois">
      {side(antes, "antes")}
      <div className="v-mudancas">
        <h4>{TXT.blocks.changes}</h4>
        {changes.length ? (
          <ul>
            {changes.map((m) => (
              <li
                key={m.id}
                className={m.procedencia ? `proc-${m.procedencia}` : undefined}
              >
                <span>
                  <Hl text={label.get(m.de)} />
                </span>
                <span className="v-seta" aria-label={TXT.blocks.becomes}>
                  {" → "}
                </span>
                <span>
                  <Hl text={label.get(m.para)} />
                </span>
                {m.rotulo && (
                  <div className="v-detalhes">
                    <Hl text={m.rotulo} />
                  </div>
                )}
                <Provenance value={m.procedencia} />
              </li>
            ))}
          </ul>
        ) : (
          <p className="vazio">{R.noMatches}</p>
        )}
      </div>
      {side(depois, "depois")}
    </div>
  );
}

function Sequence({ d, id }: { d: Block; id: string }) {
  const people: Block[] = d.participantes ?? [];
  const messages: Block[] = d.mensagens ?? [];
  const col = 170;
  const top = 44;
  const step = 46;
  const idx = new Map(people.map((p, i) => [p.id, i]));
  const W = people.length * col;
  const H = top + messages.length * step + 30;
  const name = new Map(people.map((p) => [p.id, p.rotulo]));
  const mid = `seq-${id}`;
  return (
    <div className="v-sequencia">
      <div
        className="dg-regiao"
        role="region"
        tabIndex={0}
        aria-label={R.sequenceRegion}
      >
        <svg
          className="v-seq-svg"
          viewBox={`0 0 ${W} ${H}`}
          width={W}
          height={H}
          role="img"
          aria-label={R.sequenceSummary(people.length, messages.length)}
        >
          <defs>
            <marker
              id={mid}
              viewBox="0 0 10 10"
              refX={9}
              refY={5}
              markerWidth={7}
              markerHeight={7}
              orient="auto-start-reverse"
            >
              <path d="M 0 0 L 10 5 L 0 10 z" className="dg-ponta" />
            </marker>
          </defs>
          {people.map((p, i) => {
            const x = i * col + col / 2;
            return (
              <g key={p.id}>
                <line
                  x1={x}
                  y1={top - 8}
                  x2={x}
                  y2={H - 8}
                  className="v-seq-vida"
                />
                <rect
                  x={x - col / 2 + 10}
                  y={4}
                  width={col - 20}
                  height={30}
                  rx={6}
                  className="dg-caixa"
                />
                <text x={x} y={24} textAnchor="middle" className="dg-texto">
                  {p.rotulo}
                </text>
              </g>
            );
          })}
          {messages.map((m, k) => {
            const y = top + 18 + k * step;
            const x1 = (idx.get(m.de) ?? 0) * col + col / 2;
            const x2 = (idx.get(m.para) ?? 0) * col + col / 2;
            const cls = [
              "v-seq-msg",
              m.natureza || "pedido",
              m.procedencia ? `proc-${m.procedencia}` : "",
            ].join(" ");
            const text =
              `${k + 1}. ${m.rotulo}` +
              (m.procedencia && m.procedencia !== "verificado"
                ? ` (${PROVENANCE[m.procedencia]})`
                : "");
            return (
              <g key={m.id ?? k}>
                {x1 === x2 ? (
                  <path
                    d={`M ${x1} ${y - 6} h 34 v 14 h -32`}
                    className={cls}
                    markerEnd={`url(#${mid})`}
                  />
                ) : (
                  <line
                    x1={x1}
                    y1={y}
                    x2={x2 + (x2 > x1 ? -4 : 4)}
                    y2={y}
                    className={cls}
                    markerEnd={`url(#${mid})`}
                  />
                )}
                <text
                  x={x1 === x2 ? x1 + 40 : (x1 + x2) / 2}
                  y={y - 8}
                  textAnchor={x1 === x2 ? "start" : "middle"}
                  className="v-seq-rotulo"
                >
                  {text}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
      <details className="dg-lista">
        <summary>{R.messagesInOrder}</summary>
        <ol>
          {messages.map((m, k) => (
            <li key={m.id ?? k}>
              {`${name.get(m.de)} → ${name.get(m.para)}: ${m.rotulo}`}
              {m.natureza ? ` (${m.natureza})` : ""}
              {m.procedencia ? " — " : ""}
              <Provenance value={m.procedencia} />
              {m.detalhes && (
                <div>
                  <Hl text={m.detalhes} />
                </div>
              )}
            </li>
          ))}
        </ol>
      </details>
    </div>
  );
}

function AnnotatedCode({ d }: { d: Block }) {
  const notes: Block[] = d.anotacoes ?? [];
  const [active, setActive] = useState<string | undefined>();
  const owner = (n: number) => notes.find((a) => n >= a.inicio && n <= a.fim);
  const current = notes.find((a) => a.id === active);
  return (
    <div className="v-codigo-anotado">
      <CodeBlock
        code={d.codigo}
        language={d.linguagem}
        file={d.arquivo}
        noteOf={(n) => owner(n)?.id}
        marked={(n) => !!current && n >= current.inicio && n <= current.fim}
        onLine={(n) => setActive(owner(n)?.id)}
      />
      <ol className="v-notas">
        {notes.map((a) => (
          <li
            key={a.id}
            data-anot={a.id}
            className={a.id === active ? "ativa" : undefined}
          >
            <button
              type="button"
              className="v-nota"
              aria-label={R.noteLabel(a.inicio, a.fim, a.texto)}
              onClick={() => setActive(a.id)}
            >
              <span className="v-linhas">
                {a.inicio === a.fim
                  ? `linha ${a.inicio}`
                  : `linhas ${a.inicio}–${a.fim}`}
              </span>
              <span>
                <Hl text={a.texto} />
              </span>
            </button>{" "}
            <Provenance value={a.procedencia} />
            <Details text={a.detalhes} />
          </li>
        ))}
      </ol>
    </div>
  );
}

function Anatomy({ parts }: { parts: Block[] }) {
  const children = new Map<string, Block[]>();
  for (const p of parts) {
    const k = p.pai || "";
    children.set(k, [...(children.get(k) ?? []), p]);
  }
  const region = (p: Block): ReactNode => {
    const fs = children.get(p.id) ?? [];
    return (
      <div
        key={p.id}
        className={`v-regiao${fs.length ? " com-filhos" : ""}${p.procedencia ? ` proc-${p.procedencia}` : ""}`}
        data-ent={p.id}
        role="group"
        aria-label={p.rotulo}
      >
        <div className="v-regiao-cab">
          <strong>
            <Hl text={p.rotulo} />
          </strong>{" "}
          <Provenance value={p.procedencia} />
        </div>
        <Details text={p.detalhes} />
        {fs.length > 0 && (
          <div className="v-regiao-filhos">{fs.map(region)}</div>
        )}
      </div>
    );
  };
  return (
    <div className="v-anatomia">{(children.get("") ?? []).map(region)}</div>
  );
}
