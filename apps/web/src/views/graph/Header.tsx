// Barra do grafo: recolher a barra lateral, busca (rota de busca do servidor) com contador "n de m", Enter e
// Shift+Enter, lista que diz por que um resultado está oculto, botão da paleta, contagem, "atualizado há…", controle do
// modo Mudanças, ajuda e recolher o inspector.
import { type ReactNode, type RefObject, useEffect, useState } from "react";
import { Icon } from "../../components/Icon";
import { ago, T, typeLabel, when } from "../../i18n";
import { openSheet, useSheet } from "../../layers";
import { useGraph } from "./context";
import { hiddenReason, shortLabel } from "./model";
import { validPeriod } from "./state";

const PERIODS = ["24h", "7d", "30d"];

export function GraphHeader({ searchInput, progress }: { searchInput: RefObject<HTMLInputElement | null>; progress: ReactNode }) {
  const g = useGraph();
  const { state, actions, idx, view, mobile, panels, layoutFocused, toggleLayoutFocus } = g;
  const { open } = useSheet();
  const hasPreview = idx.nodes.has(state.sel) || view.groups.has(state.sel);
  return (
    <div className="grafo-barra" role="toolbar" aria-label={T.graph.toolbar}>
      <button
        type="button"
        className={mobile ? "fantasma filtros-movel" : "icone fantasma"}
        aria-label={mobile ? T.graph.filtersButton : T.graph.toggleSide}
        title={mobile ? undefined : T.graph.toggleSideTitle}
        aria-expanded={mobile ? open === "filters" : !panels.sideCollapsed}
        aria-haspopup={mobile ? "dialog" : undefined}
        onClick={(e) => (mobile ? openSheet("filters", e.currentTarget) : actions.toggleSide())}
      >
        <Icon name={mobile ? "filtro" : "menu"} />
        {mobile && <span>{T.graph.filtersButton}</span>}
      </button>
      {mobile ? (
        <button type="button" className="fantasma busca-movel" onClick={() => actions.openPalette()} aria-label={T.graph.mobileSearch}>
          <Icon name="lupa" />
          <span>{T.graph.mobileSearch}</span>
        </button>
      ) : (
        <SearchBox input={searchInput} />
      )}
      {!mobile && (
        <div className="grafo-estat">
          <span className="num">{T.graph.count(view.ids.length, idx.graph.nodes.length, view.realEdges.length, idx.graph.edges.length)}</span>
          <Updated iso={idx.updatedAt} />
        </div>
      )}
      {progress}
      <ChangesControl />
      {!mobile && (
        <button type="button" className="icone fantasma" aria-label={T.graph.help} title={T.graph.helpTitle} onClick={() => actions.help()}>
          <Icon name="ajuda" />
        </button>
      )}
      {!mobile && (
        <button type="button" className="icone fantasma" aria-label={T.graph.layoutFocus} title={T.graph.layoutFocus}
          aria-pressed={layoutFocused} onClick={toggleLayoutFocus}>
          <Icon name="expandir" />
        </button>
      )}
      {(!mobile || !hasPreview) && (
        <button
          type="button"
          className="icone fantasma"
          aria-label={mobile ? T.graph.details : T.graph.toggleInspector}
          title={mobile ? T.graph.details : T.graph.toggleInspectorTitle}
          aria-expanded={mobile ? open === "details" : !panels.inspectorCollapsed}
          aria-haspopup={mobile ? "dialog" : undefined}
          onClick={(e) => (mobile ? openSheet("details", e.currentTarget, state.sel ? "half" : "full") : actions.toggleInspector())}
        >
          <Icon name="painel" />
        </button>
      )}
    </div>
  );
}

/** "atualizado há…": o instante mais recente entre os itens do grafo (o grafo não traz data de geração). */
function Updated({ iso }: { iso?: string }) {
  const [, tick] = useState(0);
  useEffect(() => {
    const t = setInterval(() => tick((v) => v + 1), 60_000);
    return () => clearInterval(t);
  }, []);
  if (!iso) return null;
  return (
    <span className="atualizado" title={T.graph.updatedTitle(when(iso))}>
      <span className="ponto vivo" aria-hidden="true" />
      {T.graph.updated(ago(iso))}
    </span>
  );
}

