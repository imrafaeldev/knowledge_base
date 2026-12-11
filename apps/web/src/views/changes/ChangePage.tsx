// Página de uma Change (changes.html#m=<id>): estado, id, revisão, objetivo com "ler tudo", ciclo de vida, ficha,
// troca e comparação de revisões, alertas, seções do canvas resolvido (escopo, requisitos, decisões, tarefas, fluxo,
// impacto, conformidade), índice lateral e auditoria. Estado na URL: `rev=`, `comparar=` e `secao=`.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { type ChangeDiff, type ChangeView, idMap as loadIdMap } from "../../api";
import { NormativeContext } from "../../canvas/normative";
import { SemanticsContext } from "../../canvas/context";
import { type Block, Blocks } from "../../components/CanvasBlocks";
import { Markdown, renderMarkdown } from "../../components/common";
import { Icon, type IconName } from "../../components/Icon";
import { NodeRef } from "../../components/NodeRef";
import { Async } from "../../components/ui";
import { useApi, useQuery } from "../../data";
import { T } from "../../i18n";
import { href, setParams, useUrlParam } from "../../router";
import { useCanvasEnv, useTerms } from "../canvas/env";
import { ChangesTabs, Progress, Ring, StateBadge, Time } from "./Chrome";
import { compareParam, CYCLE, parseCompare, percent, presentationLabel, stateLabel, stateSense, when } from "./model";
import { IndexItem, ReadingIndex, scrollToHeading, useScrollOnce, useScrollSpy } from "./Reading";
import "../../styles/changes.css";

const K = T.changes;

const SECTION_ICON: Record<string, IconName> = {
  "visao-geral": "mira",
  narrativa: "documento",
  mudancas: "garfo",
  requisitos: "balanca",
  decisoes: "marco",
  tarefas: "confere",
  progresso: "pulso",
  impacto: "rede",
  conformidade: "lupa",
};

const NO_IDS: Record<string, string> = {};
const sectionAnchor = (id: string) => `t-secao-${id}`;
const sectionBox = (id: string) => `secao-${id}`;

export function ChangePage({ project, id }: { project: string; id: string }) {
  const [rev] = useUrlParam("rev");
  const revision = /^\d+$/.test(rev) ? Number(rev) : undefined;
  const view = useApi("change", project, id, revision);
  const notFound = view.data === undefined && view.error?.kind === "not-found";
  return (
    <div className="pagina leitor ch-pagina ch-detalhe" data-rota="change">
      {notFound ? (
        <NotFound project={project} id={id} revision={revision} />
      ) : (
        <Async of={view} loading={K.loadingOne}>
          {(v) => <Page key={`${v.id}@${v.revision}`} project={project} view={v} />}
        </Async>
      )}
    </div>
  );
}

function NotFound({ project, id, revision }: { project: string; id: string; revision?: number }) {
  return (
    <>
      <h1>{K.notFoundTitle}</h1>
      <p>
        {K.notFoundText(id, revision)} <a href={href(project, "changes")}>{K.seeAll}</a>
      </p>
    </>
  );
}

