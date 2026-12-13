// JSON documents can come back from PostgreSQL with a different key order.
export type Row = Record<string, any>;
export interface Mutation {
  operationId: string;
  entity: string;
  entityId: string;
  action: "create" | "update" | "delete";
  base: Row | null;
  patch: Row;
  dependencies: string[];
}
export interface Pending {
  op: Mutation;
  sent?: boolean;
  error?: string;
  conflicts?: string[];
  remote?: Row | null;
}
const object = (x: any): x is Row => x !== null && typeof x === "object" && !Array.isArray(x);
export function same(a: any, b: any): boolean {
  if (a === b) return true;
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => same(x, b[i]));
  return (
    object(a) &&
    object(b) &&
    Object.keys(a).length === Object.keys(b).length &&
    Object.keys(a).every((k) => Object.hasOwn(b, k) && same(a[k], b[k]))
  );
}
export function difference(base: Row, value: Row) {
  return Object.fromEntries(Object.entries(value).filter(([k, v]) => !same(v, base[k])));
}

export function reconcile(op: Mutation, remote: Row | null, choices: Record<string, "local" | "remote"> = {}) {
  const conflicts: string[] = [];
  function merge(base: any, mine: any, theirs: any, path: string): any {
    if (same(mine, base)) return theirs;
    if (same(theirs, base) || same(mine, theirs)) return mine;
    if (object(mine) && object(theirs) && object(base)) {
      const keys = new Set([...Object.keys(mine), ...Object.keys(theirs)]);
      return Object.fromEntries(
        [...keys]
          .map((k) => [k, merge(base[k], mine[k], theirs[k], path ? path + "." + k : k)])
          .filter(([, v]) => v !== undefined),
      );
    }
    if (Array.isArray(mine) && Array.isArray(theirs) && Array.isArray(base ?? [])) {
      const before = base ?? [];
      if (["tags", "aliases", "sources", "nos"].includes(path)) {
        const has = (a: any[], v: any) => a.some((x) => same(x, v));
        return [
          ...theirs.filter((x) => !has(before, x) || has(mine, x)),
          ...mine.filter((x) => !has(before, x) && !has(theirs, x)),
        ];
      }
      const keyed = (a: any[]) =>
        a.every((x) => object(x) && typeof x.id === "string") && new Set(a.map((x) => x.id)).size === a.length;
      if ([mine, theirs, before].every(keyed)) {
        const ids = (a: Row[]) => a.map((x) => x.id);
        const common = ids(before).filter(
          (id) => mine.some((x) => x.id === id) && theirs.some((x) => x.id === id),
        );
        const ordered = (a: Row[]) => ids(a).filter((id) => common.includes(id));
        const order = merge(common, ordered(mine), ordered(theirs), path + ".ordem") as string[];
        for (const seq of [ids(theirs), ids(mine)]) {
          seq.forEach((id, i) => {
            if (!order.includes(id)) order.splice(i ? order.indexOf(seq[i - 1]) + 1 : 0, 0, id);
          });
        }
        return [...new Set([...order, ...ids(theirs), ...ids(mine)])]
          .map((id) => {
            const get = (a: Row[]) => a.find((x) => x.id === id);
            return merge(get(before), get(mine), get(theirs), path + "[" + id + "]");
          })
          .filter(Boolean);
      }
    }
    if (!Object.hasOwn(choices, path)) conflicts.push(path);
    return choices[path] === "remote" ? theirs : mine;
  }
  if (op.entity === "workflow") {
    if (
      !remote ||
      op.base?.revision !== remote.revision ||
      op.base?.state !== remote.state ||
      op.base?.hash !== remote.hash ||
      (op.patch.command === "task" && !same(op.base?.tasks?.[op.patch.task], remote.tasks?.[op.patch.task]))
    )
      conflicts.push("registro");
    return { op, conflicts };
  }
  if (op.entity === "tasks" && op.action === "update") return { op, conflicts };
  if (op.action !== "update" || !remote || !op.base) {
    if (!same(op.base, remote)) conflicts.push("registro");
    return { op, conflicts };
  }
  const next = merge(op.base, { ...op.base, ...op.patch }, remote, "");
  return { op: { ...op, base: remote, patch: difference(remote, next) }, conflicts };
}
