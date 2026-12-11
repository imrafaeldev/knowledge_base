// Specs vigentes (changes.html#specs e #spec=<capacidade>): índice por domínio com busca e aviso de autoridade, e a spec
// com requisitos, cenários WHEN/THEN, força normativa, nós ligados, histórico e requisitos removidos.
// Estado na URL: `q=` no índice; `req=` na spec.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { idMap as loadIdMap, type Spec, type SpecIndex, type SpecRequirement, type SpecScenario } from "../../api";
import { NormativeContext, parseStep } from "../../canvas/normative";
import { Markdown } from "../../components/common";
import { Icon } from "../../components/Icon";
import { NodeRef } from "../../components/NodeRef";
import { Async, ScreenHeader } from "../../components/ui";
import { useApi, useProjectGraph, useQuery } from "../../data";
import { fmt, T } from "../../i18n";
import { href, setParams, useUrlParam } from "../../router";
import { ChangesTabs, Kpi, StateBadge, Time } from "./Chrome";
import { domainOf, groupSpecs, pretty, when } from "./model";
import { type IndexItem, ReadingIndex, scrollToHeading, useScrollOnce, useScrollSpy } from "./Reading";
import "../../styles/changes.css";

const K = T.specs;
const TYPING_MS = 150;
const NO_IDS: Record<string, string> = {};

// ------------------------------------------------------------------ índice

export function SpecsIndex({ project }: { project: string }) {
  const index = useApi("specs", project);
  return (
    <div className="pagina leitor ch-pagina" data-rota="specs">
      <ScreenHeader title={K.title} sub={K.sub}>
        <ChangesTabs project={project} active="specs" />
      </ScreenHeader>
      <Async of={index} loading={K.loading}>
        {(i) => <Catalog project={project} index={i} />}
      </Async>
    </div>
  );
}

const AUTHORITY_TONE: Record<string, string> = { kg: "ok", "em-transicao": "atencao", nenhuma: "info" };

