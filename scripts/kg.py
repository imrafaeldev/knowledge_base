#!/usr/bin/env python3
"""kg — grafo de conhecimento do workspace EngineX.

Consulte antes de explorar, revalide o que estiver vencido e registre o que descobrir.
Protocolo completo: AGENTS.md na raiz do workspace.
"""

import argparse
import json
import os
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

from kglib import ErroKG  # noqa: E402
from kglib import armazenamento, autoria, busca, canvas, ciclo, contexto, diario, fontes, modelo, resposta, segredos, servico, tarefas, ui_ciclo  # noqa: E402
from kglib.semear import semear  # noqa: E402
from kglib.normas import cli as cli_normas  # noqa: E402


def _lista(valores):
    itens = []
    for v in valores or []:
        itens.extend(p.strip() for p in v.split(",") if p.strip())
    return itens or None


def _ler_texto(valor):
    if valor == "-":
        return sys.stdin.read()
    return Path(valor).read_text(encoding="utf-8")


def _ler_json(valor):
    try:
        return json.loads(_ler_texto(valor))
    except json.JSONDecodeError as e:
        raise ErroKG(f"JSON inválido em --de-json: {e}")
    except OSError as e:
        raise ErroKG(f"não foi possível ler {valor}: {e}")


def _fontes(args_fontes, extras=None):
    resultado = []
    for f in list(extras or []) + list(args_fontes or []):
        resultado.append(fontes.parse_fonte_texto(f) if isinstance(f, str) else f)
    return resultado


def _por(args):
    return getattr(args, "por", None) or os.environ.get("KG_AGENTE")


def _avisos_item(item):
    return "".join(f"\n  aviso: {a}" for a in item.get("avisos", []))


def _imprimir(args, dados, texto):
    if args.json:
        print(json.dumps(dados, ensure_ascii=False, indent=2))
    else:
        print(texto)


def _opcoes_leitura(args):
    """Opções de leitura econômica (spec 'respostas enxutas'); valem no caminho --json da CLI."""
    if not getattr(args, "json", False):
        return {}
    return {k: getattr(args, k) for k in ("campos", "formato", "se_diferente_de", "max_caracteres")
            if getattr(args, k, None) is not None}


def _leitura_item(dados, args):
    """Leitura de item (mostrar/canvas obter): sempre com `etag`; o resto só com as flags (spec 'respostas enxutas')."""
    return resposta.aplicar_item(dados, _opcoes_leitura(args))


def _leitura_lista(itens, args):
    opcoes = _opcoes_leitura(args)
    return resposta.aplicar_itens(itens, opcoes) if opcoes else itens


def _paginar(args, raiz, itens, com_canvas=False, total=None):
    """Fatie por --limite/--cursor (spec 'respostas enxutas'); sem os flags, a listagem sai inteira como hoje."""
    cursor, limite = getattr(args, "cursor", None), getattr(args, "limite", None)
    if not cursor and not limite:
        return itens, {}
    assinatura = resposta.assinatura(raiz, com_canvas)
    posicao, _ = resposta.posicao_do_cursor(cursor, assinatura)
    return resposta.paginar(itens, posicao, limite, cursor, assinatura, total=total)


def _fmt_no(r):
    marca = {"vencido": " [VENCIDO: revalide]", "suspeito": " [SUSPEITO: fonte mudou]",
             "obsoleto": " [OBSOLETO]"}.get(r["status"], "")
    return f"{r['id']} (n{r['nivel']}){marca}\n    {r['titulo']}: {r['resumo']}"


# ---------------------------------------------------------------- leitura

def _fmt_resultado(r):
    if r["natureza"] == "canvas":
        marca = " [DESATUALIZADO]" if r.get("estado") == "desatualizado" else ""
        linhas = [f"[canvas] {r['id']}{marca}", f"    {r['titulo']}", f"    › {r['trecho']}"]
        linhas += [f"    § {s['titulo']} ({s['id']}) › {s['trecho']}" for s in r.get("secoes", [])]
        return "\n".join(linhas)
    if r["campoTrecho"] == "resumo":
        return f"[{r['tipo']}] " + _fmt_no({**r, "resumo": r["trecho"]})
    return f"[{r['tipo']}] " + _fmt_no(r) + f"\n    › {r['campoTrecho']}: {r['trecho']}"


def cmd_buscar(args, raiz, schema):
    posicao, _ = (resposta.posicao_do_cursor(args.cursor, resposta.assinatura(raiz))
                  if args.cursor else (0, {}))
    res = servico.buscar(raiz, {"consulta": " ".join(args.termos), "limite": posicao + args.limite, "tipo": args.tipo, "tag": args.tag,
                                "tarefa": args.tarefa, "repo": args.repo, "status": args.status, "dominio": args.dominio,
                                "natureza": args.natureza, "incluir_obsoletos": args.incluir_obsoletos, "por": args.por,
                                "modo": args.modo, "reforco_uso": True})
    res["resultados"], pag = resposta.paginar(res["resultados"], posicao, args.limite, args.cursor,
                                              resposta.assinatura(raiz), total=res["total"])
    res.update(pag)
    itens = res["resultados"]
    texto = "\n".join(_fmt_resultado(r) for r in itens) if itens else "Nenhum resultado. Explore e registre o que descobrir."
    if itens and res["total"] > len(itens):
        texto += f"\n({len(itens)} de {res['total']}; use --cursor para a próxima página)"
    if res["parcial"] and itens:
        aviso = (f"Nenhum resultado com todos os termos. Faltando: {', '.join(res['termosAusentes'])}"
                 if res["termosAusentes"] else "Nenhum resultado tem todos os termos juntos; mostrando os que têm parte deles.")
        texto = aviso + "\n" + texto
    if not armazenamento.carregar(raiz)["nos"] and not itens:
        texto = "O grafo ainda está vazio: nenhum conhecimento foi registrado."
    _imprimir(args, {**res, "resultados": _leitura_lista(itens, args)}, texto)


def _sufixo_sugestao(a):
    if not a.get("tipoSugerido"):
        return ""
    inverso = " no sentido inverso" if a.get("inverterSugestao") else ""
    return f"  [sugestão: {a['tipoSugerido']}{inverso}, confiança {a['confiancaSugestao']}]"


def cmd_mostrar(args, raiz, schema):
    item, natureza, dados = servico.mostrar(raiz, {"id": args.id})
    linhas = [f"{item['id']}  [{natureza}] status={dados['statusEfetivo']} nível={item['ciclo']['nivel']} "
              f"próxima revisão={item['ciclo']['proximaRevisao']}"]
    if natureza == "no":
        linhas += [f"  {item['titulo']}", f"  {item['resumo']}",
                   f"  domínio: {item.get('dominio') or 'sem domínio'}"
                   + (" (inferido)" if item.get("dominio") and item.get("dominioOrigem") == "inferido" else "")
                   + (" (escolha explícita)" if not item.get("dominio") and item.get("dominioOrigem") == "nenhum" else "")]
        linhas += [f"  domínio sugerido: {c['dominio']} (confiança {c['confianca']}): {c['motivo']}"
                   for c in dados.get("dominioSugerido", [])]
        if item.get("detalhes"):
            linhas += ["", item["detalhes"], ""]
        if item.get("tags"):
            linhas.append(f"  tags: {', '.join(item['tags'])}")
        if item.get("fundidoEm"):
            linhas.append(f"  FUNDIDO EM: {item['fundidoEm']} (use o nó mantido)")
        if item.get("distintoDe"):
            linhas.append(f"  distinto de: {', '.join(item['distintoDe'])}")
    else:
        linhas.append(f"  {item['descricao']} (proximidade {item['proximidade']})")
    for f in item.get("fontes", []):
        alvo = f.get("url") or f.get("referencia") or f"{f.get('repo', 'workspace')}:{f.get('caminho')}"
        if f.get("linhas"):
            alvo += f":{f['linhas'][0]}-{f['linhas'][1]}"
        linhas.append(f"  fonte {f['tipo']}: {alvo}")
    for d in item["ciclo"].get("divergencias", []):
        linhas.append(f"  divergência: {d}")
    for r in dados.get("relacoes", []):
        seta = f"-{r['tipo']}-> {r['outro']}" if r["direcao"] == "saida" else f"<-{r['tipo']}- {r['outro']}"
        linhas.append(f"  {seta} ({r['proximidade']}): {r['descricao']}" + _sufixo_sugestao(r))
    if natureza == "no":
        if dados.get("redirecionaPara"):
            alvo = dados["redirecionaPara"]
            linhas.insert(1, f"  CONSOLIDADO EM {alvo['id']}: {alvo.get('titulo') or ''} — leia a síntese (kg mostrar {alvo['id']})")
        if dados.get("absorveu"):
            linhas.append(f"  absorveu: {', '.join(dados['absorveu'])}")
        for c in dados["canvases"]:
            marca = " [DESATUALIZADO]" if c["estado"] == "desatualizado" else ""
            linhas.append(f"  canvas: {c['id']} (r{c['revisao']}){marca}: {c['titulo']}")
        for d in dados.get("possiveisDuplicatas", []):
            linhas.append(f"  possível duplicata: {d['id']} ({d['similaridade']}): {d['titulo']} "
                          f"— funda com 'kg fundir' ou declare distinto")
    _imprimir(args, _leitura_item(dados, args), "\n".join(linhas))


def cmd_vizinhos(args, raiz, schema):
    res = servico.vizinhos(raiz, {"id": args.id, "profundidade": args.profundidade, "relacao": args.relacao,
                                  "proximidade_min": args.proximidade_min, "incluir_obsoletos": args.incluir_obsoletos})
    pagina, extras = _paginar(args, raiz, res)
    linhas = []
    for v in pagina:
        a = v["aresta"]
        seta = f"-{a['tipo']}->" if a["direcao"] == "saida" else f"<-{a['tipo']}-"
        linhas.append(f"{'  ' * (v['profundidade'] - 1)}{v['via']} {seta} {v['no']['id']} "
                      f"({a['proximidade']}): {a['descricao']}" + _sufixo_sugestao(a))
    dados = dict(itens=_leitura_lista(pagina, args), **extras) if extras else _leitura_lista(pagina, args)
    _imprimir(args, dados, "\n".join(linhas) or "Sem vizinhos.")


def cmd_contexto(args, raiz, schema):
    res = servico.contexto(raiz, {"consulta": " ".join(args.termos + ([args.consulta] if args.consulta else [])), "arquivos": args.arquivo, "tarefa": args.tarefa,
                                  "orcamento": args.orcamento})
    _imprimir(args, res, contexto.formatar_texto(res))


def cmd_pendentes(args, raiz, schema):
    res = servico.pendentes(raiz, {"janela_dias": args.janela_dias, "tipo": args.tipo, "tag": args.tag, "tarefa": args.tarefa,
                                   "repo": args.repo, "dominio": args.dominio, "por": args.por})  # full: o corte é do cursor
    pagina, extras = _paginar(args, raiz, res)
    linhas = [f"[{p['status']}] {p['id']} (n{p['nivel']}, atraso {p['atrasoDias']}d): {p['titulo']}"
              + "".join(f"\n    {d}" for d in p["divergencias"]) for p in pagina]
    dados = dict(itens=_leitura_lista(pagina, args), **extras) if extras else _leitura_lista(pagina, args)
    _imprimir(args, dados, "\n".join(linhas) or "Nada pendente de revisão.")


