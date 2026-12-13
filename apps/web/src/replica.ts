import { same, type Pending, type Row } from "./merge";

const tables = ["nodes", "edges", "tasks", "documents", "contracts", "journal", "specs"];
const stores = ["projects", "outbox", "drafts", "leases", ...tables];
let database: Promise<IDBDatabase> | undefined;
function open() {
  return (database ??= new Promise((resolve, reject) => {
    const req = indexedDB.open("kg-offline-v1", 3);
    req.onupgradeneeded = (event) => {
      const db = req.result;
      for (const name of stores) if (!db.objectStoreNames.contains(name)) db.createObjectStore(name);
      if (event.oldVersion >= 2) return;
      const tx = req.transaction!;
      const scan = tx.objectStore("projects").openCursor();
      scan.onsuccess = () => {
        const c = scan.result;
        if (c) {
          write(tx, String(c.key), c.value);
          c.continue();
        }
      };
    };
    req.onerror = () => reject(req.error);
    req.onsuccess = () => {
      req.result.onversionchange = () => {
        req.result.close();
        database = undefined;
      };
      resolve(req.result);
    };
  }));
}
function range(key: string) {
  return IDBKeyRange.bound([key], [key, []]);
}
function write(tx: IDBTransaction, key: string, data: Row) {
  const { graph, documents, contracts, journal, specs, ...meta } = data;
  const { nodes, edges, tasks, ...rest } = graph;
  const lists: Row = {
    nodes,
    edges,
    tasks: Object.values(tasks),
    documents,
    contracts,
    journal,
    specs: Object.entries(specs ?? {}),
  };
  tx.objectStore("projects").put({ ...meta, graph: rest }, key);
  for (const table of tables) {
    const store = tx.objectStore(table);
    store.delete(range(key));
    lists[table]?.forEach((v: Row, i: number) =>
      store.put(v, [
        key,
        table === "journal" ? -i : table === "specs" ? v[0] : table === "contracts" ? v.contrato.id : v.id,
      ]),
    );
  }
}
function done(tx: IDBTransaction) {
  return new Promise<void>((resolve, reject) => {
    tx.oncomplete = () => resolve();
    tx.onabort = () => reject(tx.error ?? Error("Atualização concorrente"));
  });
}
export async function get<T>(store: string, key: string) {
  const tx = (await open()).transaction(store);
  const req = tx.objectStore(store).get(key);
  await done(tx);
  return req.result as T | undefined;
}
export async function keys(store = "projects") {
  const tx = (await open()).transaction(store);
  const req = tx.objectStore(store).getAllKeys();
  await done(tx);
  return req.result.map(String);
}
export async function replace(key: string, data: Row) {
  const tx = (await open()).transaction(stores, "readwrite");
  const req = tx.objectStore("projects").get(key);
  req.onsuccess = () => {
    const old = req.result;
    if (old?.database && (old.database !== data.database || old.cursor > data.cursor)) {
      tx.abort();
      return;
    }
    write(tx, key, data);
  };
  await done(tx);
}
export async function load(key: string) {
  const tx = (await open()).transaction(stores);
  const meta = tx.objectStore("projects").get(key);
  const queue = tx.objectStore("outbox").get(key);
  const req = tables.map((t) => tx.objectStore(t).getAll(range(key)));
  await done(tx);
  if (!meta.result) return;
  const [nodes, edges, tasks, documents, contracts, journal, specs] = req.map((r) => r.result);
  return {
    ...meta.result,
    graph: { ...meta.result.graph, nodes, edges, tasks: Object.fromEntries(tasks.map((t) => [t.id, t])) },
    documents,
    contracts,
    journal: journal.reverse(),
    specs: Object.fromEntries(specs),
    queue: queue.result ?? [],
  };
}
export async function delta(
  key: string,
  from: number,
  events: Row[],
  revision: number,
  normative?: Row,
  lists?: Row,
) {
  const tx = (await open()).transaction(stores, "readwrite");
  const store = tx.objectStore("projects");
  const req = store.get(key);
  req.onsuccess = () => {
    const meta = req.result;
    if (meta?.cursor !== from) {
      tx.abort();
      return;
    }
    if (normative) {
      const contracts = tx.objectStore("contracts"),
        specs = tx.objectStore("specs");
      contracts.delete(range(key));
      specs.delete(range(key));
      for (const c of normative.contracts) contracts.put(c, [key, c.contrato.id]);
      for (const pair of Object.entries(normative.specs)) specs.put(pair, [key, pair[0]]);
    }
    if (lists) meta.lists = { ...meta.lists, ...lists };
    for (const { entity, id, body, cursor, index, text } of events) {
      meta.cursor = cursor;
      if (entity === "skip") continue;
      if (entity === "documents") {
        meta.canvasIndex = meta.canvasIndex.filter((c: Row) => c.id !== id);
        meta.canvasTexts = meta.canvasTexts.filter((c: Row) => c.id !== id);
        if (index) meta.canvasIndex.push(index);
        if (text) meta.canvasTexts.push(text);
      }
      const item = body === null ? null : JSON.parse(body);
      if (entity === "projects") meta.schema = item;
      else {
        const table = tx.objectStore(entity);
        const k = [key, entity === "journal" ? cursor : id];
        if (item) table.put(item, k);
        else table.delete(k);
      }
    }
    meta.project.revision = meta.graph.revision = revision;
    meta.saved = new Date().toISOString();
    store.put(meta, key);
  };
  await done(tx);
}
export async function updateQueue(key: string, change: (items: Pending[]) => Pending[]) {
  const tx = (await open()).transaction("outbox", "readwrite");
  const store = tx.objectStore("outbox");
  const req = store.get(key);
  req.onsuccess = () => {
    const items = change(req.result ?? []);
    if (items.length) store.put(items, key);
    else store.delete(key);
  };
  await done(tx);
}
export async function draft(key: string, value: unknown) {
  const tx = (await open()).transaction("drafts", "readwrite");
  const store = tx.objectStore("drafts");
  if (value) store.put(value, key);
  else store.delete(key);
  await done(tx);
}
export async function clearClean(account: string) {
  const db = await open();
  for (const key of await keys()) {
    if (JSON.parse(key)[0] !== account) continue;
    const tx = db.transaction(stores, "readwrite");
    const queue = tx.objectStore("outbox").get(key);
    const draft = tx.objectStore("drafts").get(key);
    draft.onsuccess = () => {
      if (queue.result || draft.result) return;
      tx.objectStore("projects").delete(key);
      for (const table of tables) tx.objectStore(table).delete(range(key));
    };
    await done(tx);
  }
}

