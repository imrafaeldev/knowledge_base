// Documentação profunda no leitor (deep.js do viewer): índice da coleção com pedido, perguntas e cobertura, capítulos e
// níveis, alegações e etapas; páginas com trilha, nível, anterior/próxima, aprofundar/fundamentos e evidências por seção.
// Tudo vem do campo `documentacao` do canvas e dos canvases irmãos (rotas já existentes).
import { Fragment } from "react";
import { api, type CanvasDoc } from "../../api";
import type { CanvasContext } from "../../canvas/context";
import { NodeRef } from "../../components/NodeRef";
import { useQuery } from "../../data";
import { T } from "../../i18n";
import { href } from "../../router";

/* eslint-disable @typescript-eslint/no-explicit-any */
type J = Record<string, any>;
const X = T.reader.deep;

function CanvasLink({ project, canvas, children, ...rest }: { project: string; canvas: string; children: React.ReactNode } & Record<string, unknown>) {
  return (
    <a href={href(project, "canvas", canvas)} data-canvas={canvas} {...rest}>
      {children}
    </a>
  );
}

function Claim({ a, dd, ctx }: { a: J; dd: J; ctx: CanvasContext }) {
  const sources = new Map<string, J>((dd.fontes ?? []).map((f: J) => [f.id, f]));
  const desc = (f: J) => {
    const x = f.fonte ?? {};
    return x.url || x.referencia || `${x.repo || "workspace"}:${x.caminho || ""}`;
  };
  return (
    <li className="alegacao" data-alegacao={a.id}>
      <span className={`selo natureza nat-${a.natureza}`}>{X.nature[a.natureza] ?? a.natureza}</span> <span>{a.texto}</span>
      {(a.fontes ?? []).length > 0 && (
        <div className="meta">
          {X.sources}{" "}
          {(a.fontes as string[]).map((f, i) => (
            <code key={i}>{desc(sources.get(f) ?? {}) + (sources.get(f) && !sources.get(f)!.examinada ? ` ${X.notExamined}` : "")} </code>
          ))}
        </div>
      )}
      {(a.nos ?? []).length > 0 && (
        <div className="ligados">
          {(a.nos as string[]).map((n) => (
            <NodeRef key={n} ctx={ctx} id={n} />
          ))}
        </div>
      )}
      {a.justificativa && <div className="v-detalhes">{X.why(a.justificativa)}</div>}
      {a.lacuna && <div className="v-detalhes">{X.gap(a.lacuna)}</div>}
    </li>
  );
}

// ------------------------------------------------------------------ índice