def cmd_semantica(args, raiz, schema):
    """A camada semântica em si é calculada na hora; aqui só se pré-calcula (aquecer) e se inspeciona (situacao)."""
    from kglib import armazenamento, semantica, servico

    if args.acao == "situacao":
        est = semantica.situacao()
        texto = (f"camada: {est['camada']}"
                 + (f"\nprovedor: {est['provedor']}" + (" (recusado: host externo exige KG_EMBEDDINGS_REMOTO=1)"
                                                        if est.get("recusado") else "") if est["provedor"] else "")
                 + f"\ncache: {est['cache']} vetores")
        _imprimir(args, est, texto)
        return 0
    grafo = armazenamento.carregar(raiz)
    r = semantica.aquecer(grafo, servico.textos_canvases(raiz))
    texto = (f"vetores calculados: {r['vetores']}" + (f"  (modelo {r['modelo']})" if r.get("modelo") else "")
             + "".join(f"\n{a}" for a in r["avisos"]))
    _imprimir(args, r, texto)
    return 0


def cmd_saude(args, raiz, schema):
    s = servico.saude(raiz)
    texto = (f"nós: {s['nos']}  arestas: {s['arestas']}\n"
             f"itens (nós + arestas) por status: {s['porStatus']}\npor nível: {s['porNivel']}\n"
             f"por tipo de nó: {s['porTipoNo']}\npor domínio: {s['porDominio']}\nvencidos: {s['vencidos']}  suspeitos: {s['suspeitos']} (por propagação: {s['suspeitosPorPropagacao']})  "
             f"nunca revisados: {s['nuncaRevisados']}  ilhados: {len(s['ilhados'])}\n"
             f"idade média desde a última validação: {s['idadeMediaDias']} dias\n"
             f"relações genéricas: {round(s['proporcaoGenerica'] * 100)}% (corrigíveis com sugestão forte: {s['genericasCorrigiveis']})\n"
              f"por agente (criados/revalidados): "
              + (", ".join(f"{k} {v['criados']}/{v['revalidados']}" for k, v in s["porAgente"].items()) or "nenhum")
              + f"  sem autoria: {s['semAutoria']}"
              + f"\nmais usados (30d): {s.get('maisUsados', [])}"
              + f"\nnunca consultados (90d): {len(s.get('nuncaConsultados', []))}"
              + f"  candidatos à obsolescência: {len(s.get('candidatosObsolescencia', []))}"
              + f"\nlacunas frequentes: {s.get('lacunasFrequentes', [])}")
    texto += "".join(f"\naviso: {a}" for a in s.get("avisos", []))
    ext = s.get("extracao") or {}
    if ext.get("configurada"):
        texto += f"\nextração estrutural: última em {ext['ultimaExecucao'] or 'nunca'}"
    _imprimir(args, s, texto)


def cmd_util(args, raiz, schema):
    r = servico.util(raiz, {"id": args.id, "avaliacao": args.avaliacao, "motivo": args.motivo,
                            "por": _por(args), "sessao": autoria.sessao_atual()})
    _imprimir(args, r, f"{args.id}: avaliação {args.avaliacao} registrada"
              + (f"\n{r['orientacao']}" if r.get("orientacao") else ""))


def cmd_sessao(args, raiz, schema):
    r = servico.sessao(raiz, {"id": args.id})
    linhas = [f"{i['em']} {i['operacao']:<10} [{i['natureza']}] {i['id']} por {i.get('por') or '?'}"
              + (f" ({i['resultado']})" if i.get("resultado") and i["operacao"] == "revalidado" else "")
              + (f" — {i['nota']}" if i.get("nota") else "") for i in r["itens"]]
    _imprimir(args, r, "\n".join(linhas) or f"Nada registrado na sessão {r['sessao']}.")


def cmd_mudancas(args, raiz, schema):
    r = servico.mudancas(raiz, {"desde": args.desde, "ate": args.ate, "dominio": args.dominio, "tarefa": args.tarefa,
                                "por": args.por, "natureza": args.natureza, "operacao": args.operacao})
    res = r["resumo"]
    linhas = [f"{e['em']} {e['operacao']:<10} [{e['natureza']}] {e['id']}"
              + (f" por {e['por']}" if e.get("por") else "") + (f" tarefa {e['tarefa']}" if e.get("tarefa") else "")
              + (f" ({', '.join(e['campos'])})" if e.get("campos") else "")
              + (f" → {e['resultado']}" if e.get("resultado") else "") for e in r["eventos"]]
    if r["eventos"]:
        linhas.append(f"{res['total']} eventos em {len(res['itens'])} itens: "
                      + ", ".join(f"{k} {v}" for k, v in res["porOperacao"].items())
                      + (f"; por domínio: " + ", ".join(f"{k} {v}" for k, v in res["porDominio"].items()) if res["porDominio"] else ""))
        linhas += [f"  removido: {i['id']}" for i in res["itens"] if i["removido"]]
    _imprimir(args, r, "\n".join(linhas) or "Nenhuma mudança no período.")


def cmd_validar(args, raiz, schema):
    erros, avisos = modelo.validar_grafo(armazenamento.carregar(raiz), schema)
    linhas = [f"ERRO: {e}" for e in erros]
    if not erros:
        linhas.append("Grafo válido." if not avisos else f"Grafo válido ({len(avisos)} avisos).")
    _imprimir(args, {"erros": erros, "avisos": avisos}, "\n".join(linhas + [f"aviso: {a}" for a in avisos]))
    return 1 if erros else 0


# ---------------------------------------------------------------- escrita

SEGREDO_AJUDA = ("só após o cliente confirmar com sim explícito que quer guardar ESTE segredo neste destino, "
                 "ciente de que pode ficar em histórico, diffs e backups; vale só para este comando")

def _sufixo_sugerido(d):
    return "".join(f"\n  domínio sugerido: {c['dominio']} (confiança {c['confianca']}): {c['motivo']}"
                   for c in d.get("dominioSugerido", []))


def cmd_adicionar_no(args, raiz, schema):
    dados = _ler_json(args.de_json) if args.de_json else {}
    for campo in ("tipo", "id", "titulo", "resumo", "dominio"):
        if getattr(args, campo):
            dados[campo] = getattr(args, campo)
    if args.detalhes_arquivo:
        dados["detalhes"] = _ler_texto(args.detalhes_arquivo)
    elif args.detalhes:
        dados["detalhes"] = args.detalhes
    dados["tags"] = (dados.get("tags") or []) + (_lista(args.tag) or [])
    if args.apelido:
        dados["apelidos"] = list(dados.get("apelidos") or []) + args.apelido
    if args.tarefa:
        dados["tarefa"] = args.tarefa
    dados["fontes"] = list(dados.get("fontes") or []) + list(args.fonte or [])
    dados["segredo_confirmado"] = args.segredo_confirmado
    if args.por:
        dados["por"] = args.por
    if args.sem_dominio:
        dados["sem_dominio"] = True
    if args.distinto_de:
        dados["distinto_de"] = list(dados.get("distinto_de") or []) + _lista(args.distinto_de)
    if args.nota:
        dados["nota"] = args.nota
    no = servico.adicionar_no(raiz, schema, dados)
    texto = (f"nó criado: {no['id']}\nAgora ligue-o a um nó existente: "
             f"kg.py ligar {no['id']} <relacao> <destino> --descricao \"...\"" + _avisos_item(no))
    if no.get("dominioInferido"):
        i = no["dominioInferido"]
        texto += f"\n  domínio inferido: {i['dominio']} (confiança {i['confianca']}): {i['motivo']}"
    texto += _sufixo_sugerido(no)
    _imprimir(args, no, texto)


def cmd_atualizar_no(args, raiz, schema):
    dados = _ler_json(args.de_json) if args.de_json else {}
    for campo in ("titulo", "resumo", "detalhes", "dominio"):
        if getattr(args, campo) is not None:
            dados[campo] = getattr(args, campo)
    if args.detalhes_arquivo:
        dados["detalhes"] = _ler_texto(args.detalhes_arquivo)
    dados.update({"id": args.id, "sem_dominio": args.sem_dominio, "por": _por(args), "nota": args.nota})
    if args.remover_fonte:
        dados["remover_fontes"] = args.remover_fonte
    if args.remover_tag:
        dados["remover_tags"] = args.remover_tag
    if args.tag:
        dados["tags"] = args.tag
    if args.apelido:
        dados["apelidos"] = args.apelido
    if args.remover_apelido:
        dados["remover_apelidos"] = args.remover_apelido
    if args.tarefa:
        dados["tarefa"] = args.tarefa
    if args.distinto_de:
        dados["distinto_de"] = _lista(args.distinto_de)
    dados["fontes"] = list(dados.get("fontes") or []) + list(args.fonte or [])
    dados["segredo_confirmado"] = args.segredo_confirmado
    no, mudou = servico.atualizar_no(raiz, schema, dados)
    _imprimir(args, no, f"nó atualizado: {no['id']} (nível {no['ciclo']['nivel']}){_avisos_item(no)}"
              + "".join(f"\n  suspeito por propagação: {x}" for x in no.get("suspeitasPropagadas", [])) if mudou
              else f"nada mudou em {no['id']}")


def cmd_ligar(args, raiz, schema):
    aresta, mudou = servico.ligar(raiz, schema, {"origem": args.origem, "tipo": args.tipo, "destino": args.destino,
                                                 "descricao": args.descricao, "proximidade": args.proximidade,
                                                 "fontes": args.fonte, "por": _por(args), "nota": args.nota,
                                                 "segredo_confirmado": args.segredo_confirmado})
    texto = f"aresta {'registrada' if mudou else 'inalterada'}: {aresta['id']}{_avisos_item(aresta)}"
    if aresta.get("aviso"):
        texto += f"\naviso: {aresta['aviso']}"
    texto += "".join(f"\n  sugestão de tipo: {s['tipo']} (confiança {s['confianca']}"
                     f"{', sentido inverso' if s.get('inverter') else ''}): {s['motivo']}" for s in aresta.get("sugestoesTipo", []))
    texto += "".join(f"\n  domínio inferido para {i['no']}: {i['dominio']} (confiança {i['confianca']}): {i['motivo']}"
                     for i in aresta.get("dominiosInferidos") or ([aresta["dominioInferido"]] if aresta.get("dominioInferido") else []))
    _imprimir(args, aresta, texto)


def cmd_retipar(args, raiz, schema):
    aresta = servico.retipar(raiz, schema, {"id": args.id, "tipo": args.tipo, "por": _por(args), "nota": args.nota})
    _imprimir(args, aresta, f"aresta retipada: {args.id} → {aresta['id']}")


def cmd_revalidar(args, raiz, schema):
    r = servico.revalidar(raiz, schema, {"id": args.id, "resultado": args.resultado, "por": _por(args), "nota": args.nota})
    item, propagadas, avisos = r["item"], r["arestasObsoletas"], r["avisos"]
    c = item["ciclo"]
    texto = (f"{item['id']}: {args.resultado} → status {c['status']}, nível {c['nivel']}, "
             f"sequência estável {c['sequenciaEstavel']}, próxima revisão {c['proximaRevisao']}")
    texto += "".join(f"\n  aresta marcada obsoleta: {p}" for p in propagadas)
    texto += "".join(f"\n  suspeito por propagação: {p}" for p in r["suspeitasPropagadas"])
    texto += "".join(f"\n  suspeita retirada: {p}" for p in r["suspeitasRetiradas"])
    texto += "".join(f"\n  aviso: {a}" for a in avisos)
    _imprimir(args, r, texto)


