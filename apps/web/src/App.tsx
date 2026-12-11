// Raiz do app: lê a rota (router.ts), escolhe a tela no registro (screens.tsx) e a desenha dentro da casca
// (components/Shell.tsx). Sem projeto na URL mostra a lista de projetos; links antigos do viewer (`#sel=…`) abrem o
// grafo do último projeto usado.
import { useEffect } from "react";
import { Shell } from "./components/Shell";
import { Empty } from "./components/ui";
import { invalidate, useApi } from "./data";
import { T } from "./i18n";
import { href, lastProject, legacyTarget, navigate, useRoute } from "./router";
import { SCREENS } from "./screens";
import { ProjectsView } from "./views/home/ProjectsView";

export function App() {
  const route = useRoute();
  const screen = route.project ? SCREENS[route.view] : undefined;
  useLegacyLinks();
  useEffect(() => {
    // a rede voltou: as telas abertas buscam de novo o que estava guardado
    const online = () => invalidate();
    window.addEventListener("online", online);
    return () => window.removeEventListener("online", online);
  }, []);
  return (
    <Shell route={route} screen={screen}>
      {!route.project ? (
        <ProjectsView />
      ) : screen ? (
        screen.render({ project: route.project, arg: route.arg, route })
      ) : (
        <div className="pagina">
          <Empty action={<a href={href(route.project)}>{T.app.backHome}</a>}>{T.app.unknownScreen(route.view)}</Empty>
        </div>
      )}
    </Shell>
  );
}

/** `#sel=…`, `#c=…`, `#t=…`, `#mud=…`: estado do grafo do viewer antigo → grafo do último projeto (ou do primeiro). */
function useLegacyLinks() {
  const route = useRoute();
  const legacy = !route.project && /^#[^/]+=/.test(location.hash);
  const projects = useApi("projects");
  useEffect(() => {
    if (!legacy || !projects.data?.length) return;
    const names = projects.data.map((p) => p.name);
    const last = lastProject();
    const project = last && names.includes(last) ? last : names[0];
    const target = legacyTarget(location.hash, project);
    if (target) navigate(target, { replace: true });
  }, [legacy, projects.data]);
}
