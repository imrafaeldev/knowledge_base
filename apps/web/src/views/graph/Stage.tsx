// Palco do grafo: chips dos filtros ativos, avisos (corte por limite, região mais conectada), fundo (grade e regiões),
// o contêiner do cytoscape, minimapa, controles de navegação, barra flutuante da seleção, cartão de hover e barra de
// status. O que acompanha a câmera (fundo, minimapa, barra flutuante) é desenhado fora do React, a cada quadro.
import { type RefObject, useEffect, useRef, useState, useSyncExternalStore } from "react";
import { Icon } from "../../components/Icon";
import { Notice } from "../../components/ui";
import { fmt, relationLabel, statusLabel, T, typeLabel } from "../../i18n";
import { drawBackdrop, drawMinimap } from "./backdrop";
import { activeMode, commandAvailable, commandLabel } from "./commands";
import { type Store, useGraph } from "./context";
import type { HoverInfo } from "./engine";
import { DEFAULT_STATUS, lensActive, lensBands, LIMIT_DEFAULT, NO_DOMAIN } from "./model";
import { NONE } from "./Sidebar";

export function Stage({ box, hover, densest, onDensest }: { box: RefObject<HTMLDivElement | null>; hover: Store<HoverInfo | null>; densest: boolean; onDensest: () => void }) {
  const { view, state, mobile, actions } = useGraph();
  return (
    <section className="grafo-centro" aria-label={T.graph.graphLabel}>
      <ActiveChips />
      {view.vis.cut && (
        <div className="aviso-corte">
          <Notice tone="atencao">{T.graph.cut(view.vis.total, state.filters.limit)}</Notice>
        </div>
      )}
      {densest && (
        <div className="aviso-corte aviso-efemero">
          <Notice>
            {T.graph.densest}{" "}
            <button
              type="button"
              className="link"
              onClick={() => {
                onDensest();
                actions.fit();
              }}
            >
              {T.graph.seeAll}
            </button>
          </Notice>
        </div>
      )}
      <div className="palco">
        <Backdrop />
        <p id="grafo-instrucoes" className="vh">
          {T.graph.instructions}
        </p>
        <div
          ref={box}
          id="grafo-palco"
          className="grafo-cy"
          tabIndex={0}
          role="application"
          aria-roledescription={T.graph.graphRole}
          aria-label={`${T.graph.graphLabel}: ${T.ui.nodeCount(view.ids.length)}`}
          aria-describedby="grafo-instrucoes"
        />
        <Minimap />
        <Controls />
        {!mobile && <FloatingToolbar />}
        {!mobile && <HoverCard store={hover} />}
      </div>
      {!mobile && <StatusBar />}
    </section>
  );
}

// ------------------------------------------------------------------ chips dos filtros ativos