def cmd_verificar_fontes(args, raiz, schema):
    agora = ciclo.agora_dt()
    with armazenamento.transacao(raiz, ciclo.formatar(agora), diario={"operacao": "manutencao"}) as grafo:
        rel = busca.verificar_fontes(grafo, raiz, agora, schema)
    linhas = [f"suspeito: {s['id']}" + "".join(f"\n    {d}" for d in s["divergencias"]) for s in rel["suspeitos"]]
    linhas += [f"relocalizada: {m['id']} {m['fonte']} → linhas {m['linhas']}" for m in rel["movidas"]]
    linhas += [f"indisponível (repo ausente): {i['id']} {i['fonte']}" for i in rel["indisponiveis"]]
    linhas += [f"commitada: {c['id']} {c['fonte']} → {c['commit']}" for c in rel["commitadas"]]
    linhas += [f"suspeito por propagação: {x['id']} (dependencia: {x['dependencia']})" for x in rel["propagadas"]]
    _imprimir(args, rel, "\n".join(linhas) or "Todas as fontes locais conferem.")


def _fmt_par(d):
    return (f"{d['similaridade']:.3f}  {d['a']['id']}  ~  {d['b']['id']}\n"
            f"       {d['a']['titulo']}  ~  {d['b']['titulo']}")


def _texto_inferencia(r):
    linhas = [f"domínios inferidos: {len(r['classificados'])}  sem classificação: {len(r['semClassificacao'])}"]
    linhas += [f"  {c['id']} → {c['dominio']} ({c['confianca']}): {c['motivo']}" for c in r["classificados"]]
    for s in r["semClassificacao"]:
        cands = ", ".join(f"{c['dominio']} ({c['confianca']})" for c in s["candidatos"]) or "sem candidatos"
        linhas.append(f"  sem domínio: {s['id']}: {cands}")
    return "\n".join(linhas)


def cmd_manutencao(args, raiz, schema):
    if args.sinonimos:
        r = servico.manutencao(raiz, schema, {"sinonimos": True})
        linhas = [f"grupos sugeridos: {len(r['sinonimosSugeridos'])} (nada é aplicado; use 'kg sinonimos adicionar ...')"]
        linhas += [f"  [{', '.join(g['grupo'])}] em {len(g['nos'])} nós: {', '.join(g['nos'])}"
                   for g in r["sinonimosSugeridos"]]
        _imprimir(args, r, "\n".join(linhas) or "Nenhum grupo com suporte em 3+ nós.")
        return 0
    if args.inferir_dominios:
        r = servico.manutencao(raiz, schema, {"inferir_dominios": True, "por": args.por})
        _imprimir(args, r, _texto_inferencia(r))
        return 0
    dados = servico.manutencao(raiz, schema, {"duplicatas": args.duplicatas, "limiar": args.limiar})
    erros, avisos, vencidos, origem, rel = (dados[k] for k in ("erros", "avisos", "vencidosMarcados", "origemCompletada", "fontes"))
    texto = (f"autoria completada com '{modelo.AUTOR_DESCONHECIDO}': {len(origem)}  tarefas registradas: {len(dados['tarefasRegistradas'])}  "
             f"vencidos marcados: {len(vencidos)}  suspeitos: {len(rel['suspeitos'])}  "
             f"suspeitos por propagação: {len(rel['propagadas'])}  "
             f"relocalizadas: {len(rel['movidas'])}  indisponíveis: {len(rel['indisponiveis'])}\n"
             f"pendentes de revisão: {dados['pendentes']}  erros: {len(erros)}  avisos: {len(avisos)}")
    texto += "".join(f"\nERRO: {e}" for e in erros)
    if "duplicatas" in dados:
        texto += (f"\npossíveis duplicatas: {len(dados['duplicatas'])}" + "".join(f"\n  {_fmt_par(d)}" for d in dados["duplicatas"])
                  + ("\n  (funda com 'kg fundir <manter> <absorver>' ou declare distinto)" if dados["duplicatas"] else ""))
    _imprimir(args, dados, texto)
    return 1 if erros else 0


def cmd_fundir(args, raiz, schema):
    r = servico.fundir(raiz, schema, {"manter": args.manter, "absorver": args.absorver, "por": _por(args), "nota": args.nota})
    texto = (f"{args.absorver} fundido em {args.manter}: {len(r['arestasMovidas'])} arestas movidas, "
             f"{len(r['arestasMescladas'])} mescladas, {len(r['arestasObsoletas'])} obsoletas; aresta {r['substitui']}")
    texto += "".join(f"\n  aviso: {a}" for a in r["avisos"])
    _imprimir(args, r, texto)


def cmd_sinonimos(args, raiz, schema):
    r = servico.sinonimos(raiz, schema, {"acao": args.acao, "grupo": args.grupo})
    if args.acao == "listar":
        texto = "\n".join(f"[{', '.join(g)}]" for g in r["sinonimos"]) or "Nenhum grupo de sinônimos."
    elif args.acao == "adicionar":
        texto = f"grupo adicionado: [{', '.join(args.grupo)}] ({len(r['sinonimos'])} grupos)"
    else:
        texto = f"grupo removido: [{', '.join(r['removido'])}] ({len(r['sinonimos'])} grupos)"
    _imprimir(args, r, texto)


def _condicoes_da_cli(pares):
    saida = {}
    for par in pares or []:
        chave, _, valor = par.partition("=")
        saida[chave.strip()] = valor.strip()
    return saida


def cmd_medir(args, raiz, schema):
    p = {"no": args.no, "metrica": args.metrica, "valor": args.valor, "em": args.em, "ambiente": args.ambiente,
         "fonte": args.fonte, "por": _por(args)}
    if args.nota:
        p["nota"] = args.nota
    if args.alvo:
        p["alvo"] = args.alvo
    if args.condicao:
        p["condicoes"] = _condicoes_da_cli(args.condicao)
    r = servico.medir(raiz, schema, p)
    m = r["medicao"]
    _imprimir(args, r, f"medição registrada em {r['no']}: {m['metrica']} de {m['alvo']} = {m['valor']} {m['unidade']}"
                        f" ({m['em']}, {m['ambiente']})")


def cmd_metricas(args, raiz, schema):
    if args.acao == "listar":
        r = servico.metricas(raiz, schema, {"acao": "listar"})
        texto = "\n".join(f"{m['id']}: {m['nome']} ({m['unidade']}, {m['sentido']})" for m in r["metricas"]) \
                or "Nenhuma métrica no catálogo."
    else:
        r = servico.metricas(raiz, schema, {"acao": "adicionar", "id": args.id, "nome": args.nome,
                                           "unidade": args.unidade, "sentido": args.sentido})
        texto = f"métrica adicionada: {args.id} ({args.unidade}, {args.sentido})"
    _imprimir(args, r, texto)


def cmd_medicoes(args, raiz, schema):
    p = {"metrica": args.metrica}
    if args.alvo:
        p["alvos"] = args.alvo
    if args.ambiente:
        p["ambiente"] = args.ambiente
    for campo in ("tarefa", "desde", "ate"):
        if getattr(args, campo):
            p[campo] = getattr(args, campo)
    if args.condicao:
        p["condicoes"] = _condicoes_da_cli(args.condicao)
    if args.incluir_obsoletos:
        p["incluir_obsoletos"] = True
    r = servico.consultar_medicoes(raiz, schema, p)
    m = r["metrica"]
    linhas = [f"{m['id']} ({m['unidade']}, {m['sentido']}); {len(r['series'])} alvo(s)"]
    for s in r["series"]:
        linha = (f"  {s['alvo']}: último {s['ultimo']} {s['unidade']}")
        if s["variacao"] is not None:
            pct = "" if s["variacaoPercentual"] is None else f" ({format(s['variacaoPercentual'], '+.1%')})"
            linha += f", variação {s['variacao']:+g}{pct}"
        linha += f", melhor {s['melhor']} em {len(s['pontos'])} ponto(s)"
        linhas.append(linha)
    _imprimir(args, r, "\n".join(linhas))


def cmd_sobre(args, raiz, schema):
    from kglib import sobre_arquivo

    if args.hook:
        saida = sobre_arquivo.hook(raiz, sys.stdin.read())
        if saida:
            print(saida)
        return 0
    r = servico.consultar_sobre_arquivo(raiz, {"caminho": args.caminho, "linhas": args.linhas})
    itens = r["resultados"]
    linhas = [f"{i['id']} [{i['natureza']}] {i['status']}"
              + (" — confirmar na fonte" if i.get("confirmar") else "")
              + f"\n  {i.get('resumo') or i['titulo']}" for i in itens]
    texto = "\n".join(linhas) if linhas else "Nenhum conhecimento registrado sobre este caminho."
    _imprimir(args, r, texto)


def cmd_registrar(args, raiz, schema):
    conteudo = sys.stdin.read() if args.de_json == "-" else Path(args.de_json).read_text(encoding="utf-8")
    lote = json.loads(conteudo)
    if args.simular:
        lote["simular"] = True
    lote["por"] = _por(args)
    r = servico.registrar(raiz, schema, lote)
    linhas = [f"criados: {', '.join(r['criados']) or 'nenhum'}"]
    linhas += [f"refs: {ref} → {id}" for ref, id in r["refs"].items()]
    if r["alterados"]:
        linhas.append(f"alterados: {', '.join(r['alterados'])}")
    linhas += [f"revalidado {x['id']}: {x['resultado']}" for x in r["revalidados"]]
    linhas += [f"aviso: {a}" for a in r["avisos"]]
    if lote.get("simular"):
        linhas.append("(simulação: nada foi gravado)")
    _imprimir(args, r, "\n".join(linhas))


def cmd_semear(args, raiz, schema):
    por = autoria.exigir(_por(args))
    agora = ciclo.agora_dt()
    sessao = autoria.sessao_atual()
    with armazenamento.transacao(raiz, ciclo.formatar(agora), diario={"operacao": "criar", "por": por, "sessao": sessao}) as grafo:
        rel = semear(grafo, schema, raiz, agora, por=por, sessao=sessao)
    texto = (f"criados: {len(rel['criados'])}  já existentes: {len(rel['existentes'])}  "
             f"arestas: {rel['arestas']}  ignorados: {len(rel['ignorados'])}")
    texto += "".join(f"\n  ignorado: {i}" for i in rel["ignorados"])
    _imprimir(args, rel, texto)


