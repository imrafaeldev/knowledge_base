// Estado e ações da tela de configuração: rascunhos por harness, preview carregado, escopo, mensagem de estado e as
// seis ações do painel (validar, salvar, preview, aplicar, reverter, atualizar catálogos). Uma ação por vez.
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type ConfigState, type PanelConnection, type PanelPlan, type PanelProblem, PanelError } from "../../api";
import type { Resource } from "../../data";
import { T } from "../../i18n";
import { bodyRoles, type Draft, groupProblems, startDraft } from "./model";

const K = T.config;

export type Tone = "ok" | "erro" | "";
export interface Status {
  text: string;
  tone: Tone;
}

export type Scope = "usuario" | "projeto";

export function useConfigPanel(conn: PanelConnection, resource: Resource<ConfigState>) {
  const state = resource.data;
  const [drafts, setDrafts] = useState<Record<string, Draft>>({});
  const [plans, setPlans] = useState<Record<string, PanelPlan>>({});
  const [scopes, setScopes] = useState<Record<string, Scope>>({});
  const [status, setStatus] = useState<Status>({ text: "", tone: "" });
  const [busy, setBusy] = useState(false);
  const locked = useRef(false);

  // depois de recarregar o estado, só ficam os rascunhos com alterações (os outros são refeitos do painel)
  useEffect(() => {
    setDrafts((d) => (Object.values(d).every((x) => x.dirty) ? d : Object.fromEntries(Object.entries(d).filter(([, x]) => x.dirty))));
  }, [state]);

  const dirty = Object.values(drafts).some((d) => d.dirty);
  useEffect(() => {
    if (!dirty) return;
    const guard = (e: BeforeUnloadEvent) => e.preventDefault();
    window.addEventListener("beforeunload", guard);
    return () => window.removeEventListener("beforeunload", guard);
  }, [dirty]);

  const draftOf = useCallback((harness: string): Draft | undefined => (state ? (drafts[harness] ?? startDraft(state, harness)) : undefined), [drafts, state]);
  const scopeOf = (harness: string): Scope => scopes[harness] ?? "usuario";

  const edit = useCallback(
    (harness: string, change: (d: Draft) => Draft) => {
      if (!state) return;
      setDrafts((all) => ({ ...all, [harness]: change(all[harness] ?? startDraft(state, harness)) }));
      setPlans((p) => omit(p, harness));
    },
    [state],
  );

  /** Troca entre perfil global e do projeto: refaz o rascunho a partir do painel. */
  const toggleOverride = (harness: string, override: boolean) => {
    if (!state) return;
    setDrafts((all) => ({ ...all, [harness]: startDraft(state, harness, override) }));
    setPlans((p) => omit(p, harness));
  };

  const setScope = (harness: string, scope: Scope) => {
    setScopes((s) => ({ ...s, [harness]: scope }));
    setPlans((p) => omit(p, harness));
  };

  const markProblems = (harness: string, problems: PanelProblem[]) => {
    if (!state) return;
    setDrafts((all) => {
      const d = all[harness] ?? startDraft(state, harness);
      return { ...all, [harness]: { ...d, errors: groupProblems(state.papeis, problems) } };
    });
  };

  /** Uma ação por vez, com a mensagem "<rótulo>…"; erro vira mensagem e, se o painel apontou campos, marca-os. */
  const run = async (harness: string, label: string, action: () => Promise<void>) => {
    if (locked.current) return;
    locked.current = true;
    setBusy(true);
    setStatus({ text: K.status.working(label), tone: "" });
    try {
      await action();
    } catch (e) {
      const body = e instanceof PanelError ? e.body : {};
      markProblems(harness, body.erros ?? (body.caminho ? [{ mensagem: (e as Error).message, caminho: body.caminho, dica: body.dica }] : []));
      if (e instanceof PanelError && e.status === 409) await resource.reload();
      if (body.codigo === "PLANO_DESATUALIZADO") setPlans((p) => omit(p, harness));
      setStatus({ text: K.status.failed(label, (e as Error).message, body.dica), tone: "erro" });
    } finally {
      locked.current = false;
      setBusy(false);
    }
  };

  const ok = (text: string) => setStatus({ text, tone: "ok" });
  const bad = (text: string) => setStatus({ text, tone: "erro" });
  const filled = (harness: string) => {
    const d = draftOf(harness);
    return state && d ? bodyRoles(state, harness, d) : {};
  };

  const validate = (harness: string) =>
    run(harness, K.labels.validate, async () => {
      const roles = Object.fromEntries(Object.entries(filled(harness)).filter(([, v]) => v !== null)) as Record<string, NonNullable<ReturnType<typeof filled>[string]>>;
      if (!Object.keys(roles).length) return bad(K.status.nothingToValidate);
      const r = await api.configValidate(conn, { harness, papeis: roles });
      markProblems(harness, r.problemas);
      if (r.valido) ok(K.status.valid(r.avisos));
      else bad(K.status.invalid(r.problemas.length));
    });

  const save = (harness: string) =>
    run(harness, K.labels.save, async () => {
      if (!state) return;
      const roles = filled(harness);
      const d = draftOf(harness)!;
      if (!Object.keys(roles).length) {
        setDrafts((all) => (all[harness] ? { ...all, [harness]: { ...all[harness], dirty: false } } : all));
        return ok(K.status.nothingToSave);
      }
      await api.configSave(conn, { harness, revisao: state.revisao, override: d.override, papeis: roles });
      setDrafts((all) => omit(all, harness));
      setPlans((p) => omit(p, harness));
      await resource.reload();
      ok(K.status.saved);
    });

  const preview = (harness: string) =>
    run(harness, K.labels.preview, async () => {
      const plan = await api.configPreview(conn, { harness, escopo: scopeOf(harness) });
      setPlans((p) => ({ ...p, [harness]: plan }));
      ok(K.status.previewed);
    });

  const apply = (harness: string, force: boolean) =>
    run(harness, K.labels.apply, async () => {
      const plan = plans[harness];
      if (!plan) return;
      const r = await api.configApply(conn, { harness, escopo: plan.escopo, plano: plan.plano, forcar: force });
      setPlans((p) => omit(p, harness));
      await resource.reload();
      ok(r.mudou ? K.status.applied(r.alterados.length, r.avisos) : K.status.alreadyApplied(r.avisos));
    });

  const revert = (harness: string) =>
    run(harness, K.labels.revert, async () => {
      const r = await api.configRevert(conn, { harness, escopo: scopeOf(harness) });
      setPlans((p) => omit(p, harness));
      await resource.reload();
      ok(K.status.reverted(r.revertidos.length, r.avisos));
    });

  const refreshCatalogs = (harness: string) =>
    run(harness, K.labels.catalogs, async () => {
      // `atualizar=1` refaz o catálogo de modelos no painel; a leitura seguinte (a do cache da tela) já o traz
      await api.configState(conn, true);
      await resource.reload();
      ok(K.status.catalogs);
    });

  const clearStatus = () => setStatus({ text: "", tone: "" });

  return { drafts, draftOf, edit, toggleOverride, plans, scopeOf, setScope, status, setStatus, clearStatus, busy, validate, save, preview, apply, revert, refreshCatalogs, dirty };
}

function omit<T>(map: Record<string, T>, key: string): Record<string, T> {
  if (!(key in map)) return map;
  const { [key]: _gone, ...rest } = map;
  return rest;
}
