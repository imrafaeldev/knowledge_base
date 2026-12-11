// Estado de um passo do roteiro (roteiro-estado.js do viewer). Puro. O caminho até um passo segue os ramos: o predecessor
// de um passo é o passo anterior que o oferece como opção de `ramificar`; sem isso, é o passo imediatamente anterior.
// O estado é a dobra das operações ao longo desse caminho; as transições do passo atual vêm à parte, para o player animar.

export interface ScriptTarget {
  bloco: string;
  no?: string | number | null;
  aresta?: string | number | null;
}
export interface ScriptOp {
  op: string;
  alvo?: ScriptTarget;
  alvos?: ScriptTarget[];
  bloco?: string;
  de?: ScriptTarget;
  para?: ScriptTarget;
  rotulo?: string;
  texto?: string;
  procedencia?: unknown;
  estado?: unknown;
  id?: string;
  transicao?: string;
  duracao_ms?: number;
  opcoes?: { passo: string; rotulo?: string; texto?: string }[];
}
export interface ScriptStep {
  id: string;
  titulo?: string;
  texto?: string;
  operacoes?: ScriptOp[];
}
export interface ScriptScene {
  id?: string;
  titulo?: string;
  passos: ScriptStep[];
}
export interface Script {
  cenas: ScriptScene[];
  titulo?: string;
}

export const targetKey = (alvo: ScriptTarget): string => alvo.bloco + ":" + (alvo.no != null ? "no:" + alvo.no : "aresta:" + alvo.aresta);

export function predecessor(cena: ScriptScene, i: number): number {
  for (let j = 0; j < i; j++) {
    for (const op of cena.passos[j].operacoes || []) {
      if (op.op === "ramificar" && (op.opcoes || []).some((o) => o.passo === cena.passos[i].id)) return j;
    }
  }
  return i - 1;
}

export function path(cena: ScriptScene, i: number): number[] {
  const out: number[] = [];
  let k = i;
  const vistos = new Set<number>();
  while (k >= 0 && !vistos.has(k)) {
    vistos.add(k);
    out.unshift(k);
    k = predecessor(cena, k);
  }
  return out;
}

/** Próximo passo linear (null no fim de um ramo ou quando o passo atual pede uma escolha). */
export function nextStep(cena: ScriptScene, i: number): number | null {
  if ((cena.passos[i].operacoes || []).some((op) => op.op === "ramificar")) return null;
  const j = i + 1;
  return j < cena.passos.length && predecessor(cena, j) === i ? j : null;
}

export function stepIndex(roteiro: Script, passoId: string): { cena: number; passo: number } | null {
  for (let c = 0; c < roteiro.cenas.length; c++) {
    const i = roteiro.cenas[c].passos.findIndex((p) => p.id === passoId);
    if (i >= 0) return { cena: c, passo: i };
  }
  return null;
}

/** Blocos que a cena revela progressivamente; um `revelar` que só desfaz um `ocultar` da cena não conta. */
function blocksWithReveal(cena: ScriptScene): Set<string> {
  const ocultados = new Set<string>();
  for (const p of cena.passos) for (const op of p.operacoes || []) if (op.op === "ocultar" && op.alvo) ocultados.add(targetKey(op.alvo));
  const s = new Set<string>();
  for (const p of cena.passos) for (const op of p.operacoes || []) if (op.op === "revelar" && op.alvo && !ocultados.has(targetKey(op.alvo))) s.add(op.alvo.bloco);
  return s;
}

export const FADE_MS = 400;
export const CAMERA_MS = 800;
const fadeMs = (op: ScriptOp) => (op.transicao === "fade" ? (op.duracao_ms != null ? op.duracao_ms : FADE_MS) : 0);

export interface CameraState {
  alvos?: ScriptTarget[];
  tudo?: boolean;
  comentarios?: { id: string; alvo: ScriptTarget; texto: string }[];
}
export interface CommentState {
  id: string;
  alvo: ScriptTarget;
  chave: string;
  texto: string;
  entrada: number;
  saida?: number;
}
export interface Transition {
  alvo: ScriptTarget;
  visivel: boolean;
  duracao: number;
}
export interface StepState {
  cena: number;
  passo: number;
  caminho: number[];
  revelados: Set<string>;
  estados: Map<string, unknown>;
  foco: Set<string>;
  transferencias: { de: ScriptTarget; para: ScriptTarget; rotulo: string }[];
  explicacoes: { texto: string; procedencia: unknown }[];
  opcoes: { passo: string; rotulo?: string; texto?: string }[];
  blocosRevelacao: Set<string>;
  visibilidade: Map<string, boolean>;
  transicoes: Map<string, Transition>;
  camera: Map<string, CameraState>;
  animacaoCamera: Map<string, number>;
  comentarios: Map<string, CommentState>;
  comentariosSaindo: CommentState[];
  duracaoMaxima: number;
  proximo: number | null;
  anterior: number | null;
}

