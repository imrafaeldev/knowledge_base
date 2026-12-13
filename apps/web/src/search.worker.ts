import { localSearch } from "./searchOffline";
import type { Snapshot } from "./snapshots";
let snapshot: Snapshot;
self.onmessage = ({ data }) => {
  if (data.snapshot) snapshot = data.snapshot;
  self.postMessage({ id: data.id, result: localSearch(snapshot, data.term, data.filters, data.limit) });
};