function IndexPanel({ doc, ctx }: { doc: CanvasDoc; ctx: CanvasContext }) {
  const dd = doc.documentacao as J;
  const summary = useQuery(["canvas-index", ctx.project], () => api.canvasIndex(ctx.project));
  const byId = new Map((summary.data ?? []).map((r) => [r.id, r]));
  const state = byId.get(doc.id ?? "")?.estadoDeep || "rascunho";
  const pages = new Map<string, J>((dd.paginas ?? []).map((p: J) => [p.id, p]));
  const targets = (list: J[] = []) =>
    list.map((d, i) =>
      d.indice ? (
        <span key={i}>{X.thisIndex} </span>
      ) : pages.get(d.pagina) ? (
        <Fragment key={i}>
          <CanvasLink project={ctx.project} canvas={pages.get(d.pagina)!.canvas}>
            {pages.get(d.pagina)!.titulo}
          </CanvasLink>{" "}
        </Fragment>
      ) : null,
    );
  const natures = Object.keys(X.nature).map((n) => [n, (dd.alegacoes ?? []).filter((a: J) => a.natureza === n).length] as const);
  return (
    <>
      <div className="deep-cab">
        <span className="selo">{X.collection}</span>
        <span className={`selo ${state}`} id="estado-deep">
          {X.state[state] ?? state}
        </span>
        <span className="meta">{X.counts((dd.paginas ?? []).length, (dd.capitulos ?? []).length)}</span>
      </div>
      <div className="deep-pedido">
        <h2>{X.request}</h2>
        <p>{dd.pedido?.resumo}</p>
        <div className="meta">
          {dd.pedido?.publico && <span>{X.audience(dd.pedido.publico)}</span>}
          {dd.pedido?.escopo && <span>{X.scope(dd.pedido.escopo)}</span>}
        </div>
        <h3>{X.questions}</h3>
        <ul className="deep-cobertura">
          {(dd.pedido?.perguntas ?? []).map((q: J) => {
            const cov = (dd.cobertura ?? []).find((c: J) => c.pergunta === q.id);
            return (
              <li key={q.id} data-pergunta={q.id}>
                <strong>{q.texto}</strong>{" "}
                {cov && cov.destinos.length ? <span>→ {targets(cov.destinos)}</span> : <span className="selo ausente">{X.noCoverage}</span>}
                {cov?.lacuna && <div className="v-detalhes">{X.gap(cov.lacuna)}</div>}
              </li>
            );
          })}
        </ul>
      </div>
      <div className="deep-capitulos">
        <h2>{X.chapters}</h2>
        {(dd.capitulos ?? []).map((c: J) => (
          <section key={c.id} className="deep-capitulo" aria-labelledby={`cap-${c.id}`}>
            <h3 id={`cap-${c.id}`}>{c.titulo}</h3>
            {c.objetivo && <p className="lead">{c.objetivo}</p>}
            <div className="deep-niveis">
              {[1, 2, 3].map((n) => {
                const ps = (dd.paginas ?? []).filter((p: J) => p.capitulo === c.id && p.nivel === n);
                if (!ps.length) return null;
                return (
                  <div key={n} className={`deep-nivel nivel-${n}`}>
                    <h4>{X.level[n]}</h4>
                    <ul>
                      {ps.map((p: J) => {
                        const r = byId.get(p.canvas);
                        return (
                          <li key={p.id} data-pagina={p.id}>
                            {r ? <CanvasLink project={ctx.project} canvas={p.canvas}>{p.titulo}</CanvasLink> : <span>{p.titulo}</span>}
                            {!r && <span className="selo ausente">{X.notCreated}</span>}
                            {r?.estado === "desatualizado" && <span className="selo desatualizado">{X.outdated}</span>}
                            {p.objetivo && <div className="v-detalhes">{p.objetivo}</div>}
                          </li>
                        );
                      })}
                    </ul>
                  </div>
                );
              })}
            </div>
          </section>
        ))}
      </div>
      <details className="deep-alegacoes">
        <summary>{X.claims(natures.map(([n, k]) => `${k} ${X.nature[n]}`).join(", "))}</summary>
        <ul>
          {(dd.alegacoes ?? []).map((a: J) => (
            <Claim key={a.id} a={a} dd={dd} ctx={ctx} />
          ))}
        </ul>
      </details>
      <details className="deep-etapas">
        <summary>{X.stages}</summary>
        <ul>
          {(dd.etapas ?? []).map((e: J) => (
            <li key={e.id}>
              <strong>{e.id}</strong>: {e.estado}
              {e.resumo ? ` — ${e.resumo}` : ""}
              {(e.lacunas ?? []).map((l: string, i: number) => (
                <div key={i} className="v-detalhes">
                  {X.gap(l)}
                </div>
              ))}
            </li>
          ))}
        </ul>
        <ul>
          {(dd.revisao?.verificacoes ?? []).map((v: J, i: number) => (
            <li key={i}>
              {X.check(v.tipo, v.estado)}
              {v.por ? ` (${v.por})` : ""}
            </li>
          ))}
        </ul>
        <ul>
          {(dd.revisao?.achados ?? [])
            .filter((a: J) => a.estado === "aberto")
            .map((a: J, i: number) => (
              <li key={i}>{X.finding(a.severidade, a.motivo)}</li>
            ))}
        </ul>
      </details>
    </>
  );
}

// ------------------------------------------------------------------ página

