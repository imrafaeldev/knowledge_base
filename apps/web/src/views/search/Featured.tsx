// Cartão de destaque do melhor nó: resumo, apelidos, vizinhos mais próximos, canvases que o citam e as ações
// "Abrir no grafo" e "Ver vizinhança".
import type { CanvasText, Node, SearchHit } from "../../api";
import { Icon, typeIcon } from "../../components/Icon";
import { relationLabel, statusLabel, T, typeLabel } from "../../i18n";
import { href, nodeHref } from "../../router";
import { STATUS_VAR, typeColor } from "../../theme";
import { effectiveStatus } from "../graph/model";
import type { Neighbor } from "./model";

const S = T.search;

export function Featured({
  project,
  hit,
  node,
  neighbors,
  canvases,
  domain,
}: {
  project: string;
  hit: SearchHit;
  node?: Node;
  neighbors: { edge: Pick<Neighbor["edge"], "id" | "type">; node: Pick<Node, "id" | "title">; out: boolean }[];
  canvases: Pick<CanvasText, "id" | "titulo">[];
  /** nome do domínio, já resolvido */
  domain: string;
}) {
  const status = node ? effectiveStatus(node, Date.now()) : (hit.status ?? "active");
  const type = node?.type ?? hit.type;
  const aliases = node?.aliases ?? [];
  return (
    <aside className="pb-destaque" aria-label={S.featured}>
      <div className="pb-dest-topo">
        <span style={{ color: typeColor(type) }}>
          <Icon name={typeIcon(type)} className="ico pb-dest-ico" />
        </span>
        <div>
          <h2 className="pb-dest-titulo">
            <a href={nodeHref(project, hit.id)}>{node?.title ?? hit.title}</a>
          </h2>
          <div className="pb-dest-meta">
            <span>{typeLabel(type)}</span> · <span>{domain}</span>
            {status !== "active" && (
              <>
                {" "}
                <span className="chip small status" style={{ "--c": STATUS_VAR[status] } as React.CSSProperties}>
                  {statusLabel(status)}
                </span>
              </>
            )}
          </div>
        </div>
      </div>
      <p className="pb-dest-resumo">{node?.summary ?? hit.summary}</p>
      {aliases.length > 0 && (
        <p className="pb-dest-apelidos">
          {S.alsoCalled}
          {aliases.join(", ")}
        </p>
      )}
      {neighbors.length > 0 && (
        <div className="pb-dest-sec">
          <h3>{S.neighbors}</h3>
          <ul className="pb-dest-vizinhos">
            {neighbors.map((n) => (
              <li key={n.edge.id}>
                <span className="pb-rel">
                  {n.out ? "→ " : "← "}
                  {relationLabel(n.edge.type)}
                </span>
                <a href={nodeHref(project, n.node.id)}>{n.node.title}</a>
              </li>
            ))}
          </ul>
        </div>
      )}
      {canvases.length > 0 && (
        <div className="pb-dest-sec">
          <h3>{S.canvases}</h3>
          <ul className="pb-dest-canvases">
            {canvases.map((c) => (
              <li key={c.id}>
                <a href={href(project, "canvas", c.id)}>
                  <Icon name="documento" />
                  {c.titulo}
                </a>
              </li>
            ))}
          </ul>
        </div>
      )}
      <div className="pb-dest-acoes">
        <a className="botao" href={nodeHref(project, hit.id)}>
          {S.openGraph}
        </a>
        <a className="botao" href={nodeHref(project, hit.id, { modo: "foco" })}>
          {S.viewNeighborhood}
        </a>
      </div>
    </aside>
  );
}
