// Peças compartilhadas das telas de Changes e specs: abas, selo de estado, progresso, indicadores e alertas.
import type { ReactNode } from "react";
import { Icon } from "../../components/Icon";
import { Tabs } from "../../components/ui";
import { ago, T } from "../../i18n";
import { href } from "../../router";
import { type Alert, percent, stateLabel, when } from "./model";

const K = T.changes;

/** Abas "Changes | Specs vigentes | Roadmap" do topo (o Roadmap é outra tela). */
export function ChangesTabs({ project, active }: { project: string; active: "changes" | "specs" }) {
  return (
    <Tabs
      label={K.tabs}
      active={active}
      items={[
        { id: "changes", label: T.nav.changes, href: href(project, "changes") },
        { id: "specs", label: K.tabSpecs, href: href(project, "specs") },
        { id: "roadmap", label: K.tabRoadmap, href: href(project, "roadmap") },
      ]}
    />
  );
}

export function StateBadge({ state }: { state: string }) {
  return (
    <span className="selo ch-estado" data-estado={state}>
      <span className="ch-ponto" aria-hidden="true" />
      {stateLabel(state)}
    </span>
  );
}

export function Progress({ done, total }: { done: number; total: number }) {
  return (
    <span className="ch-progresso" data-completo={total && done === total ? "1" : undefined}>
      <progress max={total || 1} value={done} aria-label={K.tasksProgressLabel(done, total)} />
      <span>{K.tasksProgress(done, total)}</span>
      {total > 0 && <span className="ch-pct">{percent(done, total)}%</span>}
    </span>
  );
}

/** Anel de progresso (decorativo: o número vem escrito ao lado). */
export const Ring = ({ pct }: { pct: number }) => <span className="ch-anel" style={{ "--p": pct } as React.CSSProperties} aria-hidden="true" />;

export function Kpi({ label, value, detail, tone }: { label: string; value: ReactNode; detail?: ReactNode; tone?: string }) {
  return (
    <div className="ch-kpi" data-tom={tone}>
      <span className="ch-kpi-valor">{value}</span>
      <span className="ch-kpi-rotulo">{label}</span>
      {detail && <span className="ch-kpi-detalhe">{detail}</span>}
    </div>
  );
}

export function AlertBadges({ alerts }: { alerts: Alert[] }) {
  return (
    <>
      {alerts.map((a) => (
        <span key={a.id} className={`selo ${a.id === "conflicts" ? "suspeito" : "desatualizado"}`}>
          {a.label}
        </span>
      ))}
    </>
  );
}

/** Instante relativo ("há 3 dias") com o horário exato na dica. */
export function Time({ iso }: { iso?: string | null }) {
  if (!iso) return <span>—</span>;
  return (
    <time dateTime={iso} title={when(iso)}>
      {ago(iso)}
    </time>
  );
}

export const Ico = ({ name }: { name: Parameters<typeof Icon>[0]["name"] }) => (
  <span className="ch-ico" aria-hidden="true">
    <Icon name={name} />
  </span>
);
