// O que os blocos precisam do documento em que estão: grafo vivo (status dos nós), registro de diagramas, termos
// semânticos e o modo compacto. Compartilhado entre o leitor avulso e o canvas encaixado (grafo e Change).
import { useMemo, useRef } from "react";
import type { CanvasDoc } from "../../api";
import { type CanvasContext, createDiagramRegistry, type SemanticTerm } from "../../canvas/context";
import { ROLES } from "../../canvas/semantics";
import { useProjectGraph } from "../../data";
import { useMobile } from "../../layers";
import type { Script } from "../../canvas/script";
import { scriptBlocks } from "./ScriptPlayer";

/** Termos do autor com papel válido. */
export function useTerms(doc: CanvasDoc | undefined): SemanticTerm[] {
  const raw = doc?.semantica?.termos;
  return useMemo(() => (raw ?? []).filter((t) => t && t.texto && (ROLES as string[]).includes(t.papel)) as SemanticTerm[], [raw]);
}

export function useCanvasEnv(opts: {
  project: string;
  idMap: Record<string, string>;
  doc: CanvasDoc;
  standalone?: boolean;
  exporter?: CanvasContext["exporter"];
}): CanvasContext {
  const { project, idMap, doc, standalone, exporter } = opts;
  const graph = useProjectGraph(project).data;
  const compact = useMobile();
  const registry = useRef(createDiagramRegistry());
  const nodes = useMemo(() => (graph ? new Map(graph.graph.nodes.map((n) => [n.id, n])) : undefined), [graph]);
  const now = useMemo(() => Date.now(), [doc.revisao, graph]);
  const script = useMemo(() => (standalone && doc.roteiro ? scriptBlocks(doc.roteiro as Script) : undefined), [standalone, doc.roteiro]);
  return useMemo(
    () => ({
      project,
      idMap,
      canvasId: doc.id,
      doc,
      graph: graph?.graph,
      schema: graph?.schema,
      nodes,
      now,
      compact,
      diagrams: registry.current,
      scriptBlocks: script,
      standalone,
      exporter,
    }),
    [project, idMap, doc, graph, nodes, now, compact, script, standalone, exporter],
  );
}
