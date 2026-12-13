import { useMemo } from "react";
import type { JournalEntry } from "../api";
import { StatusChip } from "../components/common";
import { Async, Empty, List, ListItem, ScreenHeader, Tabs } from "../components/ui";
import { useApi } from "../data";
import { ago, clock, day, natureLabel, operationLabel, T, when } from "../i18n";
import { href, nodeHref, useUrlParam } from "../router";

const PENDING_FILTERS = ["all", "suspect", "expired"] as const;

export function PendingView({ project }: { project: string }) {
  const pending = useApi("pending", project);
  const [filter, setFilter] = useUrlParam("status", "all");
  return (
    <div className="pagina">
      <ScreenHeader title={T.pending.title} sub={T.pending.sub} />
      <Async of={pending}>
        {(items) => {
          const shown = items.filter((p) => filter === "all" || p.status === filter);
          return (
            <>
              <Tabs
                label={T.pending.filterLabel}
                active={filter}
                onChange={setFilter}
                items={PENDING_FILTERS.map((f) => ({
                  id: f,
                  label: T.pending.filter[f],
                  count: f === "all" ? items.length : items.filter((p) => p.status === f).length,
                }))}
              />
              {shown.length === 0 ? (
                <Empty>{T.pending.empty}</Empty>
              ) : (
                <List>
                  {shown.map((p) => (
                    <ListItem
                      key={p.id}
                      href={nodeHref(project, p.id)}
                      meta={
                        <>
                          <span className="chip small">{T.pending.nature[p.nature] ?? p.nature}</span>
                          <StatusChip status={p.status} />
                          <span className="muted">{T.pending.review(ago(p.nextReviewAt))}</span>
                        </>
                      }
                      title={p.title}
                    >
                      {p.divergences?.map((d) => (
                        <span key={d} className="texto-alerta">
                          {d}
                        </span>
                      ))}
                    </ListItem>
                  ))}
                </List>
              )}
            </>
          );
        }}
      </Async>
    </div>
  );
}

export function JournalView({ project }: { project: string }) {
  const [period, setPeriod] = useUrlParam("periodo", "7d");
  const [operation, setOperation] = useUrlParam("operacao");
  const [task, setTask] = useUrlParam("tarefa");
  const entries = useApi("journal", project, { since: period || undefined, limit: 500 });
  const ops = useMemo(() => [...new Set(entries.data?.map((e) => e.operation) ?? [])].sort(), [entries.data]);
  const tasks = useMemo(() => [...new Set(entries.data?.map((e) => e.task).filter(Boolean) as string[])].sort(), [entries.data]);
  const shown = (entries.data ?? []).filter((e) => (!operation || e.operation === operation) && (!task || e.task === task));
  return (
    <div className="pagina">
      <ScreenHeader title={T.journal.title} sub={T.journal.sub} />
      <div className="filtros-linha">
        <label>
          {T.journal.period}{" "}
          <select value={period} onChange={(e) => setPeriod(e.target.value)}>
            {T.journal.periods.map(([v, l]) => (
              <option key={v} value={v}>
                {l}
              </option>
            ))}
          </select>
        </label>
        <label>
          {T.journal.operation}{" "}
          <select value={operation} onChange={(e) => setOperation(e.target.value)}>
            <option value="">{T.journal.all}</option>
            {ops.map((o) => (
              <option key={o} value={o}>
                {operationLabel(o)}
              </option>
            ))}
          </select>
        </label>
        <label>
          {T.journal.task}{" "}
          <select value={task} onChange={(e) => setTask(e.target.value)}>
            <option value="">{T.journal.all}</option>
            {tasks.map((o) => (
              <option key={o}>{o}</option>
            ))}
          </select>
        </label>
        <span className="muted">{T.journal.events(shown.length)}</span>
      </div>
      <Async of={entries} empty={() => shown.length === 0} emptyText={T.journal.empty}>
        {() => <JournalList project={project} entries={shown} />}
      </Async>
    </div>
  );
}

function journalHref(project: string, event: JournalEntry) {
  if (!event.id || ["delete", "remove", "remover", "unlink", "desligar"].includes(event.operation)) return undefined;
  switch (event.nature) {
    case "node":
    case "no":
    case "edge":
    case "aresta":
      return nodeHref(project, event.id);
    case "canvas": return href(project, "canvas", event.id);
    case "change": return href(project, "changes", event.id);
    case "task":
    case "tarefa":
      return href(project, "tasks", event.id);
    case "spec": return href(project, "specs", event.id);
  }
}

function JournalList({ project, entries }: { project: string; entries: JournalEntry[] }) {
  const days = useMemo(() => {
    const out = new Map<string, JournalEntry[]>();
    for (const e of entries) {
      const d = day(e.at);
      out.set(d, [...(out.get(d) ?? []), e]);
    }
    return [...out.entries()];
  }, [entries]);
  return (
    <div className="diario">
      {days.map(([d, list]) => (
        <section key={d}>
          <h3>{d}</h3>
          <ul>
            {list.map((e, i) => {
              const target = journalHref(project, e);
              return (
                <li key={`${e.at}-${e.id}-${i}`}>
                  <time dateTime={e.at} title={when(e.at)}>
                    {clock(e.at)}
                  </time>
                  <span className={`op op-${e.operation}`}>{operationLabel(e.operation)}</span>
                  {target
                    ? <a href={target} className="id" title={natureLabel(e.nature)}>{e.id}</a>
                    : <span className="id" title={natureLabel(e.nature)}>{e.id}</span>}
                  <span className="muted">
                    {e.by}
                    {e.task ? ` · ${e.task}` : ""}
                  </span>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}