def cmd_extrair(args, raiz, schema):
    rel = servico.extrair(raiz, schema, {"repo": _lista(args.repo), "simular": args.simular, "por": _por(args)})
    if not rel["configurado"]:
        _imprimir(args, rel, f"{rel['mensagem']}.\n{rel['dica']}")
        return 0
    linhas = []
    for repo, r in rel["repos"].items():
        linhas.append(f"{repo}: {r['itens']} itens  criados {len(r['criados'])}  atualizados {len(r['atualizados'])}  "
                      f"relocalizados {len(r['relocalizados'])}  obsoletos {len(r['obsoletos'])}  "
                      f"suspeitos {len(r['obsolescenciaAdiada']) + len(r['suspeitos'])}  "
                      f"arestas novas {len(r['arestas'])}  não interpretados {len(r['naoInterpretados'])}")
        linhas += [f"  não interpretado: {n['arquivo']}:{n['linha']} ({n['extrator']}) {n['motivo']}: {n['trecho']}"
                   for n in r["naoInterpretados"][:10]]
        if len(r["naoInterpretados"]) > 10:
            linhas.append(f"  … mais {len(r['naoInterpretados']) - 10} (use --json)")
    linhas += [f"ignorado: {i['repo']}: {i['motivo']}" for i in rel["ignorados"]]
    if rel["simulado"]:
        linhas.append("simulação: nada foi gravado")
    _imprimir(args, rel, "\n".join(linhas) or "Nenhum repositório extraído.")


def cmd_servir(args, raiz, schema):
    from kglib.servidor import criar_servidor

    srv = criar_servidor(raiz, args.porta, args.host)
    porta = srv.server_address[1]
    escuta = "todas as interfaces (0.0.0.0)" if args.host == "0.0.0.0" else args.host
    print(f"Visualizador em http://127.0.0.1:{porta}/  (escutando em {escuta}; Ctrl+C para sair)", flush=True)
    print(f"Todos os projetos em http://127.0.0.1:{porta}/projetos/  (cada um em /<projeto>/)", flush=True)
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        srv.server_close()


# ---------------------------------------------------------------- canvas

def _fmt_canvas(r):
    marca = {"desatualizado": " [DESATUALIZADO]"}.get(r.get("estado"), "")
    if r.get("apoioSuspeito"):
        marca += f" [APOIO SUSPEITO: {', '.join(x['id'] for x in r['apoioSuspeito'])}]"
    extra = f" [{r['estadoDeep']}]" if r.get("estadoDeep") else ""
    return f"{r['id']} (r{r['revisao']}){marca}{extra}\n    {r['titulo']}" + (f": {r['descricao']}" if r.get("descricao") else "")


def _avisos(avisos):
    return "".join(f"\n  aviso{' editorial' if a.get('nivel') == 'editorial' else ''}: {a['mensagem']} [{a['caminho']}]"
                   + (f" — {a['dica']}" if a.get("dica") else "") for a in avisos)


def cmd_canvas_criar(args, raiz, schema):
    documento = _ler_json(args.de_json)
    r = servico.canvas_criar(raiz, schema, {"documento": documento, "id": args.id, "fontes": args.fonte, "nos": _lista(args.no),
                                            "por": _por(args), "nota": args.nota, "segredo_confirmado": args.segredo_confirmado})
    doc, avisos = r["canvas"], r["avisos"]
    _imprimir(args, {"canvas": doc, "avisos": avisos},
              f"canvas criado: {doc['id']} (revisão {doc['revisao']}){_avisos(avisos)}")


def cmd_canvas_atualizar(args, raiz, schema):
    patch = _ler_json(args.de_json) if args.de_json else {}
    r = servico.canvas_atualizar(raiz, schema, {"id": args.id, "patch": patch, "revisao": args.revisao, "por": _por(args),
                                                "nota": args.nota, "revisar": args.revisar,
                                                "segredo_confirmado": args.segredo_confirmado})
    doc, avisos, mudou = r["canvas"], r["avisos"], r["mudou"]
    texto = (f"canvas atualizado: {doc['id']} (revisão {doc['revisao']})" if mudou
             else f"nada mudou em {doc['id']} (revisão {doc['revisao']})")
    _imprimir(args, {"canvas": doc, "avisos": avisos, "mudou": mudou}, texto + _avisos(avisos))


def cmd_canvas_diff(args, raiz, schema):
    p = {"id": args.id}
    if args.de is not None:
        p["de"] = args.de
    if args.para is not None:
        p["para"] = args.para
    r = servico.canvas_diff(raiz, p)
    linhas = [f"de r{r['de']['revisao']} para r{r['para']['revisao']}"
              + (f" ({r['para']['por']} mexeu)" if r["para"]["por"] else "")]
    linhas += [f"  {x}" for x in r["resumo"]] or ["  nada mudou"]
    for item in r["blocos"]:
        linhas += _fmt_diff_item("bloco", item)
    for secao in r["secoes"]:
        linhas += _fmt_diff_item("seção", secao)
        for item in secao.get("blocos", []):
            linhas += _fmt_diff_item("  bloco", item)
    _imprimir(args, r, "\n".join(linhas))


def _fmt_diff_item(rotulo, item):
    base = f"  {rotulo} {item['id']}: {item['estado']}"
    if item.get("movido") or item.get("movida"):
        base += f" (posição {item.get('movido') or item.get('movida')})"
    saida = [base]
    for c in item.get("campos", []):
        linha = f"    {c['campo']}: {json.dumps(c['de'], ensure_ascii=False)[:80]} → {json.dumps(c['para'], ensure_ascii=False)[:80]}"
        palavras = " ".join(("+" if w["op"] == "+" else "−") + w["texto"] for w in c.get("palavras", []))
        saida.append(linha + (("  [" + palavras[:120] + "]") if palavras else ""))
    return saida


def cmd_canvas_mostrar(args, raiz, schema):
    p = {"id": args.id}
    if args.secao:
        p["secao"] = args.secao
    doc = servico.canvas_obter(raiz, p)
    if args.secao:
        linhas = [f"{doc['id']}  revisão {doc['revisao']}  estado={doc.get('estado', 'atual')}  {doc['titulo']}"]
        for s in doc["secoes"]:
            linhas.append(f"  {s['id']}  {s['titulo']}" + (f": {s['lead']}" if s.get("lead") else ""))
    else:
        linhas = [f"{doc['id']}  revisão {doc['revisao']}  estado={doc.get('estado', 'atual')}  "
                  f"atualizado {doc['atualizadoEm']} por {doc['atualizadoPor']}", f"  {doc['titulo']}"]
        if doc.get("descricao"):
            linhas.append(f"  {doc['descricao']}")
        for d in doc.get("divergencias", []):
            linhas.append(f"  divergência: {d}")
        if doc.get("nos"):
            linhas.append(f"  nós: {', '.join(doc['nos'])}")
        for x in doc["apoioSuspeito"]:
            linhas.append(f"  apoio suspeito: {x['id']}" + "".join(f"\n    {d}" for d in x["divergencias"]))
        linhas.append(f"  blocos: {len(doc.get('blocos', []))}  seções: {len(doc.get('secoes', []))}")
        for h in doc.get("historico", [])[-5:]:
            linhas.append(f"  r{h['revisao']} {h['em']} {h['por']}" + (f" — {h['nota']}" if h.get("nota") else ""))
    _imprimir(args, _leitura_item(doc, args), "\n".join(linhas))


def cmd_canvas_listar(args, raiz, schema):
    res = canvas.listar(raiz, no=args.no, tags=_lista(args.tag))
    pagina, extras = _paginar(args, raiz, res, com_canvas=True)
    dados = dict(itens=_leitura_lista(pagina, args), **extras) if extras else _leitura_lista(pagina, args)
    _imprimir(args, dados, "\n".join(_fmt_canvas(r) for r in pagina) or "Nenhum canvas.")


def cmd_canvas_textos(args, raiz, schema):
    res = servico.textos_canvases(raiz)
    _imprimir(args, res, f"{len(res)} canvases; use --json para o corpus da busca (canvas/textos.json)")


def cmd_canvas_buscar(args, raiz, schema):
    res = servico.canvas_buscar(raiz, {"consulta": " ".join(args.termos), "limite": args.limite})
    _imprimir(args, res, "\n".join(_fmt_canvas(r) for r in res) or "Nenhum canvas encontrado.")


def cmd_canvas_remover(args, raiz, schema):
    doc = canvas.remover(raiz, args.id, args.revisao, por=_por(args))
    _imprimir(args, {"removido": doc["id"], "revisao": doc["revisao"]}, f"canvas removido: {doc['id']}")


def cmd_canvas_validar(args, raiz, schema):
    if args.de_json:
        avisos = canvas.validar(raiz, schema, _ler_json(args.de_json), estrito=args.estrito)
        _imprimir(args, {"valido": True, "avisos": avisos}, "Canvas válido." + _avisos(avisos))
        return 0
    alvos = [canvas.ler(raiz, args.id)] if args.id else canvas.todos(raiz)
    resultados, falhas = [], 0
    for doc in alvos:
        try:
            avisos = canvas.validar(raiz, schema, {k: v for k, v in doc.items() if k not in canvas.CAMPOS_SISTEMA},
                                    estrito=args.estrito, cid=doc.get("id"))
            resultados.append({"id": doc["id"], "valido": True, "avisos": avisos})
        except ErroKG as e:
            falhas += 1
            resultados.append({"id": doc.get("id"), "valido": False,
                               "erro": e.como_dict() if hasattr(e, "como_dict") else {"mensagem": str(e)}})
    texto = "\n".join((f"{r['id']}: válido" + _avisos(r["avisos"])) if r["valido"]
                      else f"{r['id']}: ERRO {r['erro'].get('mensagem')} [{r['erro'].get('caminho', '')}]"
                      for r in resultados) or "Nenhum canvas."
    _imprimir(args, resultados, texto)
    return 1 if falhas else 0


def cmd_canvas_gerar(args, raiz, schema):
    p = _ler_json(args.de_json) if args.de_json else {}
    if not isinstance(p, dict):
        raise ErroKG("--de-json de 'gerar' deve ser um objeto com os parâmetros")
    p["gerador"] = args.gerador
    for campo, valor in (("prefixo", args.prefixo), ("profundidade", args.profundidade), ("tarefa", args.tarefa),
                         ("canvas", args.canvas), ("unidade", args.unidade), ("grafico", args.grafico),
                         ("titulo", args.titulo)):
        if valor is not None:
            p[campo] = valor
    if args.no:
        if args.gerador == "relacoes":
            if len(args.no) > 1:
                raise ErroKG("'relacoes' aceita um único --no")
            p["no"] = args.no[0]
        else:
            p["nos"] = list(args.no)
    if args.cartoes:
        p["cartoes"] = True
    res = servico.canvas_gerar(raiz, schema, p)
    linhas = [f"gerador {res['gerador']}: {len(res['blocos'])} bloco(s) — use --json para o JSON completo"]
    linhas += [f"  {b['id']} ({b['tipo']})" for b in res["blocos"]]
    _imprimir(args, res, "\n".join(linhas) + _avisos(res["avisos"]))