function PagePanel({ doc, ctx }: { doc: CanvasDoc; ctx: CanvasContext }) {
  const dp = doc.documentacao as J;
  const idx = useQuery(["canvas", ctx.project, dp.indice], () => api.canvas(ctx.project, dp.indice).catch(() => null));
  if (idx.data === undefined) return <p className="vazio">{X.loading}</p>;
  const index = idx.data;
  if (!index || !index.documentacao) return <p className="vazio">{X.indexMissing(dp.indice)}</p>;
  const dd = index.documentacao as J;
  const plan = (dd.paginas ?? []).find((p: J) => p.id === dp.pagina) ?? {};
  const chapter = (dd.capitulos ?? []).find((c: J) => c.id === plan.capitulo) ?? {};
  const i = (dd.paginas ?? []).findIndex((p: J) => p.id === dp.pagina);
  const prev = dd.paginas[i - 1];
  const next = dd.paginas[i + 1];
  const byId = new Map<string, J>((dd.paginas ?? []).map((p: J) => [p.id, p]));
  const links: [string, J, string][] = [];
  for (const l of dd.ligacoes ?? []) {
    if (l.de.pagina === dp.pagina && l.para.pagina && byId.get(l.para.pagina)) links.push([X.link[l.tipo] ?? l.tipo, byId.get(l.para.pagina)!, l.tipo]);
    if (l.para.pagina === dp.pagina && l.tipo === "aprofundar" && byId.get(l.de.pagina)) links.push([X.link.prerequisito, byId.get(l.de.pagina)!, "fundamentos"]);
  }
  const own = (dd.alegacoes ?? []).filter((a: J) => (a.destinos ?? []).some((d: J) => d.pagina === dp.pagina && !d.secao));
  return (
    <>
      <nav className="deep-trilha meta" aria-label={X.trail}>
        <CanvasLink project={ctx.project} canvas={index.id ?? dp.indice}>{index.titulo}</CanvasLink>
        <span aria-hidden>›</span>
        <span>{chapter.titulo || plan.capitulo || ""}</span>
        <span aria-hidden>›</span>
        <span aria-current="page">{plan.titulo || doc.titulo}</span>
      </nav>
      <div className="deep-cab">
        <span className={`selo nivel nivel-${dp.nivel}`} id="nivel-deep">
          {X.level[dp.nivel]}
        </span>
      </div>
      {links.length > 0 && (
        <div className="deep-ligacoes" role="group" aria-label={X.otherLevels}>
          {links.map(([label, p, tipo], k) => (
            <CanvasLink key={k} project={ctx.project} canvas={p.canvas} className="deep-link" data-ligacao={tipo}>
              {`${label}: ${p.titulo} (N${p.nivel})`}
            </CanvasLink>
          ))}
        </div>
      )}
      <nav className="guia deep-pager" aria-label={X.pages}>
        {prev ? <CanvasLink project={ctx.project} canvas={prev.canvas} data-pager="anterior">{`← ${prev.titulo}`}</CanvasLink> : <span />}
        <span className="pos">{X.pageOf(i + 1, (dd.paginas ?? []).length)}</span>
        {next ? <CanvasLink project={ctx.project} canvas={next.canvas} data-pager="proxima">{`${next.titulo} →`}</CanvasLink> : <span />}
      </nav>
      {own.length > 0 && (
        <details className="deep-evidencias">
          <summary>{X.pageEvidence(own.length)}</summary>
          <ul>
            {own.map((a: J) => (
              <Claim key={a.id} a={a} dd={dd} ctx={ctx} />
            ))}
          </ul>
        </details>
      )}
    </>
  );
}

export function DeepPanel({ doc, ctx }: { doc: CanvasDoc; ctx: CanvasContext }) {
  const dd = doc.documentacao as J | undefined;
  if (!dd) return null;
  return (
    <section className="deep" id="deep" aria-label={dd.papel === "indice" ? X.collection2 : X.navigation}>
      {dd.papel === "indice" ? <IndexPanel doc={doc} ctx={ctx} /> : <PagePanel doc={doc} ctx={ctx} />}
    </section>
  );
}

/** Evidências de uma seção (alegações da coleção que apontam para ela). */
export function SectionEvidence({ doc, section, ctx }: { doc: CanvasDoc; section: string; ctx: CanvasContext }) {
  const dp = doc.documentacao as J | undefined;
  const idx = useQuery(dp && dp.papel !== "indice" ? ["canvas", ctx.project, dp.indice] : null, () => api.canvas(ctx.project, dp!.indice).catch(() => null));
  if (!dp) return null;
  const dd: J | undefined = dp.papel === "indice" ? dp : (idx.data?.documentacao as J | undefined);
  if (!dd) return null;
  const ok = (d: J) => (dp.papel === "indice" ? d.indice : d.pagina === dp.pagina) && d.secao === section;
  const list = (dd.alegacoes ?? []).filter((a: J) => (a.destinos ?? []).some(ok));
  if (!list.length) return null;
  return (
    <details className="deep-evidencias" data-evidencias={section}>
      <summary>{X.sectionEvidence(list.length)}</summary>
      <ul>
        {list.map((a: J) => (
          <Claim key={a.id} a={a} dd={dd} ctx={ctx} />
        ))}
      </ul>
    </details>
  );
}