function Catalog({ project, index }: { project: string; index: SpecIndex }) {
  const [q, setQ] = useUrlParam("q");
  const [text, setText] = useState(q);
  const written = useRef(q);
  useEffect(() => {
    if (q !== written.current) {
      written.current = q;
      setText(q);
    }
  }, [q]);
  useEffect(() => {
    if (text === written.current) return;
    const id = setTimeout(() => {
      written.current = text;
      setQ(text.trim());
    }, TYPING_MS);
    return () => clearTimeout(id);
  }, [text, setQ]);
  const domains = useMemo(() => groupSpecs(index.specs, q), [index.specs, q]);
  const all = useMemo(() => groupSpecs(index.specs, ""), [index.specs]);
  const requirements = index.specs.reduce((n, s) => n + s.requirementCount, 0);
  const tone = index.authority ? (AUTHORITY_TONE[index.authority] ?? "info") : undefined;
  return (
    <>
      {index.authority && (
        <p className="ch-autoridade" data-tom={tone}>
          <span className="ch-ico" aria-hidden="true">
            <Icon name={tone === "ok" ? "confere" : "alerta"} />
          </span>
          <span>{K.authority[index.authority] ?? index.authority}</span>
        </p>
      )}
      {index.specs.length === 0 ? (
        <p className="vazio">{K.empty}</p>
      ) : (
        <>
          <div className="ch-kpis">
            <Kpi label={K.kpiCapabilities} value={index.specs.length} />
            <Kpi label={K.kpiRequirements} value={requirements} />
            <Kpi label={K.kpiDomains} value={all.length} />
          </div>
          <div className="ch-controles">
            <div className="ch-campo ch-campo-busca">
              <label htmlFor="ch-busca">{K.search}</label>
              <input id="ch-busca" type="search" value={text} placeholder={K.searchPlaceholder} autoComplete="off" spellCheck={false} onChange={(e) => setText(e.target.value)} />
            </div>
          </div>
        </>
      )}
      <div className="ch-grupos">
        {domains.map((d) => (
          <section key={d.domain} className="ch-grupo" aria-labelledby={`d-${d.domain}`}>
            <h2 id={`d-${d.domain}`}>
              <span className="ch-ico" aria-hidden="true">
                <Icon name="camadas" />
              </span>
              <span>{pretty(d.domain)}</span>
              <span className="ch-grupo-n">{d.items.length}</span>
            </h2>
            <ul className="ch-lista ch-lista-specs">
              {d.items.map((s) => (
                <li key={s.id} className="ch-cartao ch-spec-cartao">
                  <h3>
                    <a href={href(project, "specs", s.id)}>
                      <span className="ch-spec-nome">{pretty(s.id)}</span>
                      <code>{s.id}</code>
                    </a>
                  </h3>
                  {s.purpose ? (
                    <p className="ch-objetivo">
                      <Markdown text={s.purpose} inline />
                    </p>
                  ) : (
                    <p className="ch-objetivo vazio">{K.noPurpose}</p>
                  )}
                  {s.requirements.length > 0 && (
                    <ul className="ch-req-mini" aria-label={K.requirementsLabel}>
                      {s.requirements.slice(0, 4).map((r) => (
                        <li key={r.id}>
                          <a href={href(project, "specs", s.id, { req: r.id })}>{r.name}</a>
                        </li>
                      ))}
                      {s.requirements.length > 4 && <li className="ch-mais">{K.moreRequirements(s.requirements.length - 4)}</li>}
                    </ul>
                  )}
                  <p className="ch-cartao-pe meta">
                    <span>{K.requirementsN(s.requirementCount)}</span>
                    <span>{K.revisionN(s.revision)}</span>
                    {s.removed ? <span>{K.removedN(s.removed)}</span> : null}
                  </p>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>
      {index.specs.length > 0 && domains.length === 0 && (
        <p className="vazio" role="status">
          {K.noMatch}
        </p>
      )}
    </>
  );
}

// ------------------------------------------------------------------ a spec

const reqAnchor = (id: string) => `t-req-${id}`;
const reqBox = (id: string) => `req-${id}`;

export function SpecPage({ project, capability }: { project: string; capability: string }) {
  const spec = useApi("spec", project, capability);
  const notFound = spec.data === undefined && spec.error?.kind === "not-found";
  return (
    <div className="pagina leitor ch-pagina ch-detalhe" data-rota="spec">
      {notFound ? (
        <>
          <h1>{K.notFoundTitle}</h1>
          <p>
            {K.notFoundText(capability)} <a href={href(project, "specs")}>{K.seeAll}</a>
          </p>
        </>
      ) : (
        <Async of={spec} loading={K.loadingOne}>
          {(s) => <SpecBody key={s.capability} project={project} spec={s} />}
        </Async>
      )}
    </div>
  );
}

/** O que `NodeRef` precisa para mostrar o nó ligado: grafo vivo do projeto e mapa de ids legados. */
function useNodeEnv(project: string) {
  const graph = useProjectGraph(project).data;
  const ids = useQuery(["idMap", project], () => loadIdMap(project));
  const nodes = useMemo(() => (graph ? new Map(graph.graph.nodes.map((n) => [n.id, n])) : undefined), [graph]);
  const now = useMemo(() => Date.now(), [graph]);
  return useMemo(() => ({ project, idMap: ids.data ?? NO_IDS, nodes, now }), [project, ids.data, nodes, now]);
}

function SpecBody({ project, spec: s }: { project: string; spec: Spec }) {
  const [reqParam] = useUrlParam("req");
  const env = useNodeEnv(project);
  const domain = domainOf(s.capability);
  const scenarios = s.requirements.reduce((n, r) => n + r.scenarios.length, 0);
  const mandatory = s.requirements.reduce((n, r) => n + r.scenarios.filter((c) => c.mandatory).length, 0);
  const lastUpdate = s.requirements.map((r) => r.updatedAt).filter(Boolean).sort().pop();
  const items: IndexItem[] = useMemo(() => s.requirements.map((r, i) => ({ id: r.id, label: r.name, mark: `R${i + 1}` })), [s.requirements]);
  const ids = useMemo(() => items.map((i) => i.id), [items]);
  const current = useScrollSpy(ids, reqBox);
  const go = useCallback((id: string) => {
    scrollToHeading(reqAnchor(id));
    setParams({ req: id });
  }, []);
  useScrollOnce(reqParam || undefined, reqAnchor, s.requirements.length > 0);
  return (
    <NormativeContext.Provider value={true}>
      <ChangesTabs project={project} active="specs" />
      <header className="doc-topo ch-hero ch-hero-spec">
        <nav className="meta ch-trilha" aria-label={T.changes.trail}>
          <a href={href(project, "specs")}>{K.trailSpecs}</a>
          <span aria-hidden="true">›</span>
          <span>{pretty(domain || K.generalDomain)}</span>
          <span aria-hidden="true">›</span>
          <span>{pretty(s.capability)}</span>
        </nav>
        <p className="ch-sobrelinha">
          <span className="ch-ico" aria-hidden="true">
            <Icon name="balanca" />
          </span>
          {K.eyebrow(pretty(domain || K.generalDomain))}
        </p>
        <h1>{pretty(s.capability)}</h1>
        <p className="ch-id">
          <code>{s.capability}</code>
        </p>
        <p className="descricao ch-proposito">{s.purpose ? <Markdown text={s.purpose} inline /> : K.noPurpose}</p>
        <div className="ch-kpis">
          <Kpi label={K.kpiRequirements} value={fmt(s.requirements.length)} detail={K.removedCount(s.removed.length)} />
          <Kpi label={K.kpiScenarios} value={fmt(scenarios)} detail={K.mandatoryCount(mandatory)} />
          <Kpi label={K.kpiRevision} value={`r${s.revision}`} detail={K.historyCount(s.history.length)} />
          <Kpi label={K.kpiUpdated} value={lastUpdate ? <Time iso={lastUpdate} /> : "—"} detail={lastUpdate ? when(lastUpdate) : undefined} />
        </div>
        <p className="meta ch-legenda">
          <span>{K.strength}</span>
          {K.strengths.map(([force, label]) => (
            <strong key={force} className="ch-rfc" data-forca={force}>
              {label}
            </strong>
          ))}
        </p>
      </header>
      <div className="ch-corpo">
        {s.requirements.length > 0 && <ReadingIndex title={K.indexTitle} label={K.indexLabel} items={items} current={current} onGo={go} />}
        <div className="ch-conteudo">
          {s.requirements.length === 0 && <p className="vazio">{K.noRequirements}</p>}
          {s.requirements.map((r, i) => (
            <Requirement key={r.id} project={project} capability={s.capability} req={r} index={i} env={env} />
          ))}
          {s.changes.length > 0 && (
            <details className="ch-auditoria">
              <summary>{K.changesTitle}</summary>
              <ul className="ch-removidos">
                {s.changes.map((c) => (
                  <li key={c.id}>
                    <a href={href(project, "changes", c.id)}>{c.id}</a> <StateBadge state={c.state} />
                  </li>
                ))}
              </ul>
            </details>
          )}
          {s.removed.length > 0 && (
            <details className="ch-auditoria">
              <summary>{K.removedTitle(s.removed.length)}</summary>
              <ul className="ch-removidos">
                {s.removed.map((r) => (
                  <li key={r.id}>
                    <strong>{r.name || r.id}</strong> <code>{r.id}</code>
                    {r.reason && <span> — {r.reason}</span>}
                    {r.byChange && (
                      <span>
                        {" "}
                        · <a href={href(project, "changes", r.byChange)}>{r.byChange}</a>
                      </span>
                    )}
                  </li>
                ))}
              </ul>
            </details>
          )}
          {s.history.length > 0 && (
            <details className="ch-auditoria">
              <summary>
                <span className="ch-ico" aria-hidden="true">
                  <Icon name="relogio" />
                </span>
                {K.historyTitle(s.history.length)}
              </summary>
              <ol className="ch-linha-tempo">
                {s.history
                  .slice()
                  .reverse()
                  .map((h) => (
                    <li key={h.revision}>
                      <p>
                        <strong>r{h.revision}</strong> · <ChangeLink project={project} id={h.change} /> · {h.by} · <Time iso={h.at} />
                      </p>
                      <ul className="ch-ops">
                        {h.operations.map((o, i) => (
                          <li key={i}>
                            <span className="ch-op" data-op={o.operation}>
                              {o.operation}
                            </span>{" "}
                            <code>{o.requirement}</code>
                          </li>
                        ))}
                      </ul>
                    </li>
                  ))}
              </ol>
            </details>
          )}
        </div>
      </div>
    </NormativeContext.Provider>
  );
}

/** Link para a Change que originou algo; ids de importação (`importacao…`) ficam como texto. */
function ChangeLink({ project, id }: { project: string; id?: string }) {
  if (!id) return null;
  return /^importacao/.test(id) ? <>{id}</> : <a href={href(project, "changes", id)}>{id}</a>;
}

/** Dependência de requisito: `outra/capacidade#requisito` ou só o requisito, na mesma capacidade. */
function dependencyHref(project: string, capability: string, dep: string) {
  const [cap, req] = dep.includes("#") ? (dep.split("#") as [string, string]) : [capability, dep];
  return href(project, "specs", cap, { req });
}

function Requirement({ project, capability, req: r, index, env }: { project: string; capability: string; req: SpecRequirement; index: number; env: ReturnType<typeof useNodeEnv> }) {
  return (
    <article className="secao ch-requisito" id={reqBox(r.id)} aria-labelledby={reqAnchor(r.id)}>
      <header className="ch-req-cab">
        <span className="ch-req-num" aria-hidden="true">
          R{index + 1}
        </span>
        <div>
          <h2 id={reqAnchor(r.id)} tabIndex={-1}>
            {r.name}
          </h2>
          <p className="meta">
            <code>{r.id}</code>
            <span>{K.revisionN(r.revision)}</span>
            {r.updatedByChange && (
              <span>
                {K.byChange} <ChangeLink project={project} id={r.updatedByChange} />
              </span>
            )}
            {r.updatedAt && <Time iso={r.updatedAt} />}
          </p>
        </div>
      </header>
      <div className="ch-enunciado">
        <Markdown text={r.statement} />
      </div>
      {r.nodes.length > 0 && (
        <div className="ch-req-ligados">
          <span className="ch-rotulo">{K.inGraph}</span>
          {r.nodes.map((n) => (
            <NodeRef key={n} ctx={env} id={n} />
          ))}
        </div>
      )}
      {r.depends.length > 0 && (
        <p className="ch-req-depende">
          <span className="ch-rotulo">{K.dependsOn}</span>
          {r.depends.map((d) => (
            <a key={d} href={dependencyHref(project, capability, d)}>
              {d}
            </a>
          ))}
        </p>
      )}
      {r.sources.length > 0 && (
        <ul className="ch-req-fontes" aria-label={K.sources}>
          {r.sources.map((f, i) => (
            <li key={i}>
              <code>{f}</code>
            </li>
          ))}
        </ul>
      )}
      {r.scenarios.length > 0 ? (
        <>
          <h3 className="ch-cenarios-titulo">{K.scenarios(r.scenarios.length)}</h3>
          <div className="ch-cenarios">
            {r.scenarios.map((c) => (
              <Scenario key={c.id} scenario={c} />
            ))}
          </div>
        </>
      ) : (
        <p className="vazio">{K.noScenarios}</p>
      )}
    </article>
  );
}

function Scenario({ scenario: c }: { scenario: SpecScenario }) {
  return (
    <article className="ch-cenario" aria-label={K.scenario(c.name)}>
      <h4>
        <span className="ch-ico" aria-hidden="true">
          <Icon name="confere" />
        </span>
        <span>{K.scenario(c.name)}</span>
      </h4>
      <p className="ch-cenario-meta">
        <code>{c.id}</code>
        {c.mandatory ? <span className="selo ch-obrigatorio">{K.mandatory}</span> : <span className="selo">{K.optional}</span>}
      </p>
      <ol className="ch-passos">
        {c.steps.map((p, i) => {
          const step = parseStep(p);
          return (
            <li key={i} className={step ? "ch-passo-li" : undefined}>
              {step && (
                <>
                  <span className="ch-passo" data-passo={step.role}>
                    {step.word}
                  </span>{" "}
                </>
              )}
              <span className="md-inline">
                <Markdown text={step ? step.rest : p} inline />
              </span>
            </li>
          );
        })}
      </ol>
    </article>
  );
}
