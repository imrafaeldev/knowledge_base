import { SyncCenter } from "./SyncCenter";
// Casca de todas as telas: "ir ao conteúdo", cabeçalho (marca, projeto, menu, tema), aviso de conexão, conteúdo,
// barra inferior do celular e região de anúncios. As telas só desenham o miolo (`children`).
// Celular (< 768 px): o menu vira a barra inferior; no grafo ela abre as folhas Explorar, Detalhes e Canvas.
import { type ReactNode, useEffect, useRef } from "react";
import { invalidate, useApi } from "../data";
import { T, when } from "../i18n";
import { closeSheet, openSheet, resetLayers, useSheet } from "../layers";
import { connectionNotice, resetConnection, useConnection } from "../offline";
import { href, navigate, projectsHref, rememberProject, type Route } from "../router";
import { MENU, MENU_EXTRA, MOBILE_NAV, MOBILE_NAV_OF, type NavItem, SCREENS, type ScreenDef } from "../screens";
import { Icon } from "./Icon";
import { ThemeButton } from "./ThemePicker";
import { Announcer, announce, MAIN_ID, SkipLink } from "./ui";

export function Shell({ route, screen, children, onLogout }: { route: Route; screen?: ScreenDef; children: ReactNode; onLogout?: () => void }) {
  const project = route.project;
  const section = screen ? (screen.section ?? screen.id) : route.view;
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
        {project && (
          <nav className="menu" aria-label={T.app.sections}>
            {[...MENU, ...MENU_EXTRA].map((id) => {
              const s = SCREENS[id];
              return (
                <a
                  key={id}
                  href={href(project, id)}
                  className={MENU_EXTRA.includes(id) ? "extra" : undefined}
                  aria-current={section === id ? "page" : undefined}
                  title={s.label}
                >
                  <Icon name={s.icon} />
                  <span className="rot">{s.label}</span>
                </a>
              );
            })}
          </nav>
        )}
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
      {project && <MobileNav project={project} screen={screen} section={section} />}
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

function MobileNav({ project, screen, section }: { project: string; screen?: ScreenDef; section: string }) {
  const sheet = useSheet();
  const items: NavItem[] = (screen && MOBILE_NAV_OF[screen.id]) ?? MOBILE_NAV;
  return (
    <nav className="nav-movel" aria-label={T.app.mobileNav}>
      {items.map((item) => {
        if ("sheet" in item) {
          if (!sheet.available.includes(item.sheet)) return null;
          const open = sheet.open === item.sheet;
          return (
            <button
              key={item.sheet}
              type="button"
              aria-expanded={open}
              aria-current={open ? "true" : undefined}
              onClick={(e) => (open && item.sheet !== "details" ? closeSheet() : openSheet(item.sheet, e.currentTarget))}
            >
              <Icon name={item.icon} />
              <span>{item.label}</span>
            </button>
          );
        }
        const s = SCREENS[item.screen];
        // na própria tela com folhas, o item da tela fecha a folha aberta e volta a ela
        if (item.screen === screen?.id && MOBILE_NAV_OF[item.screen]) {
          return (
            <button key={s.id} type="button" aria-current={sheet.open ? undefined : "true"} onClick={() => closeSheet()}>
              <Icon name={s.icon} />
              <span>{s.label}</span>
            </button>
          );
        }
        return (
          <a key={s.id} href={href(project, s.id)} aria-current={section === s.id ? "page" : undefined}>
            <Icon name={s.icon} />
            <span>{s.label}</span>
          </a>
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