def cmd_canvas_deep(args, raiz, schema):
    from kglib import canvas_deep
    r = canvas_deep.relatorio(raiz, args.id)
    nome = {"rascunho": "rascunho", "revisado": "revisada", "revisao-desatualizada": "REVISÃO DESATUALIZADA"}
    linhas = [f"{r['id']} (r{r['revisao']}): {r['titulo']}  [{nome[r['estadoEfetivo']]}]", "etapas:"]
    linhas += [f"  {e['estado']:<10} {e['id']}" + "".join(f"\n             lacuna: {x}" for x in e["lacunas"]) for e in r["etapas"]]
    linhas.append("páginas:")
    for p in r["paginas"]:
        situacao = "FALTA CRIAR" if not p["existe"] else f"r{p['revisao']}" + (" desatualizada" if p["estado"] == "desatualizado" else "")
        linhas.append(f"  N{p['nivel']} {p['id']} → {p['canvas']} ({situacao}): {p['titulo']}")
    for c in r["cobertura"]:
        linhas.append(f"cobertura {c['pergunta']}: {c['destinos']} destino(s)" + (f" — lacuna: {c['lacuna']}" if c.get("lacuna") else ""))
    for q in r["perguntasSemCobertura"]:
        linhas.append(f"pergunta sem cobertura: {q}")
    for a in r["achadosAbertos"]:
        linhas.append(f"achado aberto ({a['severidade']}): {a['id']} — {a['motivo']}")
    linhas.append("alegações: " + ", ".join(f"{k} {v}" for k, v in r["alegacoesPorNatureza"].items()))
    linhas.append("pode revisar." if r["podeRevisar"] else "falta para revisar:" + "".join(f"\n  - {f}" for f in r["faltasParaRevisar"]))
    _imprimir(args, r, "\n".join(linhas))


def cmd_canvas_exportar(args, raiz, schema):
    r = servico.canvas_exportar(raiz, {"id": args.id, "formato": args.formato, "secao": args.secao, "base_url": args.base_url})
    _imprimir(args, r, r["markdown"].rstrip("\n"))


def cmd_canvas_verificar(args, raiz, schema):
    rel = canvas.verificar(raiz, ciclo.agora_dt())
    linhas = [f"desatualizado: {d['id']}" + "".join(f"\n    {x}" for x in d["divergencias"]) for d in rel["desatualizados"]]
    linhas += [f"relocalizada: {m['id']} {m['fonte']} → linhas {m['linhas']}" for m in rel["movidas"]]
    linhas += [f"indisponível (repo ausente): {i['id']} {i['fonte']}" for i in rel["indisponiveis"]]
    linhas += [f"apoio suspeito: {a['id']} → {', '.join(x['id'] for x in a['nos'])}" for a in rel["apoioSuspeito"]]
    linhas += [f"cita nó consolidado: {a['id']} → " + ", ".join(f"{x['id']} (em {x['consolidadoEm']})" for x in a["nos"])
               for a in rel["citamConsolidados"]]
    _imprimir(args, rel, "\n".join(linhas) or f"Todos os canvases estão atuais ({rel['atuais']}).")


# ---------------------------------------------------------------- tarefas

def cmd_tarefa_dossie(args, raiz, schema):
    d = servico.tarefa_dossie(raiz, {"tarefa": args.tarefa})
    reg = d["registro"] or {}
    linhas = [f"tarefa {d['tarefa']} ({reg.get('estado', 'sem registro')}): {d['total']} nós, {d['totalFontes']} fontes"]
    for tipo, itens in d["porTipo"].items():
        linhas.append(f"{tipo} ({len(itens)}):")
        for i in itens:
            marca = "[candidato]" if i["candidato"] else f"[mantém: {i.get('motivo')}]"
            fora = " [referenciado de fora]" if i["referenciadoDeFora"] else ""
            linhas.append(f"  {i['id']} {marca}{fora}\n      {i['titulo']}")
    linhas += [f"fora do caminho: {x['id']}" + (f" → {x['consolidadoEm']}" if x.get("consolidadoEm") else f" [{x['status']}]")
               for x in d["foraDoCaminho"]]
    linhas += [f"canvas: {c['id']} (r{c['revisao']})" + (f" cita candidatos: {', '.join(c['citaCandidatos'])}" if c["citaCandidatos"] else "")
               for c in d["canvases"]]
    linhas += [f"outro canvas cita candidatos: {c['id']} → {', '.join(c['citaCandidatos'])}" for c in d["outrosCanvasesQueCitamCandidatos"]]
    linhas.append(f"candidatos a absorver: {len(d['candidatos'])} (use --json para o dossiê completo)")
    _imprimir(args, d, "\n".join(linhas))


def cmd_tarefa_relatorio(args, raiz, schema):
    r = servico.tarefa_relatorio(raiz, {"tarefa": args.tarefa, "base_url": args.base_url})
    if args.json:
        _imprimir(args, r, r["markdown"])
    else:
        sys.stdout.write(r["markdown"])


def cmd_tarefa_vincular(args, raiz, schema):
    r = servico.tarefa_vincular(raiz, schema, {
        "tarefa": args.tarefa, "nos": args.no, "canvases": args.canvas, "specs": args.spec,
        "remover": {"nos": args.sem_no, "canvases": args.sem_canvas, "specs": args.sem_spec},
        "simular": args.simular, "por": _por(args), "nota": args.nota, "segredo_confirmado": args.segredo_confirmado})
    if r.get("simulado"):
        pl = r["plano"]
        texto = (f"tarefa {r['tarefa']} (simulação: nada foi gravado)\n"
                 f"  nós: +{len(pl['nos'])} -{len(pl['removerNos'])}  canvases: +{len(r['canvases']['vincular'])} "
                 f"-{len(r['canvases']['desvincular'])}  specs: +{len(pl['specs'])} -{len(pl['removerSpecs'])}")
    else:
        linhas = [f"tarefa {r['tarefa']}"]
        for rot, chave, add, rem in (("nós", "nos", "vinculados", "desvinculados"),
                                     ("canvases", "canvases", "vinculados", "desvinculados"),
                                     ("specs", "specs", "vinculadas", "desvinculadas")):
            linhas += [f"  + {rot[:-1] if rot != 'nós' else 'nó'} {x}" for x in r[chave][add]]
            linhas += [f"  - {rot[:-1] if rot != 'nós' else 'nó'} {x}" for x in r[chave][rem]]
        linhas.append(f"  specs vinculadas: {', '.join(r['specs']['atuais']) or 'nenhuma'}")
        linhas += [f"  aviso: {a}" for a in r.get("avisos", [])]
        texto = "\n".join(linhas)
    _imprimir(args, r, texto)


def cmd_tarefa_encerrar(args, raiz, schema):
    pedido = _ler_json(args.de_json) if args.de_json else {}
    if not isinstance(pedido, dict):
        raise ErroKG("--de-json de 'tarefa encerrar' deve ser um objeto {sinteses, absorver}")
    r = servico.tarefa_encerrar(raiz, schema, {"tarefa": args.tarefa, "sinteses": pedido.get("sinteses"),
                                               "absorver": pedido.get("absorver"), "simular": args.simular,
                                               "por": _por(args), "nota": args.nota or pedido.get("nota"),
                                               "segredo_confirmado": args.segredo_confirmado})
    linhas = [f"tarefa {r['tarefa']}: {r['registro']['estado']}" + (" (simulação: nada foi gravado)" if r["simulado"] else "")]
    linhas += [f"  síntese {'criada' if s['criada'] else 'mantida'}: {s['id']} ({s['fontes']} fontes, absorveu {len(s['absorveu'])}, "
               f"ligada a {len(s['ligadaA'])})" for s in r["sinteses"]]
    linhas.append(f"  absorvidos: {len(r['absorvidos'])}  arestas redirecionadas: {len(r['arestasRedirecionadas'])}  "
                  f"suspeitas transferidas: {len(r['suspeitasTransferidas'])}")
    linhas += [f"  aviso: {a}" for a in r["avisos"]]
    _imprimir(args, r, "\n".join(linhas))

# ---------------------------------------------------------------- UI (ciclo GLM → Muse)

def cmd_ui_detectar(args, raiz, schema):
    vis = ui_ciclo.e_visual(args.texto or "", (args.arquivo or []))
    _imprimir(args, {"visual": vis}, "visual: sim (auditoria de UI obrigatória)" if vis
              else "visual: não (fluxo normal, sem auditoria)")


def cmd_ui_abrir(args, raiz, schema):
    estado = ui_ciclo.abrir(args.tarefa, args.requisitos or "", args.referencia, args.arquivo,
                            args.max_ciclos, _por(args))
    _imprimir(args, estado, f"ciclo aberto: {estado['tarefa']} (implemente, capture, envie ao auditor)")


def cmd_ui_auditar(args, raiz, schema):
    relatorio = _ler_json(args.de_json)
    estado = ui_ciclo.registrar_auditoria(args.tarefa, relatorio, _por(args))
    _imprimir(args, estado, f"auditoria registrada: ciclo {estado['auditorias'][-1]['ciclo']} → {estado['status']}")


def cmd_ui_testes(args, raiz, schema):
    estado = ui_ciclo.registrar_testes(args.tarefa, args.resultado == "ok")
    _imprimir(args, estado, f"testes: {'ok' if estado['testes_ok'] else 'falha'}")


def cmd_ui_fechar(args, raiz, schema):
    ok, motivo = ui_ciclo.pode_fechar(args.tarefa)
    _imprimir(args, {"pode_fechar": ok, "motivo": motivo}, motivo)
    return 0 if ok else 1


def cmd_ui_mostrar(args, raiz, schema):
    estado = ui_ciclo.carregar(args.tarefa)
    linhas = [f"{estado['tarefa']}: {estado['status']} (ciclo {estado['ciclo']}/{estado['max_ciclos']}, "
              f"testes={'ok' if estado['testes_ok'] else 'pendentes'})"]
    for a in estado["auditorias"]:
        linhas.append(f"  ciclo {a['ciclo']}: {a['veredito']} — {a['resumo'] or '(sem resumo)'} "
                      f"({len(a['screenshots'])} screenshots, {len(a['achados'])} achados)")
    _imprimir(args, estado, "\n".join(linhas))


def cmd_ui_resumo(args, raiz, schema):
    res = ui_ciclo.resumo_para_kg(args.tarefa)
    linhas = [f"{res['tarefa']}: {res['status']} após {res['ciclos']} ciclo(s)"] + res["problemas"] + res["correcoes"]
    _imprimir(args, res, "\n".join(linhas))


# ---------------------------------------------------------------- agentes (MCP, instalação)

def cmd_mcp(args, raiz, schema):
    from kglib import mcp
    return mcp.servir()


def cmd_instalar(args, raiz, schema):
    from kglib import instalacao
    r = instalacao.instalar(_lista(args.alvos), args.projeto, args.forcar, args.simular, args.dados)
    _imprimir(args, r, "\n".join(r["log"]))


def cmd_desinstalar(args, raiz, schema):
    from kglib import instalacao
    r = instalacao.desinstalar(_lista(args.alvos), args.projeto, args.simular)
    _imprimir(args, r, "\n".join(r["log"]))


def cmd_hook(args, raiz, schema):
    """Ponto de entrada dos hooks dos hosts (spec protocolo-agentes). Falha silenciosa: nunca derruba a sessão."""
    import json
    from kglib import hooks

    entrada = {}
    try:
        bruto = sys.stdin.read()
        entrada = json.loads(bruto) if bruto.strip() else {}
    except ValueError:
        pass
    saida = hooks.processar(args.host, args.evento, entrada if isinstance(entrada, dict) else {}, raiz)
    if saida:
        print(saida)
    return 0


def cmd_nada_a_registrar(args, raiz, schema):
    from kglib import armazenamento, hooks

    registro = hooks.nucleo.nada_a_registrar(armazenamento.dir_conhecimento(raiz), args.motivo,
                                              host=args.host, sessao=args.sessao)
    _imprimir(args, registro, f"declarado por {registro['autor']}: {registro['motivo']}")
    return 0


