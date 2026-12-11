// Peças da tela Tarefas: contadores, selo de estado e os cartões de nó, canvas e spec da página da tarefa.
import type { CSSProperties } from "react";
import type { TaskCounts, TaskItem, TaskSpec } from "../../api";
import { Icon, type IconName, typeIcon } from "../../components/Icon";
import { fmt, statusLabel, T, typeLabel } from "../../i18n";
import { typeColor, STATUS_VAR } from "../../theme";
import { canvasGraphHref, canvasReaderHref, itemNodeHref, specHref, stateLabel } from "./model";

const U = T.tasks.unit;

interface CounterProps {
  icon: IconName;
  n: number;
  label: string;
  alert?: boolean;
}

function Counter({ icon, n, label, alert }: CounterProps) {
  return (
    <li className={`pt-cont${alert ? " pt-cont-alerta" : ""}${n ? "" : " pt-cont-zero"}`} title={label}>
      <Icon name={icon} />
      <span className="pt-cont-n">{fmt(n)}</span>
      <span className="pt-cont-rot">{label}</span>
    </li>
  );
}

type Counts = Pick<TaskCounts, "nodes" | "canvases" | "specs" | "pending"> & Partial<Pick<TaskCounts, "edges" | "obsolete">>;

/** Nós, canvases e specs (e relações, pendentes e obsoletos quando houver), como os contadores do viewer. */
export function Counters({ counts, label, className = "" }: { counts: Counts; label: string; className?: string }) {
  return (
    <ul className={`pt-conts ${className}`} aria-label={label}>
      <Counter icon="atomo" n={counts.nodes} label={U.nodes(counts.nodes)} />
      <Counter icon="camadas" n={counts.canvases} label={U.canvases(counts.canvases)} />
      <Counter icon="documento" n={counts.specs} label={U.specs(counts.specs)} />
      {counts.edges !== undefined && <Counter icon="rede" n={counts.edges} label={U.edges(counts.edges)} />}
      {counts.pending > 0 && <Counter icon="alerta" n={counts.pending} label={U.pending(counts.pending)} alert />}
      {!!counts.obsolete && <Counter icon="redefinir" n={counts.obsolete} label={U.obsolete(counts.obsolete)} />}
    </ul>
  );
}

export function StateBadge({ state }: { state?: string | null }) {
  return <span className={`pt-estado pt-estado-${state ?? "none"}`}>{stateLabel(state)}</span>;
}

/** Selo de status do item (vencido, suspeito, obsoleto); o ativo não leva selo. */
function ItemStatus({ status }: { status: string }) {
  if (!status || status === "active") return null;
  return (
    <span className="pt-status" style={{ "--cor-status": STATUS_VAR[status] ?? "var(--st-obsoleto)" } as CSSProperties}>
      {statusLabel(status)}
    </span>
  );
}

function Tag({ icon, color, children }: { icon: IconName; color: string; children: string }) {
  return (
    <span className="pt-tipo" style={{ "--cor-tipo": color } as CSSProperties}>
      <Icon name={icon} />
      <span>{children}</span>
    </span>
  );
}

export function NodeCard({ project, item }: { project: string; item: TaskItem }) {
  const type = item.type ?? "";
  return (
    <li className="pt-no">
      <div className="pt-no-topo">
        <Tag icon={typeIcon(type)} color={typeColor(type)}>
          {type ? typeLabel(type) : T.tasks.nodeKind}
        </Tag>
        <ItemStatus status={item.status} />
        {item.project && item.project !== project && <span className="pt-rev">{item.project}</span>}
      </div>
      <h3>
        <a href={itemNodeHref(project, item)}>{item.title || item.id}</a>
      </h3>
      {item.summary && <p className="pt-no-resumo">{item.summary}</p>}
      <small className="pt-id">{item.id}</small>
    </li>
  );
}

export function CanvasCard({ project, item }: { project: string; item: TaskItem }) {
  return (
    <li className="pt-no pt-no-canvas">
      <div className="pt-no-topo">
        <Tag icon="camadas" color="var(--est-canvas, var(--azul))">
          {T.tasks.canvasKind}
        </Tag>
        {item.revision != null && <span className="pt-rev">{T.tasks.revision(item.revision)}</span>}
        {item.state && item.state !== "atual" && <span className="pt-status" style={{ "--cor-status": "var(--st-suspeito)" } as CSSProperties}>{T.tasks.canvasState[item.state] ?? item.state}</span>}
        {item.project && item.project !== project && <span className="pt-rev">{item.project}</span>}
      </div>
      <h3>
        <a href={canvasReaderHref(project, item)}>{item.title || item.id}</a>
      </h3>
      <small className="pt-id">{item.id}</small>
      <div className="pt-acoes">
        <a href={canvasReaderHref(project, item)}>{T.tasks.openCanvas}</a>
        <a href={canvasGraphHref(project, item)}>{T.tasks.openInGraph}</a>
      </div>
    </li>
  );
}

export function SpecCard({ project, spec }: { project: string; spec: TaskSpec }) {
  const meta = [spec.requirements ? T.tasks.requirements(spec.requirements) : "", spec.cites.length ? T.tasks.specCites(spec.cites.length) : ""].filter(Boolean);
  return (
    <li className="pt-no pt-no-spec">
      <div className="pt-no-topo">
        <Tag icon="documento" color="var(--cyan)">
          {spec.linked ? T.tasks.specLinkedKind : T.tasks.specCitedKind}
        </Tag>
        {spec.revision != null && <span className="pt-rev">{T.tasks.revision(spec.revision)}</span>}
        {!spec.exists && (
          <span className="pt-status" style={{ "--cor-status": "var(--st-suspeito)" } as CSSProperties}>
            {T.tasks.specGone}
          </span>
        )}
        {spec.project && spec.project !== project && <span className="pt-rev">{spec.project}</span>}
      </div>
      <h3>{spec.exists ? <a href={specHref(project, spec)}>{spec.capability}</a> : spec.capability}</h3>
      {spec.purpose && <p className="pt-no-resumo">{spec.purpose}</p>}
      {meta.length > 0 && <small className="pt-id">{meta.join(" · ")}</small>}
    </li>
  );
}
