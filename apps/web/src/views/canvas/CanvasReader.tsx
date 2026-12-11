// Leitor de canvas (app.js do viewer): documento contínuo com índice e Foco, destaques semânticos, notas de estado,
// diferenças entre revisões, roteiro, documentação deep, exportação e atualização ao vivo. Somente leitura.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ApiError, api, type CanvasDoc, idMap as loadIdMap } from "../../api";
import { prefRead, prefWrite } from "../../canvas/storage";
import { ROLES } from "../../canvas/semantics";
import { CanvasCtx, SemanticsContext } from "../../canvas/context";
import { type ExportFormat, type ExportScope, exportCanvas } from "../../canvas/export";
import { type Block, Blocks } from "../../components/CanvasBlocks";
import { ExportMenu } from "../../components/ExportMenu";
import { Hl } from "../../components/Highlight";
import { Icon } from "../../components/Icon";
import { NodeRef, nodeStatus } from "../../components/NodeRef";
import { ThemeDialog } from "../../components/ThemePicker";
import { Async, Notice, CopyButton, announce } from "../../components/ui";
import { invalidate, useQuery } from "../../data";
import { ROLE_LABEL, T } from "../../i18n";
import { useMobile } from "../../layers";
import { href, navigate, useUrlParam } from "../../router";
import { THEMES, themeName, useTheme } from "../../theme";
import { stamp } from "../../canvas/reading";
import { DeepPanel, SectionEvidence } from "./Deep";
import { DiffPanel } from "./Diff";
import { useCanvasEnv, useTerms } from "./env";
import { FocusNav, ReadingBar, useIndexOpen } from "./ReadingIndex";
import { ScriptPlayer } from "./ScriptPlayer";
import { CanvasSources } from "./Sources";
import { useHidingBars, useReading } from "./useReading";

const D = T.reader.doc;
const X = T.reader.exportar;
const isTheme = (t?: string | null): t is string => !!t && THEMES.some((x) => x.id === t);

// ------------------------------------------------------------------ tela: carrega o documento e acompanha as revisões

export function CanvasReaderView({ project, id }: { project: string; id: string }) {
  const [rev] = useUrlParam("rev");
  const revision = rev && /^\d+$/.test(rev) ? Number(rev) : 0;
  const doc = useQuery<CanvasDoc>(revision ? ["canvas", project, id, "rev", revision] : ["canvas", project, id], () =>
    revision ? api.canvasRevision(project, id, revision) : api.canvas(project, id),
  );
  const ids = useQuery(["idMap", project], () => loadIdMap(project));
  const [live, setLive] = useState<number | null>(null);
  const [newer, setNewer] = useState<number | null>(null);
  const shown = doc.data?.revisao;
  const state = doc.data?.estado;

  // atualização ao vivo: a cada 3 s compara a revisão e o estado do índice com o que está aberto
  useEffect(() => {
    if (shown === undefined) return;
    let busy = false;
    const poll = async () => {
      if (busy || document.visibilityState !== "visible") return;
      busy = true;
      try {
        const entry = (await api.canvasIndex(project)).find((x) => x.id === id);
        if (!entry) return;
        if (revision) {
          setNewer(entry.revisao > revision ? entry.revisao : null);
        } else if (entry.revisao !== shown || (entry.estado || "atual") !== (state || "atual")) {
          invalidate("canvas", project, id);
          invalidate("canvasIndex", project);
          setLive(entry.revisao);
          announce(D.liveUpdated(entry.revisao));
        }
      } catch {
        /* servidor fora do ar: tenta de novo depois */
      } finally {
        busy = false;
      }
    };
    const t = setInterval(poll, 3000);
    return () => clearInterval(t);
  }, [project, id, revision, shown, state]);

  if (doc.error && doc.data === undefined && (doc.error as ApiError).status === 404) return <NotFound project={project} id={id} />;
  return (
    <div className="pagina canvas-pagina">
      <Async of={doc} loading={D.loadingDoc}>
        {(d) => (
          <Reader
            key={id}
            project={project}
            doc={d}
            idMap={ids.data ?? {}}
            revision={revision}
            newer={revision ? newer : null}
            live={live}
            dismissLive={() => setLive(null)}
          />
        )}
      </Async>
    </div>
  );
}

