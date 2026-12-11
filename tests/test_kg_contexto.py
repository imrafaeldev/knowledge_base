"""Briefing de contexto (kg contexto / kg_contexto): ranking, orçamento, atenção, lacunas, CLI e MCP."""

import json

from kg_apoio import WorkspaceTeste

AGORA = "2026-01-01T00:00:00Z"
FUTURO = "2026-06-01T00:00:00Z"


def ciclo(status="ativo", proxima=FUTURO, divergencias=None):
    c = {"criadoEm": AGORA, "validadoEm": AGORA, "proximaRevisao": proxima, "nivel": 0, "sequenciaEstavel": 0,
         "revisoes": 0, "status": status, "historico": []}
    if divergencias:
        c["divergencias"] = divergencias
    return c


def no(nid, titulo, resumo, caminho=None, repo="wallet", tags=(), **ciclo_kw):
    tipo = nid.split(":")[0]
    n = {"id": nid, "tipo": tipo, "titulo": titulo, "resumo": resumo, "tags": list(tags), "fontes": [],
         "ciclo": ciclo(**ciclo_kw)}
    if caminho:
        n["fontes"] = [{"tipo": "codigo", "repo": repo, "caminho": caminho}]
    return n


def aresta(o, d, descricao="relacionados", prox=0.8, tipo="relacionado-a"):
    return {"id": f"{o}|{tipo}|{d}", "origem": o, "destino": d, "tipo": tipo, "descricao": descricao,
            "proximidade": prox, "fontes": [], "ciclo": ciclo()}


def canvas(cid, titulo, texto, nos=(), estado="atual"):
    return {"id": cid, "titulo": titulo, "descricao": "", "tags": [], "estado": estado, "nos": list(nos), "texto": "",
            "secoes": [{"id": "s1", "titulo": titulo, "texto": texto}]}


def grafo_base():
    return {"nos": [
        no("regra:saque-kyc", "Saque exige KYC", "Saque só com KYC aprovado.", "internal/withdraw/service.go"),
        no("regra:limite-saque", "Limite de saque diário", "Limite diário de saque por jogador.", "internal/withdraw/limite.go"),
        no("servico:wallet", "wallet", "Ledger financeiro.", "CLAUDE.md"),
        no("conceito:irmao", "Irmão do diretório", "Outra coisa qualquer em withdraw.", "internal/withdraw/outro.go"),
        no("conceito:solto", "Solto", "Sem relação nenhuma.", "internal/x/y.go"),
        no("conceito:velho", "Velho", "Substituído.", "internal/withdraw/service.go", status="obsoleto"),
    ], "arestas": [
        aresta("servico:wallet", "regra:saque-kyc", "O serviço valida o KYC antes de debitar.", 0.9),
        aresta("regra:saque-kyc", "regra:limite-saque", "Mesma validação de saque.", 0.7),
    ]}


def montar(grafo=None, canvases=None, **kw):
    from kglib import contexto

    return contexto.montar(grafo or grafo_base(), canvases=canvases, agora=_agora(), **kw)


def _agora():
    from kglib import ciclo as c

    return c.parse_data("2026-01-15T00:00:00Z")


def ids(p):
    return [n["id"] for n in p["nos"]]


