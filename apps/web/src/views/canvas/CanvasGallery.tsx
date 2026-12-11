// Galeria de canvases (galeria.js do viewer): busca sem acento, filtros por nó e por tag na URL, chips removíveis e
// cartões com os selos de estado e da coleção deep.
import { useMemo } from "react";
import type { CanvasIndexEntry } from "../../api";
import { stamp } from "../../canvas/reading";
import { normalizeText } from "../../canvas/semantics";
import { Icon } from "../../components/Icon";
import { Async, ScreenHeader } from "../../components/ui";
import { useApi } from "../../data";
import { T } from "../../i18n";
import { href, useUrlParam } from "../../router";

const G = T.reader.gallery;

interface Filter {
  q: string;
  no: string;
  tag: string;
}

/** Termos da busca: normalizados, sem acento, separados por espaço. */
const terms = (q: string) => normalizeText(q).split(" ").filter(Boolean);

export function matches(r: CanvasIndexEntry, f: Filter): boolean {
  if (f.no && !(r.nos ?? []).includes(f.no)) return false;
  if (f.tag && !(r.tags ?? []).includes(f.tag)) return false;
  const ts = terms(f.q);
  if (!ts.length) return true;
  const target = normalizeText([r.titulo, r.descricao, (r.tags ?? []).join(" "), (r.nos ?? []).join(" "), r.id].join(" "));
  return ts.every((t) => target.includes(t));
}

function Card({ project, r }: { project: string; r: CanvasIndexEntry }) {
  return (
    <li>
      <a className="cartao-canvas" href={href(project, "canvas", r.id)} data-canvas={r.id} data-estado={r.estadoDeep || r.estado}>
        <h2>{r.titulo}</h2>
        {r.descricao && <p>{r.descricao}</p>}
        <div className="meta">
          {r.estado === "desatualizado" && <span className="selo desatualizado">{G.outdated}</span>}
          {r.papelDeep && <span className="selo">{r.papelDeep === "indice" ? G.deepIndex : G.deepPage(r.nivelDeep ?? "")}</span>}
          {r.estadoDeep && <span className={`selo ${r.estadoDeep}`}>{G.deepState[r.estadoDeep] ?? r.estadoDeep}</span>}
          <span>{G.revision(r.revisao)}</span>
          <span>{G.updated(stamp(r.atualizadoEm), r.atualizadoPor ?? "")}</span>
          <span>{G.linkedNodes((r.nos ?? []).length)}</span>
          {(r.tags ?? []).map((t) => (
            <span key={t} className="selo">
              #{t}
            </span>
          ))}
        </div>
      </a>
    </li>
  );
}

export function CanvasGallery({ project }: { project: string }) {
  const index = useApi("canvasIndex", project);
  const [q, setQ] = useUrlParam("q");
  const [no, setNo] = useUrlParam("no");
  const [tag, setTag] = useUrlParam("tag");
  const filter = useMemo(() => ({ q, no, tag }), [q, no, tag]);
  return (
    <div className="pagina galeria leitor">
      <ScreenHeader title={T.canvas.title} sub={T.canvas.sub} />
      <Async of={index} loading={T.canvas.loading}>
        {(all) => {
          const found = all.filter((r) => matches(r, filter));
          const tags = [...new Set(all.flatMap((r) => r.tags ?? []))].sort();
          const chips = [
            ...(no ? [{ kind: G.kindNode, value: no, label: G.chipNode(no), clear: () => setNo("") }] : []),
            ...(tag ? [{ kind: G.kindTag, value: tag, label: G.chipTag(tag), clear: () => setTag("") }] : []),
          ];
          const sorted = [...found].sort((a, b) => String(b.atualizadoEm ?? "").localeCompare(String(a.atualizadoEm ?? "")));
          return (
            <>
              <div className="galeria-topo">
                <div className="busca">
                  <label htmlFor="busca-canvas">{G.searchLabel}</label>
                  <input
                    id="busca-canvas"
                    type="search"
                    value={q}
                    placeholder={G.searchPlaceholder}
                    autoComplete="off"
                    aria-describedby="contagem-canvas"
                    onChange={(e) => setQ(e.target.value)}
                  />
                  <span id="contagem-canvas" className="meta" aria-live="polite">
                    {G.count(found.length, all.length)}
                  </span>
                </div>
              </div>
              {chips.length > 0 && (
                <div className="chips" role="group" aria-label={G.filters}>
                  {chips.map((c) => (
                    <button key={c.kind} type="button" className="chip" aria-label={G.removeFilter(c.kind, c.value)} onClick={c.clear}>
                      {c.label}
                      <Icon name="fechar" />
                    </button>
                  ))}
                </div>
              )}
              {tags.length > 0 && (
                <div className="galeria-tags" role="group" aria-label={G.tagsLabel}>
                  {tags.map((t) => (
                    <button key={t} type="button" className="selo" aria-pressed={tag === t} onClick={() => setTag(tag === t ? "" : t)}>
                      #{t}
                    </button>
                  ))}
                </div>
              )}
              <ul className="lista-canvas" aria-label={G.list}>
                {sorted.map((r) => (
                  <Card key={r.id} project={project} r={r} />
                ))}
                {!all.length && (
                  <li className="vazio">
                    {G.emptyNone}
                    <code>kg canvas criar --de-json doc.json</code>
                    {G.emptyNoneAfter}
                  </li>
                )}
                {all.length > 0 && !found.length && <li className="vazio">{G.emptyFiltered}</li>}
              </ul>
            </>
          );
        }}
      </Async>
    </div>
  );
}
