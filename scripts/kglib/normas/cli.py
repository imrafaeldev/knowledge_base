"""Subcomandos `kg spec`, `kg change`, `kg orquestrar`, `kg config` e `kg migrar` (mesma camada do MCP)."""

import json
from pathlib import Path
import sys

from . import ErroNorma, conformidade, cutover, importacao, repo, servico
from .. import armazenamento, autoria
from ..harness import HARNESSES, PAPEIS, adaptadores, capacidades, config, painel


def _ler(caminho):
    return sys.stdin.read() if caminho == "-" else Path(caminho).read_text(encoding="utf-8")


def _json(caminho):
    if caminho is None:
        return None
    try:
        return json.loads(_ler(caminho))
    except json.JSONDecodeError as e:
        raise ErroNorma("JSON_INVALIDO", f"JSON inválido: {e}", caminho)


def _imprimir(args, dados, texto=None):
    if getattr(args, "json", False) or texto is None:
        print(json.dumps(dados, ensure_ascii=False, indent=None if args.json else 2))
    else:
        print(texto)


def _pares(args, *nomes):
    """Dicionário só com as opções informadas (nome do argparse → chave do serviço)."""
    saida = {}
    for n in nomes:
        origem, _, destino = n.partition(":")
        v = getattr(args, origem, None)
        if v is not None:
            saida[destino or origem] = v
    return saida


def _p(args, *nomes):
    return dict(_pares(args, *nomes), por=autoria.autor(getattr(args, "por", None)),
                sessao=autoria.sessao_atual(), segredo_confirmado=bool(getattr(args, "segredo_confirmado", False)))


# ------------------------------------------------------------------ spec e change

def cmd_spec(args, raiz, schema):
    if args.acao == "listar":
        r = servico.spec_listar(raiz)
        texto = "\n".join([f"autoridade: {r['autoridade']}"]
                          + [f"{s['capacidade']}  r{s['revisao']}  {len(s['requisitos'])} requisito(s)"
                             for s in r["specs"]])
        return _imprimir(args, r, texto)
    r = servico.spec_obter(raiz, dict(_pares(args, "capacidade", "requisito"),
                                      formato="toon" if args.toon else None))
    _imprimir(args, r, r.get("toon") if args.toon else None)