class MontagemTest(WorkspaceTeste):
    def test_forma_compacta_e_consulta(self):
        p = montar(consulta="limite de saque")
        n = p["nos"][0]
        self.assertEqual(n["id"], "regra:limite-saque")
        self.assertEqual(set(n) - {"dominio"}, {"id", "tipo", "titulo", "resumo", "status", "fonte", "motivo"})
        self.assertEqual(n["fonte"], "wallet:internal/withdraw/limite.go")
        self.assertNotIn("ciclo", n)
        self.assertNotIn("detalhes", n)

    def test_arquivo_exato_pesa_mais_que_diretorio_e_vizinho_entra(self):
        p = montar(arquivos=["wallet/internal/withdraw/service.go"])
        self.assertEqual(ids(p)[0], "regra:saque-kyc")
        self.assertIn("conceito:irmao", ids(p))                      # mesmo diretório
        self.assertLess(ids(p).index("regra:saque-kyc"), ids(p).index("conceito:irmao"))
        self.assertIn("servico:wallet", ids(p))                      # vizinho direto
        self.assertNotIn("conceito:solto", ids(p))
        self.assertNotIn("conceito:velho", ids(p))                   # obsoleto fica de fora
        self.assertEqual(p["nos"][0]["motivo"], ["arquivo"])

    def test_arquivo_com_prefixo_legado_ou_relativo(self):
        a = ids(montar(arquivos=["enginex-projects/wallet/internal/withdraw/service.go"]))
        b = ids(montar(arquivos=["./wallet/internal/withdraw/service.go"]))
        self.assertEqual(a, b)
        self.assertEqual(a[0], "regra:saque-kyc")

    def test_tarefa_pontua(self):
        g = grafo_base()
        g["nos"][4]["tags"] = ["tarefa-ie-9"]
        p = montar(g, tarefa="IE-9")
        self.assertEqual(ids(p)[0], "conceito:solto")

    def test_relacoes_com_descricao(self):
        p = montar(consulta="saque kyc")
        rel = {r["id"]: r for r in p["relacoes"]}
        r = rel["servico:wallet|relacionado-a|regra:saque-kyc"]
        self.assertEqual(r["descricao"], "O serviço valida o KYC antes de debitar.")
        self.assertEqual((r["origem"], r["destino"]), ("servico:wallet", "regra:saque-kyc"))

    def test_secoes_de_canvas_com_trecho_e_link(self):
        cs = [canvas("fluxo", "Fluxo de saque", "O saque passa pela validação de KYC e depois debita o ledger.")]
        p = montar(canvases=cs, consulta="saque kyc")
        s = p["secoes"][0]
        self.assertEqual((s["canvas"], s["secao"], s["link"]), ("fluxo", "s1", "#c=fluxo&secao=s1"))
        self.assertIn("KYC", s["trecho"])

    def test_determinismo(self):
        cs = [canvas("fluxo", "Fluxo de saque", "KYC e ledger do saque.")]
        a = montar(canvases=cs, consulta="saque", arquivos=["wallet/internal/withdraw/service.go"])
        b = montar(canvases=cs, consulta="saque", arquivos=["wallet/internal/withdraw/service.go"])
        self.assertEqual(json.dumps(a, sort_keys=False), json.dumps(b, sort_keys=False))

    def test_entrada_vazia(self):
        from kglib import ErroKG, contexto

        for kw in ({}, {"consulta": "  ", "arquivos": []}, {"tarefa": ""}):
            with self.assertRaises(ErroKG) as ctx:
                montar(**kw)
            self.assertEqual(ctx.exception.como_dict()["codigo"], "CONTEXTO_ENTRADA_VAZIA")
            self.assertTrue(ctx.exception.como_dict()["dica"])

    def test_nao_altera_o_grafo(self):
        g = grafo_base()
        antes = json.dumps(g)
        montar(g, consulta="saque")
        self.assertEqual(json.dumps(g), antes)

    def test_extraidos_nao_afogam_o_pacote(self):
        from kglib import contexto

        g = grafo_base()
        for i in range(30):
            n = no(f"endpoint:saque-{i}", f"POST /saque/{i}", "Endpoint de saque extraído.",
                   "internal/withdraw/handler.go", tags=["extraido"])
            g["nos"].append(n)
        p = montar(g, consulta="saque", orcamento=20000)
        extraidos = [n for n in p["nos"] if n.get("extraido")]
        self.assertLessEqual(len(extraidos), contexto.MAX_EXTRAIDOS)
        self.assertEqual(p["extraidosOmitidos"], 30 - len(extraidos))
        self.assertIn("regra:saque-kyc", ids(p))
        self.assertIn("regra:limite-saque", ids(p))