function NotFound({ project, id }: { project: string; id: string }) {
  return (
    <div className="pagina canvas-pagina">
      <h1>{D.notFoundTitle}</h1>
      <p>
        {D.notFoundText(id)} <a href={href(project, "canvas")}>{D.toGallery}</a>
      </p>
    </div>
  );
}

// ------------------------------------------------------------------ o documento

function Reader({
  project,
  doc,
  idMap,
  revision,
  newer,
  live,
  dismissLive,
}: {
  project: string;
  doc: CanvasDoc;
  idMap: Record<string, string>;
  revision: number;
  newer: number | null;
  live: number | null;
  dismissLive: () => void;
}) {
  const id = doc.id ?? "";
  const root = useRef<HTMLDivElement>(null);
  const reading = useReading(doc, root);
  const mobile = useMobile();
  const appTheme = useTheme();
  const terms = useTerms(doc);
  const [diffParam, setDiffParam] = useUrlParam("diff");
  const [themePref, setThemePref] = useState<string | null>(() => {
    const t = prefRead<string | null>(`tema:${id}`, null);
    return isTheme(t) ? t : null;
  });
  const [themeOpen, setThemeOpen] = useState(false);
  const [highlights, setHighlights] = useState(() => prefRead("destaques", true));
  const theme = themePref ?? (isTheme(doc.tema) ? doc.tema : undefined);

  // exportação: lê o estado mais recente por refs (a função entregue aos blocos é estável)
  const live_ = useRef({ doc, project, theme: theme ?? appTheme.theme, section: reading.section, highlights });
  live_.current = { doc, project, theme: theme ?? appTheme.theme, section: reading.section, highlights };
  const exporter = useMemo(
    () => ({
      run: async (format: ExportFormat, scope: ExportScope, extra?: { section?: string; block?: string }) => {
        const el = root.current;
        if (!el) return;
        const s = live_.current;
        try {
          const name = await exportCanvas(
            { doc: s.doc, project: s.project, root: el, section: s.section, theme: s.theme, noHighlights: !s.highlights },
            format,
            { scope, ...extra },
          );
          announce(X.done(name));
        } catch (e) {
          announce(X.failed(e instanceof Error ? e.message : String(e)));
        }
      },
    }),
    [],
  );
  const ctx = useCanvasEnv({ project, idMap, doc, standalone: true, exporter });

  // impressão: abre as sanfonas e as fontes e devolve como estavam
  useEffect(() => {
    const opened: HTMLDetailsElement[] = [];
    const before = () => {
      root.current?.querySelectorAll<HTMLDetailsElement>("details:not([open])").forEach((d) => {
        d.open = true;
        opened.push(d);
      });
    };
    const after = () => opened.splice(0).forEach((d) => (d.open = false));
    window.addEventListener("beforeprint", before);
    window.addEventListener("afterprint", after);
    return () => {
      window.removeEventListener("beforeprint", before);
      window.removeEventListener("afterprint", after);
    };
  }, []);

  const indexOpen = useIndexOpen(reading);
  useHidingBars(mobile && reading.hasSections, indexOpen, reading.quiet);

  const suspects = useMemo(
    () => (doc.nos ?? []).filter((n) => nodeStatus(ctx, n) === "suspect"),
    [doc.nos, ctx],
  );
  const used = ROLES.filter((r) => terms.some((t) => t.papel === r));
  const diff = useMemo(() => {
    const [a, b] = diffParam.split("-").map(Number);
    return a && b ? { from: a, to: b } : null;
  }, [diffParam]);
  const toggleHighlights = () => {
    const v = !highlights;
    setHighlights(v);
    prefWrite("destaques", v);
  };

  const legend =
    used.length > 0 ? (
      <div className="legenda-sem" role="group" aria-label={D.legendLabel}>
        <span>{D.legend}</span>
        {used.map((p) => (
          <span key={p}>
            <mark className={`sem sem-${p} amostra`} data-sem-ignorar>
              {ROLE_LABEL[p]}
            </mark>
          </span>
        ))}
        <button type="button" id="alternar-destaques" aria-pressed={highlights} onClick={toggleHighlights}>
          {highlights ? D.highlightsOn : D.highlightsOff}
        </button>
      </div>
    ) : null;

  const nodesRow =
    (doc.nos ?? []).length > 0 ? (
      <div className="ligados" aria-label={D.explainsLabel}>
        <span className="meta">{D.explains}</span>
        {(doc.nos ?? []).map((n) => (
          <NodeRef key={n} ctx={ctx} id={n} />
        ))}
      </div>
    ) : null;

  const suspect =
    suspects.length > 0 ? (
      <details className="apoio-suspeito" id="apoio-suspeito">
        <summary>
          <span className="selo suspeito">{D.suspect}</span>
          <span className="meta"> {suspects.length === 1 ? D.suspectOne : D.suspectMany(suspects.length)}</span>
        </summary>
        <ul>
          {suspects.map((n) => (
            <li key={n} data-no={n}>
              <NodeRef ctx={ctx} id={n} />
              {(ctx.nodes?.get(idMap[n] ?? n)?.cycle.divergences ?? []).length > 0 && (
                <ul className="divergencias">
                  {(ctx.nodes?.get(idMap[n] ?? n)?.cycle.divergences ?? []).map((d, i) => (
                    <li key={i}>{d}</li>
                  ))}
                </ul>
              )}
            </li>
          ))}
        </ul>
        <p className="meta">{D.suspectHint}</p>
      </details>
    ) : null;

  const setTheme = (t: string | null) => {
    prefWrite(`tema:${id}`, t);
    setThemePref(t);
    announce(t ? D.themeApplied(themeName(t)) : D.themeResetDone);
  };
  const print = useCallback(() => window.print(), []);
  const choose = (choice: ExportFormat | "print", scope: ExportScope) => {
    if (choice === "print") print();
    else void exporter.run(choice, scope);
  };
  const shownTheme = theme ?? appTheme.theme;

  return (
    <SemanticsContext.Provider value={terms}>
      <div
        ref={root}
        className={`leitor leitor-avulso${highlights ? "" : " sem-destaques"}`}
        data-tema={theme}
        data-canvas={id}
        data-revisao={doc.revisao}
        data-pronto="1"
        data-foco={reading.focus ? "1" : "0"}
      >
        {revision > 0 && (
          <Notice tone="atencao">
            {D.storedRevision(revision)} <a href={href(project, "canvas", id)}>{D.openCurrent}</a>
            {newer && (
              <>
                {" "}
                {D.newerRevision(newer)}
              </>
            )}
          </Notice>
        )}
        {live !== null && !revision && (
          <div className="aviso-vivo" role="status">
            <span>{D.liveUpdated(live)}</span>
            <button type="button" className="icone fantasma" aria-label={D.liveDismiss} title={D.liveDismiss} onClick={dismissLive}>
              <Icon name="fechar" />
            </button>
          </div>
        )}
        <DocHeader project={project} doc={doc} mobile={mobile} suspects={suspects.length} extras={{ suspect, nodes: nodesRow, legend }}>
          <div className="doc-acoes" role="toolbar" aria-label={D.toolbar}>
            <ExportMenu onChoose={choose} label={X.button} className="acao" />
            <ComparePicker project={project} id={id} />
            <button
              type="button"
              className="acao"
              aria-haspopup="dialog"
              aria-label={D.themeLabel(themeName(shownTheme))}
              onClick={() => setThemeOpen(true)}
            >
              <Icon name="paleta" /> {D.theme(themeName(shownTheme))}
            </button>
          </div>
        </DocHeader>
        {themeOpen && (
          <ThemeDialog
            current={shownTheme}
            title={D.themeTitle}
            onPick={(t) => setTheme(t)}
            onClose={() => setThemeOpen(false)}
            reset={themePref ? { label: D.themeReset, onClick: () => setTheme(null) } : undefined}
          />
        )}
        {doc.estado === "desatualizado" && <Outdated doc={doc} />}
        {diff && (
          <>
            <DiffPanel project={project} id={id} from={diff.from} to={diff.to} />
            <button type="button" className="diff-fechar" onClick={() => setDiffParam("")}>
              {D.diffClose}
            </button>
          </>
        )}
        {doc.documentacao != null && <DeepPanel doc={doc} ctx={ctx} />}
        {!mobile && legend}
        {reading.hasSections && <ReadingBar reading={reading} />}
        <div className="leitura" id="conteudo-canvas" data-foco={reading.focus ? "1" : "0"}>
          {(doc.blocos ?? []).length > 0 && (
            <div className="abertura" hidden={reading.focus && reading.position.n !== 1}>
              <Blocks blocks={doc.blocos as Block[]} ctx={ctx} />
            </div>
          )}
          {(doc.secoes ?? []).map((s) => {
            const here = s.id === reading.section;
            return (
              <section
                key={s.id}
                className={`secao${here ? " atual" : ""}`}
                id={`secao-${s.id}`}
                data-secao={s.id}
                aria-labelledby={`t-secao-${s.id}`}
                hidden={reading.focus && !here}
              >
                <header>
                  {s.pergunta && (
                    <p className="pergunta">
                      <Hl text={s.pergunta} />
                    </p>
                  )}
                  <h2 id={`t-secao-${s.id}`} tabIndex={-1}>
                    <Hl text={s.titulo} />
                  </h2>
                  {s.lead && (
                    <p className="lead">
                      <Hl text={s.lead} />
                    </p>
                  )}
                </header>
                {doc.documentacao != null && <SectionEvidence doc={doc} section={s.id ?? ""} ctx={ctx} />}
                <Blocks blocks={(s.blocos ?? []) as Block[]} ctx={ctx} />
                <div className="secao-fim" data-fim={s.id} aria-hidden="true" />
              </section>
            );
          })}
          {reading.hasSections && <FocusNav reading={reading} />}
          {!reading.hasSections && !(doc.blocos ?? []).length && <p className="vazio">{D.empty}</p>}
        </div>
        {doc.roteiro != null && (
          <CanvasCtx.Provider value={ctx}>
            <ScriptPlayer doc={doc} />
          </CanvasCtx.Provider>
        )}
        <About project={project} doc={doc} diff={diff} />
      </div>
    </SemanticsContext.Provider>
  );
}

