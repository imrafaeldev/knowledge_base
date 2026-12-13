import { expect, it } from "vitest";
import { reconcile, same, type Mutation, type Row } from "./merge";
function edit(base: Row, patch: Row): Mutation {
  return { entity: "nodes", action: "update", operationId: "a", entityId: "1", dependencies: [], base, patch };
}
it("preserva campos independentes e pede decisão por campo", () => {
  const op = edit({ a: 1, b: 2, c: 3 }, { a: 4, b: 5 });
  const remote = { a: 7, b: 2, c: 6 };
  expect(reconcile(op, remote).conflicts).toEqual(["a"]);
  expect(reconcile(op, remote, { a: "remote" }).op.patch).toEqual({ b: 5 });
  expect(reconcile(op, remote, { a: "local" }).op.patch).toEqual({ a: 4, b: 5 });
  expect(reconcile(op, { a: 4, b: 2, c: 6 }).conflicts).toEqual([]);
});
it("mescla blocos por id sem depender da ordem das chaves JSON", () => {
  const a = { id: "a", text: "1" },
    b = { id: "b", text: "2" };
  const op = edit({ blocos: [a, b] }, { blocos: [{ ...a, text: "3" }, b] });
  const result = reconcile(op, { blocos: [a, { ...b, text: "4" }] });
  expect(result.conflicts).toEqual([]);
  expect(result.op.patch.blocos.map((x: Row) => x.text)).toEqual(["3", "4"]);
  expect(same({ b, a }, { a, b })).toBe(true);
});
it("preserva adições de outros clientes, remoções locais e colisões de ID", () => {
  const op = edit({ tags: ["x", "y"] }, { tags: ["z", "y"] });
  expect(reconcile(op, { tags: ["x", "y", "r"] }).op.patch.tags).toEqual(["y", "r", "z"]);
  expect(reconcile({ ...op, action: "create", base: null }, { id: 1 }).conflicts).toEqual(["registro"]);
  expect(reconcile({ ...op, action: "delete" }, { tags: [] }).conflicts).toEqual(["registro"]);
});