class OrcamentoTest(WorkspaceTeste):
    def grafo_grande(self):
        g = {"nos": [], "arestas": []}
        for i in range(40):
            g["nos"].append(no(f"conceito:saque-{i:02d}", f"Saque variante {i}", "Regra de saque " + "detalhe " * 20,
                               f"internal/withdraw/f{i}.go"))
            if i:
                g["arestas"].append(aresta(f"conceito:saque-{i:02d}", "conceito:saque-00", "Variante do saque base " * 3))
        return g

    def test_orcamento_pequeno(self):
        p = montar(self.grafo_grande(), consulta="saque", orcamento=500)
        self.assertLessEqual(p["tokensEstimados"], 500)
        self.assertGreater(len(p["nos"]), 0)
        total = len(p["nos"]) + len(p["omitidos"]) + p.get("omitidosNaoListados", 0)
        self.assertEqual(total, 40)
        self.assertTrue(p["omitidos"])
        self.assertEqual(set(p["omitidos"][0]), {"id", "natureza", "titulo"})
        self.assertFalse({o["id"] for o in p["omitidos"]} & set(ids(p)))

    def test_orcamento_maior_inclui_mais_e_respeita_o_limite(self):
        pequeno = montar(self.grafo_grande(), consulta="saque", orcamento=500)
        medio = montar(self.grafo_grande(), consulta="saque", orcamento=3000)
        self.assertGreater(len(medio["nos"]), len(pequeno["nos"]))
        self.assertLessEqual(medio["tokensEstimados"], 3000)
        # os do pacote menor são prefixo do maior (ordem de relevância)
        self.assertEqual(ids(medio)[:len(pequeno["nos"])], ids(pequeno))

    def test_limites_do_orcamento(self):
        from kglib import contexto

        self.assertEqual(contexto.normalizar_orcamento(None), 3000)
        self.assertEqual(contexto.normalizar_orcamento(10), 500)
        self.assertEqual(contexto.normalizar_orcamento(10 ** 9), 20000)
        self.assertEqual(montar(consulta="saque", orcamento=1)["orcamento"], 500)

    def test_atencao_e_lacunas_ficam_fora_do_orcamento(self):
        """Vencidos entram em `atencao` mas não mudam quais nós cabem no orçamento."""
        sem = self.grafo_grande()
        com = self.grafo_grande()
        for n in com["nos"]:
            n["ciclo"] = ciclo(proxima="2025-01-01T00:00:00Z")  # todos vencidos
        a = montar(sem, consulta="saque palavraqueNaoExiste", orcamento=500)
        b = montar(com, consulta="saque palavraqueNaoExiste", orcamento=500)
        self.assertEqual(ids(a), ids(b))
        self.assertEqual(a["atencao"], [])
        self.assertEqual(len(b["atencao"]), len(b["nos"]))
        self.assertLessEqual(b["tokensEstimados"], 500)
        self.assertEqual(b["lacunas"]["termos"], a["lacunas"]["termos"])
        self.assertTrue(b["lacunas"]["termos"])

    def test_atencao_limitada_e_compacta(self):
        from kglib import contexto

        g = self.grafo_grande()
        for n in g["nos"]:
            n["ciclo"] = ciclo(proxima="2025-01-01T00:00:00Z")
        g["nos"][3]["ciclo"] = ciclo(status="suspeito", divergencias=["dependencia: conceito:saque-00"])
        p = montar(g, consulta="saque", orcamento=20000)
        self.assertLessEqual(len(p["atencao"]), contexto.MAX_ATENCAO)
        self.assertEqual(len(p["atencao"]) + p["atencaoNaoListados"], len(p["nos"]))
        self.assertEqual(p["atencao"][0]["id"], "conceito:saque-03", "suspeitos antes dos vencidos")
        self.assertEqual(p["atencao"][0]["divergencias"], ["dependencia: conceito:saque-00"])
        self.assertEqual(set(p["atencao"][1]), {"id", "natureza", "status"})
        self.assertTrue(all(a["natureza"] != "aresta" for a in p["atencao"]), "arestas só quando suspeitas")


