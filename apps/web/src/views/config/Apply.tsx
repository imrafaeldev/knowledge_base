// "Aplicar no harness": escopo, preview do plano (arquivos, diff, conflitos), aplicar e reverter a última aplicação.
import { useEffect, useState } from "react";
import type { ConfigHarness, PanelPlan } from "../../api";
import { Panel } from "../../components/ui";
import { T } from "../../i18n";
import type { Scope } from "./useConfigPanel";

const K = T.config.apply;

/** Diff unificado com as linhas coloridas por tipo (o texto é o mesmo do painel). */
function Diff({ text, label }: { text: string; label: string }) {
  return (
    <pre className="cf-diff" tabIndex={0} aria-label={label}>
      {text.split("\n").map((line, i) => {
        const kind = line.startsWith("+++") || line.startsWith("---") ? "cab" : line.startsWith("@@") ? "bloco" : line.startsWith("+") ? "mais" : line.startsWith("-") ? "menos" : "";
        return (
          <span key={i} className={kind ? `cf-l-${kind}` : undefined}>
            {line}
            {"\n"}
          </span>
        );
      })}
    </pre>
  );
}

function Plan({ plan, force, onForce, busy }: { plan: PanelPlan; force: boolean; onForce: (v: boolean) => void; busy: boolean }) {
  const conflicts = plan.conflitos.length;
  return (
    <div id="cf-plano">
      {conflicts > 0 && (
        <label className="cf-opcao">
          <input type="checkbox" id="cf-forcar" checked={force} disabled={busy} onChange={(e) => onForce(e.target.checked)} />
          {K.force(conflicts)}
        </label>
      )}
      <p className="cf-meta">{K.files(plan.arquivos.length)}</p>
      {plan.arquivos.map((a) => (
        <details className="cf-arquivo" key={a.arquivo}>
          <summary>
            <span className={`cf-acao ${a.acao}`}>{K.actions[a.acao] ?? a.acao}</span> {a.arquivo}
          </summary>
          {a.diff ? <Diff text={a.diff} label={K.diffOf(a.relativo)} /> : <p className="cf-meta">{K.noChanges}</p>}
        </details>
      ))}
      {plan.avisos.length > 0 && (
        <ul className="cf-lista cf-avisos">
          {plan.avisos.map((a) => (
            <li key={a}>{a}</li>
          ))}
        </ul>
      )}
    </div>
  );
}

export function ApplyCard({
  harness,
  scope,
  plan,
  dirty,
  busy,
  onScope,
  onPreview,
  onApply,
  onRevert,
}: {
  harness: ConfigHarness;
  scope: Scope;
  plan?: PanelPlan;
  dirty: boolean;
  busy: boolean;
  onScope: (scope: Scope) => void;
  onPreview: () => void;
  onApply: (force: boolean) => void;
  onRevert: () => void;
}) {
  const [force, setForce] = useState(false);
  useEffect(() => setForce(false), [plan?.plano]);
  const situation = harness.situacao[scope] ?? {};
  return (
    <Panel title={K.title} className="cf-cartao">
      <div className="cf-acoes">
        <label htmlFor="cf-escopo">{K.where}</label>
        <select id="cf-escopo" value={scope} disabled={busy} onChange={(e) => onScope(e.target.value as Scope)}>
          <option value="usuario">{K.scopeUser}</option>
          <option value="projeto">{K.scopeProject}</option>
        </select>
        <button type="button" id="cf-preview" disabled={busy || dirty} onClick={onPreview}>
          {K.preview}
        </button>
        <button type="button" id="cf-aplicar" className="primario" disabled={busy || !plan || dirty} onClick={() => onApply(force)}>
          {K.apply}
        </button>
        <button type="button" id="cf-reverter" disabled={busy || !situation.aplicado} onClick={onRevert}>
          {K.revert}
        </button>
      </div>
      {dirty && <p className="cf-meta">{K.saveFirst}</p>}
      <p className="cf-meta">{K.situation(situation.estado || K.unknownState, situation.destino ?? "")}</p>
      {(situation.problemas ?? []).length > 0 && (
        <ul className="cf-lista">
          {(situation.problemas ?? []).map((p) => (
            <li key={p}>{p}</li>
          ))}
        </ul>
      )}
      {plan && <Plan plan={plan} force={force} onForce={setForce} busy={busy} />}
    </Panel>
  );
}
