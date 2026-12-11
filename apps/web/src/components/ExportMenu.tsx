// Botão "Exportar" com menu de escopo, formatos e impressão (criarMenu do viewer), e a ação "Exportar imagem" de cada
// bloco visual (PNG ou SVG do bloco).
import { useContext, useEffect, useId, useRef, useState } from "react";
import { CanvasCtx } from "../canvas/context";
import type { ExportFormat, ExportScope } from "../canvas/export";
import { T } from "../i18n";

const X = T.reader.exportar;

export type ExportChoice = ExportFormat | "print";

interface Props {
  /** o que fazer com a escolha */
  onChoose: (choice: ExportChoice, scope: ExportScope) => void;
  formats?: ExportFormat[];
  /** escopo fixo: sem seletor de escopo nem impressão */
  scope?: ExportScope;
  label: string;
  title?: string;
  ariaLabel?: string;
  className?: string;
}

export function ExportMenu({ onChoose, formats = ["html", "svg", "png", "md"], scope: fixed, label, title, ariaLabel, className }: Props) {
  const id = useId().replace(/:/g, "");
  const [open, setOpen] = useState(false);
  const [scope, setScope] = useState<ExportScope>(fixed ?? "documento");
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const items = () => Array.from(box.current?.querySelectorAll<HTMLElement>("[role^=menuitem]") ?? []);
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", away, true);
    return () => document.removeEventListener("pointerdown", away, true);
  }, [open]);
  const openMenu = (focus: boolean) => {
    setOpen(true);
    if (focus) requestAnimationFrame(() => items()[0]?.focus());
  };
  const close = (back: boolean) => {
    setOpen(false);
    if (back) button.current?.focus();
  };
  const choose = (c: ExportChoice) => {
    close(true);
    onChoose(c, scope);
  };
  return (
    <div className="exportar" ref={box}>
      <button
        ref={button}
        type="button"
        id={`exp-${id}`}
        className={className}
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={`exp-${id}-menu`}
        aria-label={ariaLabel}
        title={title ?? X.title}
        onClick={() => (open ? close(false) : openMenu(true))}
        onKeyDown={(e) => {
          if (e.key === "ArrowDown") {
            e.preventDefault();
            openMenu(true);
          }
        }}
      >
        {label}
      </button>
      <div
        id={`exp-${id}-menu`}
        className="exportar-menu"
        role="menu"
        aria-label={title ?? X.title}
        hidden={!open}
        onKeyDown={(e) => {
          const list = items();
          const i = list.indexOf(document.activeElement as HTMLElement);
          if (e.key === "Escape" || e.key === "Tab") {
            if (e.key === "Escape") e.preventDefault();
            close(e.key === "Escape");
          } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            list[(i + (e.key === "ArrowDown" ? 1 : list.length - 1)) % list.length]?.focus();
          } else if (e.key === "Home" || e.key === "End") {
            e.preventDefault();
            list[e.key === "Home" ? 0 : list.length - 1]?.focus();
          }
        }}
      >
        {!fixed && (
          <>
            {(["documento", "secao"] as const).map((s) => (
              <button key={s} type="button" role="menuitemradio" data-escopo={s} aria-checked={scope === s} tabIndex={-1} onClick={() => setScope(s)}>
                {X.scopes[s]}
              </button>
            ))}
            <div role="separator" />
          </>
        )}
        {formats.map((f) => (
          <button key={f} type="button" role="menuitem" data-formato={f} tabIndex={-1} onClick={() => choose(f)}>
            <strong>{X.formats[f][0]}</strong>
            <small>{X.formats[f][1]}</small>
          </button>
        ))}
        {!fixed && (
          <>
            <div role="separator" />
            <button type="button" role="menuitem" data-acao="imprimir" tabIndex={-1} onClick={() => choose("print")}>
              <strong>{X.print}</strong>
              <small>{X.printHint}</small>
            </button>
          </>
        )}
      </div>
    </div>
  );
}

/** "Exportar imagem" de um bloco visual (diagrama, padrão, gráfico ou recorte do grafo). */
export function BlockExport({ id, label }: { id: string; label: string }) {
  const ctx = useContext(CanvasCtx);
  if (!ctx?.exporter) return null;
  const run = ctx.exporter.run;
  return (
    <div className="bloco-exportar">
      <ExportMenu
        formats={["png", "svg"]}
        scope="bloco"
        className="fantasma"
        label={X.image}
        ariaLabel={X.imageOf(label)}
        title={X.imageTitle}
        onChoose={(c) => c !== "print" && void run(c, "bloco", { block: id })}
      />
    </div>
  );
}
