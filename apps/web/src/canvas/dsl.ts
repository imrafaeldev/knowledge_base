// Lista dos tipos aceitos pela DSL do canvas. A fonte da verdade é o validador
// (crates/kg-core/src/canvas_dsl.rs e scripts/kglib/canvas_dsl.py + canvas_visuais.py + canvas_norma.py);
// o teste `dsl.test.ts` lê esses arquivos e falha se esta lista divergir deles.

export const BLOCK_TYPES = [
  "markdown",
  "cabecalho",
  "destaque",
  "aviso",
  "lista",
  "checklist",
  "tabela",
  "codigo",
  "metrica",
  "cartoes",
  "etapas",
  "comparacao",
  "abas",
  "sanfona",
  "arvore",
  "grade",
  "grafo",
  "diagrama",
  "visual",
  "norma",
] as const;

export const VISUAL_PATTERNS = [
  "anatomia",
  "matriz",
  "maquina-estados",
  "vista-explodida",
  "sequencia",
  "causa-efeito",
  "espectro",
  "antes-depois",
  "arvore-decisao",
  "fluxo-dados",
  "codigo-anotado",
  "linha-tempo",
  "barras",
  "linhas",
  "area",
  "pizza",
  "dispersao",
  "histograma",
] as const;

export const NORM_VIEWS = [
  "escopo",
  "comparacao",
  "requisitos",
  "decisoes",
  "tarefas",
  "fluxo",
  "progresso",
  "impacto",
  "conformidade",
  "grafo",
] as const;

export type BlockType = (typeof BLOCK_TYPES)[number];
export type VisualPattern = (typeof VISUAL_PATTERNS)[number];

/** Campos de topo que o leitor entende (os demais são metadados). */
export const TOP_LEVEL_RENDERED = ["titulo", "descricao", "blocos", "secoes", "nos", "tags", "trilha", "semantica", "mudanca"] as const;