function ActiveChips() {
  const { state, idx, actions } = useGraph();
  const f = state.filters;
  const chips: { key: string; label: string; remove: () => void }[] = [];
  const list = (title: string, values: string[], label: (v: string) => string, patch: (rest: string[]) => void) => {
    if (values.includes(NONE)) chips.push({ key: `${title}:none`, label: T.graph.chip(title, T.ui.none), remove: () => patch([]) });
    else for (const v of values) chips.push({ key: `${title}:${v}`, label: T.graph.chip(title, label(v)), remove: () => patch(values.filter((x) => x !== v)) });
  };
  if (f.status.join(",") !== DEFAULT_STATUS.join(",")) {
    chips.push({ key: "status", label: T.graph.chip(T.graph.status, f.status.map(statusLabel).join(", ") || T.ui.none), remove: () => actions.setFilters({ status: [...DEFAULT_STATUS] }) });
  }
  list(T.graph.domains, f.domains, (d) => idx.domainName(d === NO_DOMAIN ? undefined : d), (domains) => actions.setFilters({ domains }));
  list(T.graph.types, f.types, typeLabel, (types) => actions.setFilters({ types }));
  list(T.graph.relations, f.rel, relationLabel, (rel) => actions.setFilters({ rel }));
  list(T.graph.tags, f.tags, (t) => `#${t}`, (tags) => actions.setFilters({ tags }));
  list(T.graph.repos, f.repos, (r) => r, (repos) => actions.setFilters({ repos }));
  if (f.levelMin > 0 || f.levelMax < 5) chips.push({ key: "nivel", label: T.graph.chip(T.graph.level, `${f.levelMin}–${f.levelMax}`), remove: () => actions.setFilters({ levelMin: 0, levelMax: 5 }) });
  if (f.prox > 0) chips.push({ key: "prox", label: T.graph.chip(T.graph.proximity, `≥ ${f.prox.toLocaleString("pt-BR")}`), remove: () => actions.setFilters({ prox: 0 }) });
  if (f.due !== null) chips.push({ key: "vence", label: T.graph.chip(T.graph.due, `${fmt(f.due)} ${T.graph.dueDays}`), remove: () => actions.setFilters({ due: null }) });
  if (f.limit !== LIMIT_DEFAULT) chips.push({ key: "limite", label: T.graph.chip(T.graph.limit, fmt(f.limit)), remove: () => actions.setFilters({ limit: LIMIT_DEFAULT }) });
  if (lensActive(f.lens) && f.band) {
    const band = lensBands(idx, f.lens).find((b) => b.id === f.band);
    chips.push({ key: "faixa", label: T.graph.chip(T.graph.lenses[f.lens][0], band?.label ?? f.band), remove: () => actions.setFilters({ band: "" }) });
  }
  if (!chips.length) return null;
  return (
    <div className="chips-filtros" role="group" aria-label={T.graph.activeFilters}>
      {chips.map((c) => (
        <button key={c.key} type="button" className="chip-ativo" aria-label={T.graph.removeChip(c.label)} title={T.graph.removeChip(c.label)} onClick={c.remove}>
          <span>{c.label}</span>
          <Icon name="fechar" />
        </button>
      ))}
      <button type="button" className="link" onClick={() => actions.clearFilters()}>
        {T.graph.clear}
      </button>
    </div>
  );
}

// ------------------------------------------------------------------ fundo e minimapa (desenhados por quadro)

