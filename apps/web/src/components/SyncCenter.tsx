import { useEffect, useRef, useState } from "react";
import {
  decide,
  download,
  key,
  queue,
  read,
  records,
  refreshSnapshot,
  syncProblem,
  uuid,
  type Snapshot,
} from "../snapshots";
import { draft, get } from "../replica";
import { difference, type Mutation, type Pending, type Row } from "../merge";
import { invalidate } from "../data";
import "./sync.css";

const labels: Record<string, string> = {
  nodes: "Nó",
  edges: "Relação",
  domains: "Domínio",
  canvases: "Canvas e blocos",
  tasks: "Tarefa",
  metrics: "Métrica",
  measurements: "Medição",
  changes: "Change",
  workflow: "Fluxo de Change",
  specs: "Spec via Change",
};
const removal: Record<string, { label: string; effect: string }> = {
  nodes: { label: "Invalidar nó", effect: "O nó será marcado como obsoleto, sem apagar seu histórico." },
  edges: { label: "Invalidar relação", effect: "A relação será marcada como obsoleta, sem apagar seu histórico." },
  domains: { label: "Remover domínio", effect: "O domínio será retirado do vocabulário do projeto." },
  canvases: { label: "Remover Canvas", effect: "O Canvas e suas revisões serão removidos." },
  tasks: { label: "Fechar tarefa", effect: "A tarefa será encerrada, mantendo seu dossiê." },
  measurements: { label: "Remover medição", effect: "A medição selecionada será removida do nó." },
  changes: { label: "Cancelar Change", effect: "A Change será cancelada, mantendo seu histórico." },
  specs: { label: "Cancelar Change", effect: "A Change será cancelada; a especificação vigente não será alterada." },
};
const templates: Record<string, Row> = {
  nodes: {
    type: "concept",
    title: "",
    summary: "",
    details: "",
    domain: "",
    tags: [],
    aliases: [],
    sources: [{ kind: "conversation", reference: "Edição no PWA" }],
  },
  edges: { from: "", type: "related-to", to: "", description: "", proximity: 0.5, sources: [] },
  domains: { name: "", description: "" },
  canvases: {
    titulo: "",
    descricao: "",
    tags: [],
    nos: [],
    blocos: [{ id: "introducao", tipo: "destaque", titulo: "Introdução" }],
  },
  tasks: { nodes: [], canvases: [], specs: [], remove: { nodes: [], canvases: [], specs: [] } },
  metrics: { name: "", unit: "ms", direction: "lower-better" },
  measurements: { metric: "", value: 0, environment: "", source: "conversation:PWA" },
  workflow: {
    command: "propose",
    approvedBy: "",
    confirmation: "",
    task: "",
    status: "pendente",
    note: "",
    evidence: {},
  },
  changes: {
    contract: {
      esquema: 1,
      id: "",
      titulo: "",
      motivacao: "",
      objetivo: "",
      escopo: [],
      naoObjetivos: [],
      design: "",
      dependencias: [],
      decisoes: [],
      deltas: [],
      tarefas: [],
    },
    classifications: {},
  },
};
templates.specs = templates.changes;
const names: Record<string, string> = {
  type: "Tipo",
  title: "Título",
  summary: "Resumo",
  domain: "Domínio",
  details: "Detalhes",
  tags: "Tags",
  aliases: "Apelidos",
  sources: "Fontes",
  description: "Descrição",
  from: "Origem",
  to: "Destino",
  name: "Nome",
  titulo: "Título",
  descricao: "Descrição",
  reason: "Motivo",
  approvedBy: "Pessoa que aprovou",
  confirmation: "Confirmação expressa",
  task: "ID da tarefa",
  note: "Nota",
  evidence: "Evidência em JSON",
  contract: "Contrato",
  blocos: "Blocos",
  proximity: "Proximidade",
};
const print = (x: unknown) => JSON.stringify(x, null, 2);
type Form = {
  replace?: string;
  entity: string;
  id: string;
  action: Mutation["action"];
  base: Row | null;
  fields: Record<string, string>;
};
function form(entity: string, action: Form["action"], base: Row | null): Form {
  const template = templates[entity];
  const data =
    action === "delete"
      ? ["changes", "specs"].includes(entity)
        ? { reason: "" }
        : {}
      : entity === "tasks" && action === "create"
        ? {}
        : entity === "measurements"
          ? { ...template, at: new Date().toISOString() }
          : template;
  const fields = Object.fromEntries(
    Object.entries(data)
      .filter(([k]) => action !== "update" || !["from", "type", "to"].includes(k))
      .map(([k, v]) => {
        const value = base?.[k] ?? v;
        return [k, typeof value === "string" ? value : print(value)];
      }),
  );
  return { entity, id: base?.id ?? base?.node ?? "", action, base, fields };
}
function mutation(f: Form): Mutation {
  const { entity, action, fields } = f;
  const data: Row = {};
  for (const [k, v] of Object.entries(fields)) {
    const template = templates[entity][k];
    try {
      data[k] = template !== undefined && typeof template !== "string" ? JSON.parse(v) : v;
      if (Array.isArray(template) && !Array.isArray(data[k])) throw Error();
    } catch {
      throw Error("Confira o JSON de " + (names[k] ?? k));
    }
  }
  let id = f.id.trim();
  let base = f.base;
  if (entity === "edges" && action === "create") id = [data.from, data.type, data.to].join("|");
  if (!id) throw Error("Informe o identificador");
  if (action !== "create" && !base) throw Error("Escolha um registro");
  if (entity === "measurements" && base) {
    base = { ...base };
    delete base.node;
    if (fields.source === print(base.source)) delete data.source;
  }
  if (data.contract) data.contract.id = id;
  if (entity === "nodes" && action === "create" && !data.domain) {
    delete data.domain;
    data.noDomain = true;
  }
  if (entity === "nodes" && action === "update" && base)
    for (const k of Object.keys(data)) {
      if (base[k] == null && fields[k] === form(entity, action, null).fields[k]) delete data[k];
    }
  if (entity === "workflow") {
    const allowed: Record<string, string[]> = {
      task: ["task", "status", "note"],
      approve: ["approvedBy", "confirmation"],
      evidence: ["evidence"],
    };
    for (const k of Object.keys(data)) if (k !== "command" && !allowed[data.command]?.includes(k)) delete data[k];
    if (data.command === "approve" && (!data.approvedBy.trim() || !data.confirmation.trim()))
      throw Error("Informe a pessoa e a confirmação expressa da revisão.");
    if (
      ["archive", "approve"].includes(data.command) &&
      !confirm(
        "Confirmar " +
          (data.command === "approve" ? "aprovação" : "arquivamento") +
          " de " +
          id +
          " na revisão " +
          base?.revision +
          "?",
      )
    )
      throw Error("Operação cancelada");
  }
  const patch = action === "update" && base && entity !== "tasks" ? difference(base, data) : data;
  if (entity === "measurements" && action === "update" && fields.source?.startsWith("{") && data.source)
    patch.source = JSON.parse(fields.source);
  if (!Object.keys(patch).length && action === "update") throw Error("Nenhuma alteração");
  return { entity, entityId: id, action, patch, base, operationId: uuid(), dependencies: [] };
}

