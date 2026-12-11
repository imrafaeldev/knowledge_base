// Canvas encaixado: o documento sem a moldura do leitor (sem índice, Foco nem exportação), usado no painel do grafo
// e na Change. Os blocos são os mesmos do leitor; os termos semânticos e o status vivo dos nós também valem aqui.
import { useMemo } from "react";
import type { CanvasDoc } from "../../api";
import { SemanticsContext } from "../../canvas/context";
import { stamp } from "../../canvas/reading";
import { type Block, Blocks } from "../../components/CanvasBlocks";
import { Hl } from "../../components/Highlight";
import { NodeRef } from "../../components/NodeRef";
import { T } from "../../i18n";
import { useCanvasEnv, useTerms } from "./env";

const D = T.reader.doc;

export function CanvasDocument({ project, canvas, idMap }: { project: string; canvas: CanvasDoc | Record<string, unknown>; idMap: Record<string, string> }) {
  const doc = canvas as CanvasDoc;
  const terms = useTerms(doc);
  const ctx = useCanvasEnv({ project, idMap, doc });
  const nodes = useMemo(() => doc.nos ?? [], [doc.nos]);
  return (
    <SemanticsContext.Provider value={terms}>
      <article className="leitor canvas-doc" data-canvas={doc.id}>
        <header className="doc-topo">
          <h1>
            <Hl text={doc.titulo} />
          </h1>
          {doc.descricao && (
            <p className="descricao">
              <Hl text={doc.descricao} />
            </p>
          )}
          <div className="meta">
            {doc.estado && <span className={`selo ${doc.estado}`}>{D.state[doc.estado] ?? doc.estado}</span>}
            {doc.atualizadoEm && (
              <>
                <span>{D.revision(doc.revisao ?? 1)}</span>
                <span>{D.updated(stamp(doc.atualizadoEm), doc.atualizadoPor ?? doc.criadoPor ?? "")}</span>
              </>
            )}
            {(doc.tags ?? []).map((t) => (
              <span key={t} className="selo">
                #{t}
              </span>
            ))}
          </div>
          {nodes.length > 0 && (
            <div className="ligados" aria-label={D.explainsLabel}>
              <span className="meta">{D.explains}</span>
              {nodes.map((n) => (
                <NodeRef key={n} ctx={ctx} id={n} />
              ))}
            </div>
          )}
        </header>
        {(doc.blocos ?? []).length > 0 && (
          <div className="abertura">
            <Blocks blocks={doc.blocos as Block[]} ctx={ctx} />
          </div>
        )}
        {(doc.secoes ?? []).map((s, i) => (
          <section key={s.id ?? i} className="secao" data-secao={s.id} aria-label={s.titulo}>
            <header>
              {s.pergunta && (
                <p className="pergunta">
                  <Hl text={s.pergunta} />
                </p>
              )}
              {s.titulo && (
                <h2>
                  <Hl text={s.titulo} />
                </h2>
              )}
              {s.lead && (
                <p className="lead">
                  <Hl text={s.lead} />
                </p>
              )}
            </header>
            <Blocks blocks={(s.blocos ?? []) as Block[]} ctx={ctx} />
          </section>
        ))}
      </article>
    </SemanticsContext.Provider>
  );
}
