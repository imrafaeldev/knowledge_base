// Registro das telas: rota → componente, rótulo, ícone e lugar nos menus. Para criar uma tela nova:
// 1. o componente em `views/<Area>.tsx`, recebendo `ScreenProps` (projeto, `arg` da rota e a rota inteira);
// 2. uma entrada em `SCREENS` (o id é o segmento da URL: `#/p/<projeto>/<id>[/<arg>]`) e o rótulo em `T.nav`;
// 3. se for entrada de menu, o id em `MENU` (desktop) e, se couber, em `MOBILE_NAV`.
// Estado da tela na URL: `useUrlParam`/`useUrlList` (router.ts). Dados: `useApi`/`useQuery` (data.ts).
import type { ReactNode } from "react";
import type { IconName } from "./components/Icon";
import { T } from "./i18n";
import type { Route } from "./router";
import { CanvasScreen } from "./views/canvas";
import { ConfigView } from "./views/Config";
import { ChangePage, ChangesIndex, SpecPage, SpecsIndex } from "./views/changes";
import { GraphView } from "./views/GraphView";
import { HomeView } from "./views/home/HomeView";
import { JournalView, PendingView } from "./views/Lists";
import { RoadmapView } from "./views/roadmap";
import { SearchView } from "./views/search/SearchView";
import { TasksView, TaskView } from "./views/tasks";

export interface ScreenProps {
  project: string;
  /** resto do caminho depois do id da tela (id de tarefa, Change, spec ou canvas) */
  arg?: string;
  route: Route;
}

export interface ScreenDef {
  id: string;
  label: string;
  icon: IconName;
  /** item de menu que fica marcado nesta tela (padrão: o próprio id) */
  section?: string;
  /** tela de altura cheia, sem rolagem da página (grafo) */
  fullHeight?: boolean;
  render: (p: ScreenProps) => ReactNode;
}

const screen = (s: ScreenDef) => s;

export const SCREENS: Record<string, ScreenDef> = Object.fromEntries(
  [
    screen({ id: "home", label: T.nav.home, icon: "mapa", render: (p) => <HomeView project={p.project} /> }),
    screen({ id: "graph", label: T.nav.graph, icon: "rede", fullHeight: true, render: (p) => <GraphView project={p.project} /> }),
    screen({ id: "search", label: T.nav.search, icon: "lupa", render: (p) => <SearchView project={p.project} /> }),
    screen({
      id: "tasks",
      label: T.nav.tasks,
      icon: "confere",
      render: (p) => (p.arg ? <TaskView key={p.arg} project={p.project} id={p.arg} /> : <TasksView project={p.project} />),
    }),
    screen({
      id: "changes",
      label: T.nav.changes,
      icon: "garfo",
      render: (p) => (p.arg ? <ChangePage key={p.arg} project={p.project} id={p.arg} /> : <ChangesIndex project={p.project} />),
    }),
    screen({
      id: "specs",
      label: T.nav.specs,
      icon: "camadas",
      section: "changes",
      render: (p) => (p.arg ? <SpecPage key={p.arg} project={p.project} capability={p.arg} /> : <SpecsIndex project={p.project} />),
    }),
    screen({ id: "roadmap", label: T.nav.roadmap, icon: "rota", render: (p) => <RoadmapView project={p.project} /> }),
    screen({
      id: "canvas",
      label: T.nav.canvas,
      icon: "documento",
      render: (p) => <CanvasScreen project={p.project} id={p.arg} />,
    }),
    screen({ id: "pending", label: T.nav.pending, icon: "alerta", render: (p) => <PendingView project={p.project} /> }),
    screen({ id: "journal", label: T.nav.journal, icon: "relogio", render: (p) => <JournalView project={p.project} /> }),
    screen({ id: "config", label: T.nav.config, icon: "engrenagem", render: () => <ConfigView /> }),
  ].map((s) => [s.id, s]),
);

/** Menu do cabeçalho: o do viewer (Início, Grafo, Buscar, Tarefas, Changes, Roadmap) e as telas extras do port. */
export const MENU = ["home", "graph", "search", "tasks", "changes", "roadmap"];
export const MENU_EXTRA = ["canvas", "pending", "journal", "config"];

/** Item da barra inferior do celular: uma tela, ou uma folha da tela atual (layers.ts). */
export type NavItem = { screen: string } | { sheet: string; label: string; icon: IconName };

/** Barra inferior das telas (inicio.html): Início, Grafo, Buscar, Changes, Roadmap, Tarefas. */
export const MOBILE_NAV: NavItem[] = ["home", "graph", "search", "changes", "roadmap", "tasks"].map((screen) => ({ screen }));

/** Barra inferior própria de uma tela (movel.js no grafo: as folhas Explorar, Detalhes e Canvas). */
export const MOBILE_NAV_OF: Record<string, NavItem[]> = {
  graph: [
    { screen: "home" },
    { screen: "graph" },
    { sheet: "filters", label: T.nav.explore, icon: "filtro" },
    { sheet: "details", label: T.nav.details, icon: "painel" },
    { sheet: "canvas", label: T.nav.canvas, icon: "documento" },
    { screen: "tasks" },
    { screen: "changes" },
  ],
};