function Resolution({ item, project, edit }: { item: Pending; project: string; edit: (form: Form) => void }) {
  const [choices, choose] = useState<Record<string, "local" | "remote">>({});
  const { op, remote, conflicts } = item;
  return (
    <article>
      <strong>
        {labels[op.entity]} · {op.entityId}
      </strong>
      <p>{item.error ?? (item.sent ? "Aguardando confirmação" : "Pendente")}</p>
      {conflicts
        ?.filter((path) => path !== "registro")
        .map((path) => {
          const field = path.split(/[.\[]/)[0];
          return (
            <fieldset key={path}>
              <legend>{names[path] ?? path}</legend>
              <details>
                <summary>Antes</summary>
                <pre>{print(op.base?.[field])}</pre>
              </details>
              {(["local", "remote"] as const).map((side) => (
                <label key={side}>
                  <input
                    type="radio"
                    name={op.operationId + path}
                    onChange={() => choose({ ...choices, [path]: side })}
                  />
                  {side === "local" ? "Minha edição" : "Servidor"}
                  <pre>{print((side === "local" ? op.patch : remote)?.[field]) ?? "Removido"}</pre>
                </label>
              ))}
            </fieldset>
          );
        })}
      {conflicts?.includes("registro") && (
        <p>
          O registro foi criado, removido ou alterado por outra pessoa. Confira os dados antes de refazer a
          operação.
        </p>
      )}
      <details>
        <summary>Ver operação</summary>
        <pre>{print({ op, remote })}</pre>
      </details>
      {conflicts && Object.keys(choices).length === conflicts.length && (
        <button onClick={() => void decide(project, item, choices)}>Aplicar escolhas</button>
      )}
      {item.error && !item.sent && !conflicts?.length && (
        <button
          onClick={() => {
            const next = form(op.entity, op.action, op.base);
            for (const [k, v] of Object.entries(op.patch)) {
              if (k in next.fields) next.fields[k] = typeof v === "string" ? v : print(v);
            }
            edit({ ...next, id: op.entityId, replace: op.operationId });
          }}
        >
          Corrigir edição
        </button>
      )}
      {!item.sent && (
        <button
          onClick={() => {
            if (confirm("Descartar esta edição local?")) void decide(project, item);
          }}
        >
          Descartar edição
        </button>
      )}
    </article>
  );
}
export function SyncCenter({ project }: { project: string }) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [snapshot, set] = useState<Snapshot>();
  const [message, say] = useState("");
  const [issue, problem] = useState("");
  const [online, connected] = useState(navigator.onLine);
  const [busy, wait] = useState(false);
  const [history, save] = useState<Form[]>([]);
  const [index, at] = useState(-1);
  const f = history[index];
  const update = (next: Form) => {
    const list = [...history.slice(0, index + 1), next].slice(-80);
    save(list);
    at(list.length - 1);
    void draft(key(project), next).catch(() => say("Falha ao guardar rascunho"));
  };
  const reset = () => {
    save([]);
    at(-1);
    void draft(key(project), null);
  };
  useEffect(() => {
    let stopped = false;
    let stream: EventSource | undefined;
    let retry = 1000;
    let timer = 0;
    const sync = () => {
      clearTimeout(timer);
      if (stopped || document.hidden || !navigator.onLine) return;
      void refreshSnapshot(project)
        .then(
          () => {
            retry = 1000;
          },
          () => {
            retry = Math.min(30000, retry * 2);
          },
        )
        .finally(() => {
          if (!stopped) timer = window.setTimeout(sync, retry === 1000 ? 30000 : retry);
        });
    };
    const reload = async () => {
      const s = await read(project);
      if (stopped) return;
      set(s);
      if (s && !document.hidden && navigator.onLine && !stream && typeof EventSource !== "undefined") {
        stream = new EventSource("/api/projects/" + encodeURIComponent(project) + "/sync/events");
        stream.onmessage = (e) => {
          if (Number(e.data) !== s.cursor) sync();
        };
      }
    };
    const status = () => {
      connected(navigator.onLine);
      problem(syncProblem.get(key(project)) ?? "");
    };
    const refresh = () => {
      void reload();
      invalidate();
    };
    const edit = async (e: Event) => {
      const { entity, id } = (e as CustomEvent).detail;
      dialog.current?.showModal();
      try {
        if (!(await read(project))) await download(project);
        const s = await read(project);
        if (!s || stopped) return;
        const base = records(s, entity).find((r) => r.id === id);
        if (base) update(form(entity, "update", base));
      } catch {
        say("Disponibilize o projeto offline antes de editar.");
      }
    };
    void get<Form>("drafts", key(project))
      .then((d) => {
        if (d && !stopped) {
          save([d]);
          at(0);
        }
      })
      .catch(() => {});
    const visibility = () => {
      if (document.hidden || !navigator.onLine) {
        clearTimeout(timer);
        stream?.close();
        stream = undefined;
      } else {
        void reload();
        sync();
      }
    };
    void reload();
    sync();
    document.addEventListener("visibilitychange", visibility);
    window.addEventListener("kg-edit", edit);
    window.addEventListener("kg-replica", refresh);
    window.addEventListener("kg-sync-status", status);
    window.addEventListener("online", visibility);
    window.addEventListener("offline", visibility);
    window.addEventListener("online", status);
    window.addEventListener("offline", status);
    return () => {
      stopped = true;
      stream?.close();
      clearTimeout(timer);
      window.removeEventListener("kg-edit", edit);
      window.removeEventListener("kg-replica", refresh);
      window.removeEventListener("kg-sync-status", status);
      window.removeEventListener("online", visibility);
      window.removeEventListener("offline", visibility);
      document.removeEventListener("visibilitychange", visibility);
      window.removeEventListener("online", status);
      window.removeEventListener("offline", status);
    };
  }, [project]);
  const items = snapshot?.queue ?? [];
  const rows = snapshot && f ? records(snapshot, f.entity) : [];
  const removalAction = f?.action === "delete" ? removal[f.entity] : undefined;
  const start = (entity: string, action: Form["action"]) =>
    update(form(entity, entity === "workflow" ? "update" : action, null));
  const run = async (job: () => Promise<void>) => {
    wait(true);
    say("");
    try {
      await job();
    } catch (e) {
      say((e as Error).message);
    } finally {
      wait(false);
    }
  };
  return (
    <>
      <button className="kg-edit" onClick={() => dialog.current?.showModal()}>
        Editar{items.length ? " · " + items.length : ""}
        {issue || items.some((i) => i.error) ? " !" : ""}
      </button>
      <dialog className="kg-sync" ref={dialog}>
        <div className="sync-bar">
          <h2>{project} · Edição local</h2>
          <button onClick={() => dialog.current?.close()}>Fechar</button>
        </div>
        {!snapshot ? (
          <button disabled={busy} onClick={() => void run(() => download(project))}>
            Baixar para editar offline
          </button>
        ) : (
          <>
            <div className="sync-bar">
              <span>
                {items.length} pendente(s) · posição {snapshot.cursor ?? "inicial"}
              </span>
              <button disabled={busy || !online} onClick={() => void run(() => refreshSnapshot(project))}>
                Sincronizar
              </button>
              <button
                onClick={() => {
                  const a = document.createElement("a");
                  a.href = URL.createObjectURL(
                    new Blob([print({ project, database: snapshot.database, items, draft: f })], {
                      type: "application/json",
                    }),
                  );
                  a.download = project + "-pendencias.json";
                  a.click();
                  setTimeout(() => URL.revokeObjectURL(a.href), 2000);
                }}
              >
                Exportar pendências
              </button>
            </div>
            {items.map((p) => (
              <Resolution key={p.op.operationId} project={project} item={p} edit={update} />
            ))}
            {!f ? (
              <button onClick={() => start("nodes", "create")}>Nova edição</button>
            ) : (
              <form
                onSubmit={(e) => {
                  e.preventDefault();
                  void run(async () => {
                    const op = mutation(f);
                    if (removalAction) {
                      const revision = f.base?.revision ?? f.base?.revisao;
                      const target = f.entity === "measurements"
                        ? [op.entityId, f.base?.metric, f.base?.at].join(" · ")
                        : op.entityId;
                      const details = [
                        `${removalAction.label}: ${target}`,
                        `Projeto: ${project}`,
                        ...(revision == null ? [] : [`Revisão: ${revision}`]),
                        removalAction.effect,
                      ];
                      if (!confirm(details.join("\n"))) return;
                    }
                    await queue(project, op, f.replace);
                    reset();
                    say("Salvo neste dispositivo.");
                  });
                }}
              >
                <div className="sync-bar">
                  <select aria-label="Entidade" value={f.entity} onChange={(e) => start(e.target.value, "create")}>
                    {Object.entries(labels).map(([k, label]) => (
                      <option key={k} value={k}>
                        {label}
                      </option>
                    ))}
                  </select>
                  <select
                    aria-label="Operação"
                    value={f.action}
                    onChange={(e) => start(f.entity, e.target.value as Form["action"])}
                  >
                    {f.entity !== "workflow" && <option value="create">Criar</option>}
                    {f.entity !== "metrics" && (
                      <option value="update">{f.entity === "tasks" ? "Vincular" : "Editar"}</option>
                    )}
                    {removal[f.entity] && <option value="delete">{removal[f.entity].label}</option>}
                  </select>
                </div>
                {f.entity === "specs" && (
                  <p>
                    Edite os deltas no contrato da Change. A aprovação e a consolidação continuam no fluxo do KG.
                  </p>
                )}
                {f.action === "create" ? (
                  f.entity !== "edges" && (
                    <label>
                      {f.entity === "measurements" ? "ID do nó" : "Identificador"}
                      <input
                        required
                        value={f.id}
                        placeholder={f.entity === "nodes" ? "concept:meu-conceito" : ""}
                        onChange={(e) => update({ ...f, id: e.target.value })}
                      />
                    </label>
                  )
                ) : (
                  <label>
                    Registro
                    <select
                      required
                      value={
                        f.base
                          ? String(
                              rows.findIndex((r) =>
                                f.entity === "measurements" ? print(r) === print(f.base) : r.id === f.id,
                              ),
                            )
                          : ""
                      }
                      onChange={(e) => update(form(f.entity, f.action, rows[Number(e.target.value)]))}
                    >
                      <option value="" disabled>
                        Selecione…
                      </option>
                      {rows.map((r, i) => (
                        <option key={i} value={i}>
                          {r.id ?? [r.node, r.metric, r.at].join(" · ")} {r.title ?? r.titulo ?? r.name}
                        </option>
                      ))}
                    </select>
                  </label>
                )}
                {f.entity === "workflow" && (
                  <>
                    {f.base && (
                      <details>
                        <summary>
                          Revisão {f.base.revision} · {f.base.state} · ler contrato
                        </summary>
                        <pre>{print(snapshot.contracts.find((c) => c.contrato.id === f.id)?.contrato)}</pre>
                      </details>
                    )}
                    <label>
                      Ação
                      <select
                        value={f.fields.command}
                        onChange={(e) => update({ ...f, fields: { ...f.fields, command: e.target.value } })}
                      >
                        {Object.entries({
                          propose: "Propor",
                          approve: "Registrar aprovação humana",
                          start: "Iniciar",
                          task: "Atualizar tarefa",
                          evidence: "Registrar evidência",
                          verify: "Verificar",
                          archive: "Arquivar e consolidar",
                        }).map(([k, v]) => (
                          <option key={k} value={k}>
                            {v}
                          </option>
                        ))}
                      </select>
                    </label>
                  </>
                )}
                {Object.entries(f.fields)
                  .filter(
                    ([k]) =>
                      f.entity !== "workflow" ||
                      (
                        {
                          task: ["task", "status", "note"],
                          approve: ["approvedBy", "confirmation"],
                          evidence: ["evidence"],
                        } as Record<string, string[]>
                      )[f.fields.command]?.includes(k),
                  )
                  .map(([k, v]) => (
                    <label key={k}>
                      {names[k] ?? k}
                      <textarea
                        aria-label={names[k] ?? k}
                        rows={Math.min(
                          14,
                          Math.max(["summary", "details", "descricao"].includes(k) ? 3 : 1, v.split("\n").length),
                        )}
                        value={v}
                        onChange={(e) => update({ ...f, fields: { ...f.fields, [k]: e.target.value } })}
                      />
                    </label>
                  ))}
                <div className="sync-bar">
                  <button
                    type="button"
                    disabled={index <= 0}
                    onClick={() => {
                      at(index - 1);
                      void draft(key(project), history[index - 1]);
                    }}
                  >
                    Desfazer
                  </button>
                  <button
                    type="button"
                    disabled={index >= history.length - 1}
                    onClick={() => {
                      at(index + 1);
                      void draft(key(project), history[index + 1]);
                    }}
                  >
                    Refazer
                  </button>
                  <button type="button" onClick={reset}>
                    Descartar rascunho
                  </button>
                  <button disabled={busy} type="submit">
                    {removalAction?.label ?? "Salvar localmente"}
                  </button>
                </div>
              </form>
            )}
          </>
        )}
        <p role="status">
          {busy
            ? "Aguarde…"
            : issue || message || (!online ? "Sem rede. Suas edições ficam neste dispositivo." : "")}
        </p>
      </dialog>
    </>
  );
}
