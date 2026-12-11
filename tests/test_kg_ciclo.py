import json

from kg_apoio import WorkspaceTeste

REGRA = "regra-negocio:saque-exige-kyc-aprovado"
CODIGO = "enginex-projects/enginex-wallet/internal/withdraw/service.go"


class RevalidacaoTest(WorkspaceTeste):
    def ciclo(self, nid=REGRA):
        return self.no(nid)["ciclo"]

    def test_promocao_apos_revisoes_estaveis(self):
        self.criar_base()
        self.kg("revalidar", REGRA, "--resultado", "inalterado", agora="2026-01-08T00:00:00Z")
        c = self.ciclo()
        self.assertEqual((c["nivel"], c["sequenciaEstavel"]), (0, 1))
        self.kg("revalidar", REGRA, "--resultado", "inalterado", "--por", "codex", "--nota", "ok",
                agora="2026-01-15T00:00:00Z")
        c = self.ciclo()
        self.assertEqual((c["nivel"], c["sequenciaEstavel"], c["revisoes"]), (1, 0, 2))
        self.assertEqual(c["proximaRevisao"], "2026-01-29T00:00:00Z")
        self.assertEqual(c["historico"][-1], {"em": "2026-01-15T00:00:00Z", "resultado": "inalterado",
                                              "por": "codex", "sessao": "s-teste", "nota": "ok"})
        # nível 1 com sequência 1 + inalterado → nível 2, revisão em 30 dias
        self.kg("revalidar", REGRA, "--resultado", "inalterado", agora="2026-01-29T00:00:00Z")
        self.kg("revalidar", REGRA, "--resultado", "inalterado", agora="2026-02-12T00:00:00Z")
        c = self.ciclo()
        self.assertEqual(c["nivel"], 2)
        self.assertEqual(c["proximaRevisao"], "2026-03-14T00:00:00Z")

    def _levar_ao_nivel(self, nivel):
        g = self.grafo()
        for n in g["nos"]:
            if n["id"] == REGRA:
                n["ciclo"]["nivel"] = nivel
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")

    def test_rebaixamento_por_alteracao(self):
        self.criar_base()
        self._levar_ao_nivel(4)
        self.kg("revalidar", REGRA, "--resultado", "alterado", agora="2026-01-02T00:00:00Z")
        c = self.ciclo()
        self.assertEqual((c["nivel"], c["sequenciaEstavel"]), (2, 0))
        self.assertEqual(c["proximaRevisao"], "2026-02-01T00:00:00Z")
        self._levar_ao_nivel(1)
        self.kg("revalidar", REGRA, "--resultado", "alterado")
        self.assertEqual(self.ciclo()["nivel"], 0)

    def test_teto_de_consolidacao(self):
        self.criar_base()
        self._levar_ao_nivel(5)
        for dia in ("02", "03", "04", "05"):
            self.kg("revalidar", REGRA, "--resultado", "inalterado", agora=f"2026-01-{dia}T00:00:00Z")
        c = self.ciclo()
        self.assertEqual(c["nivel"], 5)
        self.assertEqual(c["proximaRevisao"], "2026-09-02T00:00:00Z")  # 05/jan + 240 dias

    def test_historico_limitado(self):
        self.criar_base()
        for i in range(13):
            self.kg("revalidar", REGRA, "--resultado", "inalterado", agora=f"2026-01-{i + 2:02d}T00:00:00Z")
        c = self.ciclo()
        self.assertEqual(len(c["historico"]), 10)
        self.assertEqual(c["revisoes"], 13)

    def test_invalidacao_propaga_para_arestas(self):
        self.criar_base()
        r = self.kg_json("revalidar", REGRA, "--resultado", "invalido", "--nota", "regra removida")
        self.assertEqual(r["arestasObsoletas"], ["servico:enginex-wallet|aplica-regra|" + REGRA])
        self.assertEqual(self.ciclo()["status"], "obsoleto")
        self.assertEqual(self.grafo()["arestas"][0]["ciclo"]["status"], "obsoleto")
        self.assertEqual(self.kg_json("buscar", "saque")["resultados"], [])
        self.assertEqual(self.kg_json("buscar", "saque", "--incluir-obsoletos")["resultados"][0]["id"], REGRA)

    def test_revalidar_aresta(self):
        self.criar_base()
        aid = "servico:enginex-wallet|aplica-regra|" + REGRA
        self.kg("revalidar", aid, "--resultado", "inalterado")
        self.assertEqual(self.grafo()["arestas"][0]["ciclo"]["revisoes"], 1)

    def test_revalidar_recalcula_hash(self):
        self.criar_base()
        arq = self.tmp / CODIGO
        arq.write_text(arq.read_text().replace("ErrKYCPendente", "ErrKYC"), encoding="utf-8")
        antigo = self.no(REGRA)["fontes"][0]["hash"]
        self.kg("revalidar", REGRA, "--resultado", "alterado")
        self.assertNotEqual(self.no(REGRA)["fontes"][0]["hash"], antigo)
        self.assertEqual(self.kg_json("verificar-fontes")["suspeitos"], [])


