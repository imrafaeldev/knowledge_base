// Componentes base de todas as telas. Antes de criar um componente numa tela, veja se ele já está aqui:
//
//   <ScreenHeader title sub actions back />    cabeçalho de tela (h1, subtítulo, ações, link de volta)
//   <Async of={recurso}>{(dados) => …}</Async>  carregamento, erro com "tentar de novo" e dados (data.ts)
//   <Loading/> <Failure/> <Empty/> <Notice/>     estados: carregando, erro, vazio, aviso (info, atencao, perigo, ok)
//   <Panel title actions>                        cartão de conteúdo
//   <List> + <ListItem href title meta>          lista de itens navegáveis
//   <FilterChips options selected onChange>      filtro por chips com contagem e "todos/nenhum"
//   <Tabs items active>                          abas (botões ou links de rota)
//   <Sheet id title desktop>                     folha móvel (uma por vez, véu, foco, Voltar); no desktop, `desktop`
//   <CopyButton text>                            copiar para a área de transferência, com anúncio
//   announce("texto")                            anúncio para leitores de tela (região aria-live do Shell)
import { type ReactNode, useEffect, useId, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import type { ApiError } from "../api";
import type { Resource } from "../data";
import { fmt, T } from "../i18n";
import { closeSheet, registerSheet, setSheetHeight, useMobile, useSheet } from "../layers";
import { Icon, type IconName } from "./Icon";

// ------------------------------------------------------------------ acessibilidade

let message = "";
const announceListeners = new Set<() => void>();

/** Anuncia `text` aos leitores de tela (região aria-live única, em `<Announcer/>`). */
export function announce(text: string) {
  message = "";
  announceListeners.forEach((l) => l());
  requestAnimationFrame(() => {
    message = text;
    announceListeners.forEach((l) => l());
  });
}

export function Announcer() {
  const text = useSyncExternalStore(
    (cb) => {
      announceListeners.add(cb);
      return () => announceListeners.delete(cb);
    },
    () => message,
    () => "",
  );
  return (
    <div className="vh" aria-live="polite" aria-atomic="true" role="status">
      {text}
    </div>
  );
}

export const MAIN_ID = "conteudo";

export function SkipLink() {
  return (
    <a className="skip" href={`#${MAIN_ID}`} onClick={(e) => {
      // o hash é da rota: só move o foco
      e.preventDefault();
      document.getElementById(MAIN_ID)?.focus();
    }}>
      {T.app.skip}
    </a>
  );
}

// ------------------------------------------------------------------ estados

export function Loading({ what = T.ui.loading }: { what?: string }) {
  return (
    <div className="estado carregando" role="status" aria-live="polite">
      <span className="spinner" aria-hidden="true" />
      {what}
    </div>
  );
}

export function Failure({ error, retry }: { error: Error | ApiError; retry?: () => void }) {
  const hint = "hint" in error ? error.hint : undefined;
  return (
    <div className="estado falha" role="alert">
      <Icon name="alerta" />
      <div>
        <strong>{T.errors.title}</strong> <span>{error.message}</span>
        {hint && <p className="dica">{hint}</p>}
      </div>
      {retry && (
        <button type="button" onClick={retry}>
          {T.ui.retry}
        </button>
      )}
    </div>
  );
}

export function Empty({ children = T.ui.empty, action }: { children?: ReactNode; action?: ReactNode }) {
  return (
    <div className="estado vazio">
      <p>{children}</p>
      {action}
    </div>
  );
}

export type Tone = "info" | "atencao" | "perigo" | "ok";

/** Aviso em linha (callout). `role="status"` para avisos que surgem depois do carregamento. */
export function Notice({ tone = "info", children, live = false }: { tone?: Tone; children: ReactNode; live?: boolean }) {
  return (
    <div className={`aviso aviso-${tone}`} role={live ? "status" : "note"}>
      {children}
    </div>
  );
}

/**
 * Mostra o recurso: carregando na primeira vez, erro com "tentar de novo", e os dados (mesmo durante a recarga em
 * segundo plano). `empty` decide quando os dados contam como vazios e `emptyText` o que dizer.
 */
export function Async<T>({
  of,
  loading,
  empty,
  emptyText,
  children,
}: {
  of: Resource<T>;
  loading?: string;
  empty?: (data: T) => boolean;
  emptyText?: ReactNode;
  children: (data: T) => ReactNode;
}) {
  if (of.data === undefined) {
    if (of.error) return <Failure error={of.error} retry={of.reload} />;
    return <Loading what={loading} />;
  }
  return (
    <>
      {of.error && <Failure error={of.error} retry={of.reload} />}
      {empty?.(of.data) ? <Empty>{emptyText}</Empty> : children(of.data)}
    </>
  );
}

// ------------------------------------------------------------------ estrutura

export function ScreenHeader({
  title,
  sub,
  actions,
  back,
  children,
}: {
  title: ReactNode;
  sub?: ReactNode;
  actions?: ReactNode;
  back?: { href: string; label: string };
  children?: ReactNode;
}) {
  return (
    <div className="tela-cab">
      {back && (
        <a className="voltar" href={back.href}>
          <Icon name="voltar" />
          {back.label}
        </a>
      )}
      <div className="tela-cab-linha">
        <div className="tela-cab-txt">
          <h1>{title}</h1>
          {sub && <p className="tela-sub">{sub}</p>}
        </div>
        {actions && <div className="tela-acoes">{actions}</div>}
      </div>
      {children}
    </div>
  );
}

export function Panel({ title, actions, children, className = "" }: { title?: ReactNode; actions?: ReactNode; children: ReactNode; className?: string }) {
  const id = useId();
  return (
    <section className={`cartao ${className}`} aria-labelledby={title ? id : undefined}>
      {(title || actions) && (
        <div className="cartao-cab">
          {title && <h2 id={id}>{title}</h2>}
          {actions}
        </div>
      )}
      {children}
    </section>
  );
}

export function List({ children, label }: { children: ReactNode; label?: string }) {
  return (
    <ul className="lista" aria-label={label}>
      {children}
    </ul>
  );
}

export function ListItem({
  href,
  title,
  meta,
  icon,
  children,
  aside,
}: {
  href?: string;
  title: ReactNode;
  meta?: ReactNode;
  icon?: IconName;
  children?: ReactNode;
  aside?: ReactNode;
}) {
  const body = (
    <>
      {icon && <Icon name={icon} className="ico lista-ico" />}
      <span className="lista-corpo">
        {meta && <span className="lista-meta">{meta}</span>}
        <strong className="lista-titulo">{title}</strong>
        {children && <span className="lista-txt">{children}</span>}
      </span>
      {aside && <span className="lista-lado">{aside}</span>}
    </>
  );
  return <li>{href ? <a href={href}>{body}</a> : <div className="lista-item">{body}</div>}</li>;
}

// ------------------------------------------------------------------ filtro por chips

export interface FilterOption {
  id: string;
  label: string;
  /** contagem mostrada no chip (facetada pela tela, se for o caso) */
  count?: number;
  /** cor do marcador (`var(--…)`) */
  color?: string;
}

/** Chips de filtro com contagem e "todos/nenhum". `selected` é a lista dos ligados. */
export function FilterChips({
  label,
  options,
  selected,
  onChange,
  feminine = false,
  bare = false,
}: {
  label: string;
  options: FilterOption[];
  selected: string[];
  onChange: (next: string[]) => void;
  feminine?: boolean;
  /** só a legenda e os chips, sem "todos/nenhum" nem "n de m" (facetas em que nada marcado é o mesmo que todos) */
  bare?: boolean;
}) {
  const on = new Set(selected);
  const toggle = (id: string) => onChange(on.has(id) ? selected.filter((s) => s !== id) : [...selected, id]);
  return (
    <fieldset className="filtro">
      <legend>
        {label} {!bare && <span className="resumo">{T.ui.countOf(selected.length, options.length)}</span>}
      </legend>
      {!bare && (
        <div className="filtro-acoes">
          <button type="button" onClick={() => onChange(options.map((o) => o.id))}>
            {feminine ? T.ui.allF : T.ui.all}
          </button>
          <button type="button" onClick={() => onChange([])}>
            {feminine ? T.ui.noneF : T.ui.none}
          </button>
        </div>
      )}
      <div className="chips" role="group" aria-label={label}>
        {options.map((o) => (
          <label key={o.id} className="chip-filtro" style={o.color ? ({ "--c": o.color } as React.CSSProperties) : undefined}>
            <input type="checkbox" checked={on.has(o.id)} onChange={() => toggle(o.id)} />
            <span className="marca" aria-hidden="true" />
            {o.label}
            {o.count !== undefined && <span className="n">{fmt(o.count)}</span>}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

// ------------------------------------------------------------------ abas

export interface TabItem {
  id: string;
  label: ReactNode;
  /** com `href`, a aba é um link de rota (troca a URL); sem, chama `onChange` */
  href?: string;
  count?: number;
}

export function Tabs({ items, active, onChange, label }: { items: TabItem[]; active: string; onChange?: (id: string) => void; label: string }) {
  const refs = useRef<(HTMLElement | null)[]>([]);
  const move = (e: React.KeyboardEvent, i: number) => {
    const d = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    if (!d) return;
    e.preventDefault();
    const next = (i + d + items.length) % items.length;
    refs.current[next]?.focus();
    if (!items[next].href) onChange?.(items[next].id);
  };
  return (
    <div className="abas" role="tablist" aria-label={label}>
      {items.map((t, i) => {
        const props = {
          role: "tab",
          "aria-selected": t.id === active,
          tabIndex: t.id === active ? 0 : -1,
          onKeyDown: (e: React.KeyboardEvent) => move(e, i),
          ref: (el: HTMLElement | null) => {
            refs.current[i] = el;
          },
        };
        const content = (
          <>
            {t.label}
            {t.count !== undefined && <span className="n">{fmt(t.count)}</span>}
          </>
        );
        return t.href ? (
          <a key={t.id} href={t.href} {...props}>
            {content}
          </a>
        ) : (
          <button key={t.id} type="button" onClick={() => onChange?.(t.id)} {...props}>
            {content}
          </button>
        );
      })}
    </div>
  );
}

// ------------------------------------------------------------------ folha móvel

/**
 * Folha do celular: uma por vez, com véu (na altura cheia), foco na abertura, Escape e Voltar do aparelho fechando.
 * Abre por `openSheet(id)` (layers.ts), em geral pela barra inferior. No desktop mostra `desktop` (ou nada).
 * `halfable` permite a meia altura, em que a tela continua visível e tocável acima.
 */
export function Sheet({
  id,
  title,
  children,
  desktop = null,
  footer,
  halfable = false,
}: {
  id: string;
  title: string;
  children: ReactNode;
  desktop?: ReactNode;
  footer?: ReactNode;
  halfable?: boolean;
}) {
  const mobile = useMobile();
  const sheet = useSheet();
  const box = useRef<HTMLDivElement>(null);
  const titleId = useId();
  const open = mobile && sheet.open === id;
  useEffect(() => registerSheet(id), [id]);
  useEffect(() => {
    if (open) box.current?.focus({ preventScroll: true });
  }, [open]);
  if (!mobile) return <>{desktop}</>;
  if (!open) return null;
  const half = sheet.height === "half";
  return createPortal(
    <>
      {!half && <div className="veu" onClick={() => closeSheet()} />}
      <div
        ref={box}
        className={`folha ${half ? "metade" : "cheia"}`}
        role="dialog"
        aria-modal={!half}
        aria-labelledby={titleId}
        tabIndex={-1}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            closeSheet();
          }
        }}
      >
        <div className="folha-topo" onPointerDown={(e) => dragSheet(e, box.current, half, halfable)}>
          <span className="alca-folha" aria-hidden="true" />
          <strong id={titleId} className="folha-titulo">
            {title}
          </strong>
          {halfable && (
            <button
              type="button"
              className="icone fantasma"
              aria-label={half ? T.ui.expandSheet : T.ui.halfSheet}
              title={half ? T.ui.expandSheet : T.ui.halfSheet}
              onClick={() => setSheetHeight(half ? "full" : "half")}
            >
              <Icon name={half ? "expandir" : "menos"} />
            </button>
          )}
          <button type="button" className="icone fantasma" aria-label={T.ui.closeSheet} title={T.ui.close} onClick={() => closeSheet()}>
            <Icon name="fechar" />
          </button>
        </div>
        <div className="folha-corpo">{children}</div>
        {footer && <div className="folha-rodape">{footer}</div>}
      </div>
    </>,
    document.body,
  );
}

/**
 * Arrastar o topo da folha: para cima expande (meia → cheia); para baixo reduz (cheia → meia, se couber) ou fecha.
 * Os botões do topo continuam respondendo ao toque normal.
 */
function dragSheet(e: React.PointerEvent, el: HTMLElement | null, half: boolean, halfable: boolean) {
  if (!el || (e.target as HTMLElement).closest("button")) return;
  const top = e.currentTarget as HTMLElement;
  const y0 = e.clientY;
  let dy = 0;
  top.setPointerCapture(e.pointerId);
  const move = (ev: PointerEvent) => {
    dy = ev.clientY - y0;
    el.style.transition = "none";
    el.style.transform = `translateY(${Math.max(dy, half ? -40 : 0)}px)`;
  };
  const up = () => {
    top.removeEventListener("pointermove", move);
    top.removeEventListener("pointerup", up);
    top.removeEventListener("pointercancel", up);
    el.style.transition = "";
    el.style.transform = "";
    if (dy < -40 && half) setSheetHeight("full");
    else if (dy > 60) {
      if (!half && halfable && dy < el.offsetHeight / 2) setSheetHeight("half");
      else closeSheet();
    }
  };
  top.addEventListener("pointermove", move);
  top.addEventListener("pointerup", up);
  top.addEventListener("pointercancel", up);
}

// ------------------------------------------------------------------ copiar

/** Copia texto para a área de transferência (com o método antigo como reserva). */
export async function writeClipboard(text: string) {
  try {
    await navigator.clipboard.writeText(text);
    return;
  } catch {
    /* sem permissão ou sem API: cai no método antigo */
  }
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.opacity = "0";
  document.body.append(area);
  area.select();
  const ok = document.execCommand("copy");
  area.remove();
  if (!ok) throw new Error(T.ui.copyFailed);
}

/** Copia `text` (ou o que `load` devolver, ex.: o Markdown de uma rota) e anuncia o resultado. */
export function CopyButton({ text, load, label = T.ui.copy, className = "" }: { text?: string; load?: () => Promise<string>; label?: string; className?: string }) {
  const [state, setState] = useState<"" | "ok" | "erro">("");
  useEffect(() => {
    if (!state) return;
    const t = setTimeout(() => setState(""), 2000);
    return () => clearTimeout(t);
  }, [state]);
  return (
    <button
      type="button"
      className={`copiar ${className}`}
      onClick={async () => {
        try {
          await writeClipboard(text ?? (load ? await load() : ""));
          setState("ok");
          announce(T.ui.copied);
        } catch (e) {
          setState("erro");
          announce(e instanceof Error ? `${T.ui.copyFailed}: ${e.message}` : T.ui.copyFailed);
        }
      }}
    >
      <Icon name={state === "ok" ? "confere" : "copiar"} />
      <span>{state === "ok" ? T.ui.copied : state === "erro" ? T.ui.copyFailed : label}</span>
    </button>
  );
}