export function stateAtStep(roteiro: Script, c: number, i: number): StepState {
  const cena = roteiro.cenas[c];
  const st: StepState = {
    cena: c,
    passo: i,
    caminho: path(cena, i),
    revelados: new Set(),
    estados: new Map(),
    foco: new Set(),
    transferencias: [],
    explicacoes: [],
    opcoes: [],
    blocosRevelacao: blocksWithReveal(cena),
    visibilidade: new Map(),
    transicoes: new Map(),
    camera: new Map(),
    animacaoCamera: new Map(),
    comentarios: new Map(),
    comentariosSaindo: [],
    duracaoMaxima: 0,
    proximo: null,
    anterior: null,
  };
  for (const k of st.caminho) {
    const atual = k === i;
    const enquadrados = new Set<string>();
    for (const op of cena.passos[k].operacoes || []) {
      if ((op.op === "revelar" || op.op === "ocultar") && op.alvo) {
        const ch = targetKey(op.alvo);
        const visivel = op.op === "revelar";
        if (visivel) st.revelados.add(ch);
        st.visibilidade.set(ch, visivel);
        if (atual) {
          st.transicoes.delete(ch);
          st.transicoes.set(ch, { alvo: op.alvo, visivel, duracao: fadeMs(op) });
        }
      } else if (op.op === "enquadrar" || op.op === "enquadrar-tudo") {
        const bloco = op.op === "enquadrar" ? op.alvos![0].bloco : op.bloco!;
        if (op.op === "enquadrar") {
          st.camera.set(bloco, { alvos: op.alvos!.slice(), comentarios: [] });
          enquadrados.add(bloco);
        } else {
          st.camera.set(bloco, { tudo: true });
          enquadrados.delete(bloco);
        }
        if (atual) st.animacaoCamera.set(bloco, op.duracao_ms != null ? op.duracao_ms : CAMERA_MS);
      } else if (op.op === "comentar" && op.alvo && op.id) {
        st.comentarios.delete(op.id);
        st.comentarios.set(op.id, { id: op.id, alvo: op.alvo, chave: targetKey(op.alvo), texto: op.texto || "", entrada: atual ? fadeMs(op) : 0 });
        if (atual) st.comentariosSaindo = st.comentariosSaindo.filter((x) => x.id !== op.id);
      } else if (op.op === "remover-comentario" && op.id) {
        const vivo = st.comentarios.get(op.id);
        st.comentarios.delete(op.id);
        if (atual && vivo && fadeMs(op)) st.comentariosSaindo.push({ ...vivo, entrada: 0, saida: fadeMs(op) });
      } else if (op.op === "transformar" && op.alvo) {
        st.revelados.add(targetKey(op.alvo));
        st.estados.set(targetKey(op.alvo), op.estado);
      } else if (atual && op.op === "focar" && op.alvo) st.foco.add(targetKey(op.alvo));
      else if (atual && op.op === "transferir" && op.de && op.para) st.transferencias.push({ de: op.de, para: op.para, rotulo: op.rotulo || "" });
      else if (atual && op.op === "explicar") st.explicacoes.push({ texto: op.texto || "", procedencia: op.procedencia || null });
      else if (atual && op.op === "ramificar") st.opcoes = (op.opcoes || []).slice();
    }
    // o quadro considera os comentários vivos ao fim do passo do `enquadrar` e não muda até outra operação de câmera
    for (const bloco of enquadrados) {
      st.camera.get(bloco)!.comentarios = [...st.comentarios.values()].filter((x) => x.alvo.bloco === bloco).map((x) => ({ id: x.id, alvo: x.alvo, texto: x.texto }));
    }
  }
  for (const t of st.transferencias) {
    st.revelados.add(targetKey(t.de));
    st.revelados.add(targetKey(t.para));
  }
  const duracoes = [
    ...[...st.transicoes.values()].map((t) => t.duracao),
    ...st.animacaoCamera.values(),
    ...[...st.comentarios.values()].map((x) => x.entrada),
    ...st.comentariosSaindo.map((x) => x.saida || 0),
  ];
  st.duracaoMaxima = Math.max(0, ...duracoes);
  st.proximo = nextStep(cena, i);
  st.anterior = i > 0 ? predecessor(cena, i) : null;
  return st;
}

export type Visibility = "visivel" | "esmaecido" | "escondido";

/** Visibilidade final de nós e arestas de um diagrama num estado (st null = fora do roteiro, tudo visível). */
export function diagramVisibility(
  st: StepState | null,
  bloco: string,
  nos: string[],
  arestas: { id: string; de: string; para: string }[],
): { nos: Map<string, Visibility>; arestas: Map<string, Visibility> } {
  const out = { nos: new Map<string, Visibility>(), arestas: new Map<string, Visibility>() };
  const k = (tipo: string, id: string) => `${bloco}:${tipo}:${id}`;
  const revelando = !!st && st.blocosRevelacao.has(bloco);
  for (const id of nos) {
    let v: Visibility = "visivel";
    if (st && st.visibilidade.get(k("no", id)) === false) v = "escondido";
    else if (revelando && !st!.revelados.has(k("no", id))) v = "esmaecido";
    out.nos.set(id, v);
  }
  for (const a of arestas) {
    const de = out.nos.get(a.de);
    const para = out.nos.get(a.para);
    let v: Visibility = "visivel";
    if (de === "escondido" || para === "escondido" || (st && st.visibilidade.get(k("aresta", a.id)) === false)) v = "escondido";
    else if (revelando && !st!.revelados.has(k("aresta", a.id)) && !(de === "visivel" && para === "visivel")) v = "esmaecido";
    out.arestas.set(a.id, v);
  }
  return out;
}