def cmd_change(args, raiz, schema):
    a = args.acao
    if a == "listar":
        r = servico.listar(raiz, {"estado": args.estado})
        texto = "\n".join(f"{c['id']}  {c['estado']}  r{c['revisao']}  tarefas {c['tarefas']['concluidas']}/"
                          f"{c['tarefas']['total']}  canvas {c['apresentacao']}"
                          + (f"  {c['conflitosBloqueantes']} conflito(s)" if c["conflitosBloqueantes"] else "")
                          for c in r) or "nenhuma Change"
        return _imprimir(args, r, texto)
    if a in ("criar", "revisar"):
        p = _p(args, "revisao", "nota")
        p.update(contrato=_ler(args.de), classificacoes=_json(args.classificacoes), canvas=_json(args.canvas))
        if a == "criar":
            r = servico.criar(raiz, dict(p, simular=args.simular))
        else:
            r = servico.revisar(raiz, dict(p, id=args.id))
        return _imprimir(args, r, f"{r['id']}: {r['estado']}, revisão {r['revisao']}, apresentação {r['apresentacao']}")
    if a == "mostrar":
        r = servico.obter(raiz, {"id": args.id, "secao": args.secao, "itens": args.item, "revisao": args.revisao,
                                 "formato": "toon" if args.toon else None})
        return _imprimir(args, r, r.get("toon") if args.toon else None)
    if a == "canvas":
        return _imprimir(args, servico.canvas(raiz, _pares(args, "id", "revisao", "resolvido")))
    if a == "publicar-canvas":
        p = _p(args, "id", "revisao", "canvas_base:canvasBase")
        return _imprimir(args, servico.publicar_canvas(raiz, dict(p, canvas=_json(args.de_json),
                                                                  narrativa=_json(args.narrativa))))
    if a == "diff":
        return _imprimir(args, servico.diff(raiz, _pares(args, "id", "de_revisao:de", "para")))
    if a == "validar":
        r = servico.validar(raiz, {"id": args.id})
        _imprimir(args, r)
        return 0 if r["pronta"] or r["estado"] in ("arquivada", "cancelada") else 1
    leituras = {"simular": servico.simular, "conflitos": servico.conflitos, "conformidade": servico.conformidade_de}
    if a in leituras:
        return _imprimir(args, leituras[a](raiz, {"id": args.id}))
    if a == "impacto":
        return _imprimir(args, servico.impacto_de(raiz, _pares(args, "id", "profundidade")))
    if a == "drift":
        return _imprimir(args, servico.drift(raiz, _p(args, "registrar")))
    if a in ("propor", "iniciar", "verificar", "arquivar"):
        r = getattr(servico, a)(raiz, _p(args, "id", "revisao"))
        return _imprimir(args, r, f"{r['id']}: {r['estado']}, revisão {r['revisao']}"
                         + (" (já estava arquivada)" if r.get("jaArquivada") else ""))
    if a == "aprovar":
        return _imprimir(args, servico.aprovar(raiz, _p(args, "id", "revisao", "aprovado_por:aprovadoPor",
                                                        "confirmacao")))
    if a == "tarefa":
        p = _p(args, "id", "tarefa", "status", "revisao", "nota")
        return _imprimir(args, servico.tarefa(raiz, p))
    if a == "fase":
        fase = None if args.remover else dict({"id": args.fase}, **({"nome": args.nome} if args.nome else {}))
        r = servico.fase(raiz, dict(_p(args, "id"), fase=fase))
        return _imprimir(args, r, f"{r['id']}: fase {(r.get('fase') or {}).get('id', '(nenhuma)')}"
                         + ("" if r["mudou"] else " (sem mudança)"))
    if a == "classificar":
        return _imprimir(args, servico.classificar(raiz, _p(args, "id", "tarefa", "nivel", "motivo", "revisao",
                                                            "aprovado_por:aprovadoPor", "confirmacao")))
    if a == "evidencia":
        p = _p(args, "id", "revisao")
        dados = _json(args.de_json) or _pares(args, "cenario", "tipo", "resultado", "ambiente", "comando",
                                              "justificativa", "commit", "tarefa", "fonte:fontes",
                                              "aprovado_por:aprovadoPor", "confirmacao")
        executado = None
        if args.executar:
            comando = getattr(args, "comando_executar", [])
            # confere antes de rodar que a Change aceita evidência para este cenário
            matriz = servico.conformidade_de(raiz, {"id": args.id})
            if dados.get("cenario") not in {c["ref"] for c in matriz["cenarios"]}:
                raise ErroNorma("CENARIO_NAO_APLICAVEL", f"cenário fora desta revisão: {dados.get('cenario')!r}",
                                "cenario")
            executado = conformidade.executar(raiz, comando, args.dir)
            dados.update(tipo="teste", resultado=executado["resultado"], comando=executado["comando"],
                         saida=executado["saida"])
        from . import mudancas
        from .. import segredos
        with segredos.confirmacao(p["segredo_confirmado"]):
            r = mudancas.registrar_evidencia(raiz, args.id, args.revisao, dados, executado, p["por"], p["sessao"])
        ev = r["evidencia"]
        _imprimir(args, r, f"{ev['id']}: {ev['cenario']} → {ev['resultado']} ({ev['origem']})")
        return 1 if ev["resultado"] == "falhou" else 0
    if a == "cancelar":
        return _imprimir(args, servico.cancelar(raiz, _p(args, "id", "motivo")))
    if a == "rebase":
        p = _p(args, "id", "revisao")
        return _imprimir(args, servico.rebase(raiz, dict(p, resolucoes=_json(args.de_json),
                                                         canvas=_json(args.canvas))))
    if a == "resolver":
        return _imprimir(args, servico.resolver_conflito(raiz, _p(args, "id", "conflito", "precedente",
                                                                  "justificativa", "aprovado_por:aprovadoPor",
                                                                  "confirmacao")))


