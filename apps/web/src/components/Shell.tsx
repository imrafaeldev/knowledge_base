import { SyncCenter } from "./SyncCenter";
// Casca de todas as telas: "ir ao conteúdo", cabeçalho (marca, projeto, menu, tema), aviso de conexão, conteúdo,
// barra inferior do celular e região de anúncios. As telas só desenham o miolo (`children`).
// Celular (< 768 px): os destinos do projeto ficam na barra inferior.
import { type MouseEventHandler, type ReactNode, useEffect, useRef } from "react";
import { invalidate, useApi } from "../data";
import { T, when } from "../i18n";
import { closeSheet, openSheet, resetLayers, useSheet } from "../layers";
import { connectionNotice, resetConnection, useConnection } from "../offline";
import { href, navigate, projectsHref, rememberProject, type Route } from "../router";
import { PROJECT_NAV, PROJECT_NAV_GROUPS, SCREENS, type ScreenDef } from "../screens";
import { Icon } from "./Icon";
import { ThemeButton } from "./ThemePicker";
import { Announcer, announce, MAIN_ID, Sheet, SkipLink } from "./ui";

export function Shell({ route, screen, children, onLogout }: { route: Route; screen?: ScreenDef; children: ReactNode; onLogout?: () => void }) {
  const project = route.project;
  const main = useRef<HTMLElement>(null);
  const first = useRef(true);

  // troca de tela: fecha folhas e diálogos, volta ao topo, leva o foco ao conteúdo e anuncia a tela
  const place = `${project ?? ""}/${route.view}/${route.arg ?? ""}`;
  useEffect(() => {
    resetLayers();
    document.title = T.app.title([screen?.label ?? (project ? "" : T.nav.projects), route.arg ?? "", project ?? ""]);
    if (project) rememberProject(project);
    if (first.current) {
      first.current = false;
      return;
    }
    window.scrollTo(0, 0);
    main.current?.focus({ preventScroll: true });
    announce(screen?.label ?? T.nav.projects);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [place]);

  return (
    <div className={`app tela-${route.view}${screen?.fullHeight ? " altura-cheia" : ""}`}>
      <SkipLink />
      <header className="topo">
        <div className="marca">
          <a href={project ? href(project) : projectsHref} aria-label={T.app.brand}>
            <Icon name="logo" className="ico logo" />
          </a>
          <div className="marca-txt">
            <strong>{T.app.brand}</strong>
            <small>
              {project && <ProjectPicker route={route} />}
              <a href={projectsHref}>{project ? ` · ${T.app.allProjects}` : T.app.allProjectsLabel}</a>
            </small>
          </div>
        </div>
        {project && <ProjectNav key={place} project={project} section={route.view} />}
        {project && <SyncCenter key={project} project={project} />}
        <ThemeButton />
        {onLogout && <button type="button" className="kg-auth-logout" onClick={async () => {
          await fetch("/api/auth/logout", { method: "POST", credentials: "same-origin" }).catch(() => {});
          onLogout();
        }}>Sair</button>}
      </header>
      <ConnectionNotice />
      <main id={MAIN_ID} ref={main} tabIndex={-1}>
        {children}
      </main>
      {project && <ProjectNav project={project} section={route.view} mobile />}
      <Announcer />
    </div>
  );
}

function ProjectPicker({ route }: { route: Route }) {
  const projects = useApi("projectsLight");
  const project = route.project!;
  const names = projects.data?.map((p) => p.name) ?? [project];
  return (
    <select
      className="projeto"
      value={project}
      aria-label={T.app.project}
      onChange={(e) => navigate(href(e.target.value, route.view === "projects" ? "home" : route.view))}
    >
      {(names.includes(project) ? names : [project, ...names]).map((n) => (
        <option key={n} value={n}>
          {n}
        </option>
      ))}
    </select>
  );
}

function ProjectNav({ project, section, mobile = false }: { project: string; section: string; mobile?: boolean }) {
  const sheet = useSheet();
  const link = (id: string, onClick?: MouseEventHandler<HTMLAnchorElement>, label = SCREENS[id].label) => (
    <a key={id} href={href(project, id)} aria-current={section === id ? "page" : undefined} onClick={onClick}>
      <Icon name={SCREENS[id].icon} />
      <span>{label}</span>
    </a>
  );
  return (
    <nav className={mobile ? "nav-movel" : "menu"} aria-label={mobile ? T.app.mobileNav : T.app.sections}>
      {PROJECT_NAV.map((id) => link(id, undefined, id === "graph" ? T.nav.explore : undefined))}
      {PROJECT_NAV_GROUPS.map((group) => {
        const active = group.screens.includes(section) || undefined;
        const label = <><Icon name={group.icon} /><span>{group.label}</span></>;
        const links = (onClick: MouseEventHandler<HTMLAnchorElement>) => (
          <div className="nav-destinos">
            {group.screens.map((id) => link(id, onClick))}
            {group.id === "nav-more" && <a href={projectsHref} onClick={onClick}><Icon name="mapa" />{T.app.allProjectsLabel}</a>}
          </div>
        );
        return (
          mobile ? (
            <div key={group.id} className="nav-grupo">
              <button type="button" data-current={active} aria-haspopup="dialog" aria-expanded={sheet.open === group.id}
                onClick={(e) => openSheet(group.id, e.currentTarget)}>{label}</button>
              <Sheet id={group.id} title={group.label}>{links((event) => {
                if (event.currentTarget.hash === location.hash) closeSheet();
              })}</Sheet>
            </div>
          ) : (
            <details key={group.id} name="projeto-navegacao" className="nav-grupo" data-current={active}
              onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget)) e.currentTarget.open = false; }}
              onKeyDown={(e) => {
                if (e.key !== "Escape" || !e.currentTarget.open) return;
                e.stopPropagation();
                e.currentTarget.open = false;
                e.currentTarget.querySelector("summary")?.focus();
              }}>
              <summary>{label}</summary>
              {links((event) => {
                const group = event.currentTarget.closest("details");
                if (group) group.open = false;
              })}
            </details>
          )
        );
      })}
    </nav>
  );
}

/** "Sem rede" e "dados guardados em <data>": o service worker (sw.ts) marca as respostas servidas do cache. */
function ConnectionNotice() {
  const c = useConnection();
  const notice = connectionNotice(c);
  if (!notice) return null;
  const saved = c.savedAt ? when(c.savedAt) : "";
  const text = notice === "offline" ? (saved ? T.connection.offlineSaved(saved) : T.connection.offline) : saved ? T.connection.stale(saved) : T.connection.staleUnknown;
  return (
    <div className={`conexao conexao-${notice}`} role="status">
      <Icon name={notice === "offline" ? "alerta" : "relogio"} />
      <span>{text}</span>
      {c.online && (
        <button
          type="button"
          onClick={() => {
            resetConnection(true);
            invalidate();
          }}
        >
          {T.connection.refresh}
        </button>
      )}
    </div>
  );
}
