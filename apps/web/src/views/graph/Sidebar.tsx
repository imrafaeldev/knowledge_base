// Barra lateral do grafo (folha Explorar no celular): modos de exploração, canvases, trilhas, visão (lente, cor,
// layout, traçado, agrupamento, camadas, minimapa, movimento, repulsão), filtros com contagem facetada e legenda.
import { type ReactNode, useState } from "react";
import { FilterChips, type FilterOption, Sheet } from "../../components/ui";
import { Icon } from "../../components/Icon";
import { fmt, relationLabel, statusLabel, T, typeLabel } from "../../i18n";
import { closeSheet } from "../../layers";
import { href } from "../../router";
import { domainColor, STATUS_VAR, typeColor } from "../../theme";
import { activeMode, EXPLORATION_MODES, MODE_ICON } from "./commands";
import { useGraph } from "./context";
import { CATEGORIES, CATEGORY, CATEGORY_TOKEN, GROUP_MODES, LENSES, type LensId, lensActive, lensBands, NO_DOMAIN, STATUSES, canonicalTag } from "./model";
import { EDGE_STYLES, LAYOUTS, PANEL_LIMITS, readPref, updateState, usePref, writePref } from "./state";

/** Valor que não casa com nada: "nenhum" numa faceta em que a lista vazia significa "todos". */
export const NONE = "__nenhum__";
const TASK_PREFIXES = ["tarefa-", "task-"];
const taskOf = (tag: string) => TASK_PREFIXES.find((p) => tag.startsWith(p));

export function Sidebar() {
  const { mobile, panels, actions } = useGraph();
  const body = <SidebarBody />;
  return (
    <Sheet
      id="filters"
      title={T.graph.explore}
      desktop={
        panels.sideCollapsed ? null : (
          <aside className="grafo-lateral" aria-label={T.graph.sideLabel}>
            {body}
            <ResizeHandle
              label={T.graph.resizeSide}
              value={panels.side}
              limits={PANEL_LIMITS.side}
              side="right"
              onChange={(v) => actions.setPanels({ side: v })}
            />
          </aside>
        )
      }
      footer={
        mobile ? (
          <button type="button" className="primario" onClick={() => closeSheet()}>
            {T.graph.showGraph}
          </button>
        ) : undefined
      }
    >
      {body}
    </Sheet>
  );
}

/** Alça de redimensionar painel: arrastar ou setas (±16 px), Home e End. */
export function ResizeHandle({
  label,
  value,
  limits,
  side,
  onChange,
}: {
  label: string;
  value: number;
  limits: readonly [number, number];
  side: "left" | "right";
  onChange: (v: number) => void;
}) {
  const clamp = (v: number) => Math.round(Math.min(limits[1], Math.max(limits[0], v)));
  return (
    <div
      className={`alca alca-${side}`}
      role="separator"
      aria-orientation="vertical"
      aria-label={label}
      aria-valuemin={limits[0]}
      aria-valuemax={limits[1]}
      aria-valuenow={value}
      tabIndex={0}
      onPointerDown={(e) => {
        e.preventDefault();
        const start = e.clientX;
        const w0 = value;
        const el = e.currentTarget;
        el.setPointerCapture(e.pointerId);
        const move = (ev: PointerEvent) => onChange(clamp(w0 + (side === "right" ? ev.clientX - start : start - ev.clientX)));
        const up = () => {
          el.removeEventListener("pointermove", move);
          el.removeEventListener("pointerup", up);
          el.removeEventListener("pointercancel", up);
        };
        el.addEventListener("pointermove", move);
        el.addEventListener("pointerup", up);
        el.addEventListener("pointercancel", up);
      }}
      onKeyDown={(e) => {
        const grow = side === "right" ? 1 : -1;
        const d = e.key === "ArrowRight" ? 16 * grow : e.key === "ArrowLeft" ? -16 * grow : 0;
        if (d) onChange(clamp(value + d));
        else if (e.key === "Home") onChange(limits[0]);
        else if (e.key === "End") onChange(limits[1]);
        else return;
        e.preventDefault();
      }}
    />
  );
}