def cmd_orquestrar(args, raiz, schema):
    a = args.acao
    if a == "plano":
        return _imprimir(args, servico.plano(raiz, {"id": args.id, "harness": args.harness}))
    if a == "despachar":
        return _imprimir(args, servico.despachar(raiz, _p(args, "id", "tarefa", "harness", "revisao", "minutos")))
    if a == "resultado":
        p = dict(_json(args.de_json) or {}, **_p(args, "id", "tarefa", "lease", "resultado", "causa", "resumo"))
        r = servico.resultado(raiz, p)
        _imprimir(args, r)
        return 0 if r.get("aceito", True) else 1
    if a == "retomar":
        return _imprimir(args, servico.retomar(raiz, _p(args, "id", "assumir")))
    p = _p(args, "id", "tarefa", "decisao", "observado", "revisao")
    return _imprimir(args, servico.reconciliar(raiz, dict(p, evidencias=_json(args.de_json))))


# ------------------------------------------------------------------ configuração dos harnesses

def cmd_config(args, raiz, schema):
    a = args.acao
    projeto = getattr(args, "projeto", None) or armazenamento.nome_projeto(raiz)
    diretorio = Path(getattr(args, "diretorio", None) or raiz).resolve()
    if a == "painel":
        painel.servir(projeto, diretorio, args.porta, args.host, args.ocioso)
        return 0
    if a == "abrir":
        r = painel.abrir(projeto, diretorio, not args.sem_navegador)
        return _imprimir(args, r, f"painel: {r['url']}\n" + ("navegador aberto" if r["aberto"] else r["aviso"]))
    if a == "mostrar":
        return _imprimir(args, config.mostrar(projeto))
    if a == "capacidades":
        alvos = [args.harness] if args.harness else HARNESSES
        return _imprimir(args, {h: capacidades.descobrir(h, diretorio, True) for h in alvos})
    if a in ("definir", "remover"):
        papel = None if a == "remover" else {"provedor": args.provedor, "modelo": args.modelo,
                                             "esforco": args.esforco or ""}
        r = config.salvar(args.harness, {args.papel: papel}, projeto if args.override else None, args.revisao,
                          diretorio)
        return _imprimir(args, r)
    if a == "politica":
        esc = {k: v for k, v in (("habilitado", None if args.escalonar is None else args.escalonar == "sim"),
                                 ("maxTentativas", args.max_tentativas), ("maxPromocoes", args.max_promocoes))
               if v is not None}
        config.salvar("claude", None, None, args.revisao, diretorio, esc or None, args.paralelismo)
        r = config.mostrar(projeto)
        return _imprimir(args, {k: r[k] for k in ("revisao", "escalonamento", "paralelismo")})
    if a == "preview":
        r = adaptadores.preview(args.harness, projeto, args.escopo, diretorio)
        texto = "\n".join([f"destino: {r['destino']} (plano {r['plano']})"]
                          + [f"{x['acao']:<10} {x['arquivo']}" for x in r["arquivos"]] + r["avisos"])
        return _imprimir(args, r, texto)
    if a == "aplicar":
        r = adaptadores.aplicar(args.harness, projeto, args.escopo, diretorio, args.plano, args.forcar)
        return _imprimir(args, r, "\n".join([f"{r['harness']}: {len(r['alterados'])} arquivo(s) alterado(s) em "
                                             f"{r['destino']}"] + r["avisos"]))
    if a == "reverter":
        return _imprimir(args, adaptadores.reverter(args.harness, args.escopo, diretorio, args.forcar))
    if a == "recuperar":
        with config.trava():
            r = adaptadores.recuperar()
        return _imprimir(args, {"recuperado": r})
    r = [adaptadores.situacao(h, e, diretorio) for h in HARNESSES for e in ("usuario", "projeto")]
    _imprimir(args, r, "\n".join(f"{x['harness']:<9} {x['escopo']:<8} {x['estado']}"
                                 + "".join(f"\n     {p}" for p in x["problemas"]) for x in r))
    return 1 if any(x["problemas"] for x in r) else 0


# ------------------------------------------------------------------ migração

