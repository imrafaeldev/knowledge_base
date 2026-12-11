// Roadmap (`/roadmap`): a linha de Changes do projeto (um nó por Change, com capítulos), o plano principal da Change em
// foco, o minimapa, o transporte ("Assistir", setas, "ir ao agora"), os filtros e o detalhe. No celular a doca guarda o
// minimapa e a prévia do detalhe, e o detalhe completo abre numa folha (layers.ts).
// Estado na URL: `?m=<change>` (selecionada), `?estado=<a,b>` e `?prontas=1` (filtros).
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { RoadmapData } from "../../api";
import { FilterChips, Async, MAIN_ID, Sheet } from "../../components/ui";
import { useApi } from "../../data";
import { changeStateLabel, T } from "../../i18n";
import { openSheet, useMedia, useMobile } from "../../layers";
import { setParams, useUrlList, useUrlParam } from "../../router";
import "../../styles/roadmap.css";
import { Detail } from "./Detail";
import { DETAIL_SHEET, Dock } from "./Dock";
import { applyFilter, isFiltered, isNoPhase, links, nowChange, orderLine, phaseName, presentStates, progressOf, type RmChange } from "./model";
import { Stage } from "./Stage";
import { Timeline } from "./Timeline";

const PLAY_MS = 2600; // quanto cada Change fica em cena no modo "Assistir"
const HINT_KEY = "kg.roadmap-dica";
const READY = "ready";
const STATE_COLOR: Record<string, string> = {
  rascunho: "var(--atencao)",
  proposta: "var(--info)",
  aprovada: "var(--ok)",
  "em-implementacao": "var(--acento)",
  verificada: "var(--ok)",
  arquivada: "var(--ok)",
  cancelada: "var(--texto-3)",
};

export function RoadmapView({ project }: { project: string }) {
  const roadmap = useApi("roadmap", project);
  return (
    <div className="rm-pagina">
      <Async of={roadmap} loading={T.roadmap.loading} empty={(r) => r.totals.changes === 0} emptyText={T.roadmap.empty}>
        {(r) => <Roadmap key={project} project={project} data={r} />}
      </Async>
    </div>
  );
}

function hintSeen(): boolean {
  try {
    return localStorage.getItem(HINT_KEY) === "1";
  } catch {
    return false;
  }
}

