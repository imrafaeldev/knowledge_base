// Perfil dos cinco agentes de um harness: provedor, modelo e esforço por papel, com perfil próprio por projeto.
import type { ConfigHarness, ConfigState, PanelProblem } from "../../api";
import { Panel } from "../../components/ui";
import { T } from "../../i18n";
import { changeField, type Draft, effortsOf, type Field, hasFieldProblem, optionsWith, providerOf, type RoleDraft } from "./model";

const K = T.config.profile;

function Options({ values, current, empty }: { values: [string, string][]; current: string; empty: string }) {
  return (
    <>
      <option value="">{empty}</option>
      {optionsWith(values, current, K.unavailable).map(([v, label]) => (
        <option key={v} value={v}>
          {label}
        </option>
      ))}
    </>
  );
}

function RoleRow({
  role,
  value,
  harness,
  origin,
  problems,
  disabled,
  onChange,
}: {
  role: string;
  value: RoleDraft;
  harness: ConfigHarness;
  /** de onde vale o perfil vigente do papel, só no perfil do projeto */
  origin?: string;
  problems: PanelProblem[];
  disabled: boolean;
  onChange: (next: RoleDraft) => void;
}) {
  const cap = harness.capacidades;
  const provider = providerOf(cap, value);
  const efforts = effortsOf(cap, value);
  const freeProvider = !cap.provedores.length;
  const freeModel = freeProvider || !!provider?.entradaLivre;
  const set = (field: Field) => (e: { target: { value: string } }) => onChange(changeField(cap, value, field, e.target.value));
  const errorId = `cf-${role}-erro`;
  const flag = (field: Field) => {
    const bad = hasFieldProblem(problems, field);
    return { id: `cf-${role}-${field}`, "aria-invalid": bad || undefined, "aria-describedby": bad ? errorId : undefined, disabled };
  };
  return (
    <fieldset className="cf-papel" data-papel={role}>
      <legend className="vh">{K.role(role)}</legend>
      <div className="cf-nome">
        <strong>{role}</strong>
        <small>{T.config.roles[role]}</small>
        {origin && <small>{K.current(origin)}</small>}
      </div>
      <div className="cf-campo">
        <label htmlFor={`cf-${role}-provedor`}>{K.provider}</label>
        {freeProvider ? (
          <input type="text" autoComplete="off" value={value.provedor} onChange={set("provedor")} {...flag("provedor")} />
        ) : (
          <select value={value.provedor} onChange={set("provedor")} {...flag("provedor")}>
            <Options values={cap.provedores.map((p) => [p.id, p.id])} current={value.provedor} empty={K.choose} />
          </select>
        )}
      </div>
      <div className="cf-campo">
        <label htmlFor={`cf-${role}-modelo`}>{K.model}</label>
        {freeModel ? (
          <>
            <input
              type="text"
              autoComplete="off"
              list={`cf-${role}-lista`}
              placeholder={K.modelHint}
              value={value.modelo}
              onChange={set("modelo")}
              {...flag("modelo")}
            />
            <datalist id={`cf-${role}-lista`}>
              {(provider?.modelos ?? []).map((m) => (
                <option key={m.id} value={m.id}>
                  {m.nome}
                </option>
              ))}
            </datalist>
          </>
        ) : (
          <select value={value.modelo} onChange={set("modelo")} {...flag("modelo")} disabled={disabled || !provider}>
            <Options values={(provider?.modelos ?? []).map((m) => [m.id, m.nome])} current={value.modelo} empty={K.choose} />
          </select>
        )}
      </div>
      <div className="cf-campo">
        <label htmlFor={`cf-${role}-esforco`}>{K.effort}</label>
        <select value={value.esforco} onChange={set("esforco")} {...flag("esforco")} disabled={disabled || (!efforts.length && !value.esforco)}>
          <Options values={efforts.map((x) => [x, x])} current={value.esforco} empty={efforts.length ? K.choose : K.notApplicable} />
        </select>
      </div>
      {problems.length > 0 && (
        <p className="cf-erro" id={errorId}>
          {problems.map((p) => p.mensagem + (p.dica ? ` — ${p.dica}` : "")).join("; ")}
        </p>
      )}
    </fieldset>
  );
}

export function ProfileCard({
  state,
  harness,
  draft,
  busy,
  onOverride,
  onChange,
  onValidate,
  onSave,
}: {
  state: ConfigState;
  harness: ConfigHarness;
  draft: Draft;
  busy: boolean;
  onOverride: (override: boolean) => void;
  onChange: (role: string, next: RoleDraft) => void;
  onValidate: () => void;
  onSave: () => void;
}) {
  return (
    <Panel title={K.title} className="cf-cartao">
      <label className="cf-opcao">
        <input type="checkbox" checked={draft.override} disabled={busy} onChange={(e) => onOverride(e.target.checked)} />
        {K.own(state.projeto)}
      </label>
      {state.papeis.map((role) => (
        <RoleRow
          key={role}
          role={role}
          value={draft.roles[role]}
          harness={harness}
          origin={draft.override ? harness.efetivo[role]?.origem : undefined}
          problems={draft.errors[role] ?? []}
          disabled={busy}
          onChange={(next) => onChange(role, next)}
        />
      ))}
      <div className="cf-acoes">
        <button type="button" id="cf-validar" disabled={busy} onClick={onValidate}>
          {K.validate}
        </button>
        <button type="button" id="cf-salvar" className="primario" disabled={busy} onClick={onSave}>
          {K.save}
        </button>
        {draft.dirty && <span className="cf-meta">{K.dirty}</span>}
      </div>
    </Panel>
  );
}