def cmd_migrar(args, raiz, schema):
    a = args.acao
    origem = Path(getattr(args, "origem", None) or raiz / "openspec").resolve()
    if a == "openspec":
        resolucoes = {}
        for item in args.resolver or []:
            chave, sep, escolha = item.rpartition("=")
            if not sep:
                raise ErroNorma("RESOLUCAO_INVALIDA", f"use chave=manter|origem: {item}", "resolver")
            resolucoes[chave] = escolha
        if args.aplicar:
            r = importacao.aplicar(raiz, origem, resolucoes, autoria.autor(args.por), autoria.sessao_atual(),
                                   args.segredo_confirmado)
        else:
            r = importacao.simular(raiz, origem, resolucoes)
        c = r["contagens"]
        linhas = [("importação aplicada: " + (r.get("id") or "sem mudanças")) if args.aplicar else
                  "simulação (nada foi gravado)",
                  ", ".join(f"{k}={v}" for k, v in c.items()),
                  f"ações: {len(r['acoes'])}; conflitos: {len(r['conflitos'])}; erros: {len(r['erros'])}; "
                  f"lacunas: {len(r['lacunas'])}"]
        linhas += [f"conflito {x['chave']}: {x['mensagem']}" for x in r["conflitos"][:40]]
        linhas += [f"erro {x['arquivo']}: {x['mensagem']}" for x in r["erros"][:40]]
        _imprimir(args, r, "\n".join(linhas))
        return 0 if r["aplicavel"] or args.aplicar else 1
    if a == "conferir":
        r = importacao.conferir(raiz, origem)
        _imprimir(args, r)
        return 0 if r["confere"] and r["mesmoSnapshot"] else 1
    if a == "reverter":
        return _imprimir(args, importacao.reverter(raiz, args.id, args.forcar, autoria.autor(args.por),
                                                   autoria.sessao_atual()))
    if a == "cutover":
        if args.aprovar:
            return _imprimir(args, cutover.aprovar(raiz, args.aprovado_por, args.confirmacao, origem,
                                                   autoria.autor(args.por), autoria.sessao_atual()))
        r = cutover.situacao(raiz, origem)
        texto = "\n".join([f"autoridade: {r['autoridade']}; fase 0 concluída: "
                           + ("sim" if r["fase0Concluida"] else "não")]
                          + [f"{'ok ' if g['ok'] else 'FALTA'} {g['gate']}" + "".join(f"\n      {f}" for f in
                                                                                    g["faltas"][:8])
                             for g in r["gates"]])
        _imprimir(args, r, texto)
        return 0 if r["fase0Concluida"] else 1
    if a == "cutover-reverter":
        return _imprimir(args, cutover.reverter(raiz, args.motivo, autoria.autor(args.por), autoria.sessao_atual()))
    return _imprimir(args, cutover.registrar_e2e(raiz, args.harness, args.item, args.resultado, args.evidencia,
                                                 args.versao, autoria.autor(args.por), autoria.sessao_atual()))


# ------------------------------------------------------------------ argparse

def separar_comando(argv):
    """(argv sem o comando, comando) para `kg change evidencia ... --executar -- <comando>`."""
    if "--executar" in argv and argv[:2] == ["change", "evidencia"]:
        i = argv.index("--executar")
        resto = argv[i + 1:]
        return argv[:i + 1], resto[1:] if resto[:1] == ["--"] else resto
    return argv, []


