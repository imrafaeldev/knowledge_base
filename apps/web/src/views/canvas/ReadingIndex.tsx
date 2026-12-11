// Índice de leitura: a barra com a seção atual, o progresso, "Continuar em" e o Foco; a lista de seções (menu no
// desktop, folha inferior no celular) e a navegação do Foco (anterior, posição, próxima).
import { useEffect, useRef } from "react";
import { Icon } from "../../components/Icon";
import { Hl } from "../../components/Highlight";
import { Sheet, announce } from "../../components/ui";
import { T } from "../../i18n";
import { closeSheet, openSheet, useMobile, useSheet } from "../../layers";
import type { Reading } from "./useReading";

const R = T.reader.reading;
export const INDEX_SHEET = "indice";

/** O índice está aberto? No celular, é a folha; no desktop, o menu da barra. */
export function useIndexOpen(reading: Reading): boolean {
  const mobile = useMobile();
  const sheet = useSheet();
  return mobile ? sheet.open === INDEX_SHEET : reading.indexOpen;
}

function toggleIndex(reading: Reading, mobile: boolean, open: boolean, from?: HTMLElement | null) {
  if (mobile) {
    if (open) closeSheet();
    else openSheet(INDEX_SHEET, from);
  } else reading.setIndexOpen(!open);
}

function IndexList({ reading, onPick }: { reading: Reading; onPick: (id: string) => void }) {
  const current = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    current.current?.scrollIntoView({ block: "center" });
  }, []);
  return (
    <ol className="indice-lista" id="indice-lista">
      {reading.units.map((u, i) => {
        const here = u.id === reading.section;
        const done = reading.read.has(u.id);
        return (
          <li key={u.id}>
            <button
              ref={here ? current : undefined}
              type="button"
              data-ir={u.id}
              aria-current={here ? "true" : undefined}
              className={done ? "lida" : undefined}
              onClick={() => onPick(u.id)}
            >
              <span className="indice-num" aria-hidden="true">
                {i + 1}
              </span>
              <span className="indice-txt">
                <strong>
                  <Hl text={u.titulo} />
                </strong>
                {u.pergunta && (
                  <small className="indice-pergunta">
                    <Hl text={u.pergunta} />
                  </small>
                )}
                {u.lead && (
                  <small>
                    <Hl text={u.lead} />
                  </small>
                )}
              </span>
              <span className="indice-lida">{here ? R.reading : done ? R.read : ""}</span>
            </button>
          </li>
        );
      })}
    </ol>
  );
}

export function ReadingBar({ reading }: { reading: Reading }) {
  const mobile = useMobile();
  const open = useIndexOpen(reading);
  const box = useRef<HTMLElement>(null);
  const { position: pos, units } = reading;
  const current = units.find((u) => u.id === reading.section);
  const readCount = units.filter((u) => reading.read.has(u.id)).length;

  // desktop: tocar fora do índice o fecha
  useEffect(() => {
    if (mobile || !open) return;
    const away = (e: PointerEvent) => {
      const t = e.target as HTMLElement;
      if (!box.current?.contains(t) && !t.closest(".foco-nav .pos")) reading.setIndexOpen(false);
    };
    document.addEventListener("pointerdown", away, true);
    return () => document.removeEventListener("pointerdown", away, true);
  }, [mobile, open, reading]);

  const pick = (id: string) => {
    if (mobile) closeSheet({ keepFocus: true });
    else reading.setIndexOpen(false);
    reading.go(id, { focusTitle: true });
  };
  const list = <IndexList reading={reading} onPick={pick} />;
  return (
    <>
      <nav ref={box} className={`indice${open ? " aberta" : ""}`} aria-label={R.index}>
        <div className="indice-linha">
          <button
            type="button"
            className="indice-botao"
            aria-expanded={open}
            aria-controls="indice-lista"
            title={R.toggleIndex}
            onClick={(e) => toggleIndex(reading, mobile, open, e.currentTarget)}
          >
            <span className="indice-pos">{R.position(pos.n, pos.total)}</span>
            <span className="indice-atual">{current?.titulo}</span>
            <span className="indice-seta" aria-hidden="true">
              ▾
            </span>
          </button>
          {reading.resume && (
            <button
              type="button"
              className="continuar"
              onClick={() => {
                const id = reading.resume!;
                reading.go(id, { focusTitle: true });
              }}
            >
              {R.resume(units.find((u) => u.id === reading.resume)?.titulo ?? "")}
            </button>
          )}
          <button type="button" className="foco-botao" aria-pressed={reading.focus} title={R.focusTitle} onClick={reading.toggleFocus}>
            {R.focus}
          </button>
        </div>
        <div
          className="indice-progresso"
          role="progressbar"
          aria-label={R.progress}
          aria-valuemin={0}
          aria-valuemax={units.length}
          aria-valuenow={readCount}
          aria-valuetext={R.progressText(readCount, units.length)}
        >
          <span style={{ width: `${Math.round((readCount / units.length) * 100)}%` }} />
        </div>
        {!mobile && open && list}
      </nav>
      <Sheet id={INDEX_SHEET} title={R.sections}>
        {list}
      </Sheet>
      {mobile && (
        <button
          type="button"
          className="indice-atalho"
          aria-controls="indice-lista"
          aria-expanded={open}
          aria-label={R.sectionsAt(pos.n, pos.total)}
          onClick={(e) => toggleIndex(reading, mobile, open, e.currentTarget)}
        >
          <Icon name="menu" />
          <span className="indice-atalho-pos">{R.short(pos.n, pos.total)}</span>
        </button>
      )}
    </>
  );
}

/** Anterior / posição / próxima, no fim do documento em Foco. */
export function FocusNav({ reading }: { reading: Reading }) {
  const mobile = useMobile();
  const open = useIndexOpen(reading);
  const { position: pos } = reading;
  if (!reading.focus) return null;
  return (
    <nav className="guia foco-nav" aria-label={R.focusNav}>
      <button type="button" disabled={!pos.previous} onClick={() => reading.step(-1)}>
        {R.previous}
      </button>
      <button
        type="button"
        className="pos"
        aria-live="polite"
        aria-controls="indice-lista"
        title={R.sections}
        onClick={(e) => {
          toggleIndex(reading, mobile, open, e.currentTarget);
          if (!mobile) announce(R.position(pos.n, pos.total));
        }}
      >
        {R.position(pos.n, pos.total)}
      </button>
      <button type="button" disabled={!pos.next} onClick={() => reading.step(1)}>
        {R.next}
      </button>
    </nav>
  );
}
