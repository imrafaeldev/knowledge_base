// Índice de tarefas (tarefa.html sem `?t=`): cartões agrupados por faixa de tempo, totais do projeto, busca por id ou
// assunto e filtro de abertas/encerradas. Busca e filtro ficam na URL (`q=` e `estado=`).
import { useEffect, useMemo, useRef, useState } from "react";
import type { TaskIndexEntry } from "../../api";
import { Icon } from "../../components/Icon";
import { announce, Async, Empty, ScreenHeader } from "../../components/ui";
import { useApi } from "../../data";
import { T } from "../../i18n";
import { href, useUrlParam } from "../../router";
import { Counters, StateBadge } from "./Parts";
import { activity, filterTasks, groupByBand, STATE_FILTERS, type StateFilter, stamp, stateCount, totalsOf } from "./model";
import "../../styles/tasks.css";

const K = T.tasks;
const TYPING_MS = 150;

export function TasksView({ project }: { project: string }) {
  const tasks = useApi("tasks", project);
  return (
    <div className="pagina pt">
      <ScreenHeader title={K.title} sub={K.sub} />
      <Async of={tasks} loading={K.loading} empty={(l) => l.length === 0} emptyText={K.empty}>
        {(list) => <Index project={project} items={list} />}
      </Async>
    </div>
  );
}

function Index({ project, items }: { project: string; items: TaskIndexEntry[] }) {
  const [q, setQ] = useUrlParam("q");
  const [stateParam, setState] = useUrlParam("estado", "all");
  const state: StateFilter = (STATE_FILTERS as string[]).includes(stateParam) ? (stateParam as StateFilter) : "all";
  const now = useMemo(() => Date.now(), []);
  const open = stateCount(items, "open");
  const closed = stateCount(items, "closed");
  const totals = totalsOf(items);

  // campo de busca: digitar troca a URL sem empilhar histórico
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
      setQ(text);
    }, TYPING_MS);
    return () => clearTimeout(id);
  }, [text, setQ]);

  const visible = useMemo(() => filterTasks(items, state, q), [items, state, q]);
  const groups = useMemo(() => groupByBand(visible, now), [visible, now]);
  const filtered = visible.length !== items.length;
  const status = !visible.length ? K.noneFound : filtered ? K.shown(visible.length, items.length) : "";
  useEffect(() => {
    if (status) announce(status);
  }, [status]);

  return (
    <>
      <div className="pt-indice-cab">
        <p className="pt-lede">{K.summary(items.length, open, closed)}</p>
        <Counters counts={totals} label={K.totals} className="pt-conts-resumo" />
      </div>
      <div className="pt-barra">
        <label className="pt-busca">
          <Icon name="lupa" />
          <input
            type="search"
            value={text}
            placeholder={K.search}
            aria-label={K.searchLabel}
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => setText(e.target.value)}
          />
        </label>
        <div className="pt-filtros" role="group" aria-label={K.filterLabel}>
          {STATE_FILTERS.map((f) => (
            <button key={f} type="button" className="pt-filtro" aria-pressed={f === state} onClick={() => setState(f, { push: true })}>
              <span>{K.filters[f]}</span>
              <span className="pt-filtro-n">{f === "all" ? items.length : f === "open" ? open : closed}</span>
            </button>
          ))}
        </div>
      </div>
      {status && filtered && visible.length > 0 && <p className="pt-status-linha">{status}</p>}
      {!visible.length ? (
        <Empty>{K.noMatch}</Empty>
      ) : (
        <div className="pt-grupos">
          {groups.map((g) => (
            <section key={g.band} className="pt-grupo" aria-labelledby={`pt-faixa-${g.band}`}>
              <h2 id={`pt-faixa-${g.band}`} className="pt-grupo-titulo">
                {K.bands[g.band]}
              </h2>
              <ul className="pt-cartoes">
                {g.items.map((t) => (
                  <li key={t.task} className="pt-cartao-item">
                    <TaskCard project={project} task={t} now={now} />
                  </li>
                ))}
              </ul>
            </section>
          ))}
        </div>
      )}
    </>
  );
}

function TaskCard({ project, task: t, now }: { project: string; task: TaskIndexEntry; now: number }) {
  const when = activity(t.period.to, now);
  const label = K.cardLabel(t.task, K.state[t.state ?? ""] ?? K.noRecord, when, K.counts(t.counts));
  return (
    <a className="pt-cartao" href={href(project, "tasks", t.task)} data-estado={t.state ?? "none"} aria-label={label}>
      <div className="pt-cartao-topo">
        <span className="pt-cartao-id">{t.task}</span>
        <StateBadge state={t.state} />
      </div>
      <p className={`pt-cartao-destaque${t.highlight ? "" : " pt-cartao-vazio"}`}>{t.highlight || K.noHighlight}</p>
      <div className="pt-cartao-pe">
        <time className="pt-cartao-quando" dateTime={t.period.to ?? undefined} title={t.period.to ? stamp(t.period.to) : undefined}>
          {when}
        </time>
        <Counters counts={{ nodes: t.counts.nodes, canvases: t.counts.canvases, specs: t.counts.specs, pending: t.counts.pending }} label={K.content} />
      </div>
      {(t.projects ?? []).length > 1 && <p className="pt-cartao-projetos">{K.projectsOf(t.projects ?? [])}</p>}
    </a>
  );
}
