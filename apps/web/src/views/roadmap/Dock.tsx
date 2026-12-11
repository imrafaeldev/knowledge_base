// Doca de navegação: minimapa (scrub) com marcas por estado, transporte (anterior, assistir, seguinte, posição, "ir ao
// agora") e, no celular, a alça e a prévia do detalhe que abrem a folha. No desktop a doca é só um agrupamento.
import { type RefObject, useEffect, useRef } from "react";
import { T } from "../../i18n";
import { openSheet } from "../../layers";
import { DetailMeta } from "./Detail";
import type { RmChange } from "./model";

export const DETAIL_SHEET = "rm-detail";

function Scrub({ scrollerRef, items, index, onPick, onInteract }: { scrollerRef: RefObject<HTMLDivElement | null>; items: RmChange[]; index: number; onPick: (id: string) => void; onInteract: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const win = useRef<HTMLSpanElement>(null);
  const live = useRef({ items, onPick, onInteract });
  live.current = { items, onPick, onInteract };

  // a janela do minimapa acompanha a rolagem da linha (direto no DOM)
  useEffect(() => {
    const sc = scrollerRef.current;
    const w = win.current;
    if (!sc || !w) return;
    let frame = 0;
    const update = () => {
      frame = 0;
      const total = sc.scrollWidth || 1;
      w.style.left = `${(sc.scrollLeft / total) * 100}%`;
      w.style.width = `${Math.min(100, (sc.clientWidth / total) * 100)}%`;
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };
    sc.addEventListener("scroll", schedule, { passive: true });
    const ro = new ResizeObserver(schedule);
    ro.observe(sc);
    if (sc.firstElementChild) ro.observe(sc.firstElementChild);
    schedule();
    return () => {
      sc.removeEventListener("scroll", schedule);
      ro.disconnect();
      cancelAnimationFrame(frame);
    };
  }, [scrollerRef, items]);

  // arrastar move a câmera; tocar sem arrastar seleciona a Change daquele ponto
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    let active: { x: number; moved: boolean } | null = null;
    const frac = (ev: PointerEvent) => {
      const r = el.getBoundingClientRect();
      return Math.min(1, Math.max(0, (ev.clientX - r.left) / r.width));
    };
    const aim = (f: number) => {
      const sc = scrollerRef.current;
      if (sc) sc.scrollLeft = f * sc.scrollWidth - sc.clientWidth / 2;
    };
    const down = (ev: PointerEvent) => {
      if (!live.current.items.length) return;
      live.current.onInteract();
      active = { x: ev.clientX, moved: false };
      el.setPointerCapture(ev.pointerId);
      el.classList.add("rm-ativo");
      aim(frac(ev));
    };
    const move = (ev: PointerEvent) => {
      if (!active) return;
      if (Math.abs(ev.clientX - active.x) > 4) active.moved = true;
      aim(frac(ev));
    };
    const up = (ev: PointerEvent) => {
      if (!active) return;
      el.classList.remove("rm-ativo");
      if (!active.moved) {
        const list = live.current.items;
        const c = list[Math.min(list.length - 1, Math.floor(frac(ev) * list.length))];
        if (c) live.current.onPick(c.id);
      }
      active = null;
    };
    const cancel = () => {
      active = null;
      el.classList.remove("rm-ativo");
    };
    el.addEventListener("pointerdown", down);
    el.addEventListener("pointermove", move);
    el.addEventListener("pointerup", up);
    el.addEventListener("pointercancel", cancel);
    return () => {
      el.removeEventListener("pointerdown", down);
      el.removeEventListener("pointermove", move);
      el.removeEventListener("pointerup", up);
      el.removeEventListener("pointercancel", cancel);
    };
  }, [scrollerRef]);

  return (
    <div ref={box} className="rm-scrub" aria-hidden="true">
      <div className="rm-scrub-marcas">
        {items.map((c) => (
          <i key={c.id} data-estado={c.state} />
        ))}
      </div>
      <span ref={win} className="rm-scrub-janela" />
      {index >= 0 && <span className="rm-scrub-cabeca" style={{ left: `${((index + 0.5) / items.length) * 100}%` }} />}
    </div>
  );
}