function Page({ project, view: v }: { project: string; view: ChangeView }) {
  const [compare] = useUrlParam("comparar");
  const [section] = useUrlParam("secao");
  const ids = useQuery(["idMap", project], () => loadIdMap(project));
  const doc = v.canvas;
  const terms = useTerms(doc);
  const ctx = useCanvasEnv({ project, idMap: ids.data ?? NO_IDS, doc });
  const sections = useMemo(() => doc.secoes ?? [], [doc.secoes]);
  const items: IndexItem[] = useMemo(() => sections.map((s, i) => ({ id: s.id ?? String(i), label: s.titulo ?? "", icon: SECTION_ICON[s.id ?? ""] ?? "documento" })), [sections]);
  const sectionIds = useMemo(() => items.map((i) => i.id), [items]);
  const current = useScrollSpy(sectionIds, sectionBox);
  const go = useCallback((sid: string) => {
    scrollToHeading(sectionAnchor(sid));
    setParams({ secao: sid });
  }, []);
  useScrollOnce(section || undefined, sectionAnchor, sections.length > 0);
  const pair = parseCompare(compare);
  return (
    <>
      <ChangesTabs project={project} active="changes" />
      <Hero project={project} view={v} />
      {v.warning && (
        <p className="ch-aviso" role="status">
          <span className="ch-ico" aria-hidden="true">
            <Icon name="alerta" />
          </span>
          <span>{v.warning}</span>
        </p>
      )}
      {pair && <DiffPanel project={project} id={v.id} from={pair[0]} to={pair[1]} />}
      <div className="ch-corpo">
        <ReadingIndex title={K.indexTitle} label={K.indexLabel} items={items} current={current} onGo={go} />
        <NormativeContext.Provider value={true}>
          <SemanticsContext.Provider value={terms}>
            <div className="ch-conteudo">
              {sections.map((s, i) => {
                const sid = s.id ?? String(i);
                return (
                  <section key={sid} className="secao ch-secao" id={sectionBox(sid)} data-secao={sid} aria-labelledby={sectionAnchor(sid)}>
                    <header className="ch-secao-cab">
                      <span className="ch-secao-icone" aria-hidden="true">
                        <Icon name={SECTION_ICON[sid] ?? "documento"} />
                      </span>
                      <span className="ch-secao-num" aria-hidden="true">
                        {String(i + 1).padStart(2, "0")}
                      </span>
                      <h2 id={sectionAnchor(sid)} tabIndex={-1}>
                        {s.titulo}
                      </h2>
                    </header>
                    <Blocks blocks={(s.blocos ?? []) as Block[]} ctx={ctx} />
                  </section>
                );
              })}
              <CitedNodes ctx={ctx} nodes={doc.nos ?? []} />
            </div>
          </SemanticsContext.Provider>
        </NormativeContext.Provider>
      </div>
      <Audit view={v} />
    </>
  );
}

// ------------------------------------------------------------------ topo

function Hero({ project, view: v }: { project: string; view: ChangeView }) {
  const last = v.history[v.history.length - 1];
  return (
    <header className="doc-topo ch-hero ch-hero-change" data-estado={v.state}>
      <nav className="meta ch-trilha" aria-label={K.trail}>
        <a href={href(project, "changes")}>{T.nav.changes}</a>
        <span aria-hidden="true">›</span>
        <span>{v.id}</span>
      </nav>
      <div className="ch-hero-linha">
        <StateBadge state={v.state} />
        <code>{v.id}</code>
        <span>{K.revisionN(v.revision)}</span>
        {v.phase && <span className="selo">{K.phase(v.phase.name ?? v.phase.id)}</span>}
        {last && (
          <span>
            {K.updatedWhen} <Time iso={last.at} />
          </span>
        )}
      </div>
      <h1>{v.title}</h1>
      <Goal text={v.goal} />
      <Cycle state={v.state} />
      <Facts view={v} />
      <Revisions view={v} />
    </header>
  );
}

/** Objetivo: recolhido quando é longo, com botão para ler tudo. */
function Goal({ text }: { text: string }) {
  const long = useMemo(() => renderMarkdown(text).replace(/<[^>]+>/g, "").replace(/\s+/g, " ").trim().length >= 420, [text]);
  const [open, setOpen] = useState(false);
  if (!text) return null;
  return (
    <div>
      <div id="ch-resumo" className="ch-resumo" data-recolhido={long && !open ? "1" : undefined}>
        <Markdown text={text} />
      </div>
      {long && (
        <button type="button" className="ch-ler-mais" aria-expanded={open} aria-controls="ch-resumo" onClick={() => setOpen(!open)}>
          {open ? K.collapse : K.readAll}
        </button>
      )}
    </div>
  );
}

