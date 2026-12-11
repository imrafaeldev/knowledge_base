// Modelo puro da tela de configuração: rascunho de perfil por harness, corpo enviado ao painel e opções dos campos.
import type { ConfigHarness, ConfigState, HarnessCapabilities, PanelProblem, PanelProvider, PanelRole } from "../../api";

export const FIELDS = ["provedor", "modelo", "esforco"] as const;
export type Field = (typeof FIELDS)[number];
export type RoleDraft = Record<Field, string>;

/** Edição em andamento de um harness: os cinco papéis, se o perfil é do projeto, e os problemas da validação. */
export interface Draft {
  override: boolean;
  roles: Record<string, RoleDraft>;
  /** só rascunhos alterados valem ao recarregar o estado; os demais são refeitos do painel */
  dirty: boolean;
  /** problemas por papel (da validação ou do erro de salvar) */
  errors: Record<string, PanelProblem[]>;
}

const blank = (r?: PanelRole): RoleDraft => ({ provedor: r?.provedor ?? "", modelo: r?.modelo ?? "", esforco: r?.esforco ?? "" });

/** Rascunho a partir do painel: o perfil do projeto (efetivo) se ele tem um próprio, senão o global. */
export function startDraft(state: ConfigState, harness: string, override?: boolean): Draft {
  const h = state.harnesses[harness];
  const own = override ?? Object.keys(h.override).length > 0;
  const source = own ? h.efetivo : h.global;
  return { override: own, roles: Object.fromEntries(state.papeis.map((p) => [p, blank(source[p])])), dirty: false, errors: {} };
}

/**
 * Papéis a enviar: só os preenchidos; papel em branco que existia vai como `null` (remove). No perfil do projeto, só o
 * que difere do global.
 */
export function bodyRoles(state: ConfigState, harness: string, draft: Draft): Record<string, PanelRole | null> {
  const h: ConfigHarness = state.harnesses[harness];
  const base = draft.override ? h.override : h.global;
  const out: Record<string, PanelRole | null> = {};
  for (const role of state.papeis) {
    const v = draft.roles[role];
    const filled = { provedor: v.provedor.trim(), modelo: v.modelo.trim(), esforco: v.esforco.trim() };
    if (filled.provedor || filled.modelo || filled.esforco) {
      const g = h.global[role] ?? {};
      if (draft.override && !h.override[role] && FIELDS.every((c) => (g[c] ?? "") === filled[c])) continue;
      out[role] = filled;
    } else if (base[role]) out[role] = null;
  }
  return out;
}

/** Papel citado por um problema (`claude.medio.modelo` → `medio`). */
export function problemRole(roles: string[], p: PanelProblem): string | undefined {
  const role = (p.caminho ?? "").split(".").slice(-2)[0];
  return roles.includes(role) ? role : undefined;
}

export function groupProblems(roles: string[], problems: PanelProblem[]): Record<string, PanelProblem[]> {
  const out: Record<string, PanelProblem[]> = {};
  for (const p of problems) {
    const role = problemRole(roles, p);
    if (role) (out[role] ??= []).push(p);
  }
  return out;
}

export const hasFieldProblem = (problems: PanelProblem[], field: Field) => problems.some((p) => (p.caminho ?? "").endsWith(`.${field}`));

export function providerOf(cap: HarnessCapabilities, v: RoleDraft): PanelProvider | undefined {
  return cap.provedores.find((p) => p.id === v.provedor);
}

/** Esforços do modelo escolhido, ou do provedor se o modelo não está no catálogo; nenhum sem provedor. */
export function effortsOf(cap: HarnessCapabilities, v: RoleDraft): string[] {
  const provider = providerOf(cap, v);
  const model = provider?.modelos.find((m) => m.id === v.modelo);
  return model ? model.esforcos : (provider?.esforcos ?? []);
}

/** Troca um campo; trocar o provedor limpa modelo e esforço, trocar o modelo limpa o esforço que ele não suporta. */
export function changeField(cap: HarnessCapabilities, v: RoleDraft, field: Field, value: string): RoleDraft {
  const next = { ...v, [field]: value };
  if (field === "provedor") {
    next.modelo = "";
    next.esforco = "";
  }
  if (field === "modelo") {
    const model = providerOf(cap, next)?.modelos.find((m) => m.id === value);
    if (model && !model.esforcos.includes(next.esforco)) next.esforco = "";
  }
  return next;
}

/** Opções de um seletor; o valor atual que não está na lista continua selecionável, marcado "não disponível". */
export function optionsWith(values: [string, string][], current: string, unavailable: (v: string) => string): [string, string][] {
  return current && !values.some(([v]) => v === current) ? [...values, [current, unavailable(current)]] : values;
}