def registrar(sub):
    """Acrescenta os grupos de comandos ao parser do kg."""
    def grupo(nome, ajuda, func):
        sp = sub.add_parser(nome, help=ajuda, description=ajuda)
        sp.set_defaults(func=func)
        return sp.add_subparsers(dest="acao", required=True, metavar="<ação>")

    def acao(g, nome, ajuda, cid=False, revisao=False, escrita=False, humano=False):
        c = g.add_parser(nome, help=ajuda, description=ajuda)
        c.add_argument("--json", action="store_true", help="saída JSON (para agentes)")
        if cid:
            c.add_argument("id")
        if revisao:
            c.add_argument("--revisao", type=int, required=True, help="revisão normativa esperada")
        if escrita:
            c.add_argument("--por", help="agente que escreve (padrão: $KG_AGENTE)")
            c.add_argument("--segredo-confirmado", action="store_true", help="só com sim explícito do cliente")
        if humano:
            c.add_argument("--aprovado-por", help="nome da pessoa que decidiu")
            c.add_argument("--confirmacao", help="a resposta dela")
        return c

    g = grupo("spec", "especificações vigentes (o que o produto DEVE fazer)", cmd_spec)
    acao(g, "listar", "lista as capacidades e requisitos vigentes")
    c = acao(g, "mostrar", "mostra a spec de uma capacidade ou um requisito")
    c.add_argument("capacidade")
    c.add_argument("--requisito")
    c.add_argument("--toon", action="store_true")

    g = grupo("change", "Changes: propostas, aprovação, execução, conformidade e arquivo", cmd_change)
    c = acao(g, "listar", "lista as Changes")
    c.add_argument("--estado", action="append")
    for nome, ajuda in (("criar", "cria uma Change a partir de change.toon (ou JSON)"),
                        ("revisar", "publica uma nova revisão do contrato")):
        c = acao(g, nome, ajuda, cid=nome == "revisar", revisao=nome == "revisar", escrita=True)
        c.add_argument("--de", required=True, help="arquivo do contrato ('-' = stdin)")
        c.add_argument("--classificacoes", help="JSON {tarefa: {nivel|criterios, justificativa}}")
        c.add_argument("--canvas", help="canvas.json próprio (padrão: gerado)")
        c.add_argument("--nota")
        if nome == "criar":
            c.add_argument("--simular", action="store_true")
    c = acao(g, "mostrar", "lê a Change inteira, por seção ou por item", cid=True)
    c.add_argument("--secao", action="append")
    c.add_argument("--item", action="append")
    c.add_argument("--revisao", type=int)
    c.add_argument("--toon", action="store_true")
    c = acao(g, "canvas", "canvas publicado ou resolvido", cid=True)
    c.add_argument("--resolvido", action="store_true", default=None)
    c.add_argument("--revisao", type=int)
    c = acao(g, "publicar-canvas", "publica ou regenera a apresentação da revisão", cid=True, revisao=True,
             escrita=True)
    c.add_argument("--de-json", help="canvas próprio (sem ele, regenera)")
    c.add_argument("--narrativa", help="JSON com blocos explicativos para a seção 'narrativa'")
    c.add_argument("--canvas-base", help="hash do canvas atual, para substituí-lo")
    c = acao(g, "diff", "diferenças entre revisões do contrato", cid=True)
    c.add_argument("--de", dest="de_revisao", type=int)
    c.add_argument("--para", type=int)
    for nome, ajuda in (("validar", "o que falta para propor (sai com 1 se não estiver pronta)"),
                        ("simular", "como ficariam as specs"), ("conflitos", "conflitos com baseline e outras Changes"),
                        ("conformidade", "matriz cenário → evidência")):
        acao(g, nome, ajuda, cid=True)
    c = acao(g, "impacto", "relatório de impacto", cid=True)
    c.add_argument("--profundidade", type=int)
    c = acao(g, "drift", "divergências entre specs vigentes e fontes", escrita=True)
    c.add_argument("--registrar", action="store_true")
    for nome, ajuda in (("propor", "passa a 'proposta'"), ("iniciar", "inicia a implementação da revisão aprovada"),
                        ("verificar", "avalia a conformidade"), ("arquivar", "consolida os deltas nas specs")):
        acao(g, nome, ajuda, cid=True, revisao=True, escrita=True)
    acao(g, "aprovar", "registra a aprovação humana da revisão", cid=True, revisao=True, escrita=True, humano=True)
    c = acao(g, "tarefa", "atualiza o progresso de uma tarefa", cid=True)
    c.add_argument("tarefa")
    c.add_argument("status", choices=["pendente", "em-andamento", "concluida", "bloqueada", "falhou"])
    c.add_argument("--revisao", type=int, required=True)
    c.add_argument("--nota")
    c.add_argument("--por")
    c.add_argument("--segredo-confirmado", action="store_true")
    c = acao(g, "fase", "define a fase de planejamento (não muda a revisão)", cid=True, escrita=True)
    c.add_argument("fase", nargs="?", help="id da fase, ex.: F2")
    c.add_argument("--nome", help="nome da fase, ex.: 'Operação universal'")
    c.add_argument("--remover", action="store_true", help="remove a fase")
    c = acao(g, "classificar", "muda o nível de uma tarefa antes da execução", cid=True)
    c.add_argument("tarefa")
    c.add_argument("--nivel", required=True, choices=["simples", "medio", "alto", "complexo"])
    c.add_argument("--motivo", required=True)
    c.add_argument("--revisao", type=int, required=True)
    c.add_argument("--aprovado-por")
    c.add_argument("--confirmacao")
    c.add_argument("--por")
    c.add_argument("--segredo-confirmado", action="store_true")
    c = acao(g, "evidencia", "registra evidência de um cenário (--executar roda o teste)", cid=True, revisao=True,
             escrita=True, humano=True)
    c.add_argument("--de-json")
    c.add_argument("--cenario")
    c.add_argument("--tipo", choices=list(conformidade.TIPOS))
    c.add_argument("--resultado", choices=list(conformidade.RESULTADOS))
    c.add_argument("--ambiente")
    c.add_argument("--comando")
    c.add_argument("--justificativa")
    c.add_argument("--commit")
    c.add_argument("--tarefa")
    c.add_argument("--fonte", action="append")
    c.add_argument("--dir", help="pasta (no workspace) onde rodar o comando de --executar")
    c.add_argument("--executar", action="store_true", help="roda o teste: '--executar -- comando args' no fim")
    c = acao(g, "cancelar", "cancela preservando o histórico", cid=True, escrita=True)
    c.add_argument("--motivo", required=True)
    c = acao(g, "rebase", "move a Change para a baseline vigente com resoluções explícitas", cid=True, revisao=True,
             escrita=True)
    c.add_argument("--de-json", required=True, help="{deltaId: {acao, justificativa, delta?}}")
    c.add_argument("--canvas")
    c = acao(g, "resolver", "resolve um conflito dizendo qual Change segue primeiro", cid=True, escrita=True,
             humano=True)
    c.add_argument("conflito")
    c.add_argument("--precedente", required=True)
    c.add_argument("--justificativa", required=True)

    g = grupo("orquestrar", "delegação das tarefas pelos agentes do harness", cmd_orquestrar)
    c = acao(g, "plano", "o que pode ser delegado agora", cid=True)
    c.add_argument("--harness", required=True, choices=HARNESSES)
    c = acao(g, "despachar", "abre o lease de uma tarefa pronta", cid=True)
    c.add_argument("tarefa")
    c.add_argument("--harness", required=True, choices=HARNESSES)
    c.add_argument("--revisao", type=int, required=True)
    c.add_argument("--minutos", type=int)
    c.add_argument("--por")
    c = acao(g, "resultado", "registra o fim de uma tentativa", cid=True, escrita=True)
    c.add_argument("tarefa")
    c.add_argument("--lease", required=True)
    c.add_argument("--resultado", choices=["concluida", "falhou", "bloqueada"])
    c.add_argument("--causa", choices=["complexidade", "configuracao", "teste", "ambiente", "outro"])
    c.add_argument("--resumo")
    c.add_argument("--de-json", help="{configuracaoEfetiva, evidencias, aceitarDivergencia, ...}")
    c = acao(g, "retomar", "marca despachos interrompidos para reconciliação", cid=True, escrita=True)
    c.add_argument("--assumir", action="store_true", help="inclui despachos ainda válidos de outras sessões")
    c = acao(g, "reconciliar", "fecha um despacho interrompido pelo estado observado", cid=True, revisao=True,
             escrita=True)
    c.add_argument("tarefa")
    c.add_argument("--decisao", required=True, choices=["concluida", "refazer"])
    c.add_argument("--observado", required=True)
    c.add_argument("--de-json", help="lista de evidências")

    g = grupo("config", "modelos e esforços por harness (local da máquina)", cmd_config)

    def c_config(nome, ajuda, harness=False, escopo=False):
        c = acao(g, nome, ajuda)
        c.add_argument("--projeto", help="nome do projeto para override (padrão: o atual)")
        c.add_argument("--diretorio", help="diretório do projeto no harness (padrão: o atual)")
        if harness:
            c.add_argument("--harness", required=True, choices=HARNESSES)
        if escopo:
            c.add_argument("--escopo", choices=["usuario", "projeto"], default="usuario")
        return c

    c = c_config("abrir", "abre o painel local no navegador")
    c.add_argument("--sem-navegador", action="store_true")
    c = c_config("painel", "serve o painel (loopback)")
    c.add_argument("--porta", type=int, default=0)
    c.add_argument("--host", default="127.0.0.1")
    c.add_argument("--ocioso", type=int, default=painel.OCIOSO_PADRAO, help="encerra após N s sem uso")
    c_config("mostrar", "perfis, política e overrides")
    c = c_config("capacidades", "o que cada harness instalado suporta")
    c.add_argument("--harness", choices=HARNESSES)
    for nome in ("definir", "remover"):
        c = c_config(nome, f"{nome} o perfil de um papel", harness=True)
        c.add_argument("--papel", required=True, choices=PAPEIS)
        c.add_argument("--override", action="store_true", help="vale só para o projeto")
        c.add_argument("--revisao", type=int)
        if nome == "definir":
            c.add_argument("--provedor", required=True)
            c.add_argument("--modelo", required=True)
            c.add_argument("--esforco")
    c = c_config("politica", "escalonamento e paralelismo da orquestração")
    c.add_argument("--escalonar", choices=["sim", "nao"])
    c.add_argument("--max-tentativas", type=int)
    c.add_argument("--max-promocoes", type=int)
    c.add_argument("--paralelismo", type=int)
    c.add_argument("--revisao", type=int)
    c_config("preview", "mostra o que 'aplicar' mudaria", harness=True, escopo=True)
    c = c_config("aplicar", "grava os agentes e comandos do harness (com backup)", harness=True, escopo=True)
    c.add_argument("--plano", help="hash do preview, para recusar se algo mudou")
    c.add_argument("--forcar", action="store_true")
    c = c_config("reverter", "desfaz a última aplicação", harness=True, escopo=True)
    c.add_argument("--forcar", action="store_true")
    c_config("recuperar", "restaura uma aplicação interrompida")
    c_config("doutor", "situação da configuração aplicada (sai com 1 em divergência)")

    g = grupo("migrar", "importa o OpenSpec e controla o cutover da fase 0", cmd_migrar)
    c = acao(g, "openspec", "simula (padrão) ou aplica a importação", escrita=True)
    c.add_argument("--origem", help="pasta openspec (padrão: ./openspec)")
    c.add_argument("--aplicar", action="store_true")
    c.add_argument("--resolver", action="append", help="chave=manter|origem (repetível)")
    c = acao(g, "conferir", "compara a origem com o que foi importado")
    c.add_argument("--origem")
    c = acao(g, "reverter", "desfaz uma importação pelo backup", cid=True, escrita=True)
    c.add_argument("--forcar", action="store_true")
    c = acao(g, "cutover", "situação dos gates; --aprovar registra a decisão humana", escrita=True, humano=True)
    c.add_argument("--origem")
    c.add_argument("--aprovar", action="store_true")
    c = acao(g, "cutover-reverter", "devolve a autoridade ao OpenSpec", escrita=True)
    c.add_argument("--motivo", required=True)
    c = acao(g, "registrar-e2e", "registra um passo de aceitação num harness real", escrita=True)
    c.add_argument("--harness", required=True, choices=HARNESSES)
    c.add_argument("--item", required=True, choices=list(cutover.FLUXOS + cutover.REQUISITOS_E2E))
    c.add_argument("--resultado", required=True, choices=["ok", "falhou", "nao-executado"])
    c.add_argument("--evidencia", required=True)
    c.add_argument("--versao")