function SearchBox({ input }: { input: RefObject<HTMLInputElement | null> }) {
  const { state, actions, search, idx, view } = useGraph();
  const [text, setText] = useState(state.q);
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(-1);
  useEffect(() => setText(state.q), [state.q]);
  // a URL acompanha o termo com um pequeno atraso (a busca é no servidor)
  useEffect(() => {
    if (text === state.q) return;
    const t = setTimeout(() => actions.setSearch(text), 220);
    return () => clearTimeout(t);
  }, [text]); // eslint-disable-line react-hooks/exhaustive-deps
  const n = search.hits.length;
  const showList = open && text.trim().length >= 2;
  const reason = (id: string) => {
    const r = hiddenReason(idx, view, state.filters, id);
    if (!r) return "";
    const H = T.graph.hiddenWhy;
    if (r.kind === "hub") return H.hub(idx.nodes.get(r.id!)?.title ?? r.id!);
    if (r.kind === "group") return H.group(view.groups.get(r.id!)?.label ?? r.id!);
    return H[r.kind];
  };
  const choose = (i: number) => {
    const hit = search.hits[i];
    if (!hit) return;
    actions.selectId(hit.id, { center: true });
    setOpen(false);
  };
  return (
    <div className="busca">
      <Icon name="lupa" />
      <input
        ref={input}
        type="search"
        value={text}
        placeholder={T.graph.search}
        aria-label={T.graph.searchLabel}
        aria-describedby="grafo-dica-busca"
        aria-expanded={showList}
        aria-controls="grafo-resultados"
        role="combobox"
        aria-autocomplete="list"
        autoComplete="off"
        onFocus={() => setOpen(true)}
        onBlur={() => setTimeout(() => setOpen(false), 150)}
        onChange={(e) => {
          setText(e.target.value);
          setOpen(true);
          setActive(-1);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            if (active >= 0) return choose(active);
            actions.searchStep(e.shiftKey ? -1 : 1);
          } else if (e.key === "ArrowDown") {
            e.preventDefault();
            setOpen(true);
            setActive((a) => Math.min(n - 1, a + 1));
          } else if (e.key === "ArrowUp") {
            e.preventDefault();
            setActive((a) => Math.max(-1, a - 1));
          } else if (e.key === "Escape") {
            e.stopPropagation();
            if (showList) setOpen(false);
            else {
              setText("");
              actions.setSearch("");
            }
          }
        }}
      />
      <span id="grafo-dica-busca" className="vh">
        {T.graph.searchHint}
      </span>
      {text.trim().length >= 2 && (
        <span className="busca-contador" aria-live="polite">
          {search.loading ? T.graph.searching : T.graph.searchCounter(n ? search.current + 1 : 0, n)}
        </span>
      )}
      <button type="button" className="atalho-paleta" aria-label={T.graph.paletteButton} title={T.graph.paletteButtonTitle} onClick={() => actions.openPalette()}>
        <kbd>Ctrl K</kbd>
      </button>
      {showList && (
        <ol id="grafo-resultados" className="resultados" role="listbox" aria-label={T.graph.searchResults}>
          {search.error && <li className="nenhum">{search.error}</li>}
          {!search.error && !search.loading && !n && <li className="nenhum">{T.graph.searchNone}</li>}
          {search.hits.map((h, i) => {
            const why = reason(h.id);
            return (
              <li
                key={h.id}
                role="option"
                aria-selected={i === active || (active < 0 && i === search.current)}
                className={why ? "oculto" : ""}
                onMouseDown={(e) => {
                  e.preventDefault();
                  choose(i);
                }}
              >
                <span className="tit">{shortLabel(h.title, 60)}</span>
                <small>
                  {typeLabel(h.type)}
                  {why && <span className="selo">{why}</span>}
                </small>
                {h.snippet && <small className="trecho">{h.snippet.replace(/[«»]/g, "")}</small>}
              </li>
            );
          })}
          {search.hits.some((h) => reason(h.id)) && <li className="nenhum">{T.graph.searchSelectHint}</li>}
        </ol>
      )}
    </div>
  );
}

/** Mudanças: botão liga/desliga, período (24 h, 7 dias, 30 dias ou desde uma data). Vai para a URL (`mud=`). */
function ChangesControl() {
  const { state, actions, mobile } = useGraph();
  const on = !!state.changes;
  const isDate = /^\d{4}-/.test(state.changes);
  return (
    <div className="mudancas-ctl" role="group" aria-label={T.graph.changesGroup}>
      <button
        type="button"
        className="fantasma"
        aria-pressed={on}
        title={T.graph.changesTitle}
        onClick={(e) => {
          actions.setChanges(on ? "" : "7d");
          if (!on && mobile) openSheet("details", e.currentTarget, "half");
        }}
      >
        <Icon name="relogio" />
        <span className="rot">{T.graph.changes}</span>
      </button>
      {on && (
        <select
          aria-label={T.graph.changesPeriod}
          value={isDate ? "data" : state.changes}
          onChange={(e) => actions.setChanges(e.target.value === "data" ? new Date().toISOString().slice(0, 10) : e.target.value)}
        >
          {PERIODS.map((p) => (
            <option key={p} value={p}>
              {T.graph.periods[p]}
            </option>
          ))}
          <option value="data">{T.graph.periodDate}</option>
        </select>
      )}
      {on && isDate && (
        <input
          type="date"
          aria-label={T.graph.changesDate}
          value={state.changes}
          onChange={(e) => {
            const v = validPeriod(e.target.value);
            if (v) actions.setChanges(v);
          }}
        />
      )}
    </div>
  );
}