function Backdrop() {
  const { engine, idx, state } = useGraph();
  const canvas = useRef<HTMLCanvasElement>(null);
  const layers = state.layers.join(",");
  useEffect(() => {
    if (!engine || !canvas.current) return;
    const el = canvas.current;
    const ls = layers ? (layers.split(",") as typeof state.layers) : [];
    const draw = () => drawBackdrop(el, engine, idx, ls);
    draw();
    const off = engine.onViewport(draw);
    const ro = new ResizeObserver(draw);
    ro.observe(el);
    return () => {
      off();
      ro.disconnect();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [engine, idx, layers]);
  return <canvas ref={canvas} className="grafo-fundo" aria-hidden="true" />;
}

function Minimap() {
  const { engine, minimap, mobile } = useGraph();
  const canvas = useRef<HTMLCanvasElement>(null);
  const toModel = useRef<((x: number, y: number) => { x: number; y: number }) | null>(null);
  useEffect(() => {
    if (!engine || !minimap || !canvas.current) return;
    const el = canvas.current;
    const draw = () => {
      toModel.current = drawMinimap(el, engine);
    };
    draw();
    return engine.onViewport(draw);
  }, [engine, minimap, mobile]);
  if (!minimap || mobile) return null;
  const go = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const p = toModel.current?.(e.clientX - r.left, e.clientY - r.top);
    if (p) engine?.centerAt(p);
  };
  return (
    <canvas
      ref={canvas}
      className="minimapa"
      tabIndex={0}
      role="img"
      aria-label={T.graph.minimapLabel}
      onPointerDown={(e) => {
        e.currentTarget.setPointerCapture(e.pointerId);
        go(e);
      }}
      onPointerMove={(e) => {
        if (e.buttons) go(e);
      }}
      onKeyDown={(e) => {
        const d = ({ ArrowRight: [-60, 0], ArrowLeft: [60, 0], ArrowUp: [0, 60], ArrowDown: [0, -60] } as Record<string, [number, number]>)[e.key];
        if (!d) return;
        e.preventDefault();
        e.stopPropagation();
        engine?.panBy(d[0], d[1]);
      }}
    />
  );
}

// ------------------------------------------------------------------ controles

function Controls() {
  const { actions, engine, mobile } = useGraph();
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!mobile || !open || !engine) return;
    const close = () => setOpen(false);
    engine.cy.on("tap", close);
    return () => { engine.cy.off("tap", close); };
  }, [engine, mobile, open]);
  const run = (action: () => void) => {
    if (mobile) setOpen(false);
    action();
  };
  const fit = (
    <button type="button" className="icone" onClick={() => run(actions.fit)} aria-label={T.graph.fit} title={T.graph.fitTitle}>
      <Icon name="ajustar" />
    </button>
  );
  const buttons = (
    <>
      <button type="button" className="icone" onClick={() => actions.zoomBy(1.25)} aria-label={T.graph.zoomIn} title={T.graph.zoomInTitle}>
        <Icon name="mais" />
      </button>
      <button type="button" className="icone" onClick={() => actions.zoomBy(0.8)} aria-label={T.graph.zoomOut} title={T.graph.zoomOutTitle}>
        <Icon name="menos" />
      </button>
      {!mobile && fit}
      <button type="button" className="icone" onClick={() => run(actions.center)} aria-label={T.graph.center} title={T.graph.centerTitle}>
        <Icon name="mira" />
      </button>
      <button type="button" className="icone" onClick={() => run(actions.reset)} aria-label={T.graph.reset} title={T.graph.resetTitle}>
        <Icon name="redefinir" />
      </button>
      {!mobile && <span className="sep" aria-hidden="true" />}
      <button type="button" className="icone" onClick={() => run(actions.relayout)} aria-label={T.graph.relayout} title={T.graph.relayoutTitle}>
        <Icon name="rede" />
      </button>
    </>
  );
  if (mobile) {
    return (
      <div className="controles compactos" role="toolbar" aria-label={T.graph.controls}>
        {fit}
        {open && buttons}
        <button type="button" className="icone" aria-expanded={open} aria-label={T.graph.moreControls} title={T.graph.moreControls} onClick={() => setOpen(!open)}>
          <Icon name={open ? "fechar" : "reticencias"} />
        </button>
      </div>
    );
  }
  return (
    <div className="controles" role="toolbar" aria-label={T.graph.controls}>
      {buttons}
    </div>
  );
}

// ------------------------------------------------------------------ barra flutuante da seleção

function FloatingToolbar() {
  const { engine, state, commands, cmdCtx } = useGraph();
  const bar = useRef<HTMLDivElement>(null);
  const sel = state.sel;
  const list = commands.filter((c) => c.toolbar && commandAvailable(c, cmdCtx));
  useEffect(() => {
    if (!engine || !sel || !bar.current) return;
    const el = bar.current;
    const place = () => {
      const b = engine.renderedBox(sel);
      const parent = el.parentElement;
      if (!b || !parent) {
        el.style.visibility = "hidden";
        return;
      }
      const w = el.offsetWidth;
      const h = el.offsetHeight;
      const pw = parent.clientWidth;
      const ph = parent.clientHeight;
      let x = (b.x1 + b.x2) / 2 - w / 2;
      let y = b.y1 - h - 10;
      if (y < 6) y = b.y2 + 10;
      x = Math.max(6, Math.min(pw - w - 6, x));
      const off = y > ph - h - 6 || b.x2 < 0 || b.x1 > pw || b.y2 < 0 || b.y1 > ph;
      el.style.visibility = off ? "hidden" : "visible";
      el.style.transform = `translate(${Math.round(x)}px, ${Math.round(y)}px)`;
    };
    place();
    const id = requestAnimationFrame(place);
    const off = engine.onViewport(place);
    return () => {
      cancelAnimationFrame(id);
      off();
    };
  }, [engine, sel, list.length]);
  if (!sel || !list.length || !engine?.has(sel)) return null;
  return (
    <div ref={bar} className="barra-flutuante" role="toolbar" aria-label={T.graph.selectionActions} style={{ visibility: "hidden" }}>
      {list.map((c) => {
        const label = commandLabel(c, cmdCtx);
        return (
          <button key={c.id} type="button" className="icone" aria-label={label} title={c.key ? `${label} (${c.key})` : label} onClick={() => c.run(cmdCtx)}>
            <Icon name={c.icon} />
          </button>
        );
      })}
    </div>
  );
}

