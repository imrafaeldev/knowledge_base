// Facetas da busca (natureza, tipo, domínio, status, tarefa), com contagem. Nada marcado numa faceta é o mesmo que todos.
import type { Domain } from "../../api";
import { FilterChips, type FilterOption } from "../../components/ui";
import { statusLabel, T, typeLabel } from "../../i18n";
import { domainColor, STATUS_VAR, typeColor } from "../../theme";
import { FACETS, type Facet, facetOptions, filterCount, hasFilters, NO_DOMAIN, type Selection } from "./model";

const S = T.search;

export function facetLabel(facet: Facet, value: string, domains: Domain[]): string {
  if (facet === "natureza") return S.nature[value] ?? value;
  if (facet === "tipos") return typeLabel(value);
  if (facet === "dominios") return domains.find((d) => d.id === value)?.name ?? (value === NO_DOMAIN ? S.noDomain : value);
  if (facet === "status") return statusLabel(value);
  return value;
}

function facetColor(facet: Facet, value: string, domains: Domain[]): string | undefined {
  if (facet === "tipos") return typeColor(value);
  if (facet === "dominios") return domainColor(domains.map((d) => d.id), value);
  if (facet === "status") return STATUS_VAR[value];
  return undefined;
}

export function Facets({
  counts,
  selection,
  domains,
  onChange,
  onClear,
  approximate,
}: {
  counts: Record<Facet, Map<string, number>> | undefined;
  selection: Selection;
  domains: Domain[];
  onChange: (facet: Facet, next: string[]) => void;
  onClear: () => void;
  /** número de resultados em que as contagens se apoiam, quando a busca tem mais que isso */
  approximate?: number;
}) {
  return (
    <div className="pb-facetas-corpo">
      {hasFilters(selection) && (
        <button type="button" className="link pb-limpar" onClick={onClear}>
          {S.clearFilters}
        </button>
      )}
      {FACETS.map((facet) => {
        const options: FilterOption[] = facetOptions(counts?.[facet] ?? new Map(), selection[facet]).map(([id, count]) => ({
          id,
          count,
          label: facetLabel(facet, id, domains),
          color: facetColor(facet, id, domains),
        }));
        if (!options.length) return null;
        return <FilterChips key={facet} bare feminine={facet === "natureza"} label={S.facet[facet]} options={options} selected={selection[facet]} onChange={(next) => onChange(facet, next)} />;
      })}
      {approximate !== undefined && <p className="muted pb-aprox">{S.approxCounts(approximate)}</p>}
    </div>
  );
}

export { filterCount };
