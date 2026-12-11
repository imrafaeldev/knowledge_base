// Página da tarefa (tarefa.html?t=<id>): estado, período, autores, contagens e sínteses; decisões, regras e fluxos,
// conhecimento; canvases, specs e pendentes; relações entre os nós; índice de seções que acompanha a rolagem
// (`secao=` na URL); cópia do Markdown da tarefa.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type TaskItem, type TaskReport } from "../../api";
import { Icon } from "../../components/Icon";
import { Async, CopyButton } from "../../components/ui";
import { useApi } from "../../data";
import { dayMonth, relationLabel, T } from "../../i18n";
import { href, nodeHref, setParams, useUrlParam } from "../../router";
import { reducedMotion } from "../../canvas/storage";
import { CanvasCard, Counters, NodeCard, SpecCard, StateBadge } from "./Parts";
import {
  highlightOf,
  markdownBase,
  nodeNames,
  projectOf,
  SECTION_LIMIT,
  type Section,
  sectionDomId,
  sectionsOf,
  stamp,
  taskGraphHref,
} from "./model";
import "../../styles/tasks.css";

const K = T.tasks;

export function TaskView({ project, id }: { project: string; id: string }) {
  const report = useApi("task", project, id);
  return (
    <div className="pagina pt pt-detalhe">
      <Async of={report} loading={K.loadingOne}>
        {(r) => <Page project={project} report={r} />}
      </Async>
    </div>
  );
}

function Page({ project, report: r }: { project: string; report: TaskReport }) {
  const sections = useMemo(() => sectionsOf(r), [r]);
  const [current, goTo] = useSections(sections);
  return (
    <>
      <div className="pt-topo-linha">
        <a className="voltar" href={href(project, "tasks")}>
          <Icon name="voltar" />
          {K.back}
        </a>
        <CopyButton label={K.copyMarkdown} load={() => api.taskMarkdown(project, r.task, markdownBase())} />
      </div>
      <Hero project={project} report={r} />
      <nav className="pt-indice-secoes" aria-label={K.sections}>
        {sections.map((s) => (
          <a
            key={s.id}
            href={href(project, "tasks", r.task, { secao: s.id })}
            aria-current={s.id === current ? "location" : undefined}
            onClick={(e) => {
              e.preventDefault();
              goTo(s.id);
            }}
          >
            <span>{s.label}</span>
            <span className="pt-filtro-n">{s.count}</span>
          </a>
        ))}
      </nav>
      <div className="pt-secoes">
        {sections.map((s) => (
          <SectionBlock key={s.id} project={project} report={r} section={s} />
        ))}
      </div>
    </>
  );
}

function Hero({ project, report: r }: { project: string; report: TaskReport }) {
  const lede = highlightOf(r);
  const state = r.record?.state ?? null;
  const syntheses = r.record?.syntheses ?? [];
  const known = new Map([...r.decisions, ...r.rulesAndFlows, ...r.knowledge].map((n) => [n.id, n]));
  const period = r.period.from && r.period.to ? K.periodShort(dayMonth(r.period.from), dayMonth(r.period.to)) : K.noPeriod;
  return (
    <header className="pt-hero" data-estado={state ?? "none"}>
      <div className="pt-hero-topo">
        <span className="pt-hero-rotulo">{K.label}</span>
        <StateBadge state={state} />
      </div>
      <h1 className="pt-titulo">{r.task}</h1>
      {lede && <p className="pt-lede">{lede}</p>}
      <div className="pt-metadados">
        <span className="pt-meta" title={K.periodTitle(stamp(r.period.from), stamp(r.period.to))}>
          <Icon name="relogio" />
          <span>{period}</span>
        </span>
        <span className="pt-meta">
          <Icon name="rede" />
          <span>{r.authors.join(", ") || K.noAuthors}</span>
        </span>
      </div>
      <Counters
        className="pt-contagens"
        label={K.content}
        counts={{ ...r.counts, pending: r.counts.pending || r.pending.length }}
      />
      {syntheses.length > 0 && (
        <p className="pt-hero-sinteses">
          {K.syntheses}:{" "}
          {syntheses.map((id, i) => {
            const node = known.get(id);
            return (
              <span key={id}>
                {i > 0 && ", "}
                <a href={nodeHref(projectOf(project, node ?? {}), id)} title={node?.title}>
                  {id}
                </a>
              </span>
            );
          })}
        </p>
      )}
    </header>
  );
}

function SectionBlock({ project, report: r, section }: { project: string; report: TaskReport; section: Section }) {
  const wide = section.id === "edges";
  return (
    <section id={sectionDomId(section.id)} className={`pt-secao${wide ? " pt-largo" : ""}`} aria-labelledby={`${sectionDomId(section.id)}-t`}>
      <h2 id={`${sectionDomId(section.id)}-t`}>
        <span>{section.label}</span>
        <span className="pt-secao-n">{section.count}</span>
      </h2>
      <SectionBody project={project} report={r} id={section.id} />
    </section>
  );
}

function Limited<I>({ items, render, project, report }: { items: I[]; render: (item: I) => React.ReactNode; project: string; report: TaskReport }) {
  return (
    <>
      <ul className="pt-nos">{items.slice(0, SECTION_LIMIT).map(render)}</ul>
      {items.length > SECTION_LIMIT && (
        <a className="pt-ver-todos" href={taskGraphHref(project, report)}>
          {K.seeAll(items.length)}
        </a>
      )}
    </>
  );
}