/** Ciclo de vida com a fase atual marcada; cancelada sai do trilho. */
function Cycle({ state }: { state: string }) {
  const i = CYCLE.indexOf(state as (typeof CYCLE)[number]);
  const ref = useRef<HTMLOListElement>(null);
  // No celular o ciclo rola sozinho: a fase atual fica centrada, sem mexer na rolagem da página.
  useEffect(() => {
    const ol = ref.current;
    const cur = ol?.querySelector<HTMLElement>('[aria-current="step"]');
    if (!ol || !cur || ol.scrollWidth <= ol.clientWidth) return;
    ol.scrollLeft = cur.offsetLeft - (ol.clientWidth - cur.offsetWidth) / 2;
  }, [state]);
  return (
    <ol ref={ref} className="ch-ciclo" aria-label={K.cycle} data-cancelada={state === "cancelada" ? "1" : undefined}>
      {CYCLE.map((s, j) => (
        <li key={s} data-fase={i < 0 ? "futura" : j < i ? "feita" : j === i ? "atual" : "futura"} aria-current={j === i ? "step" : undefined}>
          <span className="ch-ciclo-marca" aria-hidden="true" />
          <span className="ch-ciclo-rot">{stateLabel(s)}</span>
          {j < i && <span className="vh">{K.cycleDone}</span>}
        </li>
      ))}
    </ol>
  );
}

/** Ficha: um ladrilho por fato (estado, revisão, progresso, apresentação, aprovação, verificação, conflitos). */
function Facts({ view: v }: { view: ChangeView }) {
  const a = v.approval;
  const ver = v.verification;
  const done = v.tasks.total > 0 && v.tasks.done === v.tasks.total;
  const tile = (title: string, body: React.ReactNode, tone?: string) => (
    <div data-tom={tone}>
      <dt>{title}</dt>
      <dd>{body}</dd>
    </div>
  );
  return (
    <dl className="ch-ficha">
      {tile(
        K.fState,
        <span className="ch-ficha-estado">
          <StateBadge state={v.state} />
          <small>{stateSense(v.state)}</small>
        </span>,
      )}
      {tile(K.fRevision, v.revision === v.currentRevision ? K.fCurrent(v.revision) : K.fOfCurrent(v.revision, v.currentRevision))}
      {tile(
        K.fProgress,
        <span className="ch-ficha-progresso">
          <Ring pct={percent(v.tasks.done, v.tasks.total)} />
          <Progress done={v.tasks.done} total={v.tasks.total} />
        </span>,
        done ? "ok" : undefined,
      )}
      {tile(K.fPresentation, presentationLabel(v.presentation), v.presentation === "atual" ? undefined : "atencao")}
      {tile(K.fApproval, a ? K.fApproved(a.approvedBy, a.revision, when(a.at), a.registeredBy) : K.fPending, a ? "ok" : undefined)}
      {tile(
        K.fVerification,
        v.verificationOutdated ? <span className="selo desatualizado">{K.fVerificationOutdated}</span> : ver ? K.fVerified(ver.result, ver.by ?? "", ver.at ? when(ver.at) : "") : K.fNotVerified,
        v.verificationOutdated ? "perigo" : ver ? "ok" : undefined,
      )}
      {tile(K.fConflicts, v.blocking ? <span className="selo suspeito">{K.fBlocking(v.blocking)}</span> : K.fNoBlocking, v.blocking ? "perigo" : undefined)}
    </dl>
  );
}