class ConsultaNaturalTest(WorkspaceTeste):
    """Linguagem natural: palavras vazias não são termos e a cobertura parcial não elimina nós."""

    def grafo_saque(self):
        g = grafo_base()
        g["nos"].append(no("servico:enginex-wallet", "enginex-wallet", "Ledger financeiro.", "CLAUDE.md", repo="enginex-wallet"))
        g["nos"].append(no("regra:saque-limite-jogador", "Limite de saque do jogador", "O jogador tem limite diário de saque.",
                           "internal/withdraw/service.go", repo="enginex-wallet"))
        return g

    def test_cenario_da_spec_devolve_nos(self):
        p = montar(self.grafo_saque(), consulta="limite de saque por jogador",
                   arquivos=["enginex-wallet/internal/withdraw/service.go"])
        self.assertIn("regra:saque-limite-jogador", ids(p))
        self.assertIn("regra:limite-saque", ids(p))
        self.assertEqual(p["lacunas"]["termos"], [])

    def test_no_que_casa_so_um_termo_entra_por_consulta(self):
        p = montar(self.grafo_saque(), consulta="saque na wallet")
        n = next(n for n in p["nos"] if n["id"] == "servico:enginex-wallet")
        self.assertIn("consulta", n["motivo"])

    def test_palavras_vazias_nao_viram_lacuna(self):
        p = montar(self.grafo_saque(), consulta="saque na wallet por de the")
        self.assertEqual(p["lacunas"]["termos"], [])
        p = montar(self.grafo_saque(), consulta="saque na zzzinexistente")
        self.assertEqual(p["lacunas"]["termos"], ["zzzinexistente"])
        self.assertEqual(p["consulta"], "saque na zzzinexistente")

    def test_um_termo_de_quatro_nao_entra(self):
        g = grafo_base()
        g["nos"].append(no("conceito:so-wallet", "Wallet", "Apenas a carteira.", "w.go"))
        p = montar(g, consulta="saque kyc limite wallet")
        self.assertNotIn("conceito:so-wallet", ids(p))
        self.assertGreaterEqual(p["abaixoDaRelevancia"], 1)
        self.assertNotIn("conceito:so-wallet", [o["id"] for o in p["omitidos"]])
        # com 2 termos basta cobrir 1
        self.assertIn("conceito:so-wallet", ids(montar(g, consulta="saque wallet")))

    def test_so_palavras_vazias_e_entrada_vazia(self):
        from kglib import ErroKG

        with self.assertRaises(ErroKG):
            montar(consulta="de na por")


class ArquivosETopologiaTest(WorkspaceTeste):
    def test_diretorio_como_entrada(self):
        p = montar(arquivos=["wallet/internal/withdraw"])
        self.assertEqual(p["lacunas"]["arquivos"], [])
        self.assertIn("regra:saque-kyc", ids(p))
        self.assertEqual(p["nos"][0]["motivo"][0], "diretorio")
        p = montar(arquivos=["wallet/internal/withdraw/"])
        self.assertEqual(p["lacunas"]["arquivos"], [])

    def test_absoluto_fora_do_workspace_nao_vira_lacuna(self):
        from kglib import contexto

        p = montar(consulta="saque", arquivos=["/etc/passwd"])
        self.assertEqual(p["arquivos"], [])
        self.assertEqual(p["lacunas"]["foraDoWorkspace"], ["/etc/passwd"])
        self.assertEqual(p["lacunas"]["arquivos"], [])
        self.assertEqual(contexto.normalizar_arquivo("/etc/passwd", "/tmp"), ("/etc/passwd", False))
        self.assertIn("fora do workspace", contexto.formatar_texto(p))
        self.assertEqual(contexto.normalizar_arquivo(str(self.tmp / "a" / "b.go"), self.tmp), ("a/b.go", True))

    def test_hub_fraco_nao_ocupa_o_pacote(self):
        from kglib import contexto

        g = grafo_base()
        g["nos"].append(no("conceito:hub", "Hub fraco", "Tema periférico saque.", "internal/h.go"))
        for i in range(12):
            g["nos"].append(no(f"conceito:sat-{i}", f"Satélite {i}", "Nada a ver.", f"internal/s{i}.go"))
            g["arestas"].append(aresta("conceito:hub", f"conceito:sat-{i}", "ligado", 0.9))
        g["nos"][0]["tags"] = ["saque"]
        p = montar(g, consulta="saque kyc", orcamento=20000)
        sats = [i for i in ids(p) if i.startswith("conceito:sat-")]
        self.assertEqual(sats, [], "hub com pontuação < 50% da maior não semeia vizinhos")
        # um hub forte semeia, mas só até VIZINHOS_POR_SEMENTE
        g2 = grafo_base()
        for i in range(12):
            g2["nos"].append(no(f"conceito:sat-{i}", f"Satélite {i}", "Nada a ver.", f"internal/s{i}.go"))
            g2["arestas"].append(aresta("regra:saque-kyc", f"conceito:sat-{i}", "ligado", 0.9))
        p2 = montar(g2, consulta="saque kyc", orcamento=20000)
        self.assertLessEqual(len([i for i in ids(p2) if i.startswith("conceito:sat-")]), contexto.VIZINHOS_POR_SEMENTE)

    def test_motivo_vizinho_ao_elevar_pontuacao(self):
        p = montar(consulta="saque", arquivos=["wallet/internal/withdraw/service.go"])
        w = next(n for n in p["nos"] if n["id"] == "servico:wallet")
        self.assertTrue(any(m.startswith("vizinho de") for m in w["motivo"]))

    def test_nos_citados_por_canvas_bem_ranqueado(self):
        cs = [canvas("fluxo", "Fluxo de saque", "O saque passa pela validação de KYC.", nos=["conceito:solto"])]
        p = montar(canvases=cs, consulta="fluxo saque")
        n = next(n for n in p["nos"] if n["id"] == "conceito:solto")
        self.assertIn("citado no canvas fluxo", n["motivo"])

    def test_omitidos_indicam_canvas_obter(self):
        from kglib import contexto

        texto = contexto.formatar_texto({
            "consulta": "x", "arquivos": [], "tarefa": None, "orcamento": 500, "tokensEstimados": 1, "nos": [],
            "relacoes": [], "secoes": [], "atencao": [], "lacunas": {"termos": [], "arquivos": []},
            "omitidos": [{"id": "c1", "natureza": "canvas", "titulo": "t"}, {"id": "n1", "natureza": "no", "titulo": "t"}]})
        self.assertIn("canvas_obter", texto)
        self.assertIn("c1 [canvas]", texto)


