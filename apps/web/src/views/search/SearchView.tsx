// Tela Busca (busca.html do viewer): busca unificada de nós e canvases pela rota `/api/projects/{p}/search`, com trechos
// destacados, seções de canvas, facetas com contagem, aviso de resultado parcial, cartão de destaque, "mais
// resultados" e teclado (`/` foca a busca; setas percorrem os resultados). Consulta e filtros ficam na URL.
import { useEffect, useMemo, useRef, useState } from "react";
import { api, type SearchReport } from "../../api";
import { Icon } from "../../components/Icon";
import { Loading, Notice, ScreenHeader, Sheet, Failure } from "../../components/ui";
import { fetchQuery, useProjectGraph, useQuery } from "../../data";
import { T } from "../../i18n";
import { openSheet, useMobile } from "../../layers";
import { setParams, useUrlList, useUrlParam } from "../../router";
import { Facets, facetLabel } from "./Facets";
import { Featured } from "./Featured";
import {
  canonical,
  countFacets,
  type Facet,
  FACETS,
  featuredHit,
  filterCount,
  hasFilters,
  MAX_LIMIT,
  neighborsOf,
  NO_DOMAIN,
  PAGE,
  type Selection,
  toFilters,
} from "./model";
import { ResultItem } from "./Results";
import "../../styles/search.css";

const S = T.search;
const TYPING_MS = 150;
const SHEET = "busca-filtros";
const NAVIGABLE = ".pb-dest-titulo a, .pb-link";

/** Guarda o último valor não vazio: a tela continua mostrando o resultado anterior enquanto o novo carrega. */
function useLatest<V>(value: V | undefined): V | undefined {
  const last = useRef<V>(undefined);
  if (value !== undefined) last.current = value;
  return value ?? last.current;
}