// Read one confirmed entity for reconciliation without hydrating the graph.
export async function confirmed(key: string, op: Pending["op"]): Promise<Row | null> {
  const { entity, entityId: id } = op;
  const table: Record<string, string> = {
    measurements: "nodes",
    domains: "projects",
    metrics: "projects",
    workflow: "contracts",
    changes: "contracts",
    specs: "contracts",
    canvases: "documents",
  };
  const store = table[entity] ?? entity;
  const tx = (await open()).transaction(store);
  const req = tx.objectStore(store).get(store === "projects" ? key : [key, id]);
  await done(tx);
  const row = req.result;
  if (!row) return null;
  if (store === "projects") return row.schema[entity]?.find((r: Row) => r.id === id) ?? null;
  if (entity === "workflow")
    return {
      id,
      revision: row.estado.revisao,
      state: row.estado.estado,
      hash: row.estado.hash,
      tasks: row.estado.tarefas,
    };
  if (store === "contracts")
    return { id, contract: row.contrato, revision: row.estado.revisao, canvas: row.canvas };
  if (entity !== "measurements") return row;
  const target = op.base ?? op.patch;
  return (
    row.measurements?.find(
      (m: Row) =>
        m.metric === target.metric &&
        m.target === (target.target ?? id) &&
        m.environment === target.environment &&
        Date.parse(m.at) === Date.parse(target.at) &&
        same(m.conditions ?? {}, target.conditions ?? {}),
    ) ?? null
  );
}

// LAN deployments over HTTP can lack Web Locks. A readwrite transaction
// orders claims across tabs, and the deadline recovers from a closed tab.
export async function leased(key: string, token: string, work: () => Promise<void>) {
  const db = await open();
  async function claim(release = false) {
    const tx = db.transaction("leases", "readwrite");
    const store = tx.objectStore("leases");
    const req = store.get(key);
    let acquired = false;
    req.onsuccess = () => {
      if (req.result?.token !== token && req.result?.until > Date.now()) return;
      if (release) store.delete(key);
      else store.put({ token, until: Date.now() + 90000 }, key);
      acquired = true;
    };
    await done(tx);
    return acquired;
  }
  if (!(await claim())) return;
  const renew = setInterval(() => void claim().catch(() => {}), 30000);
  try {
    await work();
  } finally {
    clearInterval(renew);
    await claim(true);
  }
}
