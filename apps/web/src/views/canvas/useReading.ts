// Estado da leitura única (app.js do viewer): seção atual, Foco, índice, progresso ("lida") e "Continuar em", com a
// URL como fonte (`secao=` e `foco=`). O documento é montado uma vez, com todas as seções; o Foco só esconde as
// outras. Rolar o documento move a seção atual; ir para uma seção rola até ela (ou a mostra, no Foco).
import { type RefObject, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { CanvasDoc } from "../../api";
import { docPreference, neighbors, readingUnits, validSection, type ReadingUnit } from "../../canvas/reading";
import { readingProgress, reducedMotion, saveProgress } from "../../canvas/storage";
import { announce } from "../../components/ui";
import { T } from "../../i18n";
import { setParams, useRoute } from "../../router";

const R = T.reader.reading;
const QUIET_MS = 800;

export interface Reading {
  units: ReadingUnit[];
  hasSections: boolean;
  section: string;
  position: { n: number; total: number; previous: string | null; next: string | null };
  focus: boolean;
  indexOpen: boolean;
  read: Set<string>;
  /** seção oferecida em "Continuar em …" */
  resume: string | null;
  go: (id: string, opts?: { focusTitle?: boolean; behavior?: ScrollBehavior }) => void;
  step: (delta: number) => void;
  toggleFocus: () => void;
  setIndexOpen: (open: boolean) => void;
  dismissResume: () => void;
  /** rolagem iniciada pela leitura (ir a uma seção): as barras do celular não reagem a ela */
  quiet: () => boolean;
}

const titleOf = (units: ReadingUnit[], id: string) => units.find((u) => u.id === id)?.titulo ?? "";

export function useReading(doc: CanvasDoc, root: RefObject<HTMLElement | null>): Reading {
  const route = useRoute();
  const docId = doc.id ?? "";
  const secaoParam = route.query.get("secao") ?? "";
  const focoParam = route.query.get("foco") ?? "";
  const units = readingUnits(doc);
  const hasSections = (doc.secoes ?? []).length > 0;
  const unitsKey = units.map((u) => u.id).join("|");
  const pref = docPreference(doc);

  const [wanted, setWanted] = useState(() => validSection(doc, secaoParam));
  const section = validSection(doc, wanted);
  const [focus, setFocus] = useState(() => hasSections && (focoParam ? focoParam === "1" : pref.foco));
  const [indexOpen, setIndexOpenState] = useState(() => hasSections && !focoParam && !secaoParam && pref.indiceAberto);
  const [read, setRead] = useState(() => new Set(readingProgress(docId).lidas));
  const readRef = useRef(read);
  const programmatic = useRef(0);
  const offeredAt = useRef(Date.now());
  const [resume, setResume] = useState<string | null>(() => {
    const last = readingProgress(docId).ultima;
    return !secaoParam && hasSections && last && last !== units[0].id && units.some((u) => u.id === last) ? last : null;
  });
  const pending = useRef<{ id: string; mode: "section" | "area"; behavior?: ScrollBehavior; focusTitle?: boolean } | null>(null);
  const [tick, setTick] = useState(0);
  const quiet = useCallback(() => Date.now() - programmatic.current < QUIET_MS, []);
  const effectiveFocus = hasSections && focus;

  const request = useCallback((p: NonNullable<typeof pending.current>) => {
    pending.current = p;
    setTick((t) => t + 1);
  }, []);

  const go = useCallback<Reading["go"]>(
    (id, opts = {}) => {
      setWanted(id);
      setResume(null);
      request({ id, mode: "section", ...opts });
    },
    [request],
  );

  const step = useCallback(
    (delta: number) => {
      const n = neighbors(doc, section);
      const target = delta < 0 ? n.previous : n.next;
      if (target) go(target, { focusTitle: true });
    },
    [doc, section, go],
  );

  const toggleFocus = useCallback(() => {
    const next = !focus;
    setFocus(next);
    request({ id: section, mode: next ? "area" : "section", behavior: "auto" });
    announce(next ? R.focusOn(titleOf(units, section)) : R.focusOff);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focus, section, request, unitsKey]);

  // rolagem e foco depois que o React pintou a seção pedida (no Foco, a seção só existe visível depois da troca)
  useLayoutEffect(() => {
    const p = pending.current;
    if (!p || !root.current) return;
    pending.current = null;
    programmatic.current = Date.now();
    const area = root.current.querySelector<HTMLElement>(".leitura");
    const target = p.mode === "area" || focus ? area : document.getElementById(`secao-${p.id}`);
    target?.scrollIntoView({ block: "start", behavior: focus || p.mode === "area" ? "auto" : (p.behavior ?? (reducedMotion() ? "auto" : "smooth")) });
    if (p.focusTitle) {
      document.getElementById(`t-secao-${p.id}`)?.focus({ preventScroll: true });
      const n = neighbors(doc, p.id);
      announce(R.sectionAnnounce(n.position, n.total, titleOf(units, p.id)));
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tick]);

  // abrir já numa seção (`secao=`): rola até ela quando o documento é montado
  useEffect(() => {
    if (!secaoParam || effectiveFocus || !units.some((u) => u.id === secaoParam)) return;
    const id = requestAnimationFrame(() => {
      programmatic.current = Date.now();
      document.getElementById(`secao-${secaoParam}`)?.scrollIntoView({ block: "start", behavior: "auto" });
    });
    return () => cancelAnimationFrame(id);
    // só na montagem
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // seção "lida": atual por 2 s, ou com o fim da seção à vista
  const markRead = useCallback(
    (id: string) => {
      if (!hasSections || readRef.current.has(id)) return;
      readRef.current = new Set(readRef.current).add(id);
      saveProgress(docId, (p) => {
        p.lidas = [...readRef.current];
      });
      setRead(readRef.current);
    },
    [docId, hasSections],
  );
  useEffect(() => {
    if (!hasSections) return;
    const t = setTimeout(() => markRead(section), 2000);
    return () => clearTimeout(t);
  }, [section, hasSections, markRead]);

  // a posição acompanha a rolagem do documento contínuo; o fim de cada seção marca "lida"
  useEffect(() => {
    const el = root.current;
    if (!el || !hasSections || typeof IntersectionObserver === "undefined") return;
    const pos = new IntersectionObserver(
      (entries) => {
        if (effectiveFocus) return;
        const seen = entries.filter((e) => e.isIntersecting).sort((a, b) => a.boundingClientRect.top - b.boundingClientRect.top)[0];
        const id = (seen?.target as HTMLElement | undefined)?.dataset.secao;
        if (id) setWanted(id);
      },
      { rootMargin: "-25% 0px -65% 0px" },
    );
    const end = new IntersectionObserver((entries) => {
      for (const e of entries) if (e.isIntersecting) markRead((e.target as HTMLElement).dataset.fim ?? "");
    });
    el.querySelectorAll("[data-secao]").forEach((s) => pos.observe(s));
    el.querySelectorAll("[data-fim]").forEach((s) => end.observe(s));
    return () => {
      pos.disconnect();
      end.disconnect();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [unitsKey, effectiveFocus, hasSections, markRead]);

  // URL: grava a posição e o Foco (sem criar histórico) e acompanha mudanças vindas de fora
  const written = useRef({ secao: secaoParam, foco: focoParam });
  const first = useRef(true);
  useEffect(() => {
    if (first.current) {
      first.current = false;
      if (!secaoParam && !effectiveFocus) return;
    }
    const t = setTimeout(() => {
      const secao = hasSections ? section : "";
      const foco = effectiveFocus ? "1" : pref.foco && hasSections ? "0" : "";
      written.current = { secao, foco };
      setParams({ secao, foco });
      if (hasSections) saveProgress(docId, (p) => void (p.ultima = section));
    }, 250);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [section, effectiveFocus]);
  useEffect(() => {
    if (secaoParam === written.current.secao) return;
    written.current.secao = secaoParam;
    if (secaoParam && units.some((u) => u.id === secaoParam) && secaoParam !== section) go(secaoParam, { behavior: "auto" });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [secaoParam]);
  useEffect(() => {
    if (focoParam === written.current.foco) return;
    written.current.foco = focoParam;
    if (hasSections) setFocus(focoParam ? focoParam === "1" : pref.foco);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focoParam]);

  // teclado: Esc fecha o índice; ←/→ passam de seção no Foco
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || !hasSections) return;
      const t = e.target as HTMLElement | null;
      if (e.key !== "Escape" && t?.closest?.("input, textarea, select, [contenteditable], [role=tab], [role=application]")) return;
      if (e.key === "Escape" && indexOpen) {
        e.preventDefault();
        setIndexOpenState(false);
        return;
      }
      if (!effectiveFocus) return;
      if (e.key === "ArrowRight") {
        e.preventDefault();
        step(1);
      } else if (e.key === "ArrowLeft") {
        e.preventDefault();
        step(-1);
      }
    };
    document.addEventListener("keydown", key);
    return () => document.removeEventListener("keydown", key);
  }, [hasSections, indexOpen, effectiveFocus, step]);

  // "Continuar em" some quando a pessoa rola por conta própria
  useEffect(() => {
    if (!resume) return;
    offeredAt.current = Date.now();
    const onScroll = () => {
      if (Date.now() - programmatic.current < QUIET_MS || Date.now() - offeredAt.current < QUIET_MS) return;
      if (window.scrollY > 120) setResume(null);
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, [resume]);

  return {
    units,
    hasSections,
    section,
    position: (() => {
      const n = neighbors(doc, section);
      return { n: n.position, total: n.total, previous: n.previous, next: n.next };
    })(),
    focus: effectiveFocus,
    indexOpen,
    read,
    resume,
    go,
    step,
    toggleFocus,
    setIndexOpen: setIndexOpenState,
    dismissResume: () => setResume(null),
    quiet,
  };
}

/** Celular: rolar para baixo recolhe as barras (índice e cabeçalho do app); rolar para cima as devolve. */
export function useHidingBars(enabled: boolean, paused: boolean, quiet: () => boolean) {
  useEffect(() => {
    const html = document.documentElement;
    if (!enabled) return;
    let last = window.scrollY;
    let hidden = false;
    const set = (h: boolean) => {
      if (h === hidden) return;
      hidden = h;
      html.classList.toggle("barras-ocultas", h);
    };
    const onScroll = () => {
      const y = window.scrollY;
      const dy = y - last;
      html.classList.toggle("rolou", y > innerHeight * 0.5);
      if (Math.abs(dy) < 8 && y > 4) return;
      last = y;
      if (paused || html.classList.contains("dg-tela-cheia") || quiet()) return;
      set(dy > 0 && y > 120);
    };
    const onBars = (e: Event) => {
      const d = (e as CustomEvent<{ hide: boolean; restore?: boolean }>).detail;
      if (d.hide) set(true);
      else {
        hidden = true;
        set(false);
      }
    };
    window.addEventListener("scroll", onScroll, { passive: true });
    document.addEventListener("kg-canvas-bars", onBars);
    return () => {
      window.removeEventListener("scroll", onScroll);
      document.removeEventListener("kg-canvas-bars", onBars);
      html.classList.remove("barras-ocultas", "rolou");
    };
  }, [enabled, paused, quiet]);
  // abrir o índice devolve as barras
  useEffect(() => {
    if (paused) document.documentElement.classList.remove("barras-ocultas");
  }, [paused]);
}
