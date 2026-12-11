// Índice lateral que acompanha a rolagem (Change e spec): no desktop uma coluna fixa, no celular uma faixa horizontal
// presa ao topo. O item da seção visível fica marcado (`aria-current`); clicar leva à seção e guarda `secao=`/`req=` na URL.
import { useEffect, useRef, useState } from "react";
import { reducedMotion } from "../../canvas/storage";
import { Icon, type IconName } from "../../components/Icon";

export interface IndexItem {
  id: string;
  label: string;
  icon?: IconName;
  /** marca curta antes do rótulo (R1, R2…) */
  mark?: string;
}

/** Id da seção que está no topo da leitura. `anchor(id)` dá o id do elemento observado (a seção inteira, não o título). */
export function useScrollSpy(ids: string[], anchor: (id: string) => string): string | undefined {
  const [current, setCurrent] = useState<string | undefined>();
  const key = ids.join("|");
  useEffect(() => {
    if (!("IntersectionObserver" in window)) return;
    const visible = new Map<string, boolean>();
    const observer = new IntersectionObserver(
      (entries) => {
        for (const e of entries) visible.set(e.target.id, e.isIntersecting);
        // a primeira visível na ordem do documento
        const hit = ids.find((id) => visible.get(anchor(id)));
        if (hit) setCurrent(hit);
      },
      { rootMargin: "-120px 0px -55% 0px" },
    );
    for (const id of ids) {
      const el = document.getElementById(anchor(id));
      if (el) observer.observe(el);
    }
    return () => observer.disconnect();
    // `ids` entra pela chave: a lista muda de identidade a cada render
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, anchor]);
  return current;
}

/** Rola até o título `domId` (e foca, para leitores de tela); devolve se o elemento existe. */
export function scrollToHeading(domId: string, focus = true): boolean {
  const el = document.getElementById(domId);
  if (!el) return false;
  el.scrollIntoView({ block: "start", behavior: reducedMotion() ? "auto" : "smooth" });
  if (focus) el.focus({ preventScroll: true });
  return true;
}

export function ReadingIndex({ title, label, items, current, onGo }: { title: string; label: string; items: IndexItem[]; current?: string; onGo: (id: string) => void }) {
  const list = useRef<HTMLOListElement>(null);
  // na faixa horizontal do celular, o item atual acompanha a leitura
  useEffect(() => {
    const ol = list.current;
    const item = ol?.querySelector<HTMLElement>('[aria-current="true"]');
    if (ol && item && ol.scrollWidth > ol.clientWidth + 4) ol.scrollTo({ left: (item.parentElement?.offsetLeft ?? 0) - 16, behavior: "auto" });
  }, [current]);
  return (
    <nav className="ch-indice" aria-label={label}>
      <p className="ch-indice-titulo" aria-hidden="true">
        {title}
      </p>
      <ol ref={list}>
        {items.map((it) => (
          <li key={it.id}>
            <button type="button" aria-current={it.id === current ? "true" : undefined} onClick={() => onGo(it.id)}>
              {it.icon && (
                <span className="ch-ico" aria-hidden="true">
                  <Icon name={it.icon} />
                </span>
              )}
              {it.mark && (
                <span className="ch-req-num-mini" aria-hidden="true">
                  {it.mark}
                </span>
              )}
              <span>{it.label}</span>
            </button>
          </li>
        ))}
      </ol>
    </nav>
  );
}

const USER_INPUT = ["wheel", "touchstart", "pointerdown", "keydown"] as const;
const SETTLE_MS = 2500;

/** Rola até `id` quando ele passa a existir (vem da URL: `secao=`, `req=`). */
export function useScrollOnce(id: string | undefined, domId: (id: string) => string, ready: boolean) {
  const done = useRef<string | undefined>(undefined);
  const initial = useRef(id);
  useEffect(() => {
    if (!id || !ready || done.current === id) return;
    let observer: ResizeObserver | undefined;
    let settled: ReturnType<typeof setTimeout> | undefined;
    const stop = () => {
      observer?.disconnect();
      clearTimeout(settled);
      for (const e of USER_INPUT) window.removeEventListener(e, stop);
    };
    const start = setTimeout(() => {
      const target = document.getElementById(domId(id));
      if (!target) return;
      done.current = id;
      if (id !== initial.current) {
        scrollToHeading(domId(id), false);
        return;
      }
      // ao abrir pela URL, diagramas e nós citados chegam depois e empurram o alvo: acompanha até assentar
      const pin = () => target.scrollIntoView({ block: "start", behavior: "auto" });
      pin();
      observer = new ResizeObserver(pin);
      observer.observe(document.body);
      for (const e of USER_INPUT) window.addEventListener(e, stop, { passive: true });
      settled = setTimeout(stop, SETTLE_MS);
    }, 0);
    return () => {
      clearTimeout(start);
      stop();
    };
  }, [id, ready, domId]);
}