// ------------------------------------------------------------------ cabeçalho

function DocHeader({
  project,
  doc,
  mobile,
  suspects,
  extras,
  children,
}: {
  project: string;
  doc: CanvasDoc;
  mobile: boolean;
  suspects: number;
  extras: { suspect: React.ReactNode; nodes: React.ReactNode; legend: React.ReactNode };
  children?: React.ReactNode;
}) {
  const [more, setMore] = useState(false);
  const [overflow, setOverflow] = useState(false);
  const desc = useRef<HTMLParagraphElement>(null);
  useEffect(() => {
    const el = desc.current;
    if (!el) return;
    const check = () => setOverflow(more || el.scrollHeight > el.clientHeight + 1);
    check();
    const ro = new ResizeObserver(check);
    ro.observe(el);
    return () => ro.disconnect();
  }, [more, mobile, doc.descricao]);
  const tags = doc.tags ?? [];
  const nodeCount = (doc.nos ?? []).length;
  return (
    <header className="doc-topo">
      <nav className="meta" aria-label={D.trail}>
        <a href={href(project, "canvas")}>{T.canvas.title}</a>
        <span aria-hidden="true">›</span>
        <span>{doc.id}</span>
      </nav>
      <h1 id="titulo-doc">
        <Hl text={doc.titulo} />
      </h1>
      {doc.descricao && (
        <p ref={desc} id="descricao-doc" className={`descricao${more ? " aberta" : ""}`}>
          <Hl text={doc.descricao} />
        </p>
      )}
      <div className="meta">
        <span className={`selo ${doc.estado || "atual"}`}>{D.state[doc.estado || "atual"] ?? doc.estado}</span>
        <span id="revisao-atual">{D.revision(doc.revisao ?? 1)}</span>
        <span>{D.updated(stamp(doc.atualizadoEm), doc.atualizadoPor ?? "")}</span>
        {tags.map((t) => (
          <a key={t} className="selo" href={href(project, "canvas", undefined, { tag: t })} title={D.tagFilter(t)}>
            #{t}
          </a>
        ))}
      </div>
      {children}
      {!mobile && (
        <>
          {extras.suspect}
          {extras.nodes}
        </>
      )}
      {mobile && (
        <div className="topo-linha">
          {doc.descricao && overflow && (
            <button type="button" className="descricao-mais" aria-expanded={more} aria-controls="descricao-doc" onClick={() => setMore(!more)}>
              {more ? D.readLess : D.readMore}
            </button>
          )}
          <details className="sobre-compacto">
            <summary>
              <span>{D.about}</span>
              {nodeCount > 0 && <span className="sobre-qtd">{D.aboutNodes(nodeCount)}</span>}
              {suspects > 0 && <span className="selo suspeito">{D.aboutSuspect(suspects)}</span>}
            </summary>
            <div className="sobre-corpo">
              {extras.suspect}
              {extras.nodes}
              {extras.legend}
            </div>
            <dl>
              <dt>{D.dlState}</dt>
              <dd>{D.state[doc.estado || "atual"] ?? doc.estado}</dd>
              <dt>{D.dlRevision}</dt>
              <dd>r{doc.revisao ?? 1}</dd>
              <dt>{D.dlUpdated}</dt>
              <dd>{D.updated(stamp(doc.atualizadoEm), doc.atualizadoPor ?? "")}</dd>
              {tags.length > 0 && (
                <>
                  <dt>{D.dlTags}</dt>
                  <dd>
                    {tags.map((t) => (
                      <a key={t} className="selo" href={href(project, "canvas", undefined, { tag: t })}>
                        #{t}
                      </a>
                    ))}
                  </dd>
                </>
              )}
            </dl>
          </details>
        </div>
      )}
    </header>
  );
}

