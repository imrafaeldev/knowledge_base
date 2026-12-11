// Tela Início (inicio.html do viewer): atividade recente do projeto a partir de `GET /api/projects/{p}/home`.
import type { ReactNode } from "react";
import type { HomeData } from "../../api";
import { BarsChart } from "../../components/Charts";
import { Icon } from "../../components/Icon";
import { Async, Notice, ScreenHeader } from "../../components/ui";
import { useApi } from "../../data";
import { fmt, natureLabel, T } from "../../i18n";
import { href, legacyHref } from "../../router";
import { DaysChart } from "./DaysChart";
import { dayName, groupByDay, variation, verbs, type Recent } from "./model";
import "../../styles/home.css";

const H = T.home;

export function HomeView({ project }: { project: string }) {
  const home = useApi("home", project);
  const data = home.data;
  return (
    <div className="pagina inicio">
      <ScreenHeader
        title={H.title}
        sub={data ? T.projects.totals(data.totals.nodes, data.totals.edges, data.totals.canvases) : project}
        actions={
          <>
            <a className="botao" href={href(project, "pending")}>
              <Icon name="alerta" />
              {H.review}
            </a>
            <a className="botao primario" href={href(project, "graph")}>
              <Icon name="rede" />
              {H.openGraph}
            </a>
          </>
        }
      />
      <Async of={home} loading={H.loading}>
        {(d) => <Dashboard project={project} data={d} />}
      </Async>
    </div>
  );
}

function Dashboard({ project, data }: { project: string; data: HomeData }) {
  const today = data.generatedAt.slice(0, 10);
  const total = data.byDay.reduce((t, x) => t + x.events, 0);
  return (
    <div className="in-conteudo">
      {total === 0 && <Notice live>{H.noWrites(data.days)}</Notice>}
      <Kpis week={data.week} />
      <Card title={H.byDay(data.days)}>
        <DaysChart days={data.byDay} today={today} />
      </Card>
      <div className="in-duas">
        <Card title={H.byDomain}>
          {data.byDomain.length === 0 ? (
            <p className="in-vazio">{H.noDomainWrites}</p>
          ) : (
            <div className="compacto">
              <BarsChart
                label={H.byDomainLabel}
                compact
                data={{
                  categorias: data.byDomain.map((x) => (x.name === "sem-dominio" || x.name === "no-domain" ? H.noDomain : x.name)),
                  series: [{ rotulo: H.writesSeries, valores: data.byDomain.map((x) => x.events) }],
                }}
              />
            </div>
          )}
        </Card>
        <Card title={H.byAgent}>
          <Ranking items={data.byAgent} empty={H.noAgents} />
          <h3 className="in-sub-h">{H.byTask}</h3>
          <Ranking items={data.byTask} empty={H.noTasks} link={(name) => href(project, "tasks", name)} linkLabel={H.openTask} />
        </Card>
      </div>
      <Card title={H.recent}>
        <Recents project={project} items={data.recent} today={today} />
        <a className="in-ver-todas" href={href(project, "graph", undefined, { mud: "7d" })}>
          {H.weekOnGraph}
        </a>
      </Card>
    </div>
  );
}

function Card({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="in-cartao">
      <h2>{title}</h2>
      {children}
    </section>
  );
}

function Kpis({ week }: { week: HomeData["week"] }) {
  const v = variation(week.events, week.previous);
  const kpi = (label: string, value: number, extra?: ReactNode) => (
    <li>
      <span className="in-kpi-rot">{label}</span>
      <strong className="in-kpi-num">{fmt(value)}</strong>
      {extra}
    </li>
  );
  return (
    <ul className="in-kpis" aria-label={H.kpis}>
      {kpi(H.writes, week.events, v.text && <span className={`in-delta${v.tone ? ` in-${v.tone}` : ""}`}>{v.text}</span>)}
      {kpi(H.items, week.items)}
      {kpi(H.created, week.created)}
      {kpi(H.agents, week.agents)}
    </ul>
  );
}

function Ranking({
  items,
  empty,
  link,
  linkLabel,
}: {
  items: { name: string; events: number }[];
  empty: string;
  link?: (name: string) => string;
  linkLabel?: (name: string) => string;
}) {
  if (items.length === 0) return <p className="in-vazio">{empty}</p>;
  const max = Math.max(...items.map((x) => x.events));
  return (
    <ol className="in-ranking">
      {items.map((x) => (
        <li key={x.name}>
          {link ? (
            <a href={link(x.name)} title={linkLabel?.(x.name)}>
              {x.name}
            </a>
          ) : (
            <span>{x.name}</span>
          )}
          <span className="in-trilho" aria-hidden>
            <i style={{ width: `${Math.max(4, Math.round((x.events / max) * 100))}%` }} />
          </span>
          <span className="in-n">{fmt(x.events)}</span>
        </li>
      ))}
    </ol>
  );
}

function Recents({ project, items, today }: { project: string; items: Recent[]; today: string }) {
  if (items.length === 0) return <p className="in-vazio">{H.noRecent}</p>;
  return (
    <div className="in-recentes">
      {groupByDay(items).map(({ day, items: list }) => (
        <div className="in-dia" key={day}>
          <h3>{dayName(day, today)}</h3>
          <ul>
            {list.map((it) => {
              const nature = natureLabel(it.nature) + (it.type && it.nature !== "canvas" ? ` · ${it.type}` : "");
              const meta = [verbs(it.operations), nature, it.by, `${it.last.slice(11, 16)}Z`].filter(Boolean).join(" · ");
              return (
                <li key={`${it.nature}-${it.id}`} className={`in-item in-${it.nature}`}>
                  {it.link && !it.removed ? (
                    <a href={legacyHref(project, it.link)}>{it.title}</a>
                  ) : (
                    <span className="in-removido">{`${it.title} (${H.removed})`}</span>
                  )}
                  <small>{meta}</small>
                </li>
              );
            })}
          </ul>
        </div>
      ))}
    </div>
  );
}