function Roadmap({ project, data }: { project: string; data: RoadmapData }) {
  const R = T.roadmap;
  const mobile = useMobile();
  const motion = !useMedia("(prefers-reduced-motion: reduce)");
  const [m] = useUrlParam("m");
  const [stateList] = useUrlList("estado");
  const [readyParam] = useUrlParam("prontas");
  const line = useMemo(() => orderLine(data), [data]);
  const now = useMemo(() => nowChange(line), [line]);
  const states = useMemo(() => presentStates(data), [data]);
  const stateKey = stateList.join(",");
  const filter = useMemo(() => ({ states: stateKey ? new Set(stateKey.split(",")) : null, ready: readyParam === "1" }), [stateKey, readyParam]);
  const visible = useMemo(() => applyFilter(line.changes, filter), [line, filter]);
  const selected = (m && visible.find((c) => c.id === m)) || null;
  const index = selected ? visible.indexOf(selected) : -1;

  const [playing, setPlaying] = useState(false);
  const [previewId, setPreviewId] = useState<string | null>(null);
  const [hintDone, setHintDone] = useState(hintSeen);
  const [intro, setIntro] = useState(motion);
  const scroller = useRef<HTMLDivElement>(null);
  const stage = useRef<HTMLElement>(null);
  const ambient = useRef<HTMLDivElement>(null);
  const focusNext = useRef(false);
  const settled = useRef<string | null>(null);
  const live = useRef({ visible, selected, index, line, now, mobile, playing });
  live.current = { visible, selected, index, line, now, mobile, playing };

  // --- seleção e navegação -------------------------------------------------------------------------------------------

  const choose = useCallback((id: string | null, focus = false) => {
    focusNext.current = !!id && focus;
    setParams({ m: id ?? undefined });
  }, []);
  const interact = useCallback(() => {
    setPlaying(false);
    setHintDone((was) => {
      if (!was) {
        try {
          localStorage.setItem(HINT_KEY, "1");
        } catch {
          /* sem armazenamento */
        }
      }
      return true;
    });
  }, []);
  /** Escolhe uma Change; se o filtro a esconde, limpa os filtros na mesma troca de URL. */
  const reveal = useCallback(
    (id: string, focus = true) => {
      focusNext.current = focus;
      const hidden = !live.current.visible.some((c) => c.id === id);
      setParams({ m: id, ...(hidden ? { estado: undefined, prontas: undefined } : {}) });
    },
    [],
  );
  const step = useCallback(
    (delta: number) => {
      const { visible: list, index: i } = live.current;
      const c = list[i < 0 && delta < 0 ? 0 : i + delta];
      if (c) choose(c.id, true);
      return !!c;
    },
    [choose],
  );
  const stepUser = useCallback(
    (delta: number) => {
      interact();
      step(delta);
    },
    [interact, step],
  );
  const edge = useCallback(
    (last: boolean) => {
      interact();
      const list = live.current.visible;
      const c = last ? list[list.length - 1] : list[0];
      if (c) choose(c.id, true);
    },
    [interact, choose],
  );
  const pick = useCallback(
    (id: string) => {
      setPlaying(false);
      const sel = live.current.selected;
      if (live.current.mobile && sel?.id === id) openSheet(DETAIL_SHEET, document.activeElement as HTMLElement | null, "half");
      else choose(sel?.id === id ? null : id);
    },
    [choose],
  );
  const pickFromScrub = useCallback((id: string) => choose(id, true), [choose]);
  /** Fechar o detalhe devolve o foco ao cartão da Change. */
  const closeDetail = (id: string) => {
    const card = scroller.current?.querySelector<HTMLElement>(`.rm-cartao[data-id="${CSS.escape(id)}"]`);
    choose(null);
    card?.focus({ preventScroll: true });
  };
  const goPhase = useCallback(
    (phase: string) => {
      interact();
      const c = live.current.visible.find((x) => x.phase.id === phase) ?? live.current.line.changes.find((x) => x.phase.id === phase);
      if (c) reveal(c.id);
    },
    [interact, reveal],
  );
  const goNow = useCallback(() => {
    interact();
    const n = live.current.now;
    if (!n) return;
    // como no viewer: "ir ao agora" volta à linha inteira
    focusNext.current = true;
    setParams({ m: n.id, estado: undefined, prontas: undefined });
  }, [interact]);
  const goFromDetail = useCallback(
    (id: string) => {
      interact();
      reveal(id, !live.current.mobile);
    },
    [interact, reveal],
  );
  const preview = useCallback((id: string | null) => setPreviewId(id), []);
  const settle = useCallback(
    (id: string) => {
      settled.current = id;
      setPreviewId(null);
      choose(id);
    },
    [choose],
  );
  const swipe = useCallback(
    (dir: 1 | -1) => {
      interact();
      step(dir);
    },
    [interact, step],
  );

  // --- "Assistir": avança a cada PLAY_MS até o fim; qualquer toque pausa ----------------------------------------------

  const togglePlay = () => {
    if (playing) return setPlaying(false);
    const header = document.querySelector<HTMLElement>(".topo");
    const top = (stage.current?.getBoundingClientRect().top ?? 0) - (header?.offsetHeight ?? 0) - 8;
    if (Math.abs(top) > 40) window.scrollBy({ top, behavior: motion ? "smooth" : "instant" });
    if (!selected || index === visible.length - 1) choose(visible[0]?.id ?? null, true);
    setPlaying(true);
  };
  const selectedId = selected?.id ?? null;
  useEffect(() => {
    if (!playing) return;
    const t = setTimeout(() => {
      if (!step(1)) setPlaying(false);
    }, PLAY_MS);
    return () => clearTimeout(t);
  }, [playing, selectedId, step]);
  useEffect(() => {
    if (playing && visible.length < 2) setPlaying(false);
  }, [playing, visible.length]);

  // --- teclado: Esc limpa, Espaço assiste, setas navegam quando o foco não está em outro controle -------------------

  useEffect(() => {
    const onKey = (ev: KeyboardEvent) => {
      const target = ev.target as HTMLElement;
      const free = target === document.body || target === scroller.current || target.id === MAIN_ID;
      const l = live.current;
      if (ev.key === "Escape") {
        if (l.playing) setPlaying(false);
        else if (l.selected) choose(null);
      } else if ((ev.key === " " || ev.code === "Space") && free && l.visible.length >= 2) {
        ev.preventDefault();
        if (l.playing) setPlaying(false);
        else togglePlayRef.current();
      } else if ((ev.key === "ArrowRight" || ev.key === "ArrowLeft") && free && target !== scroller.current) {
        ev.preventDefault();
        setPlaying(false);
        step(ev.key === "ArrowRight" ? 1 : -1);
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [choose, step]);
  const togglePlayRef = useRef(togglePlay);
  togglePlayRef.current = togglePlay;

  // --- abertura: selecionar "o agora" na primeira carga ---------------------------------------------------------------

  const started = useRef(false);
  useEffect(() => {
    if (started.current) return;
    started.current = true;
    if (!line.byId.has(m) && now) {
      focusNext.current = false;
      setParams({ m: now.id });
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  useEffect(() => {
    if (!intro) return;
    const t = setTimeout(() => setIntro(false), 2600);
    return () => clearTimeout(t);
  }, [intro]);

  // --- corte de cena: título, capítulo e meta entram juntos ao trocar de Change -----------------------------------------

  const lastFocus = useRef<string | null | undefined>(undefined);
  useEffect(() => {
    const prev = lastFocus.current;
    lastFocus.current = selectedId;
    if (prev === undefined || prev === selectedId || !motion) return;
    if (settled.current === selectedId) {
      settled.current = null;
      return;
    }
    stage.current?.querySelectorAll<HTMLElement>("[data-corte]").forEach((el, i) =>
      el.animate([{ opacity: 0, transform: "translateY(18px)", filter: "blur(12px)" }, { opacity: 1, transform: "none", filter: "blur(0)" }], {
        duration: 820,
        delay: i * 70,
        easing: "cubic-bezier(.16, 1, .3, 1)",
        fill: "backwards",
      }),
    );
    ambient.current?.querySelector(".rm-luz")?.animate([{ opacity: 0.35 }, { opacity: 1 }], { duration: 1200, easing: "ease-out" });
  }, [selectedId, motion]);

  // --- luz ambiente: segue o ponteiro, de leve --------------------------------------------------------------------------

  useEffect(() => {
    if (!motion) return;
    let frame = 0;
    let x = 50;
    let y = 20;
    const onMove = (ev: PointerEvent) => {
      x = (ev.clientX / innerWidth) * 100;
      y = (ev.clientY / innerHeight) * 100;
      if (!frame)
        frame = requestAnimationFrame(() => {
          frame = 0;
          ambient.current?.style.setProperty("--mx", `${x.toFixed(1)}%`);
          ambient.current?.style.setProperty("--my", `${y.toFixed(1)}%`);
        });
    };
    window.addEventListener("pointermove", onMove, { passive: true });
    return () => {
      window.removeEventListener("pointermove", onMove);
      cancelAnimationFrame(frame);
    };
  }, [motion]);

  // --- derivados da tela --------------------------------------------------------------------------------------------------

  const focus: RmChange | null = (previewId && line.byId.get(previewId)) || selected;
  const focusIndex = focus ? visible.indexOf(focus) : -1;
  const next = selected && index >= 0 ? (visible[index + 1] ?? null) : null;
  const done = line.changes.filter((c) => c.state === "arquivada").length;
  const running = data.totals.byState["em-implementacao"] ?? 0;
  const filtered = isFiltered(filter);
  const status = line.cyclic.length ? R.cycles : visible.length === 0 ? R.noMatch : filtered ? R.inFilters(visible.length) : "";
  const phases = data.phases.filter((f) => f.changes.length);
  const filterOptions = [
    { id: READY, label: R.readyFilter, count: data.totals.ready, color: STATE_COLOR.arquivada },
    ...states.map((s) => ({ id: s, label: changeStateLabel(s), count: data.totals.byState[s] ?? 0, color: STATE_COLOR[s] })),
  ];
  const setFilter = (ids: string[]) => {
    const list = ids.filter((id) => id !== READY);
    const ready = ids.includes(READY);
    // como no viewer: uma seleção que o filtro esconde é esquecida
    const hidden = selected && !applyFilter([selected], { states: list.length ? new Set(list) : null, ready }).length;
    setParams({ prontas: ready ? "1" : undefined, estado: list.length ? list : undefined, ...(hidden ? { m: undefined } : {}) });
  };

  return (
    <div className={`rm-raiz${motion ? " rm-movimento" : ""}${intro ? " rm-intro" : ""}${playing ? " rm-tocando" : ""}`}>
      <div ref={ambient} className="rm-ambiente" aria-hidden="true" data-estado={focus ? focus.state : "neutro"}>
        <i className="rm-luz" />
        <i className="rm-vinheta" />
      </div>
      <div className="rm-pelicula" aria-hidden="true">
        <i className="rm-grao" />
      </div>
      <div className="rm-corpo">
        <div className="rm-cab">
          <h1>{R.title}</h1>
          <p className="rm-totais">{R.totals(done, line.changes.length, running, data.totals.ready, links(line.changes))}</p>
        </div>
        <Stage stageRef={stage} change={focus} index={focusIndex} total={visible.length} next={next} onNext={(id) => choose(id, true)} hint={mobile && !hintDone && visible.length > 0} onSwipe={swipe} />
        <p className="rm-status" role="status" aria-live="polite">
          {status}
        </p>
        <Timeline
          items={visible}
          selected={selected}
          nowId={now?.id}
          mobile={mobile}
          motion={motion}
          scrollerRef={scroller}
          focusNext={focusNext}
          onPick={pick}
          onPreview={preview}
          onSettle={settle}
          onInteract={interact}
          onStep={stepUser}
          onEdge={edge}
        />
        <Dock
          scrollerRef={scroller}
          items={visible}
          selected={selected}
          index={index}
          playing={playing}
          onToggle={togglePlay}
          onStep={stepUser}
          onNow={goNow}
          nowDisabled={!now}
          onPick={pickFromScrub}
          onInteract={interact}
          mobile={mobile}
        />
        <nav className="rm-capitulos" aria-label={R.chapters}>
          {phases.map((f) => {
            const members = f.changes.map((c) => line.byId.get(c.id)!);
            const p = progressOf(members);
            const noPhase = isNoPhase(members[0]);
            return (
              <button
                key={f.id}
                type="button"
                className="rm-cap"
                aria-current={selected?.phase.id === f.id ? "true" : undefined}
                aria-label={R.chapterLabel(noPhase ? phaseName(f) : `${f.id} · ${phaseName(f)}`, R.progress(p.done, p.total))}
                onClick={() => goPhase(f.id)}
              >
                <strong>{noPhase ? "—" : f.id}</strong>
                <span className="rm-cap-nome">{phaseName(f)}</span>
                <span className="rm-cap-num">
                  {p.done}/{p.total}
                </span>
                <i className="rm-cap-barra" style={{ "--pct": `${p.pct}%` } as React.CSSProperties} aria-hidden="true" />
              </button>
            );
          })}
        </nav>
        <div className="rm-filtros">
          <FilterChips
            bare
            label={R.filters}
            options={filterOptions}
            selected={[...(filter.ready ? [READY] : []), ...(filter.states ? [...filter.states] : [])]}
            onChange={setFilter}
          />
        </div>
        <p className="rm-legenda">
          <span>{R.legend.dependency}</span>
          <span>{R.legend.selected}</span>
          <span>{R.legend.dependent}</span>
          <small>{R.legend.note}</small>
        </p>
        {selected && (
          <Sheet
            id={DETAIL_SHEET}
            title={R.sheetTitle}
            halfable
            desktop={<Detail project={project} change={selected} byId={line.byId} onGo={goFromDetail} onClose={() => closeDetail(selected.id)} />}
          >
            <Detail project={project} change={selected} byId={line.byId} onGo={goFromDetail} />
          </Sheet>
        )}
      </div>
    </div>
  );
}
