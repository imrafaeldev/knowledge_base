// A linha de Changes: um nó por Change, capítulos, arcos de dependência da seleção, arraste com inércia e, no celular,
// deslizar com encaixe. Tudo que acompanha o dedo ou o ponteiro (profundidade dos cartões, arraste, prévia) é feito direto
// no DOM, fora do React: o React só redesenha quando a seleção, o filtro ou os dados mudam.
import { Fragment, memo, type MutableRefObject, type RefObject, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { changeStateLabel, T } from "../../i18n";
import { useTheme } from "../../theme";
import { isNoPhase, phaseName, phaseTag, plainTitle, type RmChange, shortId, showsWaiting, tasksPct, tasksText } from "./model";

const SETTLE_MS = 140;

type Role = "atual" | "dependencia" | "dependente";

const Card = memo(function Card({ c, i, marker, role, now }: { c: RmChange; i: number; marker: boolean; role?: Role; now: boolean }) {
  const R = T.roadmap;
  const tasks = tasksText(c);
  const desc = [changeStateLabel(c.state), tasks, c.ready ? R.readyLong : null].filter(Boolean).join(", ");
  const waiting = c.missingDependencies.length === 0 && showsWaiting(c);
  const seals = now || c.ready || c.missingDependencies.length > 0 || waiting;
  return (
    <li className={`rm-item${marker ? " rm-inicio-cap" : ""}`} data-estado={c.state} data-id={c.id} style={{ "--i": i } as React.CSSProperties}>
      {marker && (
        <span className="rm-marco" aria-hidden="true">
          <b>{isNoPhase(c) ? "—" : c.phase.id}</b> {phaseName(c.phase)}
        </span>
      )}
      <button type="button" className="rm-cartao" data-id={c.id} data-estado={c.state} data-papel={role} aria-pressed={role === "atual"} aria-label={`${plainTitle(c.title)}: ${desc}`}>
        <span className="rm-no" aria-hidden="true" />
        <span className="rm-rotulo">
          <span className="rm-id">
            {phaseTag(c)} · {shortId(c.id)}
          </span>
          <span className="rm-titulo">{plainTitle(c.title)}</span>
          <span className="rm-estado">{changeStateLabel(c.state)}</span>
          {c.tasks.total > 0 && <span className="rm-tarefas" style={{ "--pct": `${tasksPct(c)}%` } as React.CSSProperties} aria-hidden="true" />}
          <span className="rm-deps">{R.deps(c.dependencies.length, c.dependents.length)}</span>
          {seals && (
            <span className="rm-selos">
              {now && (
                <span className="rm-selo rm-agora" title={R.nowHint}>
                  {R.now}
                </span>
              )}
              {c.ready && <span className="rm-selo rm-pronta">{R.ready}</span>}
              {c.missingDependencies.length > 0 ? (
                <span className="rm-selo rm-ausente" title={R.missingHint(c.missingDependencies)}>
                  {R.missing}
                </span>
              ) : (
                waiting && (
                  <span className="rm-selo rm-bloq" title={R.waitsHint(c.blockedBy)}>
                    {R.waits(c.blockedBy.length)}
                  </span>
                )
              )}
            </span>
          )}
        </span>
      </button>
    </li>
  );
});

interface Arcs {
  w: number;
  h: number;
  paths: { d: string; role: "dependencia" | "dependente"; key: string }[];
}

export interface TimelineProps {
  items: RmChange[];
  selected: RmChange | null;
  nowId?: string;
  mobile: boolean;
  motion: boolean;
  scrollerRef: RefObject<HTMLDivElement | null>;
  /** a próxima seleção veio de um comando (setas, doca, capítulo): leva o foco ao cartão */
  focusNext: MutableRefObject<boolean>;
  /** a Change foi escolhida por clique ou toque (de novo no mesmo cartão: desmarca ou, no celular, abre a folha) */
  onPick: (id: string) => void;
  /** a linha passa por uma Change durante o gesto no celular (ou `null` ao terminar) */
  onPreview: (id: string | null) => void;
  /** o gesto parou: a Change do centro vira a seleção */
  onSettle: (id: string) => void;
  /** o usuário tocou na linha: pausa o "Assistir" e some a dica */
  onInteract: () => void;
  onStep: (delta: number) => void;
  onEdge: (last: boolean) => void;
}

export function Timeline(props: TimelineProps) {
  const { items, selected, nowId, mobile, motion, scrollerRef, focusNext } = props;
  const live = useRef(props);
  live.current = props;
  const { theme } = useTheme();
  const [arcs, setArcs] = useState<Arcs | null>(null);
  const prevItems = useRef<RmChange[] | null>(null);
  const gesture = useRef(false);
  const preview = useRef<string | null>(null);
  const dragged = useRef(false);
  const selectedId = selected?.id ?? null;

  const select = selected ? { deps: new Set(selected.dependencies), dependents: new Set(selected.dependents) } : null;

  const buttonOf = useCallback((id: string) => scrollerRef.current?.querySelector<HTMLElement>(`.rm-cartao[data-id="${CSS.escape(id)}"]`) ?? null, [scrollerRef]);

  /** Centraliza o nó na linha pelo layout (offset*), sem medir caixas transformadas. */
  const center = useCallback(
    (id: string, smooth: boolean) => {
      const sc = scrollerRef.current;
      const li = buttonOf(id)?.parentElement;
      if (!sc || !li) return;
      sc.scrollTo({ left: li.offsetLeft + li.offsetWidth / 2 - sc.clientWidth / 2, behavior: smooth && motion ? "smooth" : "instant" });
    },
    [buttonOf, motion, scrollerRef],
  );

  // centraliza na seleção (animado) e, quando a lista muda (filtro, primeira carga), sem animação
  useLayoutEffect(() => {
    const listChanged = prevItems.current !== items;
    prevItems.current = items;
    if (selectedId) center(selectedId, !listChanged);
    if (selectedId && focusNext.current) buttonOf(selectedId)?.focus({ preventScroll: true });
    focusNext.current = false;
  }, [items, selectedId, center, buttonOf, focusNext]);

  // arcos de dependência da seleção, pelo layout (offset*): as transformações de profundidade não os entortam
  const measure = useCallback(() => {
    const sc = scrollerRef.current;
    const cena = sc?.querySelector<HTMLElement>(".rm-cena");
    const sel = live.current.selected;
    if (!sc || !cena || !sel) return setArcs(null);
    const nodes = new Map<string, { x: number; y: number }>();
    for (const b of cena.querySelectorAll<HTMLElement>(".rm-cartao")) {
      const no = b.querySelector<HTMLElement>(".rm-no");
      const li = b.parentElement;
      if (no && li) nodes.set(b.dataset.id!, { x: li.offsetLeft + b.offsetLeft + no.offsetLeft + no.offsetWidth / 2, y: li.offsetTop + b.offsetTop + no.offsetTop + no.offsetHeight / 2 });
    }
    const pairs: [string, string, "dependencia" | "dependente"][] = [
      ...sel.dependencies.map((id): [string, string, "dependencia"] => [id, sel.id, "dependencia"]),
      ...sel.dependents.map((id): [string, string, "dependente"] => [sel.id, id, "dependente"]),
    ];
    const paths: Arcs["paths"] = [];
    for (const [from, to, role] of pairs) {
      const a = nodes.get(from);
      const b = nodes.get(to);
      if (!a || !b) continue;
      const rise = Math.min(a.y - 40, 26 + Math.abs(b.x - a.x) * 0.16);
      const top = a.y - rise;
      paths.push({ d: `M${a.x},${a.y} C${a.x},${top} ${b.x},${top} ${b.x},${b.y}`, role, key: `${from}>${to}` });
    }
    setArcs({ w: cena.scrollWidth, h: cena.scrollHeight, paths });
  }, [scrollerRef]);

  useLayoutEffect(() => {
    measure();
  }, [measure, items, selectedId, mobile, theme]);
  useEffect(() => {
    window.addEventListener("resize", measure);
    return () => window.removeEventListener("resize", measure);
  }, [measure]);

  // câmera (profundidade), prévia do gesto, arraste, eco e toque: tudo direto no DOM
  useEffect(() => {
    const sc = scrollerRef.current;
    if (!sc) return;
    let frame = 0;
    let settle = 0;
    let inertia = 0;
    const update = () => {
      frame = 0;
      const half = sc.clientWidth / 2;
      const radius = Math.max(half, 1);
      const mid = sc.scrollLeft + half;
      // leitura de todos os cartões primeiro e escrita depois: sem forçar layout a cada item
      const lis = sc.querySelectorAll<HTMLElement>(".rm-item");
      const dxs: number[] = [];
      let nearest: HTMLElement | null = null;
      let min = Infinity;
      lis.forEach((li) => {
        const dx = li.offsetLeft + li.offsetWidth / 2 - mid;
        dxs.push(dx);
        if (Math.abs(dx) < min) {
          min = Math.abs(dx);
          nearest = li;
        }
      });
      if (live.current.motion) {
        lis.forEach((li, i) => {
          const p = Math.min(1, Math.abs(dxs[i]) / radius).toFixed(3);
          if (li.dataset.p === p) return;
          li.dataset.p = p;
          li.style.setProperty("--p", p);
          li.style.setProperty("--lado", dxs[i] < 0 ? "1" : "-1");
        });
      }
      // no celular, enquanto o dedo move a linha, o plano principal acompanha a Change do centro
      const id = (nearest as HTMLElement | null)?.dataset.id;
      if (gesture.current && id && id !== preview.current) {
        preview.current = id;
        live.current.onPreview(id);
      }
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };
    const onScroll = () => {
      schedule();
      if (!gesture.current) return;
      sc.classList.add("rm-rolando");
      clearTimeout(settle);
      settle = window.setTimeout(() => {
        gesture.current = false;
        sc.classList.remove("rm-rolando");
        const id = preview.current;
        preview.current = null;
        if (id && id !== live.current.selected?.id) live.current.onSettle(id);
        else live.current.onPreview(null);
      }, SETTLE_MS);
    };
    const onTouch = () => {
      if (!live.current.mobile) return;
      gesture.current = true;
      live.current.onInteract();
    };

    // eco ao passar o mouse: acende os vizinhos diretos sem mudar a seleção
    const onOver = (ev: PointerEvent) => {
      const b = (ev.target as HTMLElement).closest<HTMLElement>(".rm-cartao");
      if (!b || ev.pointerType === "touch") return;
      const c = live.current.items.find((x) => x.id === b.dataset.id);
      if (!c) return;
      const near = new Set([...c.dependencies, ...c.dependents]);
      for (const x of sc.querySelectorAll<HTMLElement>(".rm-cartao")) x.classList.toggle("rm-eco", near.has(x.dataset.id!));
    };
    const onLeave = () => sc.querySelectorAll(".rm-eco").forEach((x) => x.classList.remove("rm-eco"));

    // arrastar a linha com o mouse, com inércia; no toque vale a rolagem nativa
    let start: { x: number; scroll: number; id: number } | null = null;
    let last = 0;
    let vel = 0;
    const onDown = (ev: PointerEvent) => {
      if (ev.pointerType !== "mouse" || ev.button !== 0) return;
      cancelAnimationFrame(inertia);
      start = { x: ev.clientX, scroll: sc.scrollLeft, id: ev.pointerId };
      last = ev.clientX;
      vel = 0;
      dragged.current = false;
    };
    const onMove = (ev: PointerEvent) => {
      if (!start || ev.pointerId !== start.id) return;
      const dx = ev.clientX - start.x;
      if (!dragged.current && Math.abs(dx) > 5) {
        dragged.current = true;
        live.current.onInteract();
        sc.setPointerCapture(ev.pointerId);
        sc.classList.add("rm-arrastando");
      }
      if (dragged.current) {
        sc.scrollLeft = start.scroll - dx;
        vel = ev.clientX - last;
        last = ev.clientX;
      }
    };
    const onUp = () => {
      if (!start) return;
      start = null;
      sc.classList.remove("rm-arrastando");
      if (!dragged.current) return;
      setTimeout(() => (dragged.current = false), 0); // o click que encerra o arrasto é ignorado uma vez
      if (!live.current.motion) return;
      const glide = () => {
        if (Math.abs(vel) < 0.4) return;
        sc.scrollLeft -= vel;
        vel *= 0.93;
        inertia = requestAnimationFrame(glide);
      };
      glide();
    };

    sc.addEventListener("scroll", onScroll, { passive: true });
    sc.addEventListener("touchstart", onTouch, { passive: true });
    sc.addEventListener("pointerover", onOver);
    sc.addEventListener("pointerleave", onLeave);
    sc.addEventListener("pointerdown", onDown);
    sc.addEventListener("pointermove", onMove);
    sc.addEventListener("pointerup", onUp);
    sc.addEventListener("pointercancel", onUp);
    window.addEventListener("resize", schedule);
    schedule();
    return () => {
      sc.removeEventListener("scroll", onScroll);
      sc.removeEventListener("touchstart", onTouch);
      sc.removeEventListener("pointerover", onOver);
      sc.removeEventListener("pointerleave", onLeave);
      sc.removeEventListener("pointerdown", onDown);
      sc.removeEventListener("pointermove", onMove);
      sc.removeEventListener("pointerup", onUp);
      sc.removeEventListener("pointercancel", onUp);
      window.removeEventListener("resize", schedule);
      cancelAnimationFrame(frame);
      cancelAnimationFrame(inertia);
      clearTimeout(settle);
    };
  }, [scrollerRef]);

  // a lista mudou (filtro, dados): recalcula a profundidade dos cartões
  useEffect(() => {
    scrollerRef.current?.dispatchEvent(new Event("scroll"));
  }, [items, motion, scrollerRef]);

  const roleOf = (id: string): Role | undefined =>
    !selected ? undefined : id === selected.id ? "atual" : select!.deps.has(id) ? "dependencia" : select!.dependents.has(id) ? "dependente" : undefined;

  return (
    <div
      ref={scrollerRef}
      className={`rm-raias${selected ? " rm-com-foco" : ""}`}
      role="region"
      aria-label={T.roadmap.line}
      tabIndex={0}
      onClick={(ev) => {
        if (dragged.current) {
          dragged.current = false;
          return;
        }
        const b = (ev.target as HTMLElement).closest<HTMLElement>(".rm-cartao");
        if (b?.dataset.id) props.onPick(b.dataset.id);
      }}
      onKeyDown={(ev) => {
        if (ev.key === "ArrowRight" || ev.key === "ArrowLeft") {
          ev.preventDefault();
          props.onStep(ev.key === "ArrowRight" ? 1 : -1);
        } else if (ev.key === "Home" || ev.key === "End") {
          ev.preventDefault();
          props.onEdge(ev.key === "End");
        }
      }}
    >
      <div className="rm-cena">
        <ol className="rm-lista">
          {items.map((c, i) => (
            <Card key={c.id} c={c} i={i} marker={i === 0 || items[i - 1].phase.id !== c.phase.id} role={roleOf(c.id)} now={c.id === nowId} />
          ))}
        </ol>
        {arcs && selected && (
          <svg className="rm-conexoes" width={arcs.w} height={arcs.h} aria-hidden="true">
            {arcs.paths.map((a, i) => (
              <Fragment key={a.key}>
                <path id={`rm-arco-${i}`} d={a.d} data-papel={a.role} pathLength={a.role === "dependencia" ? 1 : undefined} style={{ "--atraso": `${i * 60}ms` } as React.CSSProperties} />
                {motion && (
                  <circle r="3" data-papel={a.role}>
                    <animateMotion dur={`${(1.6 + (i % 4) * 0.35).toFixed(2)}s`} begin={`${(0.5 + i * 0.12).toFixed(2)}s`} repeatCount="indefinite" keyPoints="0;1" keyTimes="0;1" calcMode="spline" keySplines=".45 0 .55 1">
                      <mpath href={`#rm-arco-${i}`} />
                    </animateMotion>
                  </circle>
                )}
              </Fragment>
            ))}
          </svg>
        )}
      </div>
    </div>
  );
}