function Outdated({ doc }: { doc: CanvasDoc }) {
  const cmd = `kg canvas atualizar ${doc.id} --revisao ${doc.revisao} --revisar`;
  return (
    <div className="aviso atencao topo-desatualizado" role="status" id="aviso-desatualizado">
      <span aria-hidden="true">
        <Icon name="alerta" />
      </span>
      <div>
        <strong className="titulo-aviso">{D.outdatedTitle}</strong>
        {(doc.divergencias ?? []).length > 0 && (
          <ul>
            {(doc.divergencias ?? []).map((d, i) => (
              <li key={i}>{d}</li>
            ))}
          </ul>
        )}
        <p>{D.outdatedIntro}</p>
        <div className="comando">
          <code>{cmd}</code>
          <CopyButton text={cmd} label={D.copyCommand} />
        </div>
      </div>
    </div>
  );
}

/** "Comparar com…": escolhe outro canvas e abre as duas colunas alinhadas. */
function ComparePicker({ project, id }: { project: string; id: string }) {
  const [open, setOpen] = useState(false);
  const [other, setOther] = useState("");
  const index = useQuery(open ? ["canvasIndex", project] : null, () => api.canvasIndex(project));
  const others = (index.data ?? []).filter((x) => x.id !== id);
  const pick = other || others[0]?.id || "";
  if (!open)
    return (
      <button type="button" className="acao" onClick={() => setOpen(true)}>
        {D.compare}
      </button>
    );
  if (index.data && !others.length)
    return (
      <span className="acao">
        {D.compareNone}{" "}
        <button type="button" className="link" onClick={() => setOpen(false)}>
          {D.compareClose}
        </button>
      </span>
    );
  return (
    <span className="acao comparar-escolha">
      <select aria-label={D.compareWith} value={pick} onChange={(e) => setOther(e.target.value)}>
        {others.map((x) => (
          <option key={x.id} value={x.id}>
            {x.id}
          </option>
        ))}
      </select>
      <button type="button" disabled={!pick} onClick={() => navigate(href(project, "canvas", undefined, { comparar: `${id},${pick}` }))}>
        {D.compareGo}
      </button>
      <button type="button" className="link" onClick={() => setOpen(false)}>
        {D.compareClose}
      </button>
    </span>
  );
}

