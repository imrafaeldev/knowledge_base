// Detalhe da Change: estado, fase, prontidão, dependências e dependentes navegáveis e o link para a tela de Changes.
// No desktop é o painel ao fim da página; no celular mora na folha (Sheet) e a doca mostra só a linha de metadados.
import { changeStateLabel, T } from "../../i18n";
import { href } from "../../router";
import { phaseTag, plainTitle, shortId, type RmChange, tasksText } from "./model";

const NOT_STARTED = ["rascunho", "proposta", "aprovada"];

/** "<estado> · F1 · revisão 3 · 2 de 5 tarefas" (a linha que a doca mostra fechada). */
export function DetailMeta({ change }: { change: RmChange }) {
  const phase = change.phase.id === "sem-fase" ? T.roadmap.detail.phaseNone : phaseTag(change);
  return (
    <p className="rm-det-meta" data-estado={change.state}>
      <span className="rm-estado">{changeStateLabel(change.state)}</span>
      {T.roadmap.detail.meta(phase, change.revision, tasksText(change))}
    </p>
  );
}

function IdList({ label, ids, role, byId, onGo }: { label: string; ids: string[]; role: "dependencia" | "dependente"; byId: Map<string, RmChange>; onGo: (id: string) => void }) {
  if (!ids.length) return null;
  return (
    <section className="rm-det-lista" data-papel={role}>
      <h3>
        {label}
        <span>{ids.length}</span>
      </h3>
      <ul>
        {ids.map((id) => {
          const target = byId.get(id);
          return (
            <li key={id}>
              {target ? (
                <button type="button" className="rm-ir" data-estado={target.state} onClick={() => onGo(id)}>
                  <span className="rm-ir-id">{shortId(id)}</span>
                  <span className="rm-ir-txt">{plainTitle(target.title)}</span>
                  <span className="rm-ir-estado">{changeStateLabel(target.state)}</span>
                </button>
              ) : (
                <span className="rm-ausente-txt">{T.roadmap.detail.missingItem(id)}</span>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

export function Detail({
  project,
  change,
  byId,
  onGo,
  onClose,
}: {
  project: string;
  change: RmChange;
  byId: Map<string, RmChange>;
  onGo: (id: string) => void;
  /** sem `onClose` (folha do celular) o × fica por conta da folha */
  onClose?: () => void;
}) {
  const D = T.roadmap.detail;
  const waiting = change.blockedBy.length && NOT_STARTED.includes(change.state);
  return (
    <div className="rm-detalhe" aria-live="polite">
      <div className="rm-det-cab">
        <h2>{change.title}</h2>
        {onClose && (
          <button type="button" className="rm-fechar" aria-label={T.roadmap.closeDetail} onClick={onClose}>
            ×
          </button>
        )}
      </div>
      <DetailMeta change={change} />
      {change.ready ? <p className="rm-det-ok">{D.ok}</p> : waiting ? <p>{D.waits(change.blockedBy.length, change.dependencies.length)}</p> : null}
      {change.dependencies.length || change.dependents.length ? (
        <div className="rm-det-colunas">
          <IdList label={D.dependsOn} ids={change.dependencies} role="dependencia" byId={byId} onGo={onGo} />
          <IdList label={D.dependents} ids={change.dependents} role="dependente" byId={byId} onGo={onGo} />
        </div>
      ) : (
        <p>{D.none}</p>
      )}
      <a className="rm-abrir" href={href(project, "changes", change.id)}>
        {D.open}
      </a>
    </div>
  );
}
