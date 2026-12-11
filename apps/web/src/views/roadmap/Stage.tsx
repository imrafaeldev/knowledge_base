// Plano principal: o capítulo, o título, a meta e o progresso da Change em foco, mais "a seguir na linha", o código de
// tempo e (no celular) a dica de gesto. Deslizar o plano para os lados troca de Change.
import { type RefObject, useRef } from "react";
import { changeStateLabel, T } from "../../i18n";
import { focusMeta, isNoPhase, pad2, phaseName, plainTitle, type RmChange, tasksPct } from "./model";

export function Stage({
  stageRef,
  change,
  index,
  total,
  next,
  onNext,
  hint,
  onSwipe,
}: {
  stageRef: RefObject<HTMLElement | null>;
  change: RmChange | null;
  index: number;
  total: number;
  next: RmChange | null;
  onNext: (id: string) => void;
  hint: boolean;
  /** deslizar o plano: +1 para a seguinte, -1 para a anterior */
  onSwipe: (dir: 1 | -1) => void;
}) {
  const R = T.roadmap;
  const drag = useRef<{ x: number; y: number } | null>(null);
  const reset = (el: HTMLElement) => {
    el.classList.remove("rm-puxando");
    el.style.removeProperty("--arraste");
  };
  const end = (ev: React.PointerEvent<HTMLElement>, ok: boolean) => {
    if (!drag.current) return;
    const dx = ev.clientX - drag.current.x;
    drag.current = null;
    reset(ev.currentTarget);
    if (ok && Math.abs(dx) > 50) onSwipe(dx < 0 ? 1 : -1);
  };
  return (
    <section
      ref={stageRef}
      className="rm-foco"
      aria-label={R.focusLabel}
      data-estado={change ? change.state : "neutro"}
      onPointerDown={(ev) => {
        if (ev.pointerType === "mouse" || (ev.target as HTMLElement).closest("button")) return;
        drag.current = { x: ev.clientX, y: ev.clientY };
      }}
      onPointerMove={(ev) => {
        if (!drag.current) return;
        const dx = ev.clientX - drag.current.x;
        if (Math.abs(ev.clientY - drag.current.y) > Math.abs(dx)) return;
        ev.currentTarget.style.setProperty("--arraste", `${dx * 0.35}px`);
        ev.currentTarget.classList.add("rm-puxando");
      }}
      onPointerUp={(ev) => end(ev, true)}
      onPointerCancel={(ev) => end(ev, false)}
    >
      <span className="rm-mira" aria-hidden="true">
        <i />
        <i />
        <i />
        <i />
      </span>
      <p className="rm-capitulo" data-corte>
        {change ? (isNoPhase(change) ? R.noPhase : R.chapterOf(change.phase.id, phaseName(change.phase))) : R.projectRoad}
      </p>
      <h2 data-corte>{change ? plainTitle(change.title) : R.pathTitle}</h2>
      <p className="rm-foco-meta" data-corte>
        {change ? focusMeta(change, changeStateLabel(change.state)) : total > 0 ? R.pickNode : R.pathMeta}
      </p>
      {change && change.tasks.total > 0 && (
        <div className="rm-foco-barra" data-corte>
          <i style={{ width: `${tasksPct(change)}%` }} />
        </div>
      )}
      {next && (
        <button type="button" className="rm-proxima" onClick={() => onNext(next.id)}>
          {R.next(plainTitle(next.title))}
        </button>
      )}
      <span className="rm-timecode" aria-hidden="true">
        {total ? `${change ? `${change.phase.id} · ` : ""}${index < 0 ? "--" : pad2(index + 1)} / ${pad2(total)}` : ""}
      </span>
      {hint && (
        <span className="rm-dica-gesto" aria-hidden="true">
          <i />
          {R.swipeHint}
        </span>
      )}
    </section>
  );
}