// ------------------------------------------------------------------ cartão de hover (assina o store; não re-renderiza a tela)

function HoverCard({ store }: { store: Store<HoverInfo | null> }) {
  const info = useSyncExternalStore(store.subscribe, store.get, store.get);
  const { idx, view } = useGraph();
  if (!info) return null;
  let body: React.ReactNode = null;
  if (info.kind === "node") {
    const n = idx.nodes.get(info.id);
    const g = view.groups.get(info.id);
    if (n) {
      const st = idx.status.get(n.id) ?? "active";
      body = (
        <>
          <strong>{n.title}</strong>
          <span className="meta">
            {typeLabel(n.type)} · {statusLabel(st)} · {T.graph.hoverRelations(idx.degree.get(n.id) ?? 0)}
          </span>
          {n.summary && <span className="resumo">{n.summary}</span>}
        </>
      );
    } else if (g) {
      body = (
        <>
          <strong>{g.label}</strong>
          <span className="meta">{T.graph.groupSummary(g.members.length)}</span>
        </>
      );
    }
  } else {
    const e = idx.edges.get(info.id);
    const agg = view.edges.find((x) => x.id === info.id)?.aggregated;
    if (e) {
      body = (
        <>
          <strong>
            {idx.nodes.get(e.from)?.title ?? e.from} → {relationLabel(e.type)} → {idx.nodes.get(e.to)?.title ?? e.to}
          </strong>
          {e.description && <span className="resumo">{e.description}</span>}
        </>
      );
    } else if (agg) {
      body = <span className="meta">{T.graph.aggregatedSummary(agg.real.length)}</span>;
    }
  }
  if (!body) return null;
  return (
    <div className="cartao-hover" role="tooltip" style={{ transform: `translate(${Math.round(info.x + 14)}px, ${Math.round(info.y + 14)}px)` }}>
      {body}
    </div>
  );
}

// ------------------------------------------------------------------ barra de status

function StatusBar() {
  const { state, idx, view, impact, path, search, changes, actions } = useGraph();
  const mode = activeMode(state, (id) => idx.nodes.has(id));
  const domains = new Set(view.ids.map((id) => idx.nodes.get(id)?.domain).filter(Boolean)).size;
  const parts: string[] = [T.graph.statusView(domains, view.ids.length, view.realEdges.length)];
  const sel = idx.nodes.get(state.sel) ?? null;
  if (sel) parts.push(T.graph.statusSelected(sel.title));
  else if (view.groups.has(state.sel)) parts.push(T.graph.statusSelected(view.groups.get(state.sel)!.label));
  if (impact) parts.push(T.graph.statusImpact(impact.nodes.size, impact.depth));
  if (state.mode === "caminho" && state.to) parts.push(path?.kind ? T.graph.statusPath(path.steps.length) : T.graph.statusNoPath);
  if (search.term && search.hits.length) parts.push(T.graph.statusSearch(search.hits.length));
  if (changes && !changes.loading) parts.push(changes.marks.size ? T.graph.statusChanges(changes.marks.size) : T.graph.changesNone);
  if (view.groups.size) parts.push(T.graph.statusGroups(view.groups.size));
  return (
    <footer className="barra-status" aria-label={T.graph.statusBar}>
      <span className="modo-ativo">
        <span className="ponto" aria-hidden="true" />
        {T.graph.statusMode(T.graph.modes[mode])}
      </span>
      <span className="resumo-status" aria-live="polite">
        {parts.join(" · ")}
      </span>
      <span className="dica">{T.graph.statusHint}</span>
      {state.mode !== "foco" && (
        <button type="button" className="link" onClick={() => actions.exitMode()}>
          {T.graph.exit}
        </button>
      )}
    </footer>
  );
}