def cmd_doutor(args, raiz, schema):
    from kglib import instalacao
    from kglib import extracao
    r = instalacao.doutor(args.projeto)
    r["extracao"] = extracao.situacao(raiz)
    from kglib import semantica
    r["semantica"] = semantica.situacao()
    linhas = [f"kg mcp responde: {'sim' if r['mcpResponde'] else 'NÃO'}",
              "semântica: " + r["semantica"]["camada"]
              + (f"  provedor: {r['semantica']['provedor']}" if r["semantica"]["provedor"] else "")
              + f"  cache: {r['semantica']['cache']} vetores"]
    for a in r["alvos"]:
        hk = a["hooks"]
        extra = "".join(f"\n     hooks: {hk['estado']}"
                        + (f" (responde={'sim' if hk.get('responde') else 'NÃO'})" if "responde" in hk else "")
                        + (f"\n     hooks: sobre arquivo responde={'sim' if hk['sobreArquivoResponde'] else 'NÃO'}"
                           if "sobreArquivoResponde" in hk else "")
                        + (f" (plugin {hk['versaoPlugin']})" if hk.get("versaoPlugin") else "")
                        + (f"\n     hooks: faltam: {', '.join(hk['faltando'])}" if hk.get("faltando") else "")
                        + (f"\n     hooks: {hk['dica']}" if hk.get("dica") else ""))
        linhas.append(f"{'ok ' if a['ok'] else 'ERRO'} {a['alvo']:<9} detectado={'sim' if a['detectado'] else 'não'} "
                      f"mcp={a['mcp']} skill={a['skill']}  ({a['config']})" + extra
                      + "".join(f"\n     {d}" for d in a["dicas"]))
    if r["extracao"]["aviso"]:
        linhas.append(f"aviso: {r['extracao']['aviso']}")
    _imprimir(args, r, "\n".join(linhas))
    return 1 if r["problemas"] else 0


def cmd_projetos(args, raiz, schema):
    """kg projetos [criar <nome> | raiz <nome> <dir>]: projetos em data/<projeto> e a raiz das fontes de cada um."""
    acao = getattr(args, "acao_projetos", None) or "listar"
    if acao == "criar":
        d = armazenamento.criar_projeto(args.nome, args.raiz)
        r = {"criado": args.nome, "dados": str(d), "raiz": armazenamento.raizes_registradas().get(args.nome)}
        r["raiz"] = str(r["raiz"]) if r["raiz"] else None
        return _imprimir(args, r, f"criado: {args.nome} em {d}" + (f" (raiz {r['raiz']})" if r["raiz"] else ""))
    if acao == "raiz":
        caminho = armazenamento.registrar_raiz(args.nome, args.dir)
        return _imprimir(args, {"projeto": args.nome, "raiz": str(caminho)}, f"{args.nome}: raiz {caminho}")
    raizes = armazenamento.raizes_registradas()
    padrao = armazenamento.nome_projeto(raiz)
    itens = [{"projeto": n, "raiz": str(raizes[n]) if n in raizes else None, "padrao": n == padrao}
             for n in armazenamento.listar_projetos()]
    linhas = [f"{'*' if i['padrao'] else ' '} {i['projeto']:<20} {i['raiz'] or '(raiz não registrada)'}" for i in itens]
    if padrao not in {i["projeto"] for i in itens}:
        linhas.append(f"padrão deste diretório: {padrao} (inexistente; crie com 'kg projetos criar {padrao} --raiz .')")
    return _imprimir(args, {"padrao": padrao, "projetos": itens}, "\n".join(linhas))


SEM_PROJETO = ("mcp", "instalar", "desinstalar", "doutor", "hook", "sobre", "servir", "config", "projetos")


# ---------------------------------------------------------------- argparse

