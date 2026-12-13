// Tela Projetos (home.html do viewer): um cartão por projeto com totais, indicadores e trilhas.
import { useEffect, useState } from "react";
import { download, savedProjects } from "../../snapshots";
import { Async, ScreenHeader } from "../../components/ui";
import { useApi } from "../../data";
import { fmt, T } from "../../i18n";
import { href } from "../../router";
import "../../styles/home.css";

const P = T.projects;

export function ProjectsView() {
  const [saved, setSaved] = useState<string[]>([]);
  const [busy, setBusy] = useState("");
  const [failed, setFailed] = useState("");
  useEffect(() => { void savedProjects().then(setSaved).catch(() => {}); }, []);
  async function save(name: string) {
    setBusy(name);
    setFailed("");
    try {
      await download(name);
      setSaved(await savedProjects());
    } catch {
      setFailed(name);
    } finally {
      setBusy("");
    }
  }
  const projects = useApi("projectsLight");
  const summaries = useApi("projects");
  return (
    <div className="pagina">
      <ScreenHeader title={P.title} sub={P.sub} />
      <Async
        of={projects}
        loading={P.loading}
        empty={(list) => list.length === 0}
        emptyText={
          <>
            {P.emptyBefore}
            <code>{P.emptyCommand}</code>.
          </>
        }
      >
        {(list) => (
          <ul className="cartoes">
            {list.map((basic) => {
              const p = summaries.data?.find((summary) => summary.name === basic.name) ?? basic;
              const indicators = (
                [
                  ["overdue", p.overdue, P.overdue, true],
                  ["suspect", p.suspect, P.suspect, true],
                  ["openChanges", p.openChanges, P.openChanges, false],
                  ["writes7d", p.writes7d, P.writes7d, false],
                ] as const
              ).filter(([, n]) => typeof n === "number");
              return (
                <li key={p.name} className="projeto">
                  <a className="cartao projeto-cartao" href={href(p.name)} aria-label={P.open(p.name)}>
                    <strong>{p.name}</strong>
                    {p.nodes !== undefined && p.edges !== undefined && <span className="muted">{P.totals(p.nodes, p.edges, p.canvases)}</span>}
                    {p.root && <code className="muted">{p.root}</code>}
                    <span className="muted">{p.revision !== undefined && P.revision(p.revision)}</span>
                    {indicators.length > 0 && (
                      <ul className="indicadores" aria-label={P.indicators(p.name)}>
                        {indicators.map(([k, n, label, alert]) => (
                          <li key={k} className={alert && n ? "alerta" : undefined}>
                            {fmt(n ?? 0)} {label}
                          </li>
                        ))}
                      </ul>
                    )}
                  </a>
                  <button className="botao" type="button" disabled={!!busy} onClick={() => void save(p.name)}>
                    {busy === p.name ? "Baixando…" : saved.includes(p.name) ? "Atualizar cópia offline" : "Disponibilizar offline"}
                  </button>
                  {failed === p.name && <p role="alert">Não foi possível baixar o projeto. Tente novamente.</p>}
                  {p.trails && p.trails.length > 0 && (
                    <ul className="trilhas" aria-label={P.trails(p.name)}>
                      {p.trails.map((t) => (
                        <li key={t.id}>
                          <a href={href(p.name, "graph", undefined, { t: t.id, passo: "1" })} title={P.trailOpen(t.title)}>
                            {t.title}
                          </a>
                          <small className="muted"> — {P.trailDetail(t)}</small>
                        </li>
                      ))}
                    </ul>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </Async>
    </div>
  );
}