class ExpiracaoEFontesTest(WorkspaceTeste):
    def test_leitura_sinaliza_vencido(self):
        self.criar_base()
        r = self.kg_json("buscar", "saque", "--natureza", "no", agora="2026-01-09T00:00:00Z")["resultados"]
        self.assertTrue(r[0]["vencido"])
        self.assertEqual(r[0]["status"], "vencido")
        self.assertIn("VENCIDO", self.kg("buscar", "saque", agora="2026-01-09T00:00:00Z").stdout)
        self.assertEqual(self.no(REGRA)["ciclo"]["status"], "ativo")  # leitura não grava

    def test_manutencao_persiste_vencido(self):
        self.criar_base()
        d = self.kg_json("manutencao", agora="2026-01-09T00:00:00Z")
        self.assertIn(REGRA, d["vencidosMarcados"])
        self.assertEqual(self.no(REGRA)["ciclo"]["status"], "vencido")

    def test_arquivo_alterado_vira_suspeito(self):
        self.criar_base()
        arq = self.tmp / CODIGO
        arq.write_text(arq.read_text().replace("u.KYC != Aprovado", "!u.KYCOk()"), encoding="utf-8")
        rel = self.kg_json("verificar-fontes", agora="2026-01-03T00:00:00Z")
        self.assertEqual([s["id"] for s in rel["suspeitos"]], [REGRA])
        c = self.no(REGRA)["ciclo"]
        self.assertEqual((c["status"], c["proximaRevisao"], c["nivel"]), ("suspeito", "2026-01-03T00:00:00Z", 0))
        self.assertTrue(c["divergencias"][0].startswith("alterada: enginex-wallet:"))
        self.kg("revalidar", REGRA, "--resultado", "alterado")
        self.assertNotIn("divergencias", self.no(REGRA)["ciclo"])
        self.assertEqual(self.no(REGRA)["ciclo"]["status"], "ativo")

    def test_bloco_deslocado_sem_mudanca_e_relocalizado(self):
        self.criar_base()
        arq = self.tmp / CODIGO
        arq.write_text("// cabeçalho novo\n\n" + arq.read_text(), encoding="utf-8")
        rel = self.kg_json("verificar-fontes")
        self.assertEqual(rel["suspeitos"], [])
        self.assertEqual(rel["movidas"][0]["linhas"], [6, 10])
        self.assertEqual(self.no(REGRA)["fontes"][0]["linhas"], [6, 10])

    def test_arquivo_removido_vira_suspeito(self):
        self.criar_base()
        (self.tmp / CODIGO).unlink()
        rel = self.kg_json("verificar-fontes")
        self.assertTrue(rel["suspeitos"][0]["divergencias"][0].startswith("removida:"))

    def test_repo_ausente_fica_indisponivel(self):
        self.criar_base()
        import shutil
        shutil.rmtree(self.tmp / "enginex-projects" / "enginex-wallet")
        rel = self.kg_json("verificar-fontes")
        self.assertEqual(rel["suspeitos"], [])
        self.assertEqual(len(rel["indisponiveis"]), 2)
        self.assertEqual(self.no(REGRA)["ciclo"]["status"], "ativo")