def construir_parser():
    p = argparse.ArgumentParser(prog="kg.py", description=__doc__,
                                formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="comando", required=True, metavar="<comando>")

    def novo(nome, func, ajuda, json_flag=True):
        sp = sub.add_parser(nome, help=ajuda, description=ajuda)
        sp.set_defaults(func=func)
        if json_flag:
            sp.add_argument("--json", action="store_true", help="saída JSON (para agentes)")
        return sp

    def filtros(sp, status=True):
        sp.add_argument("--tipo", action="append", help="filtra por tipo (repetível ou separado por vírgula)")
        sp.add_argument("--tag", action="append", help="filtra por tag")
        sp.add_argument("--tarefa", help="filtra pela tarefa (tag tarefa-<id>)")
        sp.add_argument("--repo", action="append", help="filtra por repo das fontes")
        sp.add_argument("--dominio", action="append",
                        help=f"filtra por domínio do schema ('{modelo.SEM_DOMINIO}' = nós sem domínio)")
        if status:
            sp.add_argument("--status", action="append", help="ativo, vencido, suspeito, obsoleto")
            sp.add_argument("--incluir-obsoletos", action="store_true")

    def autor(sp):
        sp.add_argument("--por", help="agente que escreve (padrão: $KG_AGENTE; sem os dois, a escrita falha com AUTORIA_AUSENTE)")

    def autoria(sp):
        sp.add_argument("--nota", help="nota curta registrada no histórico")
        autor(sp)

    def filtro_por(sp):
        sp.add_argument("--por", action="append", help="só itens escritos (criados, atualizados ou revalidados) por este agente")

    def leitura(sp, item=False):
        """Leitura econômica (spec 'respostas enxutas'): projeção, compacto, etag e truncamento; valem com --json."""
        sp.add_argument("--campos", action="append", help="só esses campos de topo, mais o id (com --json)")
        sp.add_argument("--formato", choices=["completo", "compacto"],
                        help="compacto omite histórico e volumes de sistema (com --json)")
        sp.add_argument("--max-caracteres", type=int, help="corta detalhes e textos de blocos acima de N (com --json)")
        if item:
            sp.add_argument("--se-diferente-de", help="etag já lido: devolve só {inalterado, etag} se nada mudou (com --json)")

    def paginacao(sp):
        sp.add_argument("--limite", type=int, help="tamanho da página")
        sp.add_argument("--cursor", help="proximoCursor da página anterior, para continuar (com --json)")

    sp = novo("hook", cmd_hook, "evento de sessão dos hosts (stdin JSON; chamado pelos hooks e pelo plugin)",
              json_flag=False)
    sp.add_argument("evento", choices=["inicio", "editou", "parada", "compactar"])
    sp.add_argument("--host", required=True, choices=["claude", "codex", "opencode"])

    sp = novo("nada-a-registrar", cmd_nada_a_registrar, "declara o fim de uma sessão sem conhecimento novo (satisfaz a cobrança)")
    sp.add_argument("--motivo", required=True, help="por quê (obrigatório, até 280 caracteres)")
    sp.add_argument("--host", help="host da sessão (claude, codex, opencode)")
    sp.add_argument("--sessao", help="id da sessão no host")

    sp = novo("semantica", cmd_semantica, "camada semântica da busca: aquece o cache de embeddings e mostra a situação")
    sp.add_argument("acao", choices=["aquecer", "situacao"], help="aquecer: pré-calcula os vetores dos documentos")
    sp = novo("buscar", cmd_buscar, "busca unificada em nós e canvases (relevância, plural, prefixo, erro de digitação)")
    sp.add_argument("termos", nargs="*")
    sp.add_argument("--modo", choices=["lexico", "hibrido", "auto"],
                    help="auto acrescenta a camada semântica quando a busca léxica é parcial (padrão: lexico)")
    sp.add_argument("--limite", type=int, default=20)
    sp.add_argument("--natureza", action="append", choices=["no", "canvas"], help="restringe a nós ou a canvases")
    filtros(sp)
    filtro_por(sp)
    leitura(sp)
    sp.add_argument("--cursor", help="proximoCursor da página anterior, para continuar (com --json)")

    sp = novo("contexto", cmd_contexto, "briefing da tarefa em uma chamada: nós, relações, seções, atenção e lacunas, dentro de um orçamento")
    sp.add_argument("termos", nargs="*", help="texto da tarefa (consulta)")
    sp.add_argument("--consulta", help="alternativa aos termos posicionais")
    sp.add_argument("--arquivo", action="append", help="arquivo que vai tocar (repo/caminho ou relativo ao workspace; repetível)")
    sp.add_argument("--tarefa", help="id da tarefa (nós com a tag tarefa-<id>)")
    sp.add_argument("--orcamento", type=int, help="tokens estimados (caracteres/4): 500 a 20000, padrão 3000")

    sp = novo("sobre", cmd_sobre, "consulta o conhecimento que cita um arquivo ou diretório")
    sp.add_argument("caminho", nargs="?", help="repo/caminho ou relativo ao workspace")
    sp.add_argument("--linhas", help="intervalo para priorizar fontes (N ou N-M)")
    sp.add_argument("--hook", action="store_true", help="lê evento Claude Code do stdin e injeta contexto sem bloquear")

    sp = novo("mostrar", cmd_mostrar, "mostra um nó ou aresta completo, com relações")
    sp.add_argument("id")
    leitura(sp, item=True)
    sp = novo("util", cmd_util, "avalia a utilidade de um item sem alterá-lo")
    sp.add_argument("id")
    sp.add_argument("avaliacao", choices=["util", "inutil", "enganoso"])
    sp.add_argument("--motivo", required=True, help="motivo, até 280 caracteres")
    autor(sp)

    sp = novo("vizinhos", cmd_vizinhos, "navega pela vizinhança de um nó")
    sp.add_argument("id")
    sp.add_argument("--profundidade", type=int, default=1)
    sp.add_argument("--relacao", action="append", help="filtra por tipo de relação")
    sp.add_argument("--proximidade-min", type=float, default=0.0)
    sp.add_argument("--incluir-obsoletos", action="store_true")
    leitura(sp)
    paginacao(sp)

    for nome, func, ajuda in (("adicionar-no", cmd_adicionar_no, "cria um nó"),
                              ("atualizar-no", cmd_atualizar_no, "atualiza um nó (conta como revalidação 'alterado')")):
        sp = novo(nome, func, ajuda)
        if nome == "atualizar-no":
            sp.add_argument("id")
            sp.add_argument("--remover-tag", action="append")
            sp.add_argument("--remover-apelido", action="append", help="remove um apelido (não revalida)")
            sp.add_argument("--sem-dominio", action="store_true",
                            help="remove o domínio do nó e grava a escolha: a inferência não o classifica depois (não revalida)")
            sp.add_argument("--distinto-de", action="append",
                            help="id de nó apontado como possível duplicata que é outro fato (repetível; exige --nota; "
                                 "grava nos dois nós, não revalida)")
            sp.add_argument("--remover-fonte", action="append",
                            help="remove uma fonte pela referência (mesmo formato de --fonte; linhas ignoradas)")
            autoria(sp)
        else:
            sp.add_argument("--tipo")
            sp.add_argument("--id", help="padrão: <tipo>:<slug do título>")
            sp.add_argument("--sem-dominio", action="store_true",
                            help="escolha explícita de não ter domínio: a inferência nunca classifica este nó")
            sp.add_argument("--distinto-de", action="append",
                            help="id de nó parecido que é outro fato (repetível; exige --nota): ignora a recusa "
                                 "NO_PROVAVEL_DUPLICADO para ele e grava a distinção nos dois nós")
            autoria(sp)
        sp.add_argument("--titulo")
        sp.add_argument("--resumo", help="até 280 caracteres, autossuficiente")
        sp.add_argument("--detalhes", help="Markdown")
        sp.add_argument("--detalhes-arquivo", help="lê detalhes de um arquivo ('-' = stdin)")
        sp.add_argument("--tag", action="append")
        sp.add_argument("--apelido", action="append",
                        help="nome alternativo buscável com peso de título: sinônimo, sigla, outro idioma (não revalida)")
        sp.add_argument("--tarefa", help="tarefa em andamento: marca o nó com a tag tarefa-<id>")
        sp.add_argument("--dominio", help="id do vocabulário 'dominios' do schema.json dos dados (não revalida)")
        sp.add_argument("--fonte", action="append",
                        help="codigo:<repo>:<caminho>[:N-M] | doc:<caminho|url>[:N-M] | pesquisa:<url|ref> | conversa:<ref>")
        sp.add_argument("--de-json", help="arquivo JSON com os campos ('-' = stdin)")
        sp.add_argument("--segredo-confirmado", action="store_true", help=SEGREDO_AJUDA)

    sp = novo("ligar", cmd_ligar, "cria ou atualiza uma aresta descrita")
    sp.add_argument("origem")
    sp.add_argument("tipo")
    sp.add_argument("destino")
    sp.add_argument("--descricao", required=True, help="por que e como os nós se relacionam")
    sp.add_argument("--proximidade", type=float, help="0 a 1 (padrão 0.5)")
    sp.add_argument("--fonte", action="append")
    sp.add_argument("--segredo-confirmado", action="store_true", help=SEGREDO_AJUDA)
    autoria(sp)

    sp = novo("retipar", cmd_retipar, "troca o tipo de uma aresta preservando descrição, fontes e histórico")
    sp.add_argument("id", help="id da aresta: <origem>|<tipo>|<destino>")
    sp.add_argument("--tipo", required=True, help="novo tipo de relação")
    autoria(sp)

    sp = novo("revalidar", cmd_revalidar, "registra uma revalidação e aplica a consolidação")
    sp.add_argument("id")
    sp.add_argument("--resultado", required=True, choices=ciclo.RESULTADOS)
    autoria(sp)

    sp = novo("pendentes", cmd_pendentes, "fila de revisão priorizada (suspeitos, depois mais atrasados)")
    sp.add_argument("--janela-dias", type=int, default=0, help="inclui o que vence nos próximos N dias")
    sp.add_argument("--limite", type=int)
    filtros(sp, status=False)
    filtro_por(sp)
    leitura(sp)
    sp.add_argument("--cursor", help="proximoCursor da página anterior, para continuar (com --json)")

    sp = novo("sessao", cmd_sessao, "auditoria: o que uma sessão criou, atualizou ou revalidou (nós, arestas, canvases)")
    sp.add_argument("id", help="id da sessão (ex.: s-7f3a91bc; veja 'sessao' em origem/historico)")

    sp = novo("mudancas", cmd_mudancas, "o que mudou num período (diário de escritas): eventos e resumo")
    sp.add_argument("--desde", default="7d", help="duração (24h, 7d, 2w) ou data ISO (padrão 7d)")
    sp.add_argument("--ate", help="data ISO (data sem hora vale até o fim do dia) ou duração")
    sp.add_argument("--dominio", action="append", help=f"filtra por domínio ('{modelo.SEM_DOMINIO}' = sem domínio)")
    sp.add_argument("--tarefa", action="append", help="filtra pela tarefa registrada no evento")
    sp.add_argument("--por", action="append", help="filtra pelo autor")
    sp.add_argument("--natureza", action="append", choices=["no", "aresta", "canvas"])
    sp.add_argument("--operacao", action="append", choices=diario.OPERACOES)

    novo("verificar-fontes", cmd_verificar_fontes, "marca como suspeito o que tem fonte alterada")
    sp = novo("manutencao", cmd_manutencao, "persiste vencidos, verifica fontes e valida")
    sp.add_argument("--inferir-dominios", action="store_true",
                    help="só infere e aplica o domínio dos nós sem domínio (relata classificados e semClassificacao)")
    sp.add_argument("--por", help="quem registra a inferência (padrão: $KG_AGENTE ou 'kg-manutencao')")
    sp.add_argument("--duplicatas", action="store_true", help="lista os pares prováveis de nós duplicados (do mais similar)")
    sp.add_argument("--sinonimos", action="store_true",
                    help="propõe grupos minerados dos apelidos (leitura: nada é aplicado)")
    sp.add_argument("--limiar", type=float, help="similaridade mínima dos pares (padrão 0.75)")

    sp = novo("fundir", cmd_fundir, "funde um nó duplicado (absorver) em outro (manter): move arestas, mescla fontes, "
                                    "tags e apelidos e marca o absorvido como obsoleto com fundidoEm")
    sp.add_argument("manter", help="nó que fica")
    sp.add_argument("absorver", help="nó duplicado, que fica obsoleto apontando o mantido")
    autoria(sp)
    sp = novo("sinonimos", cmd_sinonimos, "sinônimos do projeto: grupos que a busca expande (mantidos por agentes)")
    sp.add_argument("acao", choices=["listar", "adicionar", "remover"])
    sp.add_argument("grupo", nargs="*", help="termos do grupo (adicionar: 2 a 12; remover: um termo acha o grupo)")
    sp = novo("medir", cmd_medir, "registra uma medição num nó (métrica do catálogo, idempotente, sem revalidar)")
    sp.add_argument("no", help="nó portador da medição")
    sp.add_argument("--metrica", required=True, help="id de métrica do catálogo (kg metricas listar)")
    sp.add_argument("--valor", required=True, type=float, help="número medido")
    sp.add_argument("--em", required=True, help="data ISO da medição (ex.: 2026-11-19)")
    sp.add_argument("--ambiente", required=True, help="onde mediu (ex.: ci, local)")
    sp.add_argument("--fonte", required=True, help="fonte da medição (codigo:... | doc:... | pesquisa:... | conversa:...)")
    sp.add_argument("--alvo", help="nó medido (padrão: o próprio nó portador)")
    sp.add_argument("--condicao", action="append", help="condição chave=valor (repetível; entra na chave de idempotência)")
    autoria(sp)
    sp = novo("metricas", cmd_metricas, "catálogo de métricas (medições só aceitam métrica daqui)")
    sp.add_argument("acao", choices=["listar", "adicionar"])
    sp.add_argument("id", nargs="?", help="id kebab-case da métrica (adicionar)")
    sp.add_argument("--nome", help="nome legível (adicionar)")
    sp.add_argument("--unidade", help="unidade de todas as medições da métrica (adicionar)")
    sp.add_argument("--sentido", choices=["menor-melhor", "maior-melhor"], help="qual valor é o melhor (adicionar)")
    sp = novo("medicoes", cmd_medicoes, "consulta séries de medições: último valor, variação e melhor por alvo")
    sp.add_argument("metrica", help="id de métrica (obrigatório)")
    sp.add_argument("--alvo", action="append", help="só estes alvos (repetível)")
    sp.add_argument("--ambiente", action="append", help="só estes ambientes (repetível)")
    sp.add_argument("--condicao", action="append", help="condição chave=valor exigida (repetível)")
    sp.add_argument("--tarefa", help="só medições em nós da tarefa (tag tarefa-<id>)")
    sp.add_argument("--desde", help="data ISO inicial (inclusive)")
    sp.add_argument("--ate", help="data ISO final (inclusive)")
    sp.add_argument("--incluir-obsoletos", action="store_true", help="inclui medições de nós obsoletos")
    leitura(sp)
    sp = novo("registrar", cmd_registrar, "lote atômico de escritas (criar_no, atualizar_no, ligar, revalidar): valida "
                                        "tudo e grava tudo ou nada")
    sp.add_argument("--de-json", required=True, help="caminho do lote JSON ('-' = stdin)")
    sp.add_argument("--simular", action="store_true", help="valida e devolve a resposta sem gravar")
    autoria(sp)
    novo("saude", cmd_saude, "relatório de saúde do grafo")
    novo("validar", cmd_validar, "valida a integridade (sai com 1 em erro)")
    autor(novo("semear", cmd_semear, "cria nós-âncora de serviços e da documentação (idempotente)"))
    sp = novo("extrair", cmd_extrair, "extrai endpoints, tabelas e eventos do código para o grafo (idempotente; "
                                     "configurado em 'extracao' no schema.json dos dados)")
    sp.add_argument("--repo", action="append", help="só estes repositórios de extracao.repos (repetível)")
    sp.add_argument("--simular", action="store_true", help="devolve o relatório sem gravar (não exige autor)")
    autor(sp)
    sp = novo("servir", cmd_servir, "serve o visualizador (somente leitura), por padrão em 0.0.0.0", json_flag=False)
    sp.add_argument("--porta", type=int, default=8765)
    sp.add_argument("--host", default="0.0.0.0", help="interface de escuta (padrão 0.0.0.0; use 127.0.0.1 para só local)")

    novo("mcp", cmd_mcp, "servidor MCP por stdio (para Claude Code, Codex, Cursor e OpenCode)", json_flag=False)
    sp = novo("projetos", cmd_projetos, "projetos em data/<projeto>: lista, cria e registra a raiz das fontes")
    psub = sp.add_subparsers(dest="acao_projetos", metavar="<ação>")
    t = psub.add_parser("criar", help="cria data/<nome> com schema padrão (e registra a raiz, se informada)")
    t.add_argument("nome")
    t.add_argument("--raiz", help="diretório das fontes do projeto nesta máquina")
    t.add_argument("--json", action="store_true", help="saída JSON (para agentes)")
    t = psub.add_parser("raiz", help="registra a raiz das fontes do projeto (data/<nome>/.raiz, fora do git)")
    t.add_argument("nome")
    t.add_argument("dir")
    t.add_argument("--json", action="store_true", help="saída JSON (para agentes)")
    for nome, func, ajuda in (("instalar", cmd_instalar, "registra o MCP e a skill nos agentes (com backup)"),
                              ("desinstalar", cmd_desinstalar, "remove só o que 'kg instalar' gerencia"),
                              ("doutor", cmd_doutor, "diagnóstico da integração por agente")):
        sp = novo(nome, func, ajuda)
        if nome != "doutor":
            sp.add_argument("--alvos", action="append", help="claude, codex, cursor, opencode (padrão: os detectados)")
            sp.add_argument("--simular", action="store_true", help="mostra o que faria, sem escrever")
        if nome == "instalar":
            sp.add_argument("--forcar", action="store_true", help="substitui entradas 'kg' criadas pelo usuário")
            sp.add_argument("--dados", help="projeto em data/<projeto> usado pelo MCP (padrão: nome do diretório onde o agente roda)")
        sp.add_argument("--projeto", help="Claude Code: usa <dir>/.mcp.json em vez da configuração do usuário")

    sp = sub.add_parser("tarefa", help="tarefas: dossiê e encerramento com consolidação",
                        description="Tarefas (tag tarefa-<id>): dossiê do que a tarefa produziu e encerramento com sínteses.")
    tsub = sp.add_subparsers(dest="acao_tarefa", required=True, metavar="<ação>")
    t = tsub.add_parser("dossie", help="material para consolidar a tarefa (só leitura)",
                        description="Nós da tarefa por tipo, candidatos a absorção, canvases e fontes reunidas (só leitura).")
    t.set_defaults(func=cmd_tarefa_dossie)
    t.add_argument("tarefa", help="id da tarefa (ex.: ie-582)")
    t.add_argument("--json", action="store_true", help="saída JSON (para agentes)")
    t = tsub.add_parser("encerrar", help="encerra a tarefa: cria as sínteses e absorve os nós pedidos (atômico)",
                        description="Encerra a tarefa numa escrita atômica: cria as sínteses com as fontes dos absorvidos, "
                                    "redireciona as arestas, marca os absorvidos como obsoletos (consolidadoEm) e registra a tarefa.")
    t.set_defaults(func=cmd_tarefa_encerrar)
    t.add_argument("tarefa", help="id da tarefa (ex.: ie-582)")
    t.add_argument("--de-json", help="arquivo ('-' = stdin) com {\"sinteses\": [{tipo, titulo, resumo, detalhes, fontes}], "
                                     "\"absorver\": [ids ou {id, sintese}]}; sem ele, encerra sem consolidar")
    t.add_argument("--simular", action="store_true", help="devolve o relatório sem gravar (não exige autor)")
    t.add_argument("--segredo-confirmado", action="store_true", help=SEGREDO_AJUDA)
    t.add_argument("--json", action="store_true", help="saída JSON (para agentes)")
    autoria(t)
    t = tsub.add_parser("vincular", help="liga/desliga N nós, N canvases e N specs à tarefa",
                        description="Nós e canvases recebem (ou perdem) a tag tarefa-<id>; specs vigentes ficam no "
                                    "registro da tarefa. Valida tudo antes de gravar; idempotente.")
    t.set_defaults(func=cmd_tarefa_vincular)
    t.add_argument("tarefa", help="id da tarefa (ex.: ie-582)")
    t.add_argument("--no", action="append", help="id de nó a vincular (repita ou separe por vírgula)")
    t.add_argument("--canvas", action="append", help="id de canvas a vincular")
    t.add_argument("--spec", action="append", help="capacidade vigente a vincular (ex.: grafo-conhecimento/modelo)")
    t.add_argument("--sem-no", action="append", help="id de nó a desvincular")
    t.add_argument("--sem-canvas", action="append", help="id de canvas a desvincular")
    t.add_argument("--sem-spec", action="append", help="capacidade a desvincular")
    t.add_argument("--simular", action="store_true", help="mostra o plano sem gravar")
    t.add_argument("--segredo-confirmado", action="store_true", help=SEGREDO_AJUDA)
    t.add_argument("--json", action="store_true", help="saída JSON (para agentes)")
    autoria(t)
    t = tsub.add_parser("relatorio", help="gera Markdown pronto para PR/ticket (só leitura)")
    t.set_defaults(func=cmd_tarefa_relatorio)
    t.add_argument("tarefa", help="id da tarefa (ex.: ie-582)")
    t.add_argument("--base-url", help="URL base do visualizador (padrão http://127.0.0.1:8765)")
    t.add_argument("--json", action="store_true", help="saída JSON (para agentes)")

    sp = sub.add_parser("canvas", help="canvases: explicações visuais ligadas ao grafo",
                        description="Canvases: documentos semânticos (DSL JSON) que explicam algo e ficam ligados ao grafo.")
    csub = sp.add_subparsers(dest="acao_canvas", required=True, metavar="<ação>")

    def novo_c(nome, func, ajuda):
        c = csub.add_parser(nome, help=ajuda, description=ajuda)
        c.set_defaults(func=func)
        c.add_argument("--json", action="store_true", help="saída JSON (para agentes)")
        return c

    c = novo_c("criar", cmd_canvas_criar, "cria um canvas a partir de um documento JSON")
    c.add_argument("--de-json", required=True, help="arquivo com o documento ('-' = stdin)")
    c.add_argument("--id", help="padrão: slug do título")
    c.add_argument("--fonte", action="append", help="mesma notação das fontes dos nós")
    c.add_argument("--no", action="append", help="id de nó do grafo explicado pelo canvas (repetível)")
    c.add_argument("--segredo-confirmado", action="store_true", help=SEGREDO_AJUDA)
    autoria(c)
    c = novo_c("atualizar", cmd_canvas_atualizar, "aplica um patch com revisão otimista")
    c.add_argument("id")
    c.add_argument("--revisao", type=int, required=True, help="revisão esperada (a atual)")
    c.add_argument("--de-json", help="arquivo com o patch ('-' = stdin)")
    c.add_argument("--revisar", action="store_true", help="recalcula fontes e nós e volta o estado a 'atual'")
    c.add_argument("--segredo-confirmado", action="store_true", help=SEGREDO_AJUDA)
    autoria(c)
    c = novo_c("mostrar", cmd_canvas_mostrar, "mostra um canvas")
    c.add_argument("id")
    c.add_argument("--secao", action="append", help="só essas seções, na ordem do documento (repetível)")
    leitura(c, item=True)
    c = novo_c("listar", cmd_canvas_listar, "lista os canvases")
    c.add_argument("--no", help="só os que citam este nó")
    c.add_argument("--tag", action="append")
    leitura(c)
    paginacao(c)
    novo_c("textos", cmd_canvas_textos, "texto pesquisável de cada canvas (corpus da busca do visualizador)")
    c = novo_c("diff", cmd_canvas_diff, "mostra o que mudou entre duas revisões (padrão: atual vs anterior)")
    c.add_argument("id")
    c.add_argument("--de", type=int, help="revisão inicial (padrão: a anterior à atual)")
    c.add_argument("--para", type=int, help="revisão final (padrão: a atual)")
    c = novo_c("buscar", cmd_canvas_buscar, "busca nos canvases (mesmo motor de 'kg buscar')")
    c.add_argument("termos", nargs="*")
    c.add_argument("--limite", type=int, default=20)
    c = novo_c("remover", cmd_canvas_remover, "remove um canvas")
    c.add_argument("id")
    c.add_argument("--revisao", type=int, required=True)
    autor(c)
    c = novo_c("validar", cmd_canvas_validar, "valida um documento sem gravar, ou os canvases gravados")
    c.add_argument("id", nargs="?")
    c.add_argument("--de-json", help="documento a validar ('-' = stdin)")
    c.add_argument("--estrito", action="store_true", help="avisos editoriais viram erros (use antes de entregar)")
    c = novo_c("gerar", cmd_canvas_gerar, "gera blocos DSL válidos sem gravar (nos, relacoes, dados, linha-tempo-tarefa, modelo)")
    c.add_argument("gerador", choices=["nos", "relacoes", "dados", "linha-tempo-tarefa", "modelo"])
    c.add_argument("--de-json", help="parâmetros em JSON ('-' = stdin); obrigatório em 'dados' (colunas e linhas)")
    c.add_argument("--prefixo", help="prefixo dos ids (padrão: nome do gerador)")
    c.add_argument("--no", action="append", help="nós (repetível); em 'relacoes', o nó central")
    c.add_argument("--profundidade", type=int, help="relacoes: 1 ou 2 saltos")
    c.add_argument("--tarefa", help="linha-tempo-tarefa: id da tarefa (tag tarefa-<id>)")
    c.add_argument("--canvas", help="modelo: id do canvas de origem")
    c.add_argument("--unidade", help="dados: unidade dos valores")
    c.add_argument("--grafico", choices=["barras", "linhas", "nenhum"], help="dados: gráfico (padrão barras)")
    c.add_argument("--titulo", help="título dos blocos gerados")
    c.add_argument("--cartoes", action="store_true", help="nos: inclui cartões dos nós")
    c = novo_c("deep", cmd_canvas_deep, "andamento de uma coleção deep (índice + páginas N1/N2/N3)")
    c.add_argument("id")
    c = novo_c("exportar", cmd_canvas_exportar, "converte o canvas (ou uma seção) em Markdown para publicar fora do kg")
    c.add_argument("id")
    c.add_argument("--formato", choices=list(servico.FORMATOS_EXPORTACAO), default="md")
    c.add_argument("--secao", help="id da seção a exportar (padrão: o canvas inteiro)")
    c.add_argument("--base-url", help="URL do visualizador usada nos links (padrão http://127.0.0.1:8765/)")
    novo_c("verificar", cmd_canvas_verificar, "marca como desatualizado o canvas com fonte ou nó alterado")

    sp = sub.add_parser("ui", help="ciclo opcional de UI: GLM implementa, Muse audita",
                        description="Opcional: não condiciona a conclusão de tarefas. 'ui fechar' sai com 0 com auditoria aprovada e testes ok.")
    usub = sp.add_subparsers(dest="acao_ui", required=True, metavar="<ação>")

    def novo_u(nome, func, ajuda):
        u = usub.add_parser(nome, help=ajuda, description=ajuda)
        u.set_defaults(func=func)
        u.add_argument("--json", action="store_true", help="saída JSON (para agentes)")
        return u

    u = novo_u("detectar", cmd_ui_detectar, "diz se a tarefa altera apresentação visual (auditoria obrigatória ou não)")
    u.add_argument("--texto", default="", help="título/descrição da tarefa")
    u.add_argument("--arquivo", action="append", help="arquivo tocado (repetível)")
    u = novo_u("abrir", cmd_ui_abrir, "abre o ciclo de uma tarefa visual")
    u.add_argument("--tarefa", required=True)
    u.add_argument("--requisitos", default="")
    u.add_argument("--referencia", action="append", help="screenshot/referência visual (repetível)")
    u.add_argument("--arquivo", action="append", help="arquivo tocado pela tarefa (repetível)")
    u.add_argument("--max-ciclos", type=int, default=ui_ciclo.MAX_CICLOS_PADRAO)
    u = novo_u("auditar", cmd_ui_auditar, "registra o relatório do Muse (aprovado|reprovado|bloqueado)")
    u.add_argument("--tarefa", required=True)
    u.add_argument("--de-json", required=True, help="relatório do auditor ('-' = stdin)")
    u = novo_u("testes", cmd_ui_testes, "marca o resultado dos testes técnicos")
    u.add_argument("--tarefa", required=True)
    u.add_argument("--resultado", required=True, choices=["ok", "falha"])
    u = novo_u("fechar", cmd_ui_fechar, "portão: sai com 0 só com auditoria aprovada + testes ok")
    u.add_argument("--tarefa", required=True)
    u = novo_u("mostrar", cmd_ui_mostrar, "mostra o estado do ciclo")
    u.add_argument("--tarefa", required=True)
    u = novo_u("resumo", cmd_ui_resumo, "carga para persistir o resultado no grafo (nós + canvas)")
    u.add_argument("--tarefa", required=True)
    cli_normas.registrar(sub)
    return p


def main(argv=None):
    argv, comando = cli_normas.separar_comando(list(sys.argv[1:] if argv is None else argv))
    args = construir_parser().parse_args(argv)
    args.comando_executar = comando
    try:
        raiz = armazenamento.raiz_workspace()
        if args.comando in SEM_PROJETO:
            return args.func(args, raiz, None) or 0
        schema = armazenamento.carregar_schema(raiz)
        modelo.validar_schema(schema)
        return args.func(args, raiz, schema) or 0
    except ErroKG as e:
        if getattr(args, "json", False) and hasattr(e, "como_dict"):
            print(json.dumps(e.como_dict(), ensure_ascii=False), file=sys.stderr)
        else:
            print(f"erro: {e}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