/** Revisão exibida e revisão para comparar; trocar uma delas guarda `rev=` e `comparar=` na URL. */
function Revisions({ view: v }: { view: ChangeView }) {
  const [compare] = useUrlParam("comparar");
  if (v.revisions.length < 2) return null;
  const other = parseCompare(compare)?.find((n) => n !== v.revision);
  const shown = (revision: number) => (revision === v.currentRevision ? undefined : revision);
  return (
    <div className="ch-controles ch-revisoes">
      <div className="ch-campo">
        <label htmlFor="ch-revisao">{K.shownRevision}</label>
        <select
          id="ch-revisao"
          value={v.revision}
          onChange={(e) => {
            setParams({ rev: shown(Number(e.target.value)), comparar: undefined, secao: undefined }, { push: true });
          }}
        >
          {v.revisions.map((r) => (
            <option key={r.revision} value={r.revision}>
              {K.revisionOption(r.revision, when(r.at))}
            </option>
          ))}
        </select>
      </div>
      <div className="ch-campo">
        <label htmlFor="ch-comparar">{K.compareWith}</label>
        <select
          id="ch-comparar"
          value={other ?? ""}
          onChange={(e) => {
            const o = Number(e.target.value);
            setParams({ comparar: o ? compareParam(o, v.revision) : undefined }, { push: true });
          }}
        >
          <option value="">{K.noCompare}</option>
          {v.revisions
            .filter((r) => r.revision !== v.revision)
            .map((r) => (
              <option key={r.revision} value={r.revision}>
                r{r.revision}
              </option>
            ))}
        </select>
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ comparação de revisões

function DiffValue({ value }: { value: unknown }) {
  if (value == null) return <span className="meta">—</span>;
  if (typeof value === "string") return <div className="ch-valor">{value}</div>;
  return <pre className="ch-valor">{JSON.stringify(value, null, 2)}</pre>;
}

function DiffPanel({ project, id, from, to }: { project: string; id: string; from: number; to: number }) {
  const diff = useApi("changeDiff", project, id, from, to);
  return (
    <section className="ch-diff" aria-labelledby="ch-diff-titulo">
      <h2 id="ch-diff-titulo">
        <span className="ch-ico" aria-hidden="true">
          <Icon name="garfo" />
        </span>
        {K.diffTitle(from, to)}
      </h2>
      {diff.data === undefined && diff.error ? (
        <p className="vazio" role="alert">
          {K.diffError}
        </p>
      ) : (
        <Async of={diff} loading={K.loadingOne}>
          {(d: ChangeDiff) =>
            d.changes.length ? (
              <ul className="ch-diff-lista">
                {d.changes.map((m, i) => (
                  <li key={`${m.section}-${m.id ?? i}`} data-mudanca={m.kind}>
                    <h3>
                      <span className={`selo ch-${m.kind}`}>{K.diffKinds[m.kind] ?? m.kind}</span> {K.diffSections[m.section] ?? m.section}
                      {m.id ? ` · ${m.id}` : ""}
                    </h3>
                    {m.fields.length > 0 && <p className="meta">{K.diffFields(m.fields)}</p>}
                    <div className="ch-antes-depois">
                      <div className="ch-antes">
                        <h4>{K.diffBefore(d.from)}</h4>
                        <DiffValue value={m.before} />
                      </div>
                      <div className="ch-depois">
                        <h4>{K.diffAfter(d.to)}</h4>
                        <DiffValue value={m.after} />
                      </div>
                    </div>
                  </li>
                ))}
              </ul>
            ) : (
              <p>{K.diffNone}</p>
            )
          }
        </Async>
      )}
    </section>
  );
}

// ------------------------------------------------------------------ nós citados e auditoria

function CitedNodes({ ctx, nodes }: { ctx: ReturnType<typeof useCanvasEnv>; nodes: string[] }) {
  if (!nodes.length) return null;
  return (
    <details className="ch-auditoria ch-citados">
      <summary>
        <span className="ch-ico" aria-hidden="true">
          <Icon name="rede" />
        </span>
        {K.citedNodes(nodes.length)}
      </summary>
      <div className="ligados">
        {nodes.map((n) => (
          <NodeRef key={n} ctx={ctx} id={n} />
        ))}
      </div>
    </details>
  );
}

function Audit({ view: v }: { view: ChangeView }) {
  const C = K.auditCols;
  return (
    <details className="ch-auditoria">
      <summary>
        <span className="ch-ico" aria-hidden="true">
          <Icon name="relogio" />
        </span>
        {K.auditTitle(v.history.length)}
      </summary>
      <div className="ch-rolavel" tabIndex={0} role="region" aria-label={K.auditRegion}>
        <table>
          <thead>
            <tr>
              {[C.at, C.operation, C.revision, C.by, C.session, C.detail].map((h) => (
                <th key={h} scope="col">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {v.history
              .slice()
              .reverse()
              .map((h, i) => (
                <tr key={`${h.at}-${i}`}>
                  <td>{when(h.at)}</td>
                  <td>
                    <span className="ch-operacao">{h.operation}</span>
                  </td>
                  <td>{h.revision ? `r${h.revision}` : ""}</td>
                  <td>{h.by}</td>
                  <td>{h.session}</td>
                  <td>{[h.from && h.to ? `${h.from} → ${h.to}` : null, h.task, h.note].filter(Boolean).join(" · ")}</td>
                </tr>
              ))}
          </tbody>
        </table>
      </div>
    </details>
  );
}
