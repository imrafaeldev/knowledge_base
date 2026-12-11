// Roteiro: reprodução passo a passo sobre os diagramas do canvas (roteiro.js do viewer): tocar, pausar, voltar, avançar,
// velocidade, cena, escolha de caminho (ramificar), comentários e câmera. O estado de cada passo vem de `stateAtStep`
// (puro) e é aplicado aos diagramas por `applyStep`. O player fica junto do diagrama da cena (portal no ponto de
// ancoragem que o bloco reserva) e traz o roteiro em texto, sem depender do desenho.
import { Fragment, useCallback, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import { createPortal } from "react-dom";
import type { CanvasDoc } from "../../api";
import { CanvasCtx } from "../../canvas/context";
import { type Script, type ScriptOp, type StepState, diagramVisibility, stateAtStep, stepIndex } from "../../canvas/script";
import { applyStep, finishTransitions, pauseTransitions, setSpeed } from "../../canvas/script-apply";
import { prefWrite, reducedMotion } from "../../canvas/storage";
import { download, recordVideo, videoFileName, videoSupport } from "../../canvas/export";
import { Provenance } from "../../components/Visuals";
import { announce } from "../../components/ui";
import { T } from "../../i18n";

/* eslint-disable @typescript-eslint/no-explicit-any */
type Block = Record<string, any>;
const S = T.reader.script;
const INTERVAL_MS = 2600;

/** Blocos de diagrama que o roteiro controla (ids citados nas operações). */
export function scriptBlocks(roteiro: Script | undefined): Set<string> {
  const out = new Set<string>();
  for (const c of roteiro?.cenas ?? [])
    for (const p of c.passos)
      for (const op of p.operacoes ?? []) {
        for (const a of [op.alvo, op.de, op.para, ...(op.alvos ?? [])]) if (a) out.add(a.bloco);
        if (op.bloco) out.add(op.bloco);
      }
  return out;
}

function allBlocks(doc: CanvasDoc): Block[] {
  const out: Block[] = [];
  const walk = (list: Block[] | undefined) => {
    for (const b of list ?? []) {
      out.push(b);
      walk(b.blocos);
      for (const a of b.abas ?? []) walk(a.blocos);
      if (b.tipo === "sanfona") for (const i of b.itens ?? []) walk(i.blocos);
    }
  };
  walk(doc.blocos as Block[]);
  for (const s of doc.secoes ?? []) walk(s.blocos as Block[]);
  return out;
}

export function ScriptPlayer({ doc }: { doc: CanvasDoc }) {
  const ctx = useContext(CanvasCtx);
  const registry = ctx?.diagrams;
  const script = doc.roteiro as Script;
  useSyncExternalStore(
    (cb) => registry?.subscribe(cb) ?? (() => undefined),
    () => registry?.all().size ?? 0,
  );
  const diagrams = registry?.all() ?? new Map();
  const targets = useMemo(() => scriptBlocks(script), [script]);
  const first = [...targets].find((b) => diagrams.has(b));

  const labels = useMemo(() => {
    const m = new Map<string, string>();
    for (const b of allBlocks(doc)) if (b.tipo === "diagrama") for (const n of b.nos ?? []) m.set(`${b.id}:${n.id}`, n.rotulo);
    return m;
  }, [doc]);
  const comments = useMemo(() => {
    const m = new Map<string, ScriptOp>();
    for (const c of script.cenas) for (const p of c.passos) for (const op of p.operacoes ?? []) if (op.op === "comentar" && op.id) m.set(op.id, op);
    return m;
  }, [script]);
  const nameOf = useCallback((a: { bloco: string; no?: string | number | null; aresta?: string | number | null }) => (a.no != null ? labels.get(`${a.bloco}:${a.no}`) ?? String(a.no) : String(a.aresta)), [labels]);

  const [scene, setScene] = useState(0);
  const [step, setStep] = useState(0);
  const [active, setActive] = useState(false);
  const [playing, setPlaying] = useState(false);
  const [speed, setSpeedState] = useState(1);
  const [reduce, setReduce] = useState(() => reducedMotion());
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const stateRef = useRef({ scene, step, active, playing, speed });
  stateRef.current = { scene, step, active, playing, speed };

  const st: StepState | null = useMemo(() => (active ? stateAtStep(script, scene, step) : null), [script, scene, step, active]);

  // cena → bloco onde o player fica
  const anchorOf = useCallback(
    (c: number) => {
      let block = first;
      for (const p of script.cenas[c].passos)
        for (const op of p.operacoes ?? []) {
          const a = op.alvo ?? op.de ?? op.alvos?.[0];
          const b = a ? a.bloco : op.bloco;
          if (b && diagrams.has(b)) return b;
        }
      return block;
    },
    [script, diagrams, first], // eslint-disable-line react-hooks/exhaustive-deps
  );
  const anchor = first ? anchorOf(scene) : undefined;
  const [slot, setSlot] = useState<Element | null>(null);
  useEffect(() => {
    if (!anchor) return;
    const find = () => setSlot(document.querySelector(`[data-roteiro-slot="${CSS.escape(anchor)}"]`));
    find();
    const id = requestAnimationFrame(find);
    return () => cancelAnimationFrame(id);
  }, [anchor, diagrams.size]);

  // aplica o estado aos diagramas; mudanças de passo animam, o resto (redesenho, redimensionamento) não
  const animateNext = useRef(false);
  useEffect(() => {
    for (const [block, api] of diagrams) {
      api.speed = stateRef.current.speed;
      api.reapply = () => applyStep(api, block, api.step, { animate: false });
      api.onResize = () => {
        if (api.step?.camera.has(block)) applyStep(api, block, api.step, { animate: false });
      };
      applyStep(api, block, st, { animate: animateNext.current });
    }
    animateNext.current = false;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [st, diagrams.size]);
  useEffect(
    () => () => {
      for (const [, api] of diagrams) {
        finishTransitions(api);
        api.reapply = undefined;
        api.onResize = undefined;
        applyStep(api, api.block, null);
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );

  const go = (c: number, i: number, animate = false) => {
    animateNext.current = animate;
    setScene(c);
    setStep(i);
    setActive(true);
  };
  const next = () => {
    const s = stateRef.current;
    if (!s.active) return go(s.scene, 0, true);
    const cur = stateAtStep(script, s.scene, s.step);
    if (cur.proximo != null) go(s.scene, cur.proximo, true);
    else pause();
  };
  const back = () => {
    const s = stateRef.current;
    if (!s.active) return;
    const cur = stateAtStep(script, s.scene, s.step);
    if (cur.anterior != null && cur.anterior >= 0) go(s.scene, cur.anterior);
  };
  const play = () => {
    setPlaying(true);
    for (const api of diagrams.values()) pauseTransitions(api, false);
    if (!stateRef.current.active) go(stateRef.current.scene, 0, true);
    announce(S.started);
  };
  const pause = () => {
    const was = stateRef.current.playing;
    setPlaying(false);
    clearTimeout(timer.current);
    if (was) for (const api of diagrams.values()) pauseTransitions(api, true);
  };
  const leave = () => {
    pause();
    for (const api of diagrams.values()) pauseTransitions(api, false);
    setActive(false);
  };

  // reprodução: espera a transição mais longa do passo, sem encurtar o intervalo de leitura
  useEffect(() => {
    clearTimeout(timer.current);
    if (!playing || !active) return;
    const wait = Math.max(INTERVAL_MS, st ? st.duracaoMaxima : 0) / speed;
    timer.current = setTimeout(() => next(), wait);
    return () => clearTimeout(timer.current);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [playing, active, scene, step, speed]);

  // exportação do roteiro como vídeo WebM: o gravador conduz este player (reinicia a cena, toca até o fim) e restaura o estado
  const support = useMemo(() => videoSupport(), []);
  const [recording, setRecording] = useState(false);
  const recordCtl = useRef<{ stop: boolean; cancel: boolean } | null>(null);
  const actions = useRef({ go, play, pause, leave });
  actions.current = { go, play, pause, leave };
  const mounted = useRef(true);
  useEffect(
    () => () => {
      mounted.current = false;
      if (recordCtl.current) recordCtl.current.cancel = true;
    },
    [],
  );
  const exportVideo = async () => {
    if (recordCtl.current) {
      recordCtl.current.stop = true;
      return;
    }
    if (!support.ok || !anchor) return;
    const saved = { scene: stateRef.current.scene, step: stateRef.current.step, active: stateRef.current.active };
    const ctl = (recordCtl.current = { stop: false, cancel: false });
    setRecording(true);
    const api = () => diagrams.get(anchor);
    try {
      const r = await recordVideo(
        {
          wrap: () => api()?.wrap ?? null,
          svg: () => api()?.svg ?? null,
          rewind: () => {
            actions.current.pause();
            actions.current.go(saved.scene, 0);
          },
          play: () => actions.current.play(),
          state: () => {
            const s = stateRef.current;
            const o = s.active ? stateAtStep(script, s.scene, s.step).opcoes : [];
            return { connected: mounted.current && !!api()?.wrap.isConnected, active: s.active, playing: s.playing, branches: o.length > 0 };
          },
        },
        ctl,
        support.mime,
        () => announce(S.video.started),
      );
      if (!r.blob) announce(S.video.cancelled);
      else {
        const c = script.cenas[saved.scene];
        download(r.blob, videoFileName(doc.titulo || doc.id || "", c.titulo || c.id || ""));
        announce(r.stopped ? S.video.stopped : r.branches ? S.video.doneBranches : S.video.done);
      }
    } catch (e) {
      announce(S.video.failed(e instanceof Error ? e.message : String(e)));
    } finally {
      recordCtl.current = null;
      if (mounted.current) {
        setRecording(false);
        actions.current.pause();
        if (saved.active) actions.current.go(saved.scene, saved.step);
        else actions.current.leave();
      }
    }
  };

  if (!first || !slot) return null;
  const cena = script.cenas[scene];
  const describe = (op: ScriptOp): string => {
    switch (op.op) {
      case "revelar":
        return S.appears(nameOf(op.alvo!));
      case "ocultar":
        return S.leaves(nameOf(op.alvo!));
      case "enquadrar":
        return S.zoomTo((op.alvos ?? []).map(nameOf).join(", "));
      case "enquadrar-tudo":
        return S.zoomAll;
      case "comentar":
        return S.commentOn(nameOf(op.alvo!), op.texto ?? "");
      case "remover-comentario": {
        const c = op.id ? comments.get(op.id) : undefined;
        return c ? S.commentOut(nameOf(c.alvo!), c.texto ?? "") : S.commentOutId(op.id ?? "");
      }
      case "focar":
        return S.focusOn(nameOf(op.alvo!));
      case "transferir":
        return `${nameOf(op.de!)} → ${nameOf(op.para!)}${op.rotulo ? `: ${op.rotulo}` : ""}`;
      case "transformar":
        return S.becomes(nameOf(op.alvo!), S.states[String(op.estado)] ?? String(op.estado));
      case "ramificar":
        return S.choose((op.opcoes ?? []).map((o) => o.rotulo ?? o.texto ?? "").join(" ou "));
      case "explicar":
        return op.texto ?? "";
      default:
        return op.op;
    }
  };
  const visibleNote = (c: { alvo: any }) => {
    const api = diagrams.get(c.alvo.bloco);
    if (!api || !api.nodes.size || !st) return true;
    const v = diagramVisibility(st, c.alvo.bloco, [...api.nodes.keys()], [...api.edges.values()].map(({ a }) => a));
    return (c.alvo.no != null ? v.nos.get(String(c.alvo.no)) : v.arestas.get(String(c.alvo.aresta))) !== "escondido";
  };
  const cur = active ? cena.passos[step] : null;
  const ui = (
    <section className="roteiro" aria-label={S.region} id="roteiro" data-passo={cur?.id ?? ""}>
      <div className="rt-cab">
        <strong>{S.title}</strong>
        <span className="meta">{S.subtitle}</span>
      </div>
      <div className="rt-controles" role="toolbar" aria-label={S.controls}>
        <button type="button" aria-label={S.restart} title={S.restart} data-rt="reiniciar" onClick={() => go(scene, 0)}>
          {S.restartLabel}
        </button>
        <button type="button" aria-label={S.back} title={S.back} data-rt="voltar" onClick={back}>
          {S.backLabel}
        </button>
        <button type="button" aria-label={playing ? S.pause : S.play} title={playing ? S.pause : S.play} data-rt="tocar" onClick={() => (playing ? pause() : play())}>
          {playing ? S.pauseLabel : S.playLabel}
        </button>
        <button type="button" aria-label={S.next} title={S.next} data-rt="avancar" onClick={next}>
          {S.nextLabel}
        </button>
        <select
          aria-label={S.speed}
          data-rt="velocidade"
          value={String(speed)}
          onChange={(e) => {
            const v = Number(e.target.value);
            setSpeedState(v);
            for (const api of diagrams.values()) setSpeed(api, v);
          }}
        >
          {[
            ["0.5", "0,5×"],
            ["1", "1×"],
            ["2", "2×"],
          ].map(([v, t]) => (
            <option key={v} value={v}>
              {t}
            </option>
          ))}
        </select>
        <button
          type="button"
          aria-label={S.reduceMotion}
          title={S.reduceMotion}
          aria-pressed={reduce}
          data-rt="movimento"
          onClick={() => {
            const v = !reduce;
            setReduce(v);
            prefWrite("movimento-reduzido", v);
            if (v) for (const api of diagrams.values()) finishTransitions(api);
          }}
        >
          {S.reduceMotion}
        </button>
        {script.cenas.length > 1 && (
          <select aria-label={S.scene} value={String(scene)} onChange={(e) => go(Number(e.target.value), 0)}>
            {script.cenas.map((c, i) => (
              <option key={i} value={i}>
                {c.titulo || S.sceneN(i + 1)}
              </option>
            ))}
          </select>
        )}
        <button type="button" aria-label={S.showAll} title={S.showAll} data-rt="sair" onClick={leave}>
          {S.showAllLabel}
        </button>
        <button
          type="button"
          data-rt="video"
          aria-label={recording ? S.video.stopAria : S.video.aria}
          title={support.ok ? S.video.title : S.video.unavailable(support.reason)}
          disabled={!support.ok}
          onClick={() => void exportVideo()}
        >
          {recording ? S.video.stopLabel : S.video.label}
        </button>
        {!support.ok && (
          <span className="meta" data-rt="video-nota">
            {S.video.unavailable(support.reason)}
          </span>
        )}
      </div>
      <p className="rt-pos" aria-live="polite">
        {cur ? S.position(step + 1, cena.passos.length, (cur as any).explicacao ?? cur.texto ?? "") : S.idle}
      </p>
      <div className="rt-explicacoes">
        {st?.explicacoes.map((e, i) => (
          <p key={i}>
            {e.texto}
            {e.procedencia ? " " : ""}
            <Provenance value={e.procedencia as string | undefined} />
          </p>
        ))}
      </div>
      <ul className="rt-notas" aria-label={S.notes}>
        {st &&
          [...st.comentarios.values()].filter(visibleNote).map((c) => (
            <li key={c.id} data-comentario={c.id}>
              <strong>{nameOf(c.alvo)}: </strong>
              {c.texto}
            </li>
          ))}
      </ul>
      <div className="rt-opcoes" role="group" aria-label={S.branch}>
        {st?.opcoes.map((o) => (
          <button
            key={o.passo}
            type="button"
            aria-label={S.branchLabel(o.rotulo ?? "")}
            title={S.branchLabel(o.rotulo ?? "")}
            data-opcao={o.passo}
            onClick={() => {
              const t = stepIndex(script, o.passo);
              if (t) go(t.cena, t.passo, true);
            }}
          >
            {o.rotulo}
          </button>
        ))}
      </div>
      <ol className="rt-passos" aria-label={S.steps}>
        {cena.passos.map((p, i) => (
          <li key={p.id}>
            <button type="button" aria-label={S.goToStep(i + 1)} title={S.goToStep(i + 1)} data-passo={p.id} aria-current={active && i === step ? "true" : undefined} onClick={() => go(scene, i)}>
              {i + 1}. {(p as any).explicacao ?? p.texto ?? p.titulo}
            </button>
          </li>
        ))}
      </ol>
      <details className="dg-lista rt-texto">
        <summary>{S.asText}</summary>
        {script.cenas.map((c, ci) => (
          <div key={ci}>
            <h4>{c.titulo || c.id}</h4>
            <ol>
              {c.passos.map((p) => (
                <li key={p.id}>
                  <strong>{(p as any).explicacao ?? p.texto ?? p.titulo}</strong>
                  <ul>
                    {(p.operacoes ?? []).map((op, k) => (
                      <li key={k}>
                        {describe(op)}
                        {(op as any).procedencia && (
                          <Fragment>
                            {" — "}
                            <Provenance value={(op as any).procedencia} />
                          </Fragment>
                        )}
                      </li>
                    ))}
                  </ul>
                </li>
              ))}
            </ol>
          </div>
        ))}
      </details>
    </section>
  );
  return createPortal(ui, slot);
}
