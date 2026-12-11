// Link para um nó do grafo, como o leitor o mostra: ícone do tipo, título e, se não estiver ativo, o selo do estado.
import type { Node } from "../api";
import { currentId, nodeType } from "../canvas/ids";
import type { CanvasContext } from "../canvas/context";
import { statusLabel } from "../i18n";
import { nodeHref } from "../router";
import { effectiveStatus } from "../views/graph/model";
import { Icon, typeIcon } from "./Icon";

export function lookupNode(ctx: Pick<CanvasContext, "nodes" | "idMap">, id: string): Node | undefined {
  return ctx.nodes?.get(currentId(id, ctx.idMap));
}

/** Estado do nó no instante de referência; `absent` quando o grafo não o tem. */
export function nodeStatus(ctx: Pick<CanvasContext, "nodes" | "idMap" | "now">, id: string): string {
  const n = lookupNode(ctx, id);
  return n ? effectiveStatus(n, ctx.now ?? Date.now()) : "absent";
}

export function NodeRef({ ctx, id, label }: { ctx: Pick<CanvasContext, "nodes" | "idMap" | "now" | "project">; id: string; label?: string }) {
  const cur = currentId(id, ctx.idMap);
  const node = ctx.nodes?.get(cur);
  const st = nodeStatus(ctx, id);
  const type = node?.type ?? nodeType(id.split(":")[0] || "outro");
  return (
    <a className="no-link" href={nodeHref(ctx.project, cur)} title={id} data-no={cur}>
      <Icon name={typeIcon(type)} />
      <span>{label ?? node?.title ?? id}</span>
      {st !== "active" && st !== "absent" && <span className={`selo st-${st}`}>{statusLabel(st)}</span>}
    </a>
  );
}