class CenarioSpecTest(WorkspaceTeste):
    def test_comecar_uma_tarefa_sobre_saque(self):
        """Consulta + arquivo → nós, relações com descrição, seções de canvas e atenção, juntos."""
        g = grafo_base()
        g["nos"].append(no("servico:enginex-wallet", "enginex-wallet", "Ledger.", "CLAUDE.md", repo="enginex-wallet",
                           status="suspeito", divergencias=["alterada: enginex-wallet:CLAUDE.md"]))
        g["nos"][1]["ciclo"] = ciclo(proxima="2025-12-01T00:00:00Z")      # limite-saque vencido
        g["arestas"].append(aresta("servico:enginex-wallet", "regra:limite-saque", "Aplica o limite diário.", 0.9))
        g["nos"][1]["fontes"] = [{"tipo": "codigo", "repo": "enginex-wallet", "caminho": "internal/withdraw/limite.go"}]
        g["nos"][0]["fontes"] = [{"tipo": "codigo", "repo": "enginex-wallet", "caminho": "internal/withdraw/service.go"}]
        cs = [canvas("fluxo-saque", "Fluxo de saque", "O limite de saque por jogador é checado antes do débito.",
                     nos=["servico:enginex-wallet"])]
        p = montar(g, canvases=cs, consulta="limite de saque por jogador",
                   arquivos=["enginex-wallet/internal/withdraw/service.go"])
        self.assertIn("regra:saque-kyc", ids(p))
        self.assertIn("regra:limite-saque", ids(p))
        self.assertTrue(any(r["descricao"] == "Aplica o limite diário." for r in p["relacoes"]))
        self.assertEqual(p["secoes"][0]["canvas"], "fluxo-saque")
        por = {a["id"]: a for a in p["atencao"]}
        self.assertEqual(por["regra:limite-saque"]["status"], "vencido")
        self.assertEqual(por["servico:enginex-wallet"]["status"], "suspeito")
        self.assertEqual(por["fluxo-saque"]["natureza"], "canvas")
        self.assertEqual(p["lacunas"], {"termos": [], "arquivos": []})


