import { createContext, useContext } from "react";
import type { CanvasDoc, Graph, Node, Schema } from "../api";
import type { DiagramApi } from "../components/Diagram";
import type { ExportFormat, ExportScope } from "./export";

export { ROLE_LABEL } from "../i18n";

export interface SemanticTerm {
  texto: string;
  papel: "conceito" | "mecanismo" | "evidencia" | "risco" | "conclusao";
}

/** Termos que o autor marcou para realce de leitura (`semantica.termos`). */
export const SemanticsContext = createContext<SemanticTerm[]>([]);

/** Diagramas desenhados no documento, por id de bloco (o roteiro e a exportação os controlam). Objeto estável. */
export interface DiagramRegistry {
  register: (block: string, api: DiagramApi) => () => void;
  get: (block: string) => DiagramApi | undefined;
  all: () => Map<string, DiagramApi>;
  /** avisa quando um diagrama entra ou sai */
  subscribe: (cb: () => void) => () => void;
}

export function createDiagramRegistry(): DiagramRegistry {
  const map = new Map<string, DiagramApi>();
  const listeners = new Set<() => void>();
  const emit = () => listeners.forEach((l) => l());
  return {
    register(block, api) {
      map.set(block, api);
      emit();
      return () => {
        if (map.get(block) === api) map.delete(block);
        emit();
      };
    },
    get: (block) => map.get(block),
    all: () => map,
    subscribe(cb) {
      listeners.add(cb);
      return () => listeners.delete(cb);
    },
  };
}

/** O que cada bloco precisa saber do documento em que está. */
export interface CanvasContext {
  project: string;
  /** id legado de nó → id atual (documento `legacy/id-map`) */
  idMap: Record<string, string>;
  canvasId?: string;
  doc?: CanvasDoc;
  /** grafo e schema do projeto (status vivo dos nós, medições); ausentes enquanto carregam */
  graph?: Graph;
  schema?: Schema;
  nodes?: Map<string, Node>;
  /** instante de referência do status dos nós */
  now?: number;
  /** celular: gráficos deitados, tabelas em cartões, mínimo de colunas menor */
  compact?: boolean;
  diagrams?: DiagramRegistry;
  /** blocos de diagrama que o roteiro controla: ganham o ponto de ancoragem do player logo depois deles */
  scriptBlocks?: Set<string>;
  /** exportação do documento (só no leitor avulso): usada pela ação "Exportar imagem" de cada bloco visual */
  exporter?: { run: (format: ExportFormat, scope: ExportScope, extra?: { section?: string; block?: string }) => Promise<void> };
  /** leitor avulso (o roteiro, as ações de exportação e as fontes expansíveis só existem nele) */
  standalone?: boolean;
}

export const CanvasCtx = createContext<CanvasContext | null>(null);

export function useCanvasContext(): CanvasContext {
  const ctx = useContext(CanvasCtx);
  if (!ctx) throw new Error("CanvasCtx ausente");
  return ctx;
}
