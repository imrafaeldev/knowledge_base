// Lista de Changes (changes.html sem `m=`): indicadores e pipeline por fase do ciclo, busca por título ou id, filtro por
// estado, grupos por estado (mais recente primeiro) e prévia lateral. Estado na URL: `q=`, `estado=` e `previa=`.
import { useEffect, useMemo, useRef, useState } from "react";
import type { ChangeIndexEntry } from "../../api";
import { Markdown } from "../../components/common";
import { announce, Async, ScreenHeader } from "../../components/ui";
import { useApi } from "../../data";
import { T } from "../../i18n";
import { href, useUrlParam } from "../../router";
import { AlertBadges, ChangesTabs, Kpi, Progress, StateBadge } from "./Chrome";
import { alertsOf, byRecent, CYCLE, countOf, groupChanges, percent, stateLabel, stateSense, STATES, totalsOf, when } from "./model";
import "../../styles/changes.css";

const K = T.changes;
const TYPING_MS = 150;

export function ChangesIndex({ project }: { project: string }) {
  const list = useApi("changes", project);
  return (
    <div className="pagina leitor ch-pagina" data-rota="changes">
      <ScreenHeader title={K.title} sub={K.sub}>
        <ChangesTabs project={project} active="changes" />
      </ScreenHeader>
      <Async of={list} loading={K.loading} empty={(l) => l.length === 0} emptyText={K.empty}>
        {(all) => <Explorer project={project} all={all} />}
      </Async>
    </div>
  );
}

function Explorer({ project, all }: { project: string; all: ChangeIndexEntry[] }) {
  const sorted = useMemo(() => [...all].sort(byRecent), [all]);
  const [q, setQ] = useUrlParam("q");
  const [state, setState] = useUrlParam("estado");
  const [selected, setSelected] = useUrlParam("previa");
  const groups = useMemo(() => groupChanges(sorted, state, q), [sorted, state, q]);
  const total = groups.reduce((n, g) => n + g.items.length, 0);
  const change = sorted.find((c) => c.id === selected);
  const totals = useMemo(() => totalsOf(all), [all]);
  const title = useRef<HTMLHeadingElement>(null);
  const picked = useRef(false);
  // indicadores e fases abertos no desktop; no celular o resumo fica recolhido para a lista aparecer primeiro
  const [startOpen] = useState(() => !window.matchMedia("(max-width: 760px)").matches);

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
      setQ(text.trim());
    }, TYPING_MS);
    return () => clearTimeout(id);
  }, [text, setQ]);

  useEffect(() => {
    if (change && picked.current) {
      picked.current = false;
      title.current?.focus({ preventScroll: true });
      if (window.matchMedia("(max-width: 760px)").matches) title.current?.scrollIntoView({ block: "nearest" });
      else announce(K.previewAnnounce(change.title));
    }
  }, [change]);

  const choose = (id: string | undefined) => {
    picked.current = Boolean(id);
    setSelected(id ?? "", { push: Boolean(id) });
  };
  const close = () => {
    const link = selected ? document.querySelector<HTMLElement>(`[data-change="${CSS.escape(selected)}"] a`) : null;
    setSelected("");
    link?.focus();
  };

  return (
    <div className={`ch-explorador${change ? " ch-com-previa" : ""}`} onKeyDown={(e) => e.key === "Escape" && change && e.target instanceof HTMLElement && !/^(INPUT|SELECT)$/.test(e.target.tagName) && close()}>
      <details className="ch-contexto-lista" open={startOpen}>
        <summary>{K.summary}</summary>
        <Kpis totals={totals} />
        <Pipeline all={all} state={state} onPick={(s) => setState(state === s ? "" : s)} />
      </details>
      <div className="ch-resultados">
        <div className="ch-controles">
          <div className="ch-campo ch-campo-busca">
            <label htmlFor="ch-busca">{K.search}</label>
            <input id="ch-busca" type="search" value={text} placeholder={K.searchPlaceholder} autoComplete="off" spellCheck={false} onChange={(e) => setText(e.target.value)} />
          </div>
          <div className="ch-campo">
            <label htmlFor="ch-filtro">{K.stateFilter}</label>
            <select id="ch-filtro" value={state} onChange={(e) => setState(e.target.value)}>
              <option value="">{K.allStates}</option>
              {STATES.filter((s) => countOf(all, s)).map((s) => (
                <option key={s} value={s}>
                  {K.stateOption(stateLabel(s), countOf(all, s))}
                </option>
              ))}
            </select>
          </div>
          <p className="ch-contagem" role="status">
            {K.count(total)}
          </p>
        </div>
        <div className="ch-grupos ch-grupos-changes">
          {groups.length === 0 && <p className="vazio">{K.noMatch}</p>}
          {groups.map((g) => (
            <section key={g.state} className="ch-grupo" data-estado={g.state} aria-labelledby={`g-${g.state}`}>
              <h2 id={`g-${g.state}`}>
                <StateBadge state={g.state} />
                <span className="ch-grupo-sentido">{stateSense(g.state)}</span>
                <span className="ch-grupo-n">{g.items.length}</span>
              </h2>
              <ul className="ch-lista">
                {g.items.map((c) => (
                  <li key={c.id} className="ch-cartao" data-change={c.id} data-estado={c.state}>
                    <h3>
                      <a
                        href={href(project, "changes", c.id)}
                        aria-controls="ch-previa"
                        aria-expanded={c.id === selected}
                        onClick={(e) => {
                          if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey) return;
                          e.preventDefault();
                          choose(c.id);
                        }}
                      >
                        {c.title}
                      </a>
                    </h3>
                    <div className="ch-cartao-pe meta">
                      <span className="vh">{stateLabel(c.state)}</span>
                      <Progress done={c.tasks.done} total={c.tasks.total} />
                      <AlertBadges alerts={alertsOf(c)} />
                    </div>
                  </li>
                ))}
              </ul>
            </section>
          ))}
        </div>
      </div>
      <aside id="ch-previa" className="ch-previa" aria-label={K.previewTitle}>
        {change ? <Preview project={project} change={change} onClose={close} titleRef={title} /> : <EmptyPreview />}
      </aside>
    </div>
  );
}