/** Seção recolhível que lembra se estava aberta. */
function Section({ id, title, summary, children, open: initial = false, hidden = false }: { id: string; title: ReactNode; summary?: ReactNode; children: ReactNode; open?: boolean; hidden?: boolean }) {
  const [prefs] = usePref<Record<string, boolean>>("secoes-filtros", {});
  if (hidden) return null;
  return (
    <details
      className="sec"
      id={`sec-${id}`}
      open={prefs[id] ?? initial}
      onToggle={(e) => {
        const open = (e.currentTarget as HTMLDetailsElement).open;
        const cur = readPref<Record<string, boolean>>("secoes-filtros", {});
        if (cur[id] !== open) writePref("secoes-filtros", { ...cur, [id]: open });
      }}
    >
      <summary>
        {title} {summary !== undefined && <span className="resumo-sec">{summary}</span>}
      </summary>
      {children}
    </details>
  );
}

function SidebarBody() {
  return (
    <div className="lateral-corpo">
      <Modes />
      <Canvases />
      <Trails />
      <ViewSection />
      <Filters />
      <Legend />
    </div>
  );
}

function Modes() {
  const { state, idx, actions } = useGraph();
  const active = activeMode(state, (id) => idx.nodes.has(id));
  return (
    <div className="bloco">
      <h2 id="t-modos">{T.graph.modesTitle}</h2>
      <nav className="modos" aria-labelledby="t-modos">
        {EXPLORATION_MODES.map((m) => (
          <button key={m} type="button" aria-current={active === m ? "true" : undefined} onClick={() => actions.setMode(m)}>
            <Icon name={MODE_ICON[m]} />
            <span>{T.graph.modes[m]}</span>
          </button>
        ))}
      </nav>
    </div>
  );
}