// ------------------------------------------------------------------ "Sobre este canvas": histórico, diferenças e fontes

function About({ project, doc, diff }: { project: string; doc: CanvasDoc; diff: { from: number; to: number } | null }) {
  const hist = [...(doc.historico ?? [])].reverse();
  const revs = useQuery(["canvas-revisions", project, doc.id ?? ""], () => api.canvasRevisions(project, doc.id ?? ""));
  const stored = new Set((revs.data?.revisoes ?? []).filter((r) => r.guardada).map((r) => r.revisao));
  const [from, setFrom] = useState(String(diff?.from ?? hist[1]?.revisao ?? ""));
  const [to, setTo] = useState(String(diff?.to ?? hist[0]?.revisao ?? ""));
  const opts = (value: string, set: (v: string) => void, label: string) => (
    <select aria-label={label} value={value} onChange={(e) => set(e.target.value)}>
      {hist.map((h) => (
        <option key={h.revisao} value={String(h.revisao)}>
          r{h.revisao} — {h.por}
        </option>
      ))}
    </select>
  );
  return (
    <div className="sobre">
      <details id="historico">
        <summary>{D.historySummary(hist.length)}</summary>
        <table>
          <thead>
            <tr>
              {D.historyCols.map((c) => (
                <th key={c} scope="col">
                  {c}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {hist.map((h) => (
              <tr key={h.revisao}>
                <td>
                  {stored.has(h.revisao) && h.revisao !== doc.revisao ? (
                    <a href={href(project, "canvas", doc.id, { rev: String(h.revisao) })} aria-label={D.historyOpen(h.revisao)}>
                      r{h.revisao}
                    </a>
                  ) : (
                    <>r{h.revisao}</>
                  )}
                </td>
                <td>{stamp(h.em)}</td>
                <td>{h.por}</td>
                <td>{h.nota ?? ""}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {hist.length > 1 && (
          <p>
            <span className="diff-seletor" aria-label={D.diffLabel}>
              {D.diffs} {opts(from, setFrom, D.diffFrom)} → {opts(to, setTo, D.diffTo)}{" "}
              <button
                type="button"
                className="diff-ver"
                onClick={() => navigate(href(project, "canvas", doc.id, { diff: `${from}-${to}` }))}
              >
                {D.diffGo}
              </button>
            </span>
          </p>
        )}
      </details>
      <details id="fontes">
        <summary>{D.sources((doc.fontes ?? []).length)}</summary>
        <CanvasSources project={project} id={doc.id ?? ""} sources={doc.fontes ?? []} />
      </details>
    </div>
  );
}
