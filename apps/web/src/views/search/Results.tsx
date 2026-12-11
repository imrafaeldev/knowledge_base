// Lista de resultados da busca: nó ou canvas, com selo de tipo, id, estado, trecho com os termos destacados e, nos
// canvases, as seções que casaram (com link para a seção no leitor).
import type { SearchHit } from "../../api";
import { Icon, typeIcon } from "../../components/Icon";
import { statusLabel, T, typeLabel } from "../../i18n";
import { href, nodeHref } from "../../router";
import { STATUS_VAR, typeColor } from "../../theme";
import { segments } from "./model";

const S = T.search;

/** Trecho com os termos casados em `<mark>`. */
export function Snippet({ text, className = "pb-trecho" }: { text: string; className?: string }) {
  return (
    <p className={className}>
      {segments(text).map((s, i) => (s.match ? <mark key={i}>{s.text}</mark> : s.text))}
    </p>
  );
}

export function ResultItem({ project, hit }: { project: string; hit: SearchHit }) {
  const canvas = hit.nature === "canvas";
  const url = canvas ? href(project, "canvas", hit.id) : nodeHref(project, hit.id);
  return (
    <li className="pb-res" data-id={hit.id} data-natureza={hit.nature}>
      <div className="pb-res-topo">
        {canvas ? (
          <span className="pb-natureza canvas">
            <Icon name="documento" />
            {S.canvas}
          </span>
        ) : (
          <span className="pb-natureza" style={{ color: typeColor(hit.type) }}>
            <Icon name={typeIcon(hit.type)} />
            <span className="pb-tipo">{typeLabel(hit.type)}</span>
          </span>
        )}
        <code className="pb-id">{hit.id}</code>
        {canvas && hit.state === "desatualizado" && <span className="chip small status" style={{ "--c": STATUS_VAR.expired } as React.CSSProperties}>{S.outdated}</span>}
        {!canvas && hit.status && hit.status !== "active" && (
          <span className="chip small status" style={{ "--c": STATUS_VAR[hit.status] } as React.CSSProperties}>
            {statusLabel(hit.status)}
          </span>
        )}
        {hit.reason === "semantic" && <span className="chip small tag">{S.related}</span>}
      </div>
      <h3 className="pb-res-titulo">
        <a className="pb-link" href={url}>
          {hit.title}
        </a>
      </h3>
      <Snippet text={hit.snippet || hit.summary} />
      {canvas && !!hit.sections?.length && (
        <ul className="pb-secoes" aria-label={S.sections}>
          {hit.sections.map((s) => (
            <li key={s.id}>
              <a className="pb-link pb-secao" href={href(project, "canvas", hit.id, { secao: s.id })}>
                {S.section(s.title)}
              </a>
              <Snippet text={s.snippet} className="pb-trecho pb-trecho-secao" />
            </li>
          ))}
        </ul>
      )}
    </li>
  );
}