function SectionBody({ project, report: r, id }: { project: string; report: TaskReport; id: Section["id"] }) {
  const nodes = (items: TaskItem[]) => (
    <Limited items={items} project={project} report={r} render={(item) => <NodeCard key={`${item.project}:${item.id}`} project={project} item={item} />} />
  );
  switch (id) {
    case "decisions":
    case "rulesAndFlows":
    case "knowledge":
      return nodes(r[id]);
    case "pending":
    case "obsolete":
      return nodes(r[id]);
    case "nodes":
      return <p className="pt-vazio">{K.emptySection.nodes}</p>;
    case "canvases":
      return r.canvases.length ? (
        <Limited items={r.canvases} project={project} report={r} render={(item) => <CanvasCard key={`${item.project}:${item.id}`} project={project} item={item} />} />
      ) : (
        <p className="pt-vazio">{K.emptySection.canvases}</p>
      );
    case "specs":
      return r.specs.length ? (
        <Limited items={r.specs} project={project} report={r} render={(spec) => <SpecCard key={`${spec.project}:${spec.capability}`} project={project} spec={spec} />} />
      ) : (
        <p className="pt-vazio">{K.emptySection.specs}</p>
      );
    case "edges":
      return <Edges project={project} report={r} />;
  }
}

function Edges({ project, report: r }: { project: string; report: TaskReport }) {
  const edges = r.excerpt.edges;
  if (!edges.length) return <p className="pt-vazio">{r.excerpt.nodes.length ? K.emptySection.edges : K.emptySection.edgesNoNodes}</p>;
  const names = nodeNames(r.excerpt.nodes);
  const name = (p: string | undefined, id: string) => names.get(`${p ?? ""}:${id}`) ?? id;
  return (
    <ul className="pt-arestas">
      {edges.map((e) => {
        const p = projectOf(project, e);
        return (
          <li key={`${e.project}:${e.id}`} className="pt-aresta">
            <a href={nodeHref(p, e.from ?? "")}>{name(e.project, e.from ?? "")}</a>
            <span className="pt-aresta-tipo">{e.type ? relationLabel(e.type) : ""}</span>
            <a href={nodeHref(p, e.to ?? "")}>{name(e.project, e.to ?? "")}</a>
          </li>
        );
      })}
    </ul>
  );
}

// ------------------------------------------------------------------ índice de seções

const QUIET_MS = 900;
const WRITE_MS = 350;

/**
 * A seção atual acompanha a rolagem e a URL (`secao=`): ir a uma seção rola até ela; rolar a página troca a seção
 * marcada e grava na URL sem empilhar histórico. A primeira seção é o padrão e sai da URL.
 */
function useSections(sections: Section[]): [string, (id: string) => void] {
  const [param] = useUrlParam("secao");
  const ids = sections.map((s) => s.id);
  const first = ids[0];
  const valid = (id: string) => (ids.includes(id as Section["id"]) ? id : first);
  const [current, setCurrent] = useState(() => valid(param));
  const lock = useRef(0);
  const currentRef = useRef(current);
  currentRef.current = current;
  const written = useRef(param);

  const scrollTo = useCallback((id: string, behavior: ScrollBehavior) => {
    lock.current = Date.now();
    document.getElementById(sectionDomId(id))?.scrollIntoView({ block: "start", behavior });
  }, []);

  const goTo = useCallback(
    (id: string) => {
      setCurrent(id);
      written.current = id === first ? "" : id;
      setParams({ secao: id === first ? undefined : id });
      scrollTo(id, reducedMotion() ? "auto" : "smooth");
    },
    [first, scrollTo],
  );

  // abrir já numa seção, ou voltar a ela pelo endereço (Voltar do aparelho, link compartilhado)
  useEffect(() => {
    if (param === written.current) return;
    written.current = param;
    const id = valid(param);
    setCurrent(id);
    const frame = requestAnimationFrame(() => scrollTo(id, "auto"));
    return () => cancelAnimationFrame(frame);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [param]);
  useEffect(() => {
    if (!param || !ids.includes(param as Section["id"])) return;
    const frame = requestAnimationFrame(() => scrollTo(param, "auto"));
    return () => cancelAnimationFrame(frame);
    // só na abertura
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // a rolagem move a seção atual: a última cujo topo já passou da linha logo abaixo das barras fixas
  const key = ids.join("|");
  useEffect(() => {
    let frame = 0;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const update = () => {
      frame = 0;
      if (Date.now() - lock.current < QUIET_MS) return;
      const nav = document.querySelector<HTMLElement>(".pt-indice-secoes");
      const line = (nav?.getBoundingClientRect().bottom ?? 0) + 24;
      const atEnd = window.innerHeight + window.scrollY >= document.documentElement.scrollHeight - 4;
      // a última seção cujo topo passou da linha; as lado a lado (mesmo topo) valem juntas e a atual é mantida
      let best = -Infinity;
      let tops: [string, number][] = [];
      for (const s of ids) {
        const top = document.getElementById(sectionDomId(s))?.getBoundingClientRect().top;
        if (top !== undefined && top <= line) tops.push([s, top]);
      }
      for (const [, top] of tops) best = Math.max(best, top);
      tops = tops.filter(([, top]) => top > best - 4);
      let id = tops.some(([s]) => s === currentRef.current) ? currentRef.current : (tops[0]?.[0] ?? first);
      if (window.scrollY < 8) id = first;
      if (atEnd && window.scrollY > 0) id = ids[ids.length - 1];
      currentRef.current = id;
      setCurrent(id);
      clearTimeout(timer);
      timer = setTimeout(() => {
        const next = id === first ? "" : id;
        if (next === written.current) return;
        written.current = next;
        setParams({ secao: next || undefined });
      }, WRITE_MS);
    };
    const onScroll = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      window.removeEventListener("scroll", onScroll);
      cancelAnimationFrame(frame);
      clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  return [current, goTo];
}