function Canvases() {
  const { canvases, canvasNodes, state, actions } = useGraph();
  const [q, setQ] = useState("");
  const [onlySel, setOnlySel] = useState(false);
  if (!canvases.length) return null;
  const term = q.trim().toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "");
  const list = canvases.filter((c) => {
    if (onlySel && !(state.sel && canvasNodes(c).includes(state.sel))) return false;
    if (!term) return true;
    return [c.titulo, c.descricao ?? "", ...c.tags].join(" ").toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").includes(term);
  });
  return (
    <Section id="canvases" title={T.graph.canvases} summary={fmt(canvases.length)} open>
      <input className="filtro-texto" type="search" value={q} onChange={(e) => setQ(e.target.value)} placeholder={T.graph.canvasSearch} aria-label={T.graph.canvasSearchLabel} />
      <label className="linha-ctl">
        <span>{T.graph.onlySelected}</span>
        <input className="switch" type="checkbox" role="switch" checked={onlySel} onChange={(e) => setOnlySel(e.target.checked)} />
      </label>
      {list.length ? (
        <ul className="canvases-lista" aria-label={T.graph.canvasList}>
          {list.map((c) => (
            <li key={c.id}>
              <button type="button" className={`canvas-item ${state.canvas === c.id ? "ativo" : ""}`} aria-current={state.canvas === c.id ? "true" : undefined} onClick={() => actions.openCanvas(c.id)}>
                <Icon name="documento" />
                <span className="tit">{c.titulo}</span>
                <small>{T.graph.canvasNodes(canvasNodes(c).length)}</small>
                {c.estado === "desatualizado" && <span className="selo suspeito">{T.graph.outdated}</span>}
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="vazio">{T.graph.canvasEmpty}</p>
      )}
    </Section>
  );
}

function Trails() {
  const { canvases, actions, idx } = useGraph();
  const trails = canvases.filter((c) => c.trilha);
  if (!trails.length) return null;
  return (
    <Section id="trilhas" title={T.graph.trails} summary={fmt(trails.length)}>
      <ul className="canvases-lista" aria-label={T.graph.trailsList}>
        {trails.map((c) => {
          const t = c.trilha as { dominio?: string; publico?: string; passos?: number | unknown[]; minutos?: number };
          const steps = Array.isArray(t.passos) ? t.passos.length : Number(t.passos ?? 0);
          const p = readPref<{ step: number; seen: number[] }>(`trilha:${c.id}`, { step: 1, seen: [] });
          return (
            <li key={c.id}>
              <button type="button" className="canvas-item trilha-entrada" onClick={() => actions.openTrail(c.id, 1)}>
                <strong>{c.titulo}</strong>
                <small>{T.graph.trailMeta(t.dominio ? idx.domainName(t.dominio) : T.graph.noDomainLower, t.publico ?? "", steps, t.minutos ?? 0, c.estado === "desatualizado")}</small>
              </button>
              <button type="button" className="link trilha-continuar" onClick={() => actions.openTrail(c.id, p.step || 1, true)}>
                {T.graph.trailContinue(p.step || 1)}
              </button>
            </li>
          );
        })}
      </ul>
    </Section>
  );
}

function ViewSection() {
  const { state, actions, edgeStyle, reducedMotion, minimap } = useGraph();
  const lens = state.filters.lens;
  return (
    <Section id="visao" title={T.graph.view} open>
      <div className="linha-ctl">
        <label htmlFor="g-lente">{T.graph.lens}</label>
        <select id="g-lente" value={lens} aria-describedby="g-dica-lente" onChange={(e) => actions.setLens(e.target.value as LensId)}>
          {LENSES.map((l) => (
            <option key={l} value={l}>
              {T.graph.lenses[l][0]}
            </option>
          ))}
        </select>
      </div>
      <p id="g-dica-lente" className="dica-lente">
        {T.graph.lenses[lens][1]}
      </p>
      <div className="linha-ctl">
        <span id="g-cor">{T.graph.colorBy}</span>
        <div className="segmentado" role="radiogroup" aria-labelledby="g-cor">
          {(["tipo", "dominio"] as const).map((c) => (
            <label key={c}>
              <input type="radio" name="g-cor" value={c} checked={state.color === c} disabled={lensActive(lens)} onChange={() => actions.toggleColor()} />
              {c === "tipo" ? T.graph.colorType : T.graph.colorDomain}
            </label>
          ))}
        </div>
      </div>
      <div className="linha-ctl">
        <label htmlFor="g-layout">{T.graph.layout}</label>
        <select id="g-layout" value={state.layout} onChange={(e) => actions.setLayout(e.target.value as (typeof LAYOUTS)[number])}>
          {LAYOUTS.map((l) => (
            <option key={l} value={l}>
              {T.graph.layouts[l]}
            </option>
          ))}
        </select>
      </div>
      <div className="linha-ctl">
        <label htmlFor="g-arestas">{T.graph.edgeStyle}</label>
        <select id="g-arestas" value={edgeStyle} onChange={(e) => actions.setEdgeStyle(e.target.value as (typeof EDGE_STYLES)[number])}>
          {EDGE_STYLES.map((s) => (
            <option key={s} value={s}>
              {T.graph.edgeStyles[s]}
            </option>
          ))}
        </select>
      </div>
      <div className="linha-ctl">
        <label htmlFor="g-grupo">{T.graph.groupBy}</label>
        <select
          id="g-grupo"
          value={state.group}
          onChange={(e) =>
            updateState((s) => {
              s.group = e.target.value as (typeof GROUP_MODES)[number];
              s.collapsedGroups = [];
            })
          }
        >
          {GROUP_MODES.map((m) => (
            <option key={m} value={m}>
              {T.graph.groupModes[m]}
            </option>
          ))}
        </select>
      </div>
      <Switch label={T.graph.regions} checked={state.layers.includes("regioes")} onChange={() => actions.toggleRegions()} />
      <Switch
        label={T.graph.grid}
        checked={state.layers.includes("grade")}
        onChange={(on) =>
          updateState((s) => {
            s.layers = on ? [...s.layers.filter((l) => l !== "grade"), "grade"] : s.layers.filter((l) => l !== "grade");
          })
        }
      />
      <Switch label={T.graph.minimap} checked={minimap} onChange={(on) => actions.setMinimap(on)} />
      <Switch label={T.graph.reduceMotion} checked={reducedMotion} onChange={(on) => actions.setReducedMotion(on)} />
      <details className="sec sub">
        <summary>{T.graph.layoutTuning}</summary>
        <Range label={T.graph.repulsion} min={0.5} max={3} value={state.rep} onChange={(v) => setRep("rep", v)} />
        <Range label={T.graph.repulsionInter} min={1} max={3} value={state.repInter} onChange={(v) => setRep("repInter", v)} />
      </details>
    </Section>
  );
}

function setRep(key: "rep" | "repInter", v: number) {
  updateState((s) => {
    s[key] = Math.round(v * 10) / 10;
  });
}

function Switch({ label, checked, onChange }: { label: string; checked: boolean; onChange: (on: boolean) => void }) {
  return (
    <label className="linha-ctl">
      <span>{label}</span>
      <input className="switch" type="checkbox" role="switch" checked={checked} onChange={(e) => onChange(e.target.checked)} />
    </label>
  );
}

function Range({ label, min, max, value, onChange }: { label: string; min: number; max: number; value: number; onChange: (v: number) => void }) {
  const [draft, setDraft] = useState<number | null>(null);
  const v = draft ?? value;
  return (
    <div className="campo-num bloco-range">
      <label>
        {label} <output>{T.graph.factor(v)}</output>
        <input
          type="range"
          min={min}
          max={max}
          step={0.1}
          value={v}
          onChange={(e) => setDraft(+e.target.value)}
          onPointerUp={() => {
            if (draft !== null) onChange(draft);
            setDraft(null);
          }}
          onKeyUp={() => {
            if (draft !== null) onChange(draft);
            setDraft(null);
          }}
        />
      </label>
    </div>
  );
}

// ------------------------------------------------------------------ filtros

/** Facetas em que a lista vazia quer dizer "todos": os chips mostram todos ligados e "nenhum" usa o valor que não casa. */
function facetSelection(list: string[], options: FilterOption[]) {
  if (list.includes(NONE)) return [];
  return list.length ? list : options.map((o) => o.id);
}

function facetChange(next: string[], options: FilterOption[]): string[] {
  if (!next.length) return [NONE];
  return next.length === options.length ? [] : next;
}

function TextFilteredChips({
  label,
  options,
  selected,
  onChange,
  placeholder,
  aria,
  feminine,
  extra,
}: {
  label: string;
  options: FilterOption[];
  selected: string[];
  onChange: (next: string[]) => void;
  placeholder: string;
  aria: string;
  feminine?: boolean;
  extra?: ReactNode;
}) {
  const [q, setQ] = useState("");
  const term = q.trim().toLowerCase();
  const shown = term ? options.filter((o) => o.label.toLowerCase().includes(term) || selected.includes(o.id)) : options;
  return (
    <>
      {options.length > 8 && <input className="filtro-texto" type="search" value={q} onChange={(e) => setQ(e.target.value)} placeholder={placeholder} aria-label={aria} />}
      <FilterChips label={label} options={shown} selected={selected.filter((s) => shown.some((o) => o.id === s))} onChange={(next) => onChange([...selected.filter((s) => !shown.some((o) => o.id === s)), ...next])} feminine={feminine} />
      {extra}
    </>
  );
}

function Filters() {
  const { state, facets, idx, actions, project } = useGraph();
  const f = state.filters;
  const allTags = [...idx.tagFreq.keys()].sort();
  const taskTags = allTags.filter((t) => taskOf(t));
  const plainTags = allTags.filter((t) => !taskOf(t));
  const statusOpts: FilterOption[] = STATUSES.map((s) => ({ id: s, label: statusLabel(s), count: facets.status[s] ?? 0, color: STATUS_VAR[s] }));
  const domainOpts: FilterOption[] = [...idx.domains, NO_DOMAIN]
    .filter((d) => d !== NO_DOMAIN || idx.graph.nodes.some((n) => !n.domain))
    .map((d) => ({ id: d, label: idx.domainName(d === NO_DOMAIN ? undefined : d), count: facets.domains[d] ?? 0, color: domainColor(idx.domains, d === NO_DOMAIN ? undefined : d) }));
  const types = [...new Set([...idx.schema.nodeTypes, ...idx.graph.nodes.map((n) => n.type)])].filter((t) => idx.graph.nodes.some((n) => n.type === t));
  const typeOpts: FilterOption[] = types.map((t) => ({ id: t, label: typeLabel(t), count: facets.types[t] ?? 0, color: typeColor(t) }));
  const rels = [...new Set([...idx.schema.relationTypes, ...idx.graph.edges.map((e) => e.type)])].filter((t) => idx.graph.edges.some((e) => e.type === t));
  const relOpts: FilterOption[] = rels.map((r) => ({ id: r, label: relationLabel(r), count: facets.rel[r] ?? 0, color: `var(${CATEGORY_TOKEN[CATEGORY[r] ?? "contextual"]})` }));
  const tagOpts: FilterOption[] = plainTags.map((t) => ({ id: t, label: `#${t}`, count: facets.tags[t] ?? 0 }));
  const taskOpts: FilterOption[] = taskTags.map((t) => ({ id: t, label: t.slice(taskOf(t)!.length), count: facets.tags[t] ?? 0 }));
  const repos = [...new Set([...idx.reposOf.values()].flat())].sort();
  const repoOpts: FilterOption[] = repos.map((r) => ({ id: r, label: r, count: facets.repos[r] ?? 0 }));
  const selTasks = taskTags.filter((t) => f.tags.some((x) => canonicalTag(x) === canonicalTag(t)));
  const selTags = f.tags.filter((t) => !taskOf(t));
  const dirty =
    f.status.join(",") !== "active,expired,suspect" ||
    f.types.length + f.rel.length + f.tags.length + f.repos.length + f.domains.length > 0 ||
    f.levelMin > 0 ||
    f.levelMax < 5 ||
    f.prox > 0 ||
    f.due !== null ||
    f.limit !== 600 ||
    !!f.band;
  const summary = (list: string[], total: number) => (list.length && !list.includes(NONE) ? `${fmt(list.length)}/${fmt(total)}` : list.includes(NONE) ? "0" : "");
  const singleTask = selTasks.length === 1 ? selTasks[0].slice(taskOf(selTasks[0])!.length) : "";
  return (
    <>
      <div className="cab-filtros">
        <h2>{T.graph.filters}</h2>
        {dirty && (
          <button type="button" className="link" onClick={() => actions.clearFilters()}>
            {T.graph.clear}
          </button>
        )}
      </div>
      <Section id="status" title={T.graph.status} summary={`${fmt(f.status.length)}/${fmt(STATUSES.length)}`} open>
        <FilterChips label={T.graph.status} options={statusOpts} selected={f.status} onChange={(next) => actions.setFilters({ status: next })} />
      </Section>
      <Section id="dominios" title={T.graph.domains} summary={summary(f.domains, domainOpts.length)} open>
        <FilterChips label={T.graph.domains} options={domainOpts} selected={facetSelection(f.domains, domainOpts)} onChange={(next) => actions.setFilters({ domains: facetChange(next, domainOpts) })} />
      </Section>
      <Section id="tipos" title={T.graph.types} summary={summary(f.types, typeOpts.length)}>
        <FilterChips label={T.graph.types} options={typeOpts} selected={facetSelection(f.types, typeOpts)} onChange={(next) => actions.setFilters({ types: facetChange(next, typeOpts) })} />
      </Section>
      <Section id="rel" title={T.graph.relations} summary={summary(f.rel, relOpts.length)}>
        <FilterChips label={T.graph.relations} options={relOpts} selected={facetSelection(f.rel, relOpts)} onChange={(next) => actions.setFilters({ rel: facetChange(next, relOpts) })} feminine />
      </Section>
      <Section id="tarefas" title={T.graph.tasks} summary={selTasks.length ? fmt(selTasks.length) : ""} hidden={!taskOpts.length}>
        <TextFilteredChips
          label={T.graph.tasks}
          options={taskOpts}
          selected={selTasks}
          onChange={(next) => actions.setFilters({ tags: [...selTags, ...next] })}
          placeholder={T.graph.filterTasks}
          aria={T.graph.filterTasksLabel}
          feminine
          extra={
            singleTask ? (
              <a className="link-pagina-tarefa" href={href(project, "tasks", singleTask)}>
                {T.graph.taskPage}
              </a>
            ) : null
          }
        />
      </Section>
      <Section id="tags" title={T.graph.tags} summary={selTags.length ? fmt(selTags.length) : ""} hidden={!tagOpts.length}>
        <TextFilteredChips
          label={T.graph.tags}
          options={tagOpts}
          selected={selTags}
          onChange={(next) => actions.setFilters({ tags: [...selTasks, ...next] })}
          placeholder={T.graph.filterTags}
          aria={T.graph.filterTagsLabel}
          feminine
        />
      </Section>
      <Section id="repos" title={T.graph.repos} summary={f.repos.length ? fmt(f.repos.length) : ""} hidden={!repoOpts.length}>
        <TextFilteredChips
          label={T.graph.repos}
          options={repoOpts}
          selected={f.repos}
          onChange={(next) => actions.setFilters({ repos: next })}
          placeholder={T.graph.filterRepos}
          aria={T.graph.filterReposLabel}
        />
      </Section>
      <Section id="outros" title={T.graph.levelGroup}>
        <div className="campo-num">
          <label>
            {T.graph.level}{" "}
            <input type="number" min={0} max={5} value={f.levelMin} onChange={(e) => actions.setFilters({ levelMin: Math.max(0, Math.min(5, +e.target.value || 0)) })} />
          </label>
          <label>
            {T.graph.levelTo}{" "}
            <input type="number" min={0} max={5} value={f.levelMax} onChange={(e) => actions.setFilters({ levelMax: Math.max(0, Math.min(5, e.target.value === "" ? 5 : +e.target.value)) })} />
          </label>
        </div>
        <div className="campo-num bloco-range">
          <label>
            {T.graph.proximity} <output>{f.prox.toLocaleString("pt-BR")}</output>
            <input type="range" min={0} max={1} step={0.05} value={f.prox} onChange={(e) => actions.setFilters({ prox: +e.target.value })} />
          </label>
        </div>
        <div className="campo-num">
          <label>
            {T.graph.due}{" "}
            <input type="number" min={0} placeholder="—" value={f.due ?? ""} onChange={(e) => actions.setFilters({ due: e.target.value === "" ? null : Math.max(0, +e.target.value) })} />{" "}
            {T.graph.dueDays}
          </label>
        </div>
        <div className="campo-num">
          <label>
            {T.graph.limit} <input type="number" min={10} step={10} value={f.limit} onChange={(e) => actions.setFilters({ limit: Math.max(10, +e.target.value || 600) })} />
          </label>
        </div>
      </Section>
    </>
  );
}

// ------------------------------------------------------------------ legenda (dinâmica e clicável)

function Legend() {
  const { state, idx, facets, actions } = useGraph();
  const f = state.filters;
  const lens = f.lens;
  let items: { id: string; label: string; color: string; count: number; on: boolean; toggle: () => void }[];
  if (lensActive(lens)) {
    items = lensBands(idx, lens).map((b) => ({
      id: b.id,
      label: b.label,
      color: `var(${b.token})`,
      count: facets.band[b.id] ?? 0,
      on: f.band === b.id,
      toggle: () => actions.setFilters({ band: f.band === b.id ? "" : b.id }),
    }));
  } else if (state.color === "dominio") {
    items = [...idx.domains, NO_DOMAIN].map((d) => ({
      id: d,
      label: idx.domainName(d === NO_DOMAIN ? undefined : d),
      color: domainColor(idx.domains, d === NO_DOMAIN ? undefined : d),
      count: facets.domains[d] ?? 0,
      on: f.domains.length === 1 && f.domains[0] === d,
      toggle: () => actions.setFilters({ domains: f.domains.length === 1 && f.domains[0] === d ? [] : [d] }),
    }));
  } else {
    items = lensBands(idx, "tipo").map((b) => ({
      id: b.id,
      label: b.label,
      color: `var(${b.token})`,
      count: facets.types[b.id] ?? 0,
      on: f.types.length === 1 && f.types[0] === b.id,
      toggle: () => actions.setFilters({ types: f.types.length === 1 && f.types[0] === b.id ? [] : [b.id] }),
    }));
  }
  const note = T.graph.lensNote[lens];
  return (
    <Section id="legenda" title={T.graph.legend}>
      <section className="legenda" aria-label={T.graph.legend}>
        <h3>{lensActive(lens) ? T.graph.lenses[lens][0] : state.color === "dominio" ? T.graph.domains : T.graph.types}</h3>
        <ul className="legenda-faixas">
          {items.map((it) => (
            <li key={it.id}>
              <button type="button" aria-pressed={it.on} title={it.on ? T.graph.legendBandAll : T.graph.legendBand(it.label)} onClick={it.toggle} disabled={!it.count && !it.on}>
                <span className="amostra" style={{ background: it.color }} aria-hidden="true" />
                <span className="rot">{it.label}</span>
                <span className="n">{fmt(it.count)}</span>
              </button>
            </li>
          ))}
        </ul>
        {note && <p className="dica-lente">{note}</p>}
        <h3>{T.graph.legendNodes}</h3>
        <p className="dica-lente">{T.graph.legendBorder}</p>
        <p className="dica-lente">{T.graph.legendSize}</p>
        <p className="dica-lente">{T.graph.legendBadge}</p>
        <h3>{T.graph.legendEdges}</h3>
        <ul className="legenda-cats">
          {CATEGORIES.map((c) => (
            <li key={c}>
              <span className="linha" style={{ background: `var(${CATEGORY_TOKEN[c]})` }} aria-hidden="true" />
              {T.graph.categories[c]}
            </li>
          ))}
        </ul>
        <h3>{T.graph.legendStates}</h3>
        <ul className="legenda-cats">
          {(["selection", "out", "in", "search", "impact", "path", "canvas", "forced"] as const).map((s) => (
            <li key={s}>
              <span className="halo" style={{ background: `var(${STATE_TOKEN[s]})` }} aria-hidden="true" />
              {T.graph.states[s]}
            </li>
          ))}
        </ul>
      </section>
    </Section>
  );
}

const STATE_TOKEN: Record<string, string> = {
  selection: "--est-selecao",
  out: "--est-saida",
  in: "--est-entrada",
  search: "--est-busca",
  impact: "--est-impacto",
  path: "--est-caminho",
  canvas: "--est-canvas",
  forced: "--violeta",
};