class AtencaoLacunasTest(WorkspaceTeste):
    def test_atencao_lista_vencidos_e_suspeitos_do_pacote(self):
        g = grafo_base()
        g["nos"][0]["ciclo"] = ciclo(status="suspeito", divergencias=["fonte alterada: wallet:internal/withdraw/service.go"])
        g["nos"][1]["ciclo"] = ciclo(proxima="2025-12-01T00:00:00Z")
        p = montar(g, consulta="saque")
        por_id = {a["id"]: a for a in p["atencao"]}
        self.assertEqual(por_id["regra:saque-kyc"]["status"], "suspeito")
        self.assertEqual(por_id["regra:saque-kyc"]["divergencias"], ["fonte alterada: wallet:internal/withdraw/service.go"])
        self.assertNotIn("conferir", por_id["regra:saque-kyc"])  # a fonte já está em nos[].fonte
        self.assertEqual(por_id["regra:limite-saque"]["status"], "vencido")
        self.assertNotIn("servico:wallet", por_id)

    def test_atencao_so_do_que_esta_no_pacote(self):
        g = grafo_base()
        g["nos"][4]["ciclo"] = ciclo(status="suspeito")   # nó solto, fora do pacote
        self.assertEqual(montar(g, consulta="saque")["atencao"], [])

    def test_canvas_com_no_suspeito(self):
        g = grafo_base()
        g["nos"][0]["ciclo"] = ciclo(status="suspeito", divergencias=["fonte removida"])
        cs = [canvas("fluxo", "Fluxo de saque", "KYC e ledger do saque.", nos=["regra:saque-kyc"])]
        p = montar(g, canvases=cs, consulta="saque", orcamento=500)
        c = next(a for a in p["atencao"] if a["natureza"] == "canvas")
        self.assertEqual(c["id"], "fluxo")
        self.assertEqual(c["nosSuspeitos"][0]["id"], "regra:saque-kyc")
        self.assertEqual(c["nosSuspeitos"][0]["conferir"], "wallet:internal/withdraw/service.go")

    def test_lacunas_de_termos(self):
        p = montar(consulta="saque zzzinexistente")
        self.assertEqual(p["lacunas"]["termos"], ["zzzinexistente"])

    def test_arquivo_sem_conhecimento(self):
        p = montar(arquivos=["wallet/internal/withdraw/service.go", "wallet/internal/novo/pacote/arquivo.go"])
        self.assertEqual(p["lacunas"]["arquivos"], ["wallet/internal/novo/pacote/arquivo.go"])

    def test_texto_legivel(self):
        from kglib import contexto

        t = contexto.formatar_texto(montar(consulta="saque", arquivos=["wallet/nada/aqui.go"]))
        self.assertIn("regra:saque-kyc", t)
        self.assertIn("Arquivos sem conhecimento", t)


class InterfaceTest(WorkspaceTeste):
    def test_cli_json_e_texto(self):
        self.criar_base()
        p = self.kg_json("contexto", "saque", "kyc", "--arquivo", "enginex-wallet/internal/withdraw/service.go",
                         "--arquivo", "enginex-wallet/internal/novo/x.go")
        self.assertEqual(p["nos"][0]["id"], "regra-negocio:saque-exige-kyc-aprovado")
        self.assertEqual(p["lacunas"]["arquivos"], ["enginex-wallet/internal/novo/x.go"])
        self.assertLessEqual(p["tokensEstimados"], 3000)
        t = self.kg("contexto", "--consulta", "saque kyc").stdout
        self.assertIn("regra-negocio:saque-exige-kyc-aprovado", t)

    def test_cli_caminho_absoluto_do_workspace(self):
        self.criar_base()
        p = self.kg_json("contexto", "--arquivo", str(self.tmp / "enginex-projects" / "enginex-wallet" / "internal" / "withdraw" / "service.go"))
        self.assertEqual(p["arquivos"], ["enginex-wallet/internal/withdraw/service.go"])
        self.assertEqual(p["nos"][0]["id"], "regra-negocio:saque-exige-kyc-aprovado")

    def test_cli_entrada_vazia(self):
        r = self.kg("contexto", "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "CONTEXTO_ENTRADA_VAZIA")
        r = self.kg("contexto", esperar=1)
        self.assertIn("ao menos um", r.stderr)

    def test_cli_nao_escreve_no_grafo(self):
        self.criar_base()
        antes = self.bytes_grafo()
        self.kg("contexto", "saque")
        self.assertEqual(self.bytes_grafo(), antes)

    def test_cli_tarefa(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Nota da tarefa", "--resumo", "Algo.", "--tarefa", "ie-7",
                "--fonte", "conversa:x")
        p = self.kg_json("contexto", "--tarefa", "ie-7")
        self.assertEqual(p["nos"][0]["id"], "conceito:nota-da-tarefa")
