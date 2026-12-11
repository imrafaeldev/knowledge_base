// Fontes do canvas (fontes.js do viewer): cada fonte local expande o trecho sob demanda (rota /source, por canvas e
// índice, nunca por caminho), com o selo de estado e os links para o editor e o remoto.
import { useState } from "react";
import { api, type CanvasSource } from "../../api";
import { Failure } from "../../components/ui";
import { useQuery } from "../../data";
import { T } from "../../i18n";

const D = T.reader.doc;

const isLocal = (f: CanvasSource) => f.tipo === "codigo" || (f.tipo === "doc" && !!f.caminho);

function target(f: CanvasSource) {
  if (f.url)
    return (
      <a href={f.url} target="_blank" rel="noopener noreferrer">
        {f.url}
      </a>
    );
  if (f.referencia) return <>{f.referencia}</>;
  return (
    <code>
      {f.repo || "workspace"}:{f.caminho}
      {f.linhas ? `:${f.linhas.join("-")}` : ""}
    </code>
  );
}

function Excerpt({ project, id, index, source }: { project: string; id: string; index: number; source: CanvasSource }) {
  const res = useQuery(["source", project, id, index], () => api.source(project, id, index));
  if (res.loading && !res.data) return <p className="meta">{D.excerptLoading}</p>;
  if (res.error && !res.data) return <Failure error={res.error} retry={res.reload} />;
  const d = res.data;
  if (!d) return null;
  const cited = d.state === "movida" ? d.currentLines : source.linhas;
  return (
    <div className="fonte-detalhe">
      {d.state && d.state !== "nao-local" && <span className={`selo ${d.state}`}>{D.sourceState[d.state] ?? d.state}</span>}
      {d.state === "movida" && d.currentLines && <p className="meta">{D.movedTo(d.currentLines[0], d.currentLines[1])}</p>}
      {d.excerpt && d.excerpt.length > 0 && (
        <table className="fonte-trecho" aria-label={D.sourceLabel(source.caminho ?? id)}>
          <tbody>
            {d.excerpt.map((l) => (
              <tr key={l.n} className={cited && l.n >= cited[0] && l.n <= cited[1] ? "citada" : undefined}>
                <th scope="row">{l.n}</th>
                <td>
                  <pre>{l.text}</pre>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      {(d.editor || d.remote) && (
        <p className="meta">
          {d.editor && <a href={d.editor}>{D.openEditor}</a>}
          {d.editor && d.remote && " · "}
          {d.remote && (
            <a href={d.remote} target="_blank" rel="noopener noreferrer">
              {D.openRemote}
            </a>
          )}
        </p>
      )}
    </div>
  );
}

function Source({ project, id, index, source, expand }: { project: string; id: string; index: number; source: CanvasSource; expand: boolean }) {
  const [open, setOpen] = useState(false);
  return (
    <li>
      {source.tipo}: {target(source)}
      {source.commit && <small> @{source.commit.slice(0, 8)}</small>}
      {expand && isLocal(source) && (
        <>
          {" "}
          <button type="button" className="fonte-botao" aria-expanded={open} onClick={() => setOpen(!open)}>
            {open ? D.hideExcerpt : D.showExcerpt}
          </button>
        </>
      )}
      {open && <Excerpt project={project} id={id} index={index} source={source} />}
    </li>
  );
}

export function CanvasSources({ project, id, sources, expand = true }: { project: string; id: string; sources: CanvasSource[]; expand?: boolean }) {
  if (!sources.length) return <p className="vazio">{D.noSources}</p>;
  return (
    <ul className="fontes">
      {sources.map((s, i) => (
        <Source key={i} project={project} id={id} index={i} source={s} expand={expand} />
      ))}
    </ul>
  );
}
