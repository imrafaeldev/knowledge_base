import { expect, it } from "vitest";
import type { SearchReport } from "../../api";
import { featuredHit } from "./model";

it("reserva o destaque para resultados ativos, mesmo com correspondência exata", () => {
  for (const status of ["suspect", "expired", "obsolete", "active"]) {
    const hit = { id: "module:api", title: "API", nature: "node", status, score: 1 };
    const report = { results: [hit] } as SearchReport;
    expect(featuredHit(report, "API", undefined, false)).toBe(status === "active" ? hit : undefined);
  }
});
