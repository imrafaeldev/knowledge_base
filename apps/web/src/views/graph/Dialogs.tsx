// Diálogos da tela do grafo: paleta (Ctrl+K: nós pela busca do servidor, canvases, recentes e, com ">", ações, modos,
// layouts e lentes do registro único de comandos), ajuda de atalhos e gestos (gerada do mesmo registro) e o menu do
// nó (tocar e segurar no celular).
import { type ReactNode, useEffect, useMemo, useRef, useState } from "react";
import { api } from "../../api";
import { Icon, type IconName } from "../../components/Icon";
import { useQuery } from "../../data";
import { T, typeLabel } from "../../i18n";
import { openSheet, useLayer } from "../../layers";
import { commandAvailable, commandLabel } from "./commands";
import { useGraph } from "./context";
import { hiddenReason } from "./model";
import { readPref, writePref } from "./state";

export interface PaletteRequest {
  /** só nós (escolher o alvo de um modo) */
  nodesOnly?: boolean;
  title?: string;
  onPick?: (id: string) => void;
}

const fold = (s: string) =>
  s
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase();

/** `<dialog>` modal com Voltar do aparelho (useLayer), Escape e clique no fundo fechando. */
function Modal({ id, className, label, onClose, children }: { id: string; className: string; label: string; onClose: () => void; children: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useLayer(id, true, onClose);
  useEffect(() => {
    const d = ref.current;
    if (d && !d.open) d.showModal();
  }, []);
  return (
    <dialog
      ref={ref}
      className={`dialogo-grafo ${className}`}
      aria-label={label}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
      onClick={(e) => {
        if (e.target === ref.current) onClose();
      }}
    >
      {children}
    </dialog>
  );
}

// ------------------------------------------------------------------ paleta

interface Item {
  key: string;
  group: string;
  label: string;
  hint?: string;
  icon: IconName;
  run: () => void;
  recent?: { kind: "no" | "canvas" | "cmd"; id: string };
}

type Recent = { kind: "no" | "canvas" | "cmd"; id: string };
const RECENTS = "paleta-recentes";

export function Palette({ request, onClose }: { request: PaletteRequest; onClose: () => void }) {
  const { project, idx, view, state, canvases, commands, cmdCtx, actions, resolve, mobile } = useGraph();
  const [q, setQ] = useState("");
  const [active, setActive] = useState(0);
  const input = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const box = useRef<HTMLDivElement>(null);
  const commandMode = !request.nodesOnly && q.startsWith(">");
  const term = (commandMode ? q.slice(1) : q).trim();
  const search = useQuery(!commandMode && term.length >= 2 ? ["search", project, term, "paleta"] : null, () => api.search(project, term, 20));

  useEffect(() => input.current?.focus(), []);
  // no celular a paleta sobe com o teclado virtual (visualViewport)
  useEffect(() => {
    const vv = window.visualViewport;
    if (!vv || !mobile) return;
    const fit = () => {
      const el = box.current?.closest("dialog") as HTMLElement | null;
      if (!el) return;
      el.style.top = `${vv.offsetTop + 8}px`;
      el.style.maxHeight = `${vv.height - 16}px`;
    };
    fit();
    vv.addEventListener("resize", fit);
    vv.addEventListener("scroll", fit);
    return () => {
      vv.removeEventListener("resize", fit);
      vv.removeEventListener("scroll", fit);
    };
  }, [mobile]);

  const close = onClose;
  const remember = (r: Recent) => {
    const cur = readPref<Recent[]>(RECENTS, []).filter((x) => !(x.kind === r.kind && x.id === r.id));
    writePref(RECENTS, [r, ...cur].slice(0, 8));
  };
  const why = (id: string) => {
    if (!idx.nodes.has(id)) return T.graph.hiddenWhy.missing;
    const r = hiddenReason(idx, view, state.filters, id);
    if (!r) return undefined;
    if (r.kind === "hub") return T.graph.hiddenWhy.hub(idx.nodes.get(r.id ?? "")?.title ?? r.id ?? "");
    if (r.kind === "group") return T.graph.hiddenWhy.group(view.groups.get(r.id ?? "")?.label ?? r.id ?? "");
    return T.graph.hiddenWhy[r.kind];
  };
  const nodeItem = (id: string, group: string): Item | null => {
    const n = idx.nodes.get(id);
    if (!n) return null;
    const reason = why(id);
    return {
      key: `no:${id}:${group}`,
      group,
      label: n.title,
      hint: [typeLabel(n.type), reason].filter(Boolean).join(" · "),
      icon: "mira",
      recent: { kind: "no", id },
      run: () => (request.onPick ? request.onPick(id) : actions.select(id)),
    };
  };
  const canvasItem = (id: string, group: string): Item | null => {
    const c = canvases.find((x) => x.id === id);
    if (!c) return null;
    return { key: `canvas:${id}:${group}`, group, label: c.titulo, hint: c.descricao, icon: "documento", recent: { kind: "canvas", id }, run: () => actions.openCanvas(id) };
  };
  const commandItems = (filter: string): Item[] =>
    commands
      .filter((c) => !c.hidden && commandAvailable(c, cmdCtx) && (!filter || fold(commandLabel(c, cmdCtx)).includes(fold(filter))))
      .map((c) => ({
        key: `cmd:${c.id}`,
        group: T.graph.paletteGroups[c.section],
        label: commandLabel(c, cmdCtx),
        hint: c.key,
        icon: c.icon,
        recent: { kind: "cmd" as const, id: c.id },
        run: () => c.run(cmdCtx),
      }));

  const items = useMemo<Item[]>(() => {
    if (commandMode) {
      const order = ["acao", "modo", "layout"].map((s) => T.graph.paletteGroups[s]);
      return commandItems(term).sort((a, b) => order.indexOf(a.group) - order.indexOf(b.group));
    }
    const out: Item[] = [];
    if (!term) {
      for (const r of readPref<Recent[]>(RECENTS, [])) {
        if (request.nodesOnly && r.kind !== "no") continue;
        const it =
          r.kind === "no"
            ? nodeItem(r.id, T.graph.paletteGroups.recentes)
            : r.kind === "canvas"
              ? canvasItem(r.id, T.graph.paletteGroups.recentes)
              : (() => {
                  const c = commands.find((x) => x.id === r.id);
                  return c && commandAvailable(c, cmdCtx)
                    ? { key: `cmd:${c.id}:r`, group: T.graph.paletteGroups.recentes, label: commandLabel(c, cmdCtx), hint: c.key, icon: c.icon, recent: r, run: () => c.run(cmdCtx) }
                    : null;
                })();
        if (it) out.push(it);
      }
      if (state.sel && idx.nodes.has(state.sel) && !request.nodesOnly) {
        const it = nodeItem(state.sel, T.graph.paletteGroups.nos);
        if (it) out.push(it);
      }
      return out;
    }
    const seen = new Set<string>();
    for (const h of search.data ?? []) {
      if (h.nature === "canvas") continue;
      const id = resolve(h.id);
      if (seen.has(id)) continue;
      seen.add(id);
      const it = nodeItem(id, T.graph.paletteGroups.nos);
      if (it) out.push(it);
    }
    if (!request.nodesOnly) {
      const f = fold(term);
      for (const c of canvases) {
        if (fold(`${c.titulo} ${c.descricao ?? ""} ${c.tags.join(" ")}`).includes(f)) {
          const it = canvasItem(c.id, T.graph.paletteGroups.canvases);
          if (it) out.push(it);
        }
      }
    }
    return out;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [commandMode, term, search.data, request.nodesOnly, canvases, commands, cmdCtx, idx, view, state.sel, state.filters]);

  useEffect(() => setActive(0), [q]);
  useEffect(() => {
    list.current?.querySelector(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const choose = (it: Item) => {
    if (it.recent) remember(it.recent);
    close();
    requestAnimationFrame(() => it.run());
  };
  let lastGroup = "";
  return (
    <Modal id="paleta" className="paleta" label={request.title ?? T.graph.palette} onClose={close}>
      <div ref={box} className="paleta-corpo">
        {request.title && <p className="paleta-titulo">{request.title}</p>}
        <div className="paleta-entrada">
          <Icon name={commandMode ? "comando" : "lupa"} />
          <input
            ref={input}
            type="text"
            role="combobox"
            aria-expanded="true"
            aria-controls="paleta-lista"
            aria-activedescendant={items[active] ? `paleta-op-${active}` : undefined}
            aria-label={T.graph.paletteInput}
            placeholder={request.nodesOnly ? T.graph.paletteNodePlaceholder : T.graph.palettePlaceholder}
            value={q}
            autoComplete="off"
            spellCheck={false}
            onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setActive((a) => Math.min(items.length - 1, a + 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setActive((a) => Math.max(0, a - 1));
              } else if (e.key === "Enter") {
                e.preventDefault();
                if (items[active]) choose(items[active]);
              }
            }}
          />
          {mobile && (
            <button type="button" className="fantasma" onClick={close}>
              {T.graph.cancel}
            </button>
          )}
        </div>
        <ul ref={list} id="paleta-lista" className="paleta-lista" role="listbox" aria-label={T.graph.paletteResults}>
          {search.loading && !commandMode && term.length >= 2 && !items.length && <li className="muted">{T.graph.searching}</li>}
          {search.error && !commandMode && <li className="erro">{search.error.message}</li>}
          {!items.length && !search.loading && (term || commandMode) && <li className="muted">{T.graph.paletteEmpty}</li>}
          {items.map((it, i) => {
            const head = it.group !== lastGroup;
            lastGroup = it.group;
            return (
              <li key={it.key} role="presentation">
                {head && (
                  <div className="paleta-grupo" role="presentation">
                    {it.group}
                  </div>
                )}
                <div
                  id={`paleta-op-${i}`}
                  data-i={i}
                  role="option"
                  aria-selected={i === active}
                  className="paleta-item"
                  onPointerMove={() => i !== active && setActive(i)}
                  onClick={() => choose(it)}
                >
                  <Icon name={it.icon} />
                  <span className="rot">{it.label}</span>
                  {it.hint && <span className="dica">{it.hint}</span>}
                </div>
              </li>
            );
          })}
        </ul>
        {!mobile && (
          <p className="paleta-rodape muted">
            <kbd>↑↓</kbd> {T.graph.paletteNavigate} · <kbd>Enter</kbd> {T.graph.paletteChoose} · <kbd>Esc</kbd> {T.graph.paletteClose}
            {!request.nodesOnly && (
              <>
                {" "}
                · <kbd>&gt;</kbd> {T.graph.paletteOnlyActions}
              </>
            )}
          </p>
        )}
      </div>
    </Modal>
  );
}

// ------------------------------------------------------------------ ajuda (gerada do registro de comandos)

export function HelpDialog({ onClose }: { onClose: () => void }) {
  const { commands, cmdCtx, mobile } = useGraph();
  const keyed = commands.filter((c) => c.key);
  return (
    <Modal id="ajuda" className="ajuda" label={T.graph.helpHeading} onClose={onClose}>
      <div className="cab-bloco">
        <h2>{T.graph.helpHeading}</h2>
        <button type="button" className="icone fantasma" onClick={onClose} aria-label={T.ui.close} title={T.ui.close}>
          <Icon name="fechar" />
        </button>
      </div>
      <div className="ajuda-corpo" aria-label={T.graph.helpBody}>
        {!mobile && (
          <section>
            <h3>{T.graph.helpKeys}</h3>
            <dl className="atalhos">
              {keyed.map((c) => (
                <div key={c.id}>
                  <dt>
                    <kbd>{c.key}</kbd>
                  </dt>
                  <dd>{commandLabel(c, cmdCtx)}</dd>
                </div>
              ))}
            </dl>
          </section>
        )}
        <section>
          <h3>{mobile ? T.graph.helpTouch : T.graph.helpGestures}</h3>
          <dl className="atalhos">
            {(mobile ? T.graph.touchGestures : T.graph.gestures).map(([k, v]) => (
              <div key={k}>
                <dt>{k}</dt>
                <dd>{v}</dd>
              </div>
            ))}
          </dl>
        </section>
      </div>
    </Modal>
  );
}

// ------------------------------------------------------------------ menu do nó (tocar e segurar)

export function NodeMenu({ id, onClose }: { id: string; onClose: () => void }) {
  const { idx, commands, cmdCtx, actions } = useGraph();
  const n = idx.nodes.get(id);
  const list = commands.filter((c) => c.toolbar && commandAvailable(c, cmdCtx));
  const canvases = idx.canvasesOf.get(id) ?? [];
  const run = (fn: () => void) => {
    onClose();
    requestAnimationFrame(fn);
  };
  return (
    <Modal id="menu-no" className="menu-no" label={T.graph.nodeMenu} onClose={onClose}>
      <div className="cab-bloco">
        <h2>{n?.title ?? id}</h2>
        <button type="button" className="icone fantasma" onClick={onClose} aria-label={T.ui.close} title={T.ui.close}>
          <Icon name="fechar" />
        </button>
      </div>
      <ul className="menu-acoes" role="menu" aria-label={T.graph.nodeMenu}>
        {list.map((c) => (
          <li key={c.id} role="none">
            <button type="button" role="menuitem" onClick={() => run(() => c.run(cmdCtx))}>
              <Icon name={c.icon} /> {commandLabel(c, cmdCtx)}
            </button>
          </li>
        ))}
        {canvases.length > 0 && (
          <li role="none">
            <button type="button" role="menuitem" onClick={() => run(() => (canvases.length === 1 ? actions.openCanvas(canvases[0].id) : openSheet("canvas", null, "full")))}>
              <Icon name="documento" /> {T.graph.explainedIn(canvases.length)}
            </button>
          </li>
        )}
        <li role="none">
          <button type="button" role="menuitem" onClick={() => run(() => openSheet("details", null, "half"))}>
            <Icon name="painel" /> {T.graph.details}
          </button>
        </li>
      </ul>
    </Modal>
  );
}