class PendentesESaudeTest(WorkspaceTeste):
    def test_ordem_de_prioridade(self):
        self.criar_base()
        for i, dia in enumerate(("01", "02", "03")):
            self.kg("adicionar-no", "--tipo", "conceito", "--titulo", f"C{i}", "--resumo", "r",
                    "--fonte", "codigo:enginex-wallet:CLAUDE.md", agora=f"2026-01-{dia}T00:00:00Z")
        arq = self.tmp / CODIGO
        arq.write_text(arq.read_text().replace("Aprovado", "Ok"), encoding="utf-8")
        self.kg("verificar-fontes", agora="2026-01-20T00:00:00Z")
        p = self.kg_json("pendentes", agora="2026-01-20T00:00:00Z")
        ids = [i["id"] for i in p]
        # suspeitos primeiro: a regra (fonte alterada) e, por propagação, o serviço que a aplica e a aresta
        aresta = "servico:enginex-wallet|aplica-regra|" + REGRA
        self.assertEqual(set(ids[:3]), {REGRA, "servico:enginex-wallet", aresta})
        self.assertEqual({i["status"] for i in p[:3]}, {"suspeito"})
        self.assertEqual(ids[3], "conceito:c0")  # o mais atrasado depois dos suspeitos
        atrasos = [i["atrasoDias"] for i in p[3:]]
        self.assertEqual(atrasos, sorted(atrasos, reverse=True))

    def test_filtro_por_repo_e_limite(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Fora", "--resumo", "r", "--fonte", "conversa:x")
        p = self.kg_json("pendentes", "--repo", "enginex-wallet", "--limite", "5", agora="2026-02-01T00:00:00Z")
        ids = {i["id"] for i in p}
        self.assertNotIn("conceito:fora", ids)
        self.assertIn(REGRA, ids)
        self.assertLessEqual(len(p), 5)

    def test_janela(self):
        self.criar_base()
        self.assertEqual(self.kg_json("pendentes"), [])
        self.assertEqual(len(self.kg_json("pendentes", "--janela-dias", "7")), 3)

    def test_saude_com_grafo_vazio_e_cheio(self):
        s = self.kg_json("saude")
        self.assertEqual((s["nos"], s["arestas"], s["idadeMediaDias"]), (0, 0, 0))
        self.criar_base()
        s = self.kg_json("saude", agora="2026-01-11T00:00:00Z")
        self.assertEqual(s["porStatus"], {"vencido": 3})
        self.assertEqual(s["porNivel"], {"0": 3})
        self.assertEqual(s["idadeMediaDias"], 10.0)
        self.assertEqual(s["ilhados"], [])


WALLET = "servico:enginex-wallet"
GATEWAY = "servico:enginex-gateway"
ARESTA_REGRA = WALLET + "|aplica-regra|" + REGRA
ARESTA_GATEWAY = GATEWAY + "|chama|" + WALLET
CLAUDE_MD = "enginex-projects/enginex-wallet/CLAUDE.md"


class BasePropagacao(WorkspaceTeste):
    def no_conceito(self, slug, fonte="conversa:x"):
        # título com radical único por slug: o detector de duplicatas descarta letras soltas, então "A" e "B"
        # com o mesmo resumo teriam vetores idênticos e a criação seria recusada como duplicata
        self.kg("adicionar-no", "--tipo", "conceito", "--id", f"conceito:{slug}", "--titulo", f"{slug}{slug}".upper(),
                "--resumo", f"Conceito {slug}.", "--fonte", fonte)
        return f"conceito:{slug}"

    def ligar(self, origem, tipo, destino):
        self.kg("ligar", origem, tipo, destino, "--descricao", f"{origem} {tipo} {destino}.")
        return f"{origem}|{tipo}|{destino}"

    def item(self, iid):
        g = self.grafo()
        return next(i for i in g["nos"] + g["arestas"] if i["id"] == iid)

    def editar_ciclo(self, iid, **campos):
        g = self.grafo()
        for i in g["nos"] + g["arestas"]:
            if i["id"] == iid:
                i["ciclo"].update(campos)
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")

    def editar_schema(self, **ciclo):
        caminho = self.dados / "schema.json"
        s = json.loads(caminho.read_text(encoding="utf-8"))
        s["ciclo"].update(ciclo)
        caminho.write_text(json.dumps(s), encoding="utf-8")

    def alterar(self, relativo, trecho="\n<!-- só um comentário -->\n"):
        arq = self.tmp / relativo
        arq.write_text(arq.read_text() + trecho, encoding="utf-8")

    def alterar_regra(self):
        arq = self.tmp / CODIGO
        arq.write_text(arq.read_text().replace("u.KYC != Aprovado", "!u.KYCOk()"), encoding="utf-8")

    def origens(self, iid):
        return [e["id"] for e in self.item(iid)["ciclo"].get("suspeitoPor", [])]


class PropagacaoTest(BasePropagacao):
    """Spec ciclo-de-vida, "Propagação de suspeita a dependentes"."""

    def test_regra_alterada_torna_suspeito_o_servico_que_a_aplica(self):
        self.criar_base()
        self.editar_ciclo(WALLET, nivel=3, sequenciaEstavel=1)
        antes = self.item(WALLET)["ciclo"]
        r = self.kg_json("revalidar", REGRA, "--resultado", "alterado", "--nota", "regra mudou", agora="2026-01-02T00:00:00Z")
        self.assertEqual(r["suspeitasPropagadas"], [ARESTA_REGRA, WALLET])
        self.assertEqual(r["suspeitasRetiradas"], [])
        self.assertEqual(r["item"]["ciclo"]["status"], "ativo")
        for iid in (ARESTA_REGRA, WALLET):
            c = self.item(iid)["ciclo"]
            self.assertEqual(c["status"], "suspeito")
            self.assertEqual(c["divergencias"], ["dependencia: " + REGRA])
            # o registro da propagação: origem, causa, instante, autor e sessão
            self.assertEqual(c["suspeitoPor"], [{"id": REGRA, "causa": "revalidado alterado", "em": "2026-01-02T00:00:00Z",
                                                 "por": "teste", "sessao": "s-teste"}])
            self.assertEqual(c["statusAntesSuspeita"], "ativo")
        c = self.item(WALLET)["ciclo"]
        # nível, sequência estável, próxima revisão, revisões e histórico preservados (propagação não é revalidação)
        for campo in ("nivel", "sequenciaEstavel", "proximaRevisao", "revisoes", "validadoEm", "historico"):
            self.assertEqual(c[campo], antes[campo], campo)
        self.assertEqual(self.kg_json("mostrar", WALLET)["statusEfetivo"], "suspeito")
        self.assertEqual(self.kg_json("validar")["erros"], [])
        # auditoria: a sessão mostra a propagação (vinda de suspeitoPor), que não conta como revalidação do agente
        sessao = self.kg_json("sessao", "s-teste")
        self.assertIn({"natureza": "no", "id": WALLET, "operacao": "suspeitaPropagada", "dependencia": REGRA,
                       "causa": "revalidado alterado", "em": "2026-01-02T00:00:00Z", "por": "teste"}, sessao["itens"])
        self.assertEqual(self.kg_json("saude")["porAgente"]["teste"]["revalidados"], 1)  # só a regra

    def test_saida_de_texto(self):
        self.criar_base()
        texto = self.kg("revalidar", REGRA, "--resultado", "alterado").stdout
        self.assertIn("suspeito por propagação: " + WALLET, texto)
        self.assertIn("suspeito por propagação: " + ARESTA_REGRA, texto)
        self.alterar(CLAUDE_MD)
        self.kg("adicionar-no", "--tipo", "servico", "--id", GATEWAY, "--titulo", "gw", "--resumo", "Gateway.",
                "--fonte", "conversa:x")
        self.ligar(GATEWAY, "chama", WALLET)
        self.kg("verificar-fontes")
        self.assertIn("suspeita retirada: " + GATEWAY, self.kg("revalidar", WALLET, "--resultado", "inalterado").stdout)

    def test_relacao_generica_nao_propaga_para_o_no_vizinho(self):
        self.criar_base()
        a, b, c = self.no_conceito("a"), self.no_conceito("b"), self.no_conceito("c")
        rel = self.ligar(a, "relacionado-a", b)
        parte = self.ligar(c, "parte-de", a)
        r = self.kg_json("revalidar", a, "--resultado", "alterado")
        self.assertEqual(r["suspeitasPropagadas"], [rel, parte])
        self.assertEqual(self.item(rel)["ciclo"]["status"], "suspeito")
        self.assertEqual(self.item(parte)["ciclo"]["status"], "suspeito")
        for vizinho in (b, c):
            self.assertEqual(self.item(vizinho)["ciclo"]["status"], "ativo")
            self.assertNotIn("suspeitoPor", self.item(vizinho)["ciclo"])

    def test_direcao_da_dependencia(self):
        # wallet aplica-regra REGRA: wallet depende da regra, então mudar o wallet não torna a regra suspeita
        self.criar_base()
        r = self.kg_json("revalidar", WALLET, "--resultado", "alterado")
        self.assertEqual(r["suspeitasPropagadas"], [ARESTA_REGRA])
        self.assertEqual(self.item(REGRA)["ciclo"]["status"], "ativo")

    def test_profundidade_limitada(self):
        self.criar_base()
        b, c = self.no_conceito("b"), self.no_conceito("c")
        cb = self.ligar(c, "depende-de", b)
        self.ligar(b, "depende-de", REGRA)
        antes_c, antes_cb = self.item(c)["ciclo"], self.item(cb)["ciclo"]
        self.alterar_regra()
        rel = self.kg_json("verificar-fontes")
        self.assertEqual(self.item(b)["ciclo"]["status"], "suspeito")
        self.assertEqual(self.item(b)["ciclo"]["divergencias"], ["dependencia: " + REGRA])
        self.assertEqual(self.item(c)["ciclo"], antes_c)
        self.assertEqual(self.item(cb)["ciclo"], antes_cb)
        self.assertNotIn(c, {p["id"] for p in rel["propagadas"]})
        self.assertEqual({p["dependencia"] for p in rel["propagadas"]}, {REGRA})

    def test_profundidade_configurada(self):
        self.criar_base()
        b, c = self.no_conceito("b"), self.no_conceito("c")
        cb = self.ligar(c, "depende-de", b)
        bregra = self.ligar(b, "depende-de", REGRA)
        self.editar_schema(profundidadePropagacao=2)
        r = self.kg_json("revalidar", REGRA, "--resultado", "alterado")
        propagadas = r["suspeitasPropagadas"]
        self.assertEqual(set(propagadas), {ARESTA_REGRA, WALLET, bregra, b, cb, c})
        self.assertLess(propagadas.index(b), propagadas.index(cb))  # salto a salto
        # a divergência aponta sempre para a origem da mudança, mesmo no segundo salto
        self.assertEqual(self.item(c)["ciclo"]["divergencias"], ["dependencia: " + REGRA])
        self.editar_schema(profundidadePropagacao=0)
        self.assertEqual(self.kg_json("revalidar", b, "--resultado", "alterado")["suspeitasPropagadas"], [])

    def test_direcao_configurada_no_schema(self):
        self.criar_base()
        self.editar_schema(propagacao={"aplica-regra": "destino"})
        r = self.kg_json("revalidar", WALLET, "--resultado", "alterado")
        self.assertEqual(r["suspeitasPropagadas"], [ARESTA_REGRA, REGRA])
        self.kg("revalidar", ARESTA_REGRA, "--resultado", "inalterado")
        self.kg("revalidar", REGRA, "--resultado", "inalterado")
        # 'ambos' propaga nos dois sentidos; um tipo fora do mapa não passa ao nó
        self.editar_schema(propagacao={"aplica-regra": "ambos"})
        self.assertEqual(self.kg_json("revalidar", REGRA, "--resultado", "alterado")["suspeitasPropagadas"], [ARESTA_REGRA, WALLET])
        b = self.no_conceito("b")
        dep = self.ligar(b, "depende-de", REGRA)
        self.assertEqual(self.kg_json("revalidar", REGRA, "--resultado", "alterado")["suspeitasPropagadas"], [dep])

    def test_obsoleto_nao_e_marcado(self):
        self.criar_base()
        d = self.no_conceito("d")
        dep = self.ligar(d, "depende-de", REGRA)
        self.kg("revalidar", d, "--resultado", "invalido")
        r = self.kg_json("revalidar", REGRA, "--resultado", "alterado")
        self.assertNotIn(d, r["suspeitasPropagadas"])
        self.assertNotIn(dep, r["suspeitasPropagadas"])
        self.assertEqual((self.item(d)["ciclo"]["status"], self.item(dep)["ciclo"]["status"]), ("obsoleto", "obsoleto"))
        self.assertNotIn("suspeitoPor", self.item(d)["ciclo"])

    def test_invalido_obsoleta_arestas_e_torna_dependentes_suspeitos(self):
        self.criar_base()
        r = self.kg_json("revalidar", REGRA, "--resultado", "invalido")
        self.assertEqual(r["arestasObsoletas"], [ARESTA_REGRA])
        self.assertEqual(r["suspeitasPropagadas"], [WALLET])
        a = self.item(ARESTA_REGRA)["ciclo"]
        self.assertEqual(a["status"], "obsoleto")
        self.assertNotIn("suspeitoPor", a)
        self.assertEqual(self.item(WALLET)["ciclo"]["divergencias"], ["dependencia: " + REGRA])
        self.assertEqual(self.item(WALLET)["ciclo"]["suspeitoPor"][0]["causa"], "revalidado invalido")

    def test_atualizar_no_conta_como_alterado_e_propaga(self):
        self.criar_base()
        self.kg("atualizar-no", REGRA, "--apelido", "regra do kyc")  # só classificação: não revalida nem propaga
        self.assertEqual(self.item(WALLET)["ciclo"]["status"], "ativo")
        no = self.kg_json("atualizar-no", REGRA, "--resumo", "Saque só com KYC aprovado e conta ativa.")
        self.assertEqual(no["suspeitasPropagadas"], [ARESTA_REGRA, WALLET])
        self.assertNotIn("suspeitasPropagadas", self.item(REGRA))  # só na resposta
        self.assertEqual(self.item(WALLET)["ciclo"]["suspeitoPor"][0]["causa"], "conteúdo atualizado")

    def test_fonte_alterada_propaga_e_manutencao_lista(self):
        self.criar_base()
        self.alterar_regra()
        d = self.kg_json("manutencao", agora="2026-01-03T00:00:00Z")
        esperado = [{"id": ARESTA_REGRA, "dependencia": REGRA}, {"id": WALLET, "dependencia": REGRA}]
        self.assertEqual(d["propagadas"], esperado)
        self.assertEqual(d["fontes"]["propagadas"], esperado)
        c = self.item(WALLET)["ciclo"]
        # escrita mecânica: sem autor nem sessão
        self.assertEqual(c["suspeitoPor"], [{"id": REGRA, "causa": "fonte alterada", "em": "2026-01-03T00:00:00Z"}])
        self.assertEqual(c["historico"], [])
        s = self.kg_json("saude")
        self.assertEqual((s["suspeitos"], s["suspeitosPorPropagacao"]), (3, 2))

    def test_verificar_fontes_duas_vezes_nao_repropaga(self):
        self.criar_base()
        self.alterar_regra()
        primeira = self.kg_json("verificar-fontes", agora="2026-01-03T00:00:00Z")
        self.assertEqual(len(primeira["propagadas"]), 2)
        grafo = self.grafo()
        segunda = self.kg_json("verificar-fontes", agora="2026-01-04T00:00:00Z")
        self.assertEqual(segunda["propagadas"], [])
        self.assertEqual([s["id"] for s in segunda["suspeitos"]], [REGRA])
        self.assertEqual(self.grafo(), grafo)  # nada muda: nem suspeitoPor.em, nem divergências

    def test_texto_da_manutencao(self):
        self.criar_base()
        self.alterar_regra()
        self.assertIn("suspeitos por propagação: 2", self.kg("manutencao").stdout)

    def test_propagacao_nao_apaga_historico_real(self):
        # historicoMaximo = 10: doze origens não podem empurrar revalidações reais para fora do histórico
        self.criar_base()
        for i in range(10):
            self.kg("revalidar", WALLET, "--resultado", "inalterado", agora=f"2026-01-{i + 2:02d}T00:00:00Z")
        historico = self.item(WALLET)["ciclo"]["historico"]
        self.assertEqual(len(historico), 10)
        origens = [self.no_conceito(f"o{i}") for i in range(12)]
        for o in origens:
            self.ligar(WALLET, "depende-de", o)
        for o in origens:
            self.kg("revalidar", o, "--resultado", "alterado", agora="2026-01-20T00:00:00Z")
        c = self.item(WALLET)["ciclo"]
        self.assertEqual(c["historico"], historico)
        self.assertEqual([e["id"] for e in c["suspeitoPor"]], origens)
        self.assertEqual(len(c["divergencias"]), 12)
        self.assertEqual(self.kg_json("validar")["erros"], [])

    def test_dependente_com_fonte_propria_alterada_guarda_as_duas_divergencias(self):
        self.criar_base()
        self.alterar_regra()
        self.alterar(CLAUDE_MD, "\nMais texto.\n")
        self.kg("verificar-fontes")
        c = self.item(WALLET)["ciclo"]
        self.assertEqual(c["divergencias"], ["alterada: enginex-wallet:CLAUDE.md", "dependencia: " + REGRA])
        self.assertEqual(self.origens(WALLET), [REGRA])
        self.assertNotIn("statusAntesSuspeita", c)  # já estava suspeito pela própria fonte
        self.kg("verificar-fontes")
        self.assertEqual(self.item(WALLET)["ciclo"]["divergencias"], c["divergencias"])
        # revalidar o dependente resolve as duas suspeitas
        self.kg("revalidar", WALLET, "--resultado", "alterado")
        c = self.item(WALLET)["ciclo"]
        self.assertEqual(c["status"], "ativo")
        for campo in ("divergencias", "suspeitoPor", "statusAntesSuspeita"):
            self.assertNotIn(campo, c)


class RetiradaTest(BasePropagacao):
    """Spec ciclo-de-vida, "Retirada da suspeita propagada"."""

    def preparar_gateway(self, fonte="conversa:x"):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "servico", "--id", GATEWAY, "--titulo", "enginex-gateway",
                "--resumo", "Gateway de entrada.", "--fonte", fonte)
        self.ligar(GATEWAY, "chama", WALLET)

    def test_alarme_falso(self):
        self.preparar_gateway()
        self.alterar(CLAUDE_MD)
        rel = self.kg_json("verificar-fontes", agora="2026-01-02T00:00:00Z")
        self.assertEqual(rel["propagadas"], [{"id": ARESTA_GATEWAY, "dependencia": WALLET},
                                             {"id": GATEWAY, "dependencia": WALLET},
                                             {"id": ARESTA_REGRA, "dependencia": WALLET}])
        self.assertEqual(self.item(REGRA)["ciclo"]["status"], "ativo")  # a regra não depende do wallet
        suspeitos = {i: self.item(i)["ciclo"] for i in (GATEWAY, ARESTA_GATEWAY, ARESTA_REGRA)}
        r = self.kg_json("revalidar", WALLET, "--resultado", "inalterado", agora="2026-01-03T00:00:00Z")
        self.assertEqual(sorted(r["suspeitasRetiradas"]), sorted([GATEWAY, ARESTA_REGRA, ARESTA_GATEWAY]))
        self.assertEqual(r["suspeitasPropagadas"], [])
        for iid, antes in suspeitos.items():
            c = self.item(iid)["ciclo"]
            self.assertEqual(c["status"], "ativo", iid)
            for campo in ("divergencias", "suspeitoPor", "statusAntesSuspeita"):
                self.assertNotIn(campo, c, iid)
            # sem entrada nova de revalidação no histórico, nem revisão contada
            self.assertEqual(c["historico"], antes["historico"], iid)
            self.assertEqual((c["revisoes"], c["validadoEm"]), (antes["revisoes"], antes["validadoEm"]), iid)
        self.assertEqual(self.kg_json("saude")["suspeitosPorPropagacao"], 0)

    def test_origem_alterada_e_depois_confirmada_inalterada_nao_retira(self):
        self.preparar_gateway()
        self.kg("revalidar", WALLET, "--resultado", "alterado", agora="2026-01-02T00:00:00Z")
        antes = self.item(GATEWAY)["ciclo"]
        # revisão periódica posterior do wallet: a mudança foi real, o gateway precisa ser revisto por si
        r = self.kg_json("revalidar", WALLET, "--resultado", "inalterado", agora="2026-01-09T00:00:00Z")
        self.assertEqual(r["suspeitasRetiradas"], [])
        self.assertEqual(self.item(GATEWAY)["ciclo"], antes)
        self.assertEqual(self.item(GATEWAY)["ciclo"]["divergencias"], ["dependencia: " + WALLET])
        # só a revalidação do próprio dependente tira a suspeita
        self.kg("revalidar", GATEWAY, "--resultado", "inalterado")
        self.assertEqual(self.item(GATEWAY)["ciclo"]["status"], "ativo")

    def test_fonte_alterada_e_depois_origem_alterada_deixa_de_ser_retiravel(self):
        self.preparar_gateway()
        self.alterar(CLAUDE_MD)
        self.kg("verificar-fontes", agora="2026-01-02T00:00:00Z")
        self.assertEqual(self.item(GATEWAY)["ciclo"]["suspeitoPor"][0]["causa"], "fonte alterada")
        r = self.kg_json("revalidar", WALLET, "--resultado", "alterado", agora="2026-01-03T00:00:00Z")
        self.assertIn(GATEWAY, r["suspeitasPropagadas"])
        self.assertEqual(self.item(GATEWAY)["ciclo"]["suspeitoPor"],
                         [{"id": WALLET, "causa": "revalidado alterado", "em": "2026-01-03T00:00:00Z", "por": "teste",
                           "sessao": "s-teste"}])
        self.assertEqual(self.item(GATEWAY)["ciclo"]["divergencias"], ["dependencia: " + WALLET])
        self.assertEqual(self.kg_json("revalidar", WALLET, "--resultado", "inalterado")["suspeitasRetiradas"], [])
        self.assertEqual(self.item(GATEWAY)["ciclo"]["status"], "suspeito")

    def test_duas_origens_retirar_uma_mantem_a_outra(self):
        self.preparar_gateway()
        self.ligar(GATEWAY, "depende-de", REGRA)
        self.alterar(CLAUDE_MD)
        self.alterar_regra()
        self.kg("verificar-fontes")
        self.assertEqual(sorted(self.origens(GATEWAY)), sorted([WALLET, REGRA]))
        self.kg("revalidar", REGRA, "--resultado", "inalterado")
        c = self.item(GATEWAY)["ciclo"]
        self.assertEqual((c["status"], c["divergencias"], self.origens(GATEWAY)),
                         ("suspeito", ["dependencia: " + WALLET], [WALLET]))
        self.assertEqual(c["statusAntesSuspeita"], "ativo")
        self.kg("revalidar", WALLET, "--resultado", "inalterado")
        c = self.item(GATEWAY)["ciclo"]
        self.assertEqual(c["status"], "ativo")
        for campo in ("divergencias", "suspeitoPor", "statusAntesSuspeita"):
            self.assertNotIn(campo, c)

    def test_volta_ao_status_anterior_conforme_o_prazo(self):
        self.preparar_gateway()
        self.editar_ciclo(GATEWAY, status="vencido", proximaRevisao="2025-12-01T00:00:00Z")
        self.alterar(CLAUDE_MD)
        self.kg("verificar-fontes")
        self.assertEqual(self.item(GATEWAY)["ciclo"]["statusAntesSuspeita"], "vencido")
        self.kg("revalidar", WALLET, "--resultado", "inalterado")
        self.assertEqual(self.item(GATEWAY)["ciclo"]["status"], "vencido")
        # ativo antes, mas o prazo venceu enquanto estava suspeito: volta ativo e lê como vencido
        self.alterar(CLAUDE_MD, "\n<!-- outro -->\n")
        self.kg("verificar-fontes")
        self.assertEqual(self.item(ARESTA_GATEWAY)["ciclo"]["statusAntesSuspeita"], "ativo")
        r = self.kg("revalidar", WALLET, "--resultado", "inalterado", agora="2026-03-01T00:00:00Z")
        self.assertIn("suspeita retirada", r.stdout)
        self.assertEqual(self.item(ARESTA_GATEWAY)["ciclo"]["status"], "ativo")
        self.assertEqual(self.kg_json("mostrar", ARESTA_GATEWAY, agora="2026-03-01T00:00:00Z")["statusEfetivo"], "vencido")

    def test_suspeito_legado_continua_suspeito(self):
        # suspeito antes desta versão, sem divergência registrada: a retirada não pode torná-lo ativo
        self.preparar_gateway()
        self.editar_ciclo(GATEWAY, status="suspeito")
        self.alterar(CLAUDE_MD)
        self.kg("verificar-fontes")
        c = self.item(GATEWAY)["ciclo"]
        self.assertEqual((c["statusAntesSuspeita"], self.origens(GATEWAY)), ("suspeito", [WALLET]))
        self.assertIn(GATEWAY, self.kg_json("revalidar", WALLET, "--resultado", "inalterado")["suspeitasRetiradas"])
        c = self.item(GATEWAY)["ciclo"]
        self.assertEqual(c["status"], "suspeito")
        for campo in ("divergencias", "suspeitoPor", "statusAntesSuspeita"):
            self.assertNotIn(campo, c)

    def test_dependente_com_outra_divergencia(self):
        self.preparar_gateway()
        g = self.grafo()
        for n in g["nos"]:
            if n["id"] == GATEWAY:  # o gateway também tem uma fonte própria, que muda
                n["fontes"] = self.item(REGRA)["fontes"]
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        self.alterar(CLAUDE_MD)
        self.alterar_regra()
        self.kg("verificar-fontes")
        self.assertIn("dependencia: " + WALLET, self.item(GATEWAY)["ciclo"]["divergencias"])
        self.kg("revalidar", WALLET, "--resultado", "inalterado")
        c = self.item(GATEWAY)["ciclo"]
        self.assertEqual(c["status"], "suspeito")
        self.assertEqual(len(c["divergencias"]), 1)
        self.assertTrue(c["divergencias"][0].startswith("alterada: enginex-wallet:internal/withdraw/service.go"))
        self.assertNotIn("suspeitoPor", c)

    def test_dependente_revalidado_depois_nao_e_alterado(self):
        self.preparar_gateway()
        self.alterar(CLAUDE_MD)
        self.kg("verificar-fontes")
        self.kg("revalidar", GATEWAY, "--resultado", "alterado", "--nota", "conferi o gateway")
        antes = self.item(GATEWAY)["ciclo"]
        self.assertNotIn("suspeitoPor", antes)
        r = self.kg_json("revalidar", WALLET, "--resultado", "inalterado")
        self.assertNotIn(GATEWAY, r["suspeitasRetiradas"])
        self.assertEqual(self.item(GATEWAY)["ciclo"], antes)
