// Condutor da trilha (trilha.js do viewer): guia os passos de um canvas de trilha, abrindo o nó ou o canvas de cada
// passo, com introdução, anterior/próximo e progresso local (passos vistos) guardado no navegador.
import type { CanvasDoc } from "../../api";
import { Icon } from "../../components/Icon";
import type { Resource } from "../../data";
import { T } from "../../i18n";
import { useGraph } from "./context";
import { usePref } from "./state";

type Step = { no?: string; canvas?: string; secao?: string; porque?: string };

export function TrailConductor({ doc }: { doc: Resource<CanvasDoc> }) {
  const { state, actions, idx, resolve, canvases } = useGraph();
  const [progress] = usePref<{ step: number; seen: number[] }>(`trilha:${state.trail}`, { step: 1, seen: [] });
  const trail = doc.data?.trilha as { passos?: Step[]; introducao?: string } | undefined;
  const steps = trail?.passos ?? [];
  const total = steps.length;
  const n = Math.max(1, Math.min(total || 1, state.step || 1));
  const step = steps[n - 1];
  const entry = canvases.find((c) => c.id === state.trail);
  const target = step?.no ? (idx.nodes.get(resolve(step.no))?.title ?? step.no) : step?.canvas ? (canvases.find((c) => c.id === step.canvas)?.titulo ?? step.canvas) : "";
  return (
    <section className="condutor-trilha" aria-label={T.graph.trailConductor}>
      <div className="cab-bloco">
        <strong>{doc.data?.titulo ?? entry?.titulo ?? state.trail}</strong>
        <button type="button" className="icone fantasma" onClick={() => actions.closeTrail()} aria-label={T.graph.closeTrail} title={T.graph.closeTrail}>
          <Icon name="fechar" />
        </button>
      </div>
      {doc.loading && !doc.data ? (
        <p className="muted">{T.graph.changesLoading}</p>
      ) : doc.error ? (
        <p className="erro">{T.graph.trailError(doc.error.message)}</p>
      ) : (
        <>
          {entry?.estado === "desatualizado" && <p className="aviso">{T.graph.trailOutdated(entry.apoioSuspeito.join(", "))}</p>}
          {step && (
            <p className="passo" aria-live="polite">
              {T.graph.trailStep(n, step.porque ?? "")}
              {target && <span className="muted"> · {target}</span>}
            </p>
          )}
          <div className="barra-progresso" role="progressbar" aria-valuemin={0} aria-valuemax={total} aria-valuenow={progress.seen.length}>
            <span style={{ width: `${total ? (progress.seen.filter((s) => s <= total).length / total) * 100 : 0}%` }} />
          </div>
          <p className="muted">{T.graph.trailProgress(progress.seen.filter((s) => s <= total).length, total, n)}</p>
          <div className="acoes-trilha">
            <button type="button" onClick={() => actions.trailIntro()}>
              {T.graph.trailIntro}
            </button>
            <button type="button" disabled={n <= 1} onClick={() => actions.trailStep(n - 1)}>
              <Icon name="voltar" /> {T.graph.trailPrev}
            </button>
            <button type="button" disabled={!step} onClick={() => actions.trailStep(n)}>
              {T.graph.trailOpenStep}
            </button>
            <button type="button" className="primario" disabled={n >= total} onClick={() => actions.trailStep(n + 1)}>
              {T.graph.trailNext} <Icon name="avancar" />
            </button>
          </div>
        </>
      )}
    </section>
  );
}