export function SearchView({ project }: { project: string }) {
  const mobile = useMobile();
  const [q, setQ] = useUrlParam("q");
  const [natureza, setNatureza] = useUrlList("natureza");
  const [tipos, setTipos] = useUrlList("tipos");
  const [dominios, setDominios] = useUrlList("dominios");
  const [status, setStatus] = useUrlList("status");
  const [tarefa, setTarefa] = useUrlList("tarefa");
  const setters: Record<Facet, (v: string[], o?: { push?: boolean }) => void> = { natureza: setNatureza, tipos: setTipos, dominios: setDominios, status: setStatus, tarefa: setTarefa };
  const selection = useMemo<Selection>(
    () => ({
      natureza: canonical("natureza", natureza),
      tipos: canonical("tipos", tipos),
      dominios: canonical("dominios", dominios),
      status: canonical("status", status),
      tarefa: canonical("tarefa", tarefa),
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [natureza.join(), tipos.join(), dominios.join(), status.join(), tarefa.join()],
  );
  const term = q.trim();
  const selKey = JSON.stringify(selection);

  // campo de busca: digitar troca a URL sem empilhar; Enter empilha (Voltar desfaz a busca)
  const [text, setText] = useState(q);
  const written = useRef(q);
  const field = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (q !== written.current) {
      written.current = q;
      setText(q);
    }
  }, [q]);
  useEffect(() => {
    if (text === written.current) return;
    const id = setTimeout(() => {
      written.current = text;
      setQ(text);
    }, TYPING_MS);
    return () => clearTimeout(id);
  }, [text, setQ]);
  useEffect(() => {
    if (!q && !mobile) field.current?.focus();
    // só na abertura da tela
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // "Mais resultados": volta a uma página quando a consulta ou os filtros mudam
  const scope = `${project}|${term}|${selKey}`;
  const [paging, setPaging] = useState({ scope, pages: 1 });
  const pages = paging.scope === scope ? paging.pages : 1;
  const limit = Math.min(MAX_LIMIT, pages * PAGE);

  const filters = toFilters(selection);
  const main = useQuery(["search", project, term, filters, limit], () => api.searchReport(project, term, limit, filters));
  const report = useLatest(main.data);

  // contagens: uma busca por faceta, sem o filtro dela mesma (como o viewer); as iguais são uma só
  const facetReports = useQuery(["search-facets", project, term, selKey], () =>
    Promise.all(
      FACETS.map((k) => {
        const f = toFilters({ ...selection, [k]: [] });
        return fetchQuery(["search", project, term, f, MAX_LIMIT], () => api.searchReport(project, term, MAX_LIMIT, f));
      }),
    ),
  );
  const facetData = useLatest(facetReports.data);
  const graph = useProjectGraph(project);
  const nodes = useMemo(() => (graph.data ? new Map(graph.data.graph.nodes.map((n) => [n.id, n])) : undefined), [graph.data]);
  const domains = graph.data?.schema.domains ?? [];
  const counts = useMemo(() => {
    if (!facetData) return undefined;
    const byFacet = Object.fromEntries(FACETS.map((k, i) => [k, facetData[i]])) as Record<Facet, SearchReport>;
    return countFacets(byFacet, nodes);
  }, [facetData, nodes]);
  const approximate = facetData?.some((r) => r.total > r.results.length) ? MAX_LIMIT : undefined;

  const onlyCanvas = selection.natureza.length === 1 && selection.natureza[0] === "canvas";
  const featured = featuredHit(report, term, nodes, onlyCanvas);
  const canvasTexts = useQuery(featured ? ["canvasTexts", project] : null, () => api.canvasTexts(project));
  const featuredNode = featured ? nodes?.get(featured.id) : undefined;
  const neighbors = useMemo(
    () => (featured && graph.data && nodes?.get(featured.id) ? neighborsOf(graph.data.graph, nodes, featured.id, Date.now()) : []),
    [featured, graph.data, nodes],
  );
  const featuredCanvases = (canvasTexts.data ?? []).filter((c) => featured && (c.nos ?? []).includes(featured.id));
  const domainName = (id?: string) => facetLabel("dominios", id || NO_DOMAIN, domains);

  const change = (facet: Facet, next: string[]) => setters[facet](next, { push: true });
  const clearFilters = () => setParams({ natureza: undefined, tipos: undefined, dominios: undefined, status: undefined, tarefa: undefined }, { push: true });

  // teclado: `/` foca a busca; setas percorrem os resultados e o cartão de destaque
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const links = () => [...(root.current?.querySelectorAll<HTMLElement>(NAVIGABLE) ?? [])];
    const onKey = (e: KeyboardEvent) => {
      const target = e.target as HTMLElement | null;
      const typing = !!target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.tagName === "SELECT" || target.isContentEditable);
      if (e.key === "/" && !typing && !e.ctrlKey && !e.metaKey && !e.altKey) {
        e.preventDefault();
        field.current?.focus();
        field.current?.select();
        return;
      }
      if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
      if (target === field.current) {
        const all = links();
        if (e.key === "ArrowDown" && all.length) {
          e.preventDefault();
          all[0].focus();
        }
        return;
      }
      if (!target?.matches(NAVIGABLE)) return;
      const all = links();
      const i = all.indexOf(target);
      e.preventDefault();
      if (e.key === "ArrowDown" && i < all.length - 1) all[i + 1].focus();
      else if (e.key === "ArrowUp") (i > 0 ? all[i - 1] : field.current)?.focus();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, []);

  const active = filterCount(selection);
  const facets = <Facets counts={counts} selection={selection} domains={domains} onChange={change} onClear={clearFilters} approximate={approximate} />;
  const shown = report?.results ?? [];
  const total = report?.total ?? 0;

  return (
    <div className="pagina pb" ref={root}>
      <ScreenHeader title={S.title} />
      <form
        className="pb-form"
        role="search"
        autoComplete="off"
        onSubmit={(e) => {
          e.preventDefault();
          written.current = text;
          setQ(text, { push: true });
        }}
      >
        <Icon name="lupa" />
        <input
          ref={field}
          type="search"
          value={text}
          onChange={(e) => setText(e.target.value)}
          placeholder={S.placeholder}
          aria-label={S.label}
          aria-describedby="pb-dica"
          enterKeyHint="search"
        />
        <kbd aria-hidden="true">/</kbd>
        <span id="pb-dica" className="vh">
          {S.hint}
        </span>
      </form>
      <div className="pb-corpo">
        <div className="pb-facetas" role="region" aria-label={S.filtersFor}>
          {mobile && (
            <button type="button" className="pb-btn-facetas" onClick={(e) => openSheet(SHEET, e.currentTarget)}>
              <Icon name="filtro" />
              {S.filters}
              {active > 0 && <span className="pb-n">{active}</span>}
            </button>
          )}
          <Sheet id={SHEET} title={S.filters} desktop={facets}>
            {facets}
          </Sheet>
        </div>
        <section className="pb-centro" aria-busy={main.loading || main.refreshing}>
          <p className="pb-total" role="status" aria-live="polite">
            {report ? S.total(total, term) : S.loading}
          </p>
          {main.error && !report && <Failure error={main.error} retry={main.reload} />}
          {!report && !main.error && <Loading what={S.loading} />}
          {report && <Warning report={report} term={term} filtered={hasFilters(selection)} onClear={clearFilters} />}
          {featured && (
            <Featured
              project={project}
              hit={featured}
              node={featuredNode}
              neighbors={neighbors}
              canvases={featuredCanvases}
              domain={domainName(featuredNode?.domain ?? featured.domain)}
            />
          )}
          <ol className="pb-lista" aria-label={S.results}>
            {shown.map((hit) => (
              <ResultItem key={`${hit.nature}:${hit.id}`} project={project} hit={hit} />
            ))}
          </ol>
          {report && total > shown.length && limit < MAX_LIMIT && (
            <button type="button" className="pb-mais" onClick={() => setPaging({ scope, pages: pages + 1 })}>
              {S.more}
            </button>
          )}
          {report && total > shown.length && limit >= MAX_LIMIT && <p className="muted pb-aprox">{S.capped(MAX_LIMIT)}</p>}
        </section>
      </div>
    </div>
  );
}

/** Aviso sobre o resultado: nada encontrado (com como remover os filtros) ou só parte dos termos. */
function Warning({ report, term, filtered, onClear }: { report: SearchReport; term: string; filtered: boolean; onClear: () => void }) {
  if (!report.total && (term || filtered)) {
    return (
      <Notice tone="atencao" live>
        <p>{term ? S.nothing(term) : S.nothingFiltered}</p>
        {filtered && (
          <p>
            {S.activeFilters}
            <button type="button" className="link" onClick={onClear}>
              {S.removeFilters}
            </button>
          </p>
        )}
      </Notice>
    );
  }
  if (report.partial && report.total) {
    return (
      <Notice tone="atencao" live>
        <p>
          {S.partial}
          {report.missingTerms.length ? (
            <>
              {S.missing}
              {report.missingTerms.map((t, i) => (
                <span key={t}>
                  {i > 0 && ", "}
                  <s>{t}</s>
                </span>
              ))}
            </>
          ) : (
            S.partialSome
          )}
        </p>
      </Notice>
    );
  }
  return null;
}