export function Dock({
  scrollerRef,
  items,
  selected,
  index,
  playing,
  onToggle,
  onStep,
  onNow,
  nowDisabled,
  onPick,
  onInteract,
  mobile,
}: {
  scrollerRef: RefObject<HTMLDivElement | null>;
  items: RmChange[];
  selected: RmChange | null;
  index: number;
  playing: boolean;
  onToggle: () => void;
  onStep: (delta: number) => void;
  onNow: () => void;
  nowDisabled: boolean;
  onPick: (id: string) => void;
  onInteract: () => void;
  mobile: boolean;
}) {
  const R = T.roadmap;
  const dock = useRef<HTMLDivElement>(null);
  const handle = useRef<HTMLButtonElement>(null);
  const pull = useRef<{ y: number; moved: boolean } | null>(null);

  const open = () => {
    onInteract();
    openSheet(DETAIL_SHEET, handle.current, "half");
  };
  // alça e prévia: tocar abre a folha; puxar para cima também (a doca acompanha o dedo)
  const pullProps = {
    onPointerDown: (ev: React.PointerEvent) => {
      pull.current = { y: ev.clientY, moved: false };
    },
    onPointerMove: (ev: React.PointerEvent) => {
      const p = pull.current;
      if (!p) return;
      const dy = ev.clientY - p.y;
      if (Math.abs(dy) > 8) p.moved = true;
      dock.current?.style.setProperty("--puxao", `${Math.max(-40, Math.min(60, dy))}px`);
    },
    onPointerUp: (ev: React.PointerEvent) => {
      const p = pull.current;
      pull.current = null;
      dock.current?.style.removeProperty("--puxao");
      if (!p) return;
      const dy = ev.clientY - p.y;
      if (p.moved ? dy < -24 : !(ev.target as HTMLElement).closest("button, a")) open();
    },
    onPointerCancel: () => {
      pull.current = null;
      dock.current?.style.removeProperty("--puxao");
    },
  };

  return (
    <div ref={dock} className="rm-doca">
      {mobile && selected && (
        <>
          <button ref={handle} type="button" className="rm-alca" aria-haspopup="dialog" {...pullProps} onClick={open}>
            <span className="rm-alca-traco" aria-hidden="true" />
            <span className="rm-alca-txt">{R.handle}</span>
          </button>
          <div className="rm-doca-det" {...pullProps}>
            <DetailMeta change={selected} />
          </div>
        </>
      )}
      <Scrub scrollerRef={scrollerRef} items={items} index={index} onPick={onPick} onInteract={onInteract} />
      <div className="rm-controles" role="group" aria-label={R.controls}>
        <div className="rm-transporte">
          <button type="button" aria-label={R.previous} disabled={index <= 0} onClick={() => onStep(-1)}>
            ←
          </button>
          <button type="button" className="rm-play" aria-pressed={playing} disabled={items.length < 2} onClick={onToggle}>
            <span className="rm-play-icone" aria-hidden="true" />
            <span className="rm-play-txt">{playing ? R.pause : R.watch}</span>
            {playing && <span className="rm-tempo" key={selected?.id} aria-hidden="true" />}
          </button>
          <button type="button" aria-label={R.nextChange} disabled={!items.length || index === items.length - 1} onClick={() => onStep(1)}>
            →
          </button>
          <span className="rm-posicao" aria-live="polite">
            {R.position(index, items.length)}
          </span>
        </div>
        <p className="rm-dica">
          {R.hint} <kbd>{R.hintKey}</kbd> {R.hintAfter}
        </p>
        <button type="button" className="rm-agora-btn" disabled={nowDisabled} onClick={onNow}>
          {R.goNow}
        </button>
      </div>
    </div>
  );
}