function EmptyPreview() {
  return (
    <div className="ch-previa-vazia">
      <h2>{K.previewNone}</h2>
      <p>{K.previewNoneHint}</p>
    </div>
  );
}

function Kpis({ totals: t }: { totals: ReturnType<typeof totalsOf> }) {
  return (
    <div className="ch-kpis">
      <Kpi label={K.kpiChanges} value={t.changes} detail={K.kpiOpen(t.open)} />
      <Kpi label={K.kpiTasks} value={`${t.done}/${t.tasks}`} detail={t.tasks ? K.kpiPercent(percent(t.done, t.tasks)) : undefined} />
      <Kpi label={K.kpiCapabilities} value={t.capabilities} />
      <Kpi label={K.kpiAlerts} value={t.alerts} detail={K.kpiAlertsHint} tone="atencao" />
    </div>
  );
}

/** O ciclo de vida inteiro, com quantas Changes estão em cada fase (clicar filtra a lista). */
function Pipeline({ all, state, onPick }: { all: ChangeIndexEntry[]; state: string; onPick: (state: string) => void }) {
  const cancelled = countOf(all, "cancelada");
  return (
    <nav className="ch-pipeline" aria-label={K.pipeline}>
      <ol>
        {CYCLE.map((s) => (
          <li key={s}>
            <button type="button" data-estado={s} aria-pressed={state === s} disabled={!countOf(all, s)} aria-label={K.phaseLabel(stateLabel(s), countOf(all, s))} onClick={() => onPick(s)}>
              <span className="ch-fase-num">{countOf(all, s)}</span>
              <span className="ch-fase-rot">{stateLabel(s)}</span>
              <span className="ch-fase-sentido">{stateSense(s)}</span>
            </button>
          </li>
        ))}
      </ol>
      {cancelled > 0 && (
        <button type="button" className="ch-fase-cancelada" data-estado="cancelada" aria-pressed={state === "cancelada"} onClick={() => onPick("cancelada")}>
          {K.cancelledCount(cancelled)}
        </button>
      )}
    </nav>
  );
}

function Preview({ project, change: c, onClose, titleRef }: { project: string; change: ChangeIndexEntry; onClose: () => void; titleRef: React.Ref<HTMLHeadingElement> }) {
  return (
    <div>
      <div className="ch-previa-barra">
        <span>{K.previewTitle}</span>
        <button type="button" onClick={onClose}>
          {K.previewClose}
        </button>
      </div>
      <h2 ref={titleRef} tabIndex={-1}>
        {c.title}
      </h2>
      <p className="meta">
        <StateBadge state={c.state} />
        <code>{c.id}</code>
        <AlertBadges alerts={alertsOf(c)} />
      </p>
      <a className="ch-abrir" href={href(project, "changes", c.id)}>
        {K.openFull}
      </a>
      <div className="ch-previa-bloco">
        <h3>{K.goal}</h3>
        <Markdown text={c.goal || K.noGoal} />
      </div>
      <dl className="ch-previa-dados">
        <div>
          <dt>{K.progress}</dt>
          <dd>
            <Progress done={c.tasks.done} total={c.tasks.total} />
          </dd>
        </div>
        <div>
          <dt>{K.revision}</dt>
          <dd>
            {K.revisionShort(c.revision)}
            {c.imported ? ` · ${K.imported}` : ""}
          </dd>
        </div>
        <div>
          <dt>{K.updatedAt}</dt>
          <dd>
            <time dateTime={c.updatedAt ?? undefined}>{when(c.updatedAt)}</time>
          </dd>
        </div>
        {c.capabilities.length > 0 && (
          <div>
            <dt>{K.capabilities}</dt>
            <dd>{c.capabilities.join(" · ")}</dd>
          </div>
        )}
      </dl>
    </div>
  );
}
