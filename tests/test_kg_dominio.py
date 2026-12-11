"""Domínio do nó: vocabulário no schema, validação, CLI, busca e ciclo (spec modelo, "Domínio do nó")."""

import json
import unittest

from kg_apoio import WorkspaceTeste


class SchemaDominiosTest(WorkspaceTeste):
    def _schema(self, dominios):
        caminho = self.dados / "schema.json"
        s = json.loads(caminho.read_text(encoding="utf-8"))
        s["dominios"] = dominios
        caminho.write_text(json.dumps(s), encoding="utf-8")

    def test_id_reservado_rejeitado(self):
        self._schema([{"id": "sem-dominio", "nome": "X", "descricao": ""}])
        r = self.kg("saude", esperar=1)
        self.assertIn("reservado", r.stderr)

    def test_id_duplicado_rejeitado(self):
        self._schema([{"id": "carteira", "nome": "A"}, {"id": "carteira", "nome": "B"}])
        r = self.kg("saude", esperar=1)
        self.assertIn("duplicado", r.stderr)

    def test_schema_sem_dominios_continua_valido(self):
        self._schema([])
        self.criar_base()
        d = self.kg_json("validar")
        self.assertEqual(d["erros"], [])
        self.assertFalse(any("domínio" in a for a in d["avisos"]))


class DominioNoTest(WorkspaceTeste):
    def test_definir_dominio_valido(self):
        self.kg("adicionar-no", "--tipo", "regra-negocio", "--id", "regra-negocio:saque-somente-do-saldo-real",
                "--titulo", "Saque só usa saldo real", "--resumo", "Saque usa só o saldo real livre.",
                "--dominio", "carteira", "--fonte", "conversa:teste")
        self.assertEqual(self.no("regra-negocio:saque-somente-do-saldo-real")["dominio"], "carteira")

    def test_dominio_fora_do_vocabulario(self):
        self.criar_base()
        antes = self.bytes_grafo()
        r = self.kg("atualizar-no", "servico:enginex-wallet", "--dominio", "pagamentos-x", esperar=1)
        self.assertIn("domínio desconhecido", r.stderr)
        self.assertIn("carteira", r.stderr)
        self.assertEqual(antes, self.bytes_grafo())

    def test_grafo_anterior_sem_dominios(self):
        self.criar_base()
        r = self.kg("validar")
        self.assertIn("Grafo válido", r.stdout)
        d = self.kg_json("validar")
        self.assertEqual(d["erros"], [])
        self.assertEqual([a for a in d["avisos"] if "sem domínio" in a],
                         ["serviço sem domínio: servico:enginex-wallet — classifique com 'kg atualizar-no --dominio'"])

    def test_dominio_editado_a_mao_invalido(self):
        self.criar_base()
        g = self.grafo()
        g["nos"][0]["dominio"] = "inexistente"
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        r = self.kg("validar", esperar=1)
        self.assertIn("domínio desconhecido", r.stdout)

    def test_classificar_dominio_sem_rebaixar(self):
        self.criar_base()
        for dia in ("2026-01-09", "2026-01-24"):
            self.kg("revalidar", "servico:enginex-wallet", "--resultado", "inalterado", agora=f"{dia}T00:00:00Z")
        ciclo_antes = self.no("servico:enginex-wallet")["ciclo"]
        self.assertEqual(ciclo_antes["nivel"], 1)
        self.kg("atualizar-no", "servico:enginex-wallet", "--dominio", "carteira", agora="2026-01-25T00:00:00Z")
        no = self.no("servico:enginex-wallet")
        self.assertEqual(no["dominio"], "carteira")
        self.assertEqual(no["ciclo"], ciclo_antes)
        self.kg("atualizar-no", "servico:enginex-wallet", "--sem-dominio", agora="2026-01-26T00:00:00Z")
        no = self.no("servico:enginex-wallet")
        self.assertNotIn("dominio", no)
        self.assertEqual(no["ciclo"], ciclo_antes)

    def test_dominio_junto_de_conteudo(self):
        self.criar_base()
        revisoes = self.no("servico:enginex-wallet")["ciclo"]["revisoes"]
        self.kg("atualizar-no", "servico:enginex-wallet", "--dominio", "carteira", "--resumo", "Ledger e saldos.")
        no = self.no("servico:enginex-wallet")
        self.assertEqual(no["dominio"], "carteira")
        self.assertEqual(no["ciclo"]["revisoes"], revisoes + 1)
        self.assertEqual(no["ciclo"]["historico"][-1]["resultado"], "alterado")
        self.assertEqual(len(no["ciclo"]["historico"]), 1)

    def test_dominio_e_sem_dominio_juntos(self):
        self.criar_base()
        r = self.kg("atualizar-no", "servico:enginex-wallet", "--dominio", "carteira", "--sem-dominio", esperar=1)
        self.assertIn("não os dois", r.stderr)


class DominioConsultasTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        self.criar_base()
        self.kg("atualizar-no", "regra-negocio:saque-exige-kyc-aprovado", "--dominio", "carteira")

    def test_filtrar_busca_por_dominio(self):
        r = self.kg_json("buscar", "saque", "--dominio", "carteira")["resultados"]
        self.assertEqual([x["id"] for x in r], ["regra-negocio:saque-exige-kyc-aprovado"])
        self.assertTrue(all(x["dominio"] == "carteira" for x in r))
        r = self.kg_json("buscar", "saque", "--dominio", "sem-dominio")["resultados"]
        self.assertEqual([x["id"] for x in r], ["servico:enginex-wallet"])
        self.assertIsNone(r[0]["dominio"])

    def test_mostrar_vizinhos_saude_e_pendentes(self):
        self.assertIn("domínio: carteira", self.kg("mostrar", "regra-negocio:saque-exige-kyc-aprovado").stdout)
        self.assertIn("domínio: sem domínio", self.kg("mostrar", "servico:enginex-wallet").stdout)
        v = self.kg_json("vizinhos", "servico:enginex-wallet")
        self.assertEqual(v[0]["no"]["dominio"], "carteira")
        self.assertEqual(self.kg_json("saude")["porDominio"], {"carteira": 1, "sem-dominio": 1})
        p = self.kg_json("pendentes", "--janela-dias", "30", "--dominio", "carteira")
        ids = {x["id"] for x in p}
        self.assertIn("regra-negocio:saque-exige-kyc-aprovado", ids)
        self.assertNotIn("servico:enginex-wallet", ids)
        # a aresta entra pela extremidade com o domínio filtrado
        self.assertIn("servico:enginex-wallet|aplica-regra|regra-negocio:saque-exige-kyc-aprovado", ids)


class RemoverFonteTest(WorkspaceTeste):
    def test_trocar_fonte_removida(self):
        self.criar_base()
        self.kg("atualizar-no", "servico:enginex-wallet", "--fonte", "doc:docs/documentacao-tecnica-da-plataforma-enginex/index.md")
        self.kg("atualizar-no", "servico:enginex-wallet", "--remover-fonte", "codigo:enginex-wallet:CLAUDE.md")
        fontes = self.no("servico:enginex-wallet")["fontes"]
        self.assertEqual([f.get("caminho") for f in fontes], ["docs/documentacao-tecnica-da-plataforma-enginex/index.md"])

    def test_nao_deixa_no_sem_fonte(self):
        self.criar_base()
        r = self.kg("atualizar-no", "servico:enginex-wallet", "--remover-fonte", "codigo:enginex-wallet:CLAUDE.md", esperar=1)
        self.assertIn("ficaria sem fontes", r.stderr)

    def test_fonte_inexistente(self):
        self.criar_base()
        r = self.kg("atualizar-no", "servico:enginex-wallet", "--remover-fonte", "conversa:nada", esperar=1)
        self.assertIn("fonte não encontrada", r.stderr)

    def test_remover_so_o_intervalo_indicado(self):
        self.criar_base()
        rid = "regra-negocio:saque-exige-kyc-aprovado"
        self.kg("atualizar-no", rid, "--fonte", "codigo:enginex-wallet:internal/withdraw/service.go:1-3")
        self.kg("atualizar-no", rid, "--remover-fonte", "codigo:enginex-wallet:internal/withdraw/service.go:4-8")
        self.assertEqual([f["linhas"] for f in self.no(rid)["fontes"]], [[1, 3]])


# ------------------------------------------------------------------ inferência de domínio (change inferir-dominio-no)

from kglib import dominios  # noqa: E402  (o sys.path é preparado por kg_apoio)


def _no(nid, repos=(), dominio=None, origem=None, tags=(), titulo="Item", resumo="Texto neutro sem relação.",
        status="ativo", apelidos=()):
    no = {"id": nid, "tipo": nid.split(":")[0], "titulo": titulo, "resumo": resumo, "tags": list(tags),
          "fontes": [{"tipo": "codigo", "repo": r, "caminho": "x.go"} for r in repos] or [{"tipo": "conversa", "referencia": "x"}],
          "ciclo": {"status": status}}
    if dominio:
        no["dominio"] = dominio
    if origem:
        no["dominioOrigem"] = origem
    if apelidos:
        no["apelidos"] = list(apelidos)
    return no


def _aresta(a, b, tipo="depende-de", prox=0.5, status="ativo"):
    return {"id": f"{a}|{tipo}|{b}", "origem": a, "destino": b, "tipo": tipo, "proximidade": prox, "ciclo": {"status": status}}


SCHEMA_INFERENCIA = {"dominios": [
    {"id": "carteira", "nome": "Carteira e pagamentos", "descricao": "Saldos, ledger, saques e depósitos.",
     "repos": ["enginex-wallet", "enginex-payment"]},
    {"id": "plataforma", "nome": "Plataforma", "descricao": "Gateway, notificações e relatórios.", "repos": ["enginex-gateway"]},
    {"id": "infraestrutura", "nome": "Infraestrutura", "descricao": "Docker, Kafka e deploy.", "repos": ["enginex-env"]},
]}


class SchemaReposTest(WorkspaceTeste):
    def _repos(self, mapa):
        caminho = self.dados / "schema.json"
        s = json.loads(caminho.read_text(encoding="utf-8"))
        for d in s["dominios"]:
            if d["id"] in mapa:
                d["repos"] = mapa[d["id"]]
        caminho.write_text(json.dumps(s), encoding="utf-8")

    def test_repositorio_em_dois_dominios_falha_no_validar(self):
        self._repos({"carteira": ["enginex-wallet"], "plataforma": ["enginex-wallet"]})
        r = self.kg("validar", esperar=1)
        self.assertIn("enginex-wallet", r.stderr)
        self.assertIn("repetido", r.stderr)

    def test_repositorio_repetido_no_mesmo_dominio_falha(self):
        self._repos({"carteira": ["enginex-wallet", "enginex-wallet"]})
        self.assertIn("repetido", self.kg("validar", esperar=1).stderr)

    def test_repos_deve_ser_lista_de_textos(self):
        for invalido in ("enginex-wallet", [1], [""]):
            self._repos({"carteira": invalido})
            self.assertIn("lista de nomes de repositório", self.kg("validar", esperar=1).stderr)

    def test_mapa_valido_e_aviso_de_repositorio_sem_dominio(self):
        self._repos({"carteira": ["enginex-wallet"]})
        self.criar_base()
        d = self.kg_json("validar")
        self.assertEqual(d["erros"], [])
        self.assertFalse([a for a in d["avisos"] if "sem domínio mapeado" in a])

    def test_aviso_quando_fonte_cita_repo_nao_mapeado(self):
        self._repos({"carteira": ["enginex-wallet"]})
        self.criar_base()
        g = self.grafo()
        g["nos"][0]["fontes"].append({"tipo": "codigo", "repo": "enginex-novo", "caminho": "a.go", "hash": "x"})
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        avisos = self.kg_json("validar")["avisos"]
        self.assertTrue([a for a in avisos if a.startswith("repositório sem domínio mapeado: enginex-novo")], avisos)

    def test_repos_sem_dominio_pulam_o_aviso(self):
        self._repos({"carteira": ["enginex-wallet"]})
        self.criar_base()
        g = self.grafo()
        g["nos"][0]["fontes"] += [{"tipo": "codigo", "repo": "enginex-admin", "caminho": "a.go", "hash": "x"},
                                  {"tipo": "codigo", "repo": "enginex-novo", "caminho": "b.go", "hash": "x"}]
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        schema = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
        schema["reposSemDominio"] = ["enginex-admin"]
        (self.dados / "schema.json").write_text(json.dumps(schema), encoding="utf-8")
        avisos = [a for a in self.kg_json("validar")["avisos"] if "sem domínio mapeado" in a]
        self.assertEqual(len(avisos), 1)
        self.assertIn("enginex-novo", avisos[0])

    def test_repos_sem_dominio_e_validado(self):
        for invalido, trecho in ((["enginex-wallet"], "reposSemDominio e em dominios[carteira].repos"),
                                 (["a", "a"], "repetido em reposSemDominio"), ("a", "lista de nomes"), ([3], "lista de nomes")):
            self._repos({"carteira": ["enginex-wallet"]})
            schema = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
            schema["reposSemDominio"] = invalido
            (self.dados / "schema.json").write_text(json.dumps(schema), encoding="utf-8")
            self.assertIn(trecho, self.kg("validar", esperar=1).stderr)

    def test_servico_com_escolha_explicita_nao_avisa_sem_dominio(self):
        self.kg("adicionar-no", "--tipo", "servico", "--titulo", "Isolado", "--resumo", "r", "--fonte", "conversa:x", "--sem-dominio")
        self.kg("adicionar-no", "--tipo", "servico", "--titulo", "Esquecido", "--resumo", "r", "--fonte", "conversa:x")
        avisos = [a for a in self.kg_json("validar")["avisos"] if a.startswith("serviço sem domínio")]
        self.assertEqual(len(avisos), 1)
        self.assertIn("servico:esquecido", avisos[0])

    def test_dominio_origem_invalido_e_erro(self):
        self.criar_base()
        g = self.grafo()
        g["nos"][0]["dominioOrigem"] = "talvez"
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        self.assertIn("dominioOrigem", self.kg("validar", esperar=1).stdout)


class InferirSinaisTest(unittest.TestCase):
    """`dominios.inferir` por sinal, sobre grafos montados à mão."""

    def inferir(self, no, nos=(), arestas=()):
        grafo = {"nos": [no, *nos], "arestas": list(arestas)}
        return dominios.inferir(grafo, no, SCHEMA_INFERENCIA)

    def test_repositorio_mapeado(self):
        r = self.inferir(_no("servico:a", repos=["enginex-wallet"]))
        self.assertEqual((r["dominio"], r["confianca"], r["motivo"]), ("carteira", 1.0, "repositório enginex-wallet"))
        self.assertEqual(r["sinais"], ["repo"])

    def test_repositorio_nao_mapeado_nao_tem_sinal(self):
        r = self.inferir(_no("servico:a", repos=["enginex-desconhecido"]))
        self.assertEqual((r["dominio"], r["candidatos"], r["sinais"]), (None, [], []))

    def test_repositorios_de_dominios_diferentes_empatam(self):
        r = self.inferir(_no("servico:a", repos=["enginex-gateway", "enginex-env"]))
        self.assertIsNone(r["dominio"])
        self.assertEqual({c["dominio"] for c in r["candidatos"]}, {"plataforma", "infraestrutura"})
        self.assertEqual([c["confianca"] for c in r["candidatos"]], [0.5, 0.5])

    def test_dois_repositorios_do_mesmo_dominio(self):
        r = self.inferir(_no("servico:a", repos=["enginex-wallet", "enginex-payment"]))
        self.assertEqual((r["dominio"], r["motivo"]), ("carteira", "repositórios enginex-payment, enginex-wallet"))

    def test_dois_vizinhos_do_mesmo_dominio_aplicam_um_nao(self):
        alvo = _no("conceito:x")
        v1, v2 = _no("servico:v1", dominio="carteira"), _no("servico:v2", dominio="carteira")
        um = self.inferir(alvo, [v1], [_aresta("conceito:x", "servico:v1")])
        self.assertIsNone(um["dominio"])
        self.assertEqual(um["candidatos"][0]["dominio"], "carteira")
        dois = self.inferir(alvo, [v1, v2], [_aresta("conceito:x", "servico:v1"), _aresta("servico:v2", "conceito:x")])
        self.assertEqual(dois["dominio"], "carteira")
        self.assertIn("2 vizinhos em carteira", dois["motivo"])

    def test_vizinho_inferido_vale_metade(self):
        alvo = _no("conceito:x")
        decl = _no("servico:v1", dominio="carteira", origem="declarado")
        inf1, inf2 = _no("servico:v2", dominio="plataforma", origem="inferido"), _no("servico:v3", dominio="plataforma", origem="inferido")
        arestas = [_aresta("conceito:x", i) for i in ("servico:v1", "servico:v2", "servico:v3")]
        r = self.inferir(alvo, [decl, inf1, inf2], arestas)
        # carteira pesa 1 e plataforma 0,5 + 0,5; a vantagem some: nada é aplicado
        self.assertIsNone(r["dominio"])
        self.assertEqual({c["dominio"] for c in r["candidatos"]}, {"carteira", "plataforma"})

    def test_vizinhos_ponderados_pela_proximidade(self):
        alvo = _no("conceito:x")
        a, b, c = (_no(f"servico:{n}", dominio=d) for n, d in (("a", "carteira"), ("b", "carteira"), ("c", "plataforma")))
        arestas = [_aresta("conceito:x", "servico:a", prox=0.9), _aresta("conceito:x", "servico:b", prox=0.9),
                   _aresta("conceito:x", "servico:c", prox=0.1)]
        self.assertEqual(self.inferir(alvo, [a, b, c], arestas)["dominio"], "carteira")

    def test_arestas_e_vizinhos_obsoletos_nao_contam(self):
        alvo = _no("conceito:x")
        v1, v2 = _no("servico:v1", dominio="carteira"), _no("servico:v2", dominio="carteira", status="obsoleto")
        v3 = _no("servico:v3", dominio="carteira")
        arestas = [_aresta("conceito:x", "servico:v1"), _aresta("conceito:x", "servico:v2"),
                   _aresta("conceito:x", "servico:v3", status="obsoleto")]
        self.assertIsNone(self.inferir(alvo, [v1, v2, v3], arestas)["dominio"])

    def test_tarefa(self):
        alvo = _no("conceito:x", tags=["tarefa-pix"])
        irmaos = [_no(f"conceito:i{i}", dominio="infraestrutura", tags=["tarefa-pix"]) for i in range(3)]
        outro = _no("conceito:o", dominio="carteira", tags=["tarefa-outra"])
        r = self.inferir(alvo, irmaos + [outro])
        self.assertEqual((r["dominio"], r["sinais"]), ("infraestrutura", ["tarefa"]))
        self.assertIn("tarefa tarefa-pix: 3 nós em infraestrutura", r["motivo"])
        self.assertIsNone(self.inferir(alvo, irmaos[:1])["dominio"], "um só nó da tarefa não basta")

    def test_texto_sozinho_nunca_aplica(self):
        r = self.inferir(_no("conceito:x", titulo="Saldos do ledger", resumo="Saques e depósitos do ledger."))
        self.assertEqual(r["sinais"], ["texto"])
        self.assertIsNone(r["dominio"])
        self.assertEqual(r["candidatos"][0]["dominio"], "carteira")
        self.assertLessEqual(r["candidatos"][0]["confianca"], 0.5)
        self.assertIn("texto:", r["candidatos"][0]["motivo"])

    def test_texto_sem_termos_em_comum(self):
        r = self.inferir(_no("conceito:x", titulo="Banana", resumo="Maçã e pera."))
        self.assertEqual((r["dominio"], r["candidatos"], r["sinais"]), (None, [], []))

    def test_sinais_se_somam(self):
        alvo = _no("conceito:x", repos=["enginex-env"], resumo="Docker em deploy.")
        r = self.inferir(alvo)
        self.assertEqual(r["dominio"], "infraestrutura")
        self.assertEqual(r["sinais"], ["repo", "texto"])
        self.assertTrue(r["motivo"].startswith("repositório enginex-env; texto:"))

    def test_sinal_forte_vence_texto_discordante(self):
        alvo = _no("conceito:x", repos=["enginex-wallet"], resumo="Docker, Kafka e deploy.")
        self.assertEqual(self.inferir(alvo)["dominio"], "carteira")

    def test_nao_le_o_dominio_do_proprio_no(self):
        alvo = _no("servico:a", repos=["enginex-wallet"], dominio="plataforma")
        self.assertEqual(self.inferir(alvo)["dominio"], "carteira")

    def test_schema_sem_dominios(self):
        no = _no("servico:a", repos=["enginex-wallet"])
        r = dominios.inferir({"nos": [no], "arestas": []}, no, {"dominios": []})
        self.assertEqual((r["dominio"], r["candidatos"]), (None, []))

    def test_elegibilidade(self):
        self.assertTrue(dominios.elegivel(_no("servico:a")))
        self.assertFalse(dominios.elegivel(_no("servico:a", dominio="carteira")))
        self.assertFalse(dominios.elegivel(_no("servico:a", origem="nenhum")))
        self.assertFalse(dominios.elegivel(_no("endpoint:a", tags=["extraido"])))
        self.assertFalse(dominios.elegivel(_no("servico:a", status="obsoleto")))
        vazio = {"nos": [], "arestas": []}
        for no in (_no("servico:a", origem="nenhum", repos=["enginex-wallet"]),
                   _no("endpoint:a", repos=["enginex-wallet"], tags=["extraido"]),
                   _no("servico:a", repos=["enginex-wallet"], status="obsoleto")):
            self.assertEqual(dominios.sugerir(vazio, no, SCHEMA_INFERENCIA), [], no["id"])
        self.assertEqual(dominios.sugerir(vazio, _no("servico:a", repos=["enginex-wallet"]), SCHEMA_INFERENCIA)[0]["dominio"],
                         "carteira")


class InferirNaCriacaoTest(WorkspaceTeste):
    """Cenários do spec: criação, empate, escolha explícita e ligação."""

    def setUp(self):
        super().setUp()
        s = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
        mapa = {"carteira": ["enginex-wallet"], "plataforma": ["enginex-gateway"], "infraestrutura": ["enginex-env"]}
        for d in s["dominios"]:
            if d["id"] in mapa:
                d["repos"] = mapa[d["id"]]
        (self.dados / "schema.json").write_text(json.dumps(s), encoding="utf-8")
        for repo in ("enginex-gateway", "enginex-env"):
            pasta = self.tmp / "enginex-projects" / repo
            pasta.mkdir(parents=True)
            (pasta / "README.md").write_text("# x\n", encoding="utf-8")

    def novo(self, titulo, *extra):
        return self.kg_json("adicionar-no", "--tipo", "conceito", "--titulo", titulo, "--resumo", "Texto neutro sem relação.", *extra)

    def test_fonte_em_repositorio_mapeado(self):
        r = self.novo("Saldo do ledger", "--fonte", "codigo:enginex-wallet:internal/withdraw/service.go:4-8")
        self.assertEqual(r["dominioInferido"]["dominio"], "carteira")
        self.assertIn("repositório enginex-wallet", r["dominioInferido"]["motivo"])
        no = self.no("conceito:saldo-do-ledger")
        self.assertEqual((no["dominio"], no["dominioOrigem"]), ("carteira", "inferido"))
        self.assertNotIn("dominioInferido", no, "a inferência só acompanha a resposta")

    def test_inferencia_nao_conta_como_revalidacao(self):
        self.novo("Saldo", "--fonte", "codigo:enginex-wallet:CLAUDE.md")
        c = self.no("conceito:saldo")["ciclo"]
        self.assertEqual((c["revisoes"], c["nivel"], c["historico"]), (0, 0, []))
        self.assertEqual(self.no("conceito:saldo")["origem"], {"criadoPor": "teste", "sessao": "s-teste"})

    def test_dominio_informado_prevalece_e_e_declarado(self):
        self.novo("Saldo", "--dominio", "plataforma", "--fonte", "codigo:enginex-wallet:CLAUDE.md")
        no = self.no("conceito:saldo")
        self.assertEqual((no["dominio"], no["dominioOrigem"]), ("plataforma", "declarado"))

    def test_sinais_empatados_gravam_sem_dominio_e_sugerem(self):
        r = self.novo("Misto", "--fonte", "codigo:enginex-gateway:README.md", "--fonte", "codigo:enginex-env:README.md")
        self.assertNotIn("dominioInferido", r)
        self.assertEqual({c["dominio"] for c in r["dominioSugerido"]}, {"plataforma", "infraestrutura"})
        no = self.no("conceito:misto")
        self.assertNotIn("dominio", no)
        self.assertNotIn("dominioOrigem", no)

    def test_texto_cli_da_inferencia_e_da_sugestao(self):
        out = self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Saldo", "--resumo", "Neutro.",
                      "--fonte", "codigo:enginex-wallet:CLAUDE.md").stdout
        self.assertIn("domínio inferido: carteira", out)
        out = self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Misto", "--resumo", "Neutro.",
                      "--fonte", "codigo:enginex-gateway:README.md", "--fonte", "codigo:enginex-env:README.md").stdout
        self.assertIn("domínio sugerido: plataforma", out)

    def test_sem_dominio_explicito_nunca_recebe_inferido(self):
        self.novo("Isolado", "--sem-dominio", "--fonte", "codigo:enginex-wallet:CLAUDE.md")
        no = self.no("conceito:isolado")
        self.assertEqual((no.get("dominio"), no["dominioOrigem"]), (None, "nenhum"))
        for i in (1, 2):
            self.novo(f"Carteira {i}", "--dominio", "carteira", "--fonte", "conversa:x")
            self.kg("ligar", "conceito:isolado", "depende-de", f"conceito:carteira-{i}", "--descricao", "usa o saldo")
        no = self.no("conceito:isolado")
        self.assertEqual((no.get("dominio"), no["dominioOrigem"]), (None, "nenhum"))
        self.kg("manutencao", "--inferir-dominios")
        self.assertNotIn("dominio", self.no("conceito:isolado"))

    def test_dominio_e_sem_dominio_juntos_na_criacao(self):
        r = self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "X", "--resumo", "r", "--fonte", "conversa:x",
                    "--dominio", "carteira", "--sem-dominio", esperar=1)
        self.assertIn("não os dois", r.stderr)

    def test_ligacao_completa_a_inferencia(self):
        for i in (1, 2):
            self.novo(f"Carteira {i}", "--dominio", "carteira", "--fonte", "conversa:x")
        r = self.novo("Sem sinais", "--fonte", "conversa:x")
        self.assertNotIn("dominioSugerido", r)
        a1 = self.kg_json("ligar", "conceito:sem-sinais", "depende-de", "conceito:carteira-1", "--descricao", "usa o saldo")
        self.assertNotIn("dominioInferido", a1, "um vizinho só não basta")
        self.assertNotIn("dominio", self.no("conceito:sem-sinais"))
        antes = self.no("conceito:carteira-1")
        a2 = self.kg_json("ligar", "conceito:sem-sinais", "depende-de", "conceito:carteira-2", "--descricao", "usa o saldo")
        self.assertEqual(a2["dominioInferido"]["no"], "conceito:sem-sinais")
        self.assertEqual(a2["dominioInferido"]["dominio"], "carteira")
        self.assertIn("2 vizinhos em carteira", a2["dominioInferido"]["motivo"])
        no = self.no("conceito:sem-sinais")
        self.assertEqual((no["dominio"], no["dominioOrigem"]), ("carteira", "inferido"))
        self.assertEqual(no["ciclo"]["historico"], [], "classificar não revalida")
        self.assertEqual(self.no("conceito:carteira-1"), antes, "o outro lado não muda")

    def test_texto_cli_do_ligar_informa_a_inferencia(self):
        for i in (1, 2):
            self.novo(f"Carteira {i}", "--dominio", "carteira", "--fonte", "conversa:x")
        self.novo("Sem sinais", "--fonte", "conversa:x")
        self.kg("ligar", "conceito:sem-sinais", "depende-de", "conceito:carteira-1", "--descricao", "usa")
        out = self.kg("ligar", "conceito:sem-sinais", "depende-de", "conceito:carteira-2", "--descricao", "usa").stdout
        self.assertIn("domínio inferido para conceito:sem-sinais: carteira", out)

    def test_ligar_nunca_muda_o_dominio_de_quem_ja_tem(self):
        for i in (1, 2):
            self.novo(f"Carteira {i}", "--dominio", "carteira", "--fonte", "conversa:x")
        self.novo("Plataforma", "--dominio", "plataforma", "--fonte", "conversa:x")
        for i in (1, 2):
            self.kg("ligar", "conceito:plataforma", "depende-de", f"conceito:carteira-{i}", "--descricao", "usa")
        self.assertEqual(self.no("conceito:plataforma")["dominio"], "plataforma")

    def test_reenviar_o_mesmo_dominio_nao_promove_nem_reescreve_a_origem(self):
        self.novo("Saldo", "--fonte", "codigo:enginex-wallet:CLAUDE.md")
        antes = self.no("conceito:saldo")
        self.assertEqual(antes["dominioOrigem"], "inferido")
        r = self.kg("atualizar-no", "conceito:saldo", "--dominio", "carteira", agora="2026-02-01T00:00:00Z")
        self.assertIn("nada mudou", r.stdout)
        self.assertEqual(self.no("conceito:saldo"), antes)
        self.kg("atualizar-no", "conceito:saldo", "--dominio", "plataforma")
        self.assertEqual(self.no("conceito:saldo")["dominioOrigem"], "declarado")

    def test_atualizar_no_grava_a_origem_e_a_escolha_explicita(self):
        self.novo("Saldo", "--fonte", "codigo:enginex-wallet:CLAUDE.md")
        self.kg("atualizar-no", "conceito:saldo", "--dominio", "plataforma")
        self.assertEqual(self.no("conceito:saldo")["dominioOrigem"], "declarado")
        self.kg("atualizar-no", "conceito:saldo", "--sem-dominio")
        no = self.no("conceito:saldo")
        self.assertEqual((no.get("dominio"), no["dominioOrigem"]), (None, "nenhum"))
        self.assertEqual(no["ciclo"]["historico"], [], "só domínio não revalida")
        self.kg("manutencao", "--inferir-dominios")
        self.assertNotIn("dominio", self.no("conceito:saldo"), "a escolha explícita não é desfeita pelo lote")
        self.kg("atualizar-no", "conceito:saldo", "--dominio", "carteira")
        self.assertEqual(self.no("conceito:saldo")["dominioOrigem"], "declarado")


class SugestaoNaLeituraTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        for i in (1, 2):
            self.kg("adicionar-no", "--tipo", "servico", "--titulo", f"Carteira {i}", "--resumo", "Neutro.",
                    "--dominio", "carteira", "--fonte", "conversa:x")
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Solto", "--resumo", "Neutro.", "--fonte", "conversa:x")

    def test_mostrar_sugere_sem_gravar(self):
        self.kg("ligar", "conceito:solto", "depende-de", "servico:carteira-1", "--descricao", "usa")
        antes = self.bytes_grafo()
        d = self.kg_json("mostrar", "conceito:solto")
        self.assertEqual(d["dominioSugerido"][0]["dominio"], "carteira")
        self.assertEqual(set(d["dominioSugerido"][0]), {"dominio", "confianca", "motivo"})
        self.assertLess(d["dominioSugerido"][0]["confianca"], 0.6)
        self.assertNotIn("dominio", d)
        self.assertIn("domínio sugerido: carteira", self.kg("mostrar", "conceito:solto").stdout)
        self.assertEqual(self.bytes_grafo(), antes, "mostrar não grava")

    def test_sem_candidatos_ou_com_dominio_nao_traz_sugestao(self):
        self.assertNotIn("dominioSugerido", self.kg_json("mostrar", "conceito:solto"))
        self.assertNotIn("dominioSugerido", self.kg_json("mostrar", "servico:carteira-1"))
        self.kg("atualizar-no", "conceito:solto", "--sem-dominio")
        self.kg("ligar", "conceito:solto", "depende-de", "servico:carteira-1", "--descricao", "usa")
        self.assertNotIn("dominioSugerido", self.kg_json("mostrar", "conceito:solto"))
        self.assertIn("escolha explícita", self.kg("mostrar", "conceito:solto").stdout)

    def test_dominio_inferido_aparece_no_texto(self):
        for i in (1, 2):
            self.kg("ligar", "conceito:solto", "depende-de", f"servico:carteira-{i}", "--descricao", "usa")
        self.assertIn("domínio: carteira (inferido)", self.kg("mostrar", "conceito:solto").stdout)


class InferenciaEmLoteTest(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        # nós criados antes de o schema mapear os repositórios: ficam sem domínio
        self.kg("adicionar-no", "--tipo", "servico", "--id", "servico:enginex-wallet", "--titulo", "enginex-wallet",
                "--resumo", "Ledger.", "--fonte", "codigo:enginex-wallet:CLAUDE.md")
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Sem sinais", "--resumo", "Neutro.", "--fonte", "conversa:x")
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Escolheu", "--resumo", "Neutro.", "--fonte", "conversa:x",
                "--sem-dominio")
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Declarado", "--resumo", "Neutro.", "--fonte", "conversa:x",
                "--dominio", "plataforma")
        self.kg("ligar", "conceito:sem-sinais", "depende-de", "conceito:declarado", "--descricao", "usa")
        self.kg("ligar", "conceito:escolheu", "depende-de", "servico:enginex-wallet", "--descricao", "usa")
        s = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
        for d in s["dominios"]:
            if d["id"] == "carteira":
                d["repos"] = ["enginex-wallet"]
        (self.dados / "schema.json").write_text(json.dumps(s), encoding="utf-8")

    def test_lote_so_muda_os_classificados(self):
        antes = self.grafo()
        r = self.kg_json("manutencao", "--inferir-dominios")
        self.assertEqual([(c["id"], c["dominio"]) for c in r["classificados"]], [("servico:enginex-wallet", "carteira")])
        self.assertIn("repositório enginex-wallet", r["classificados"][0]["motivo"])
        self.assertEqual([s["id"] for s in r["semClassificacao"]], ["conceito:sem-sinais"])
        self.assertEqual(set(r["semClassificacao"][0]), {"id", "candidatos"})
        depois = self.grafo()
        mudados = [n["id"] for n, m in zip(antes["nos"], depois["nos"]) if n != m]
        self.assertEqual(len(antes["nos"]), len(depois["nos"]))
        self.assertEqual(mudados, ["servico:enginex-wallet"])
        self.assertEqual(antes["arestas"], depois["arestas"])
        wallet = self.no("servico:enginex-wallet")
        self.assertEqual((wallet["dominio"], wallet["dominioOrigem"]), ("carteira", "inferido"))
        self.assertEqual(wallet["ciclo"], next(n for n in antes["nos"] if n["id"] == wallet["id"])["ciclo"], "o ciclo não é tocado")
        self.assertEqual(wallet["origem"]["atualizadoPor"], "teste")

    def test_lote_e_idempotente(self):
        self.kg("manutencao", "--inferir-dominios")
        depois = self.bytes_grafo()
        r = self.kg_json("manutencao", "--inferir-dominios")
        self.assertEqual(r["classificados"], [])
        self.assertEqual(self.bytes_grafo(), depois)

    def test_vizinho_classificado_na_propria_execucao_nao_conta(self):
        # "Novo" liga-se a um nó declarado de carteira e a um nó de wallet ainda sem domínio. O lote classifica o wallet pelo
        # repositório, mas esse nó recém-classificado não conta como vizinho de "Novo": ele fica com 1 vizinho forte (0,5).
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Decl carteira", "--resumo", "Neutro.", "--fonte", "conversa:x",
                "--dominio", "carteira")
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Novo", "--resumo", "Neutro.", "--fonte", "conversa:x")
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Outro wallet", "--resumo", "Neutro.",
                "--fonte", "codigo:enginex-wallet:CLAUDE.md")  # o repositório já está mapeado: classifica na criação
        for alvo in ("conceito:decl-carteira", "conceito:outro-wallet"):
            self.kg("ligar", "conceito:novo", "depende-de", alvo, "--descricao", "usa")
        g = self.grafo()  # a criação e o ligar já classificaram os dois; desfaz à mão para o lote ter o que fazer
        for n in g["nos"]:
            if n["id"] in ("conceito:novo", "conceito:outro-wallet"):
                del n["dominio"], n["dominioOrigem"]
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        r = self.kg_json("manutencao", "--inferir-dominios")
        self.assertEqual({c["id"] for c in r["classificados"]}, {"conceito:outro-wallet", "servico:enginex-wallet"})
        sem = {x["id"]: x["candidatos"] for x in r["semClassificacao"]}
        self.assertEqual(sem["conceito:novo"][0]["dominio"], "carteira")
        self.assertLess(sem["conceito:novo"][0]["confianca"], 0.6)
        self.assertNotIn("dominio", self.no("conceito:novo"))

    def test_lote_sem_dominios_no_schema(self):
        s = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
        s["dominios"] = []
        (self.dados / "schema.json").write_text(json.dumps(s), encoding="utf-8")
        antes = self.bytes_grafo()
        r = self.kg("manutencao", "--inferir-dominios", "--json", esperar=1)
        self.assertIn("DOMINIOS_AUSENTES", r.stderr)
        self.assertEqual(self.bytes_grafo(), antes)

    def test_manutencao_padrao_nao_infere(self):
        self.kg("manutencao")
        self.assertNotIn("dominio", self.no("servico:enginex-wallet"))
        self.assertIn("vencidosMarcados", self.kg_json("manutencao"))

    def test_lote_nao_toca_extraidos_nem_obsoletos(self):
        base = self.grafo()["nos"][0]
        fonte = [{"tipo": "codigo", "repo": "enginex-wallet", "caminho": "CLAUDE.md", "hash": "sha256:x"}]
        extraido = {"id": "endpoint:wallet-extraido", "tipo": "endpoint", "titulo": "GET /x", "resumo": "Rota extraída.",
                    "tags": ["extraido"], "fontes": fonte, "ciclo": dict(base["ciclo"]), "origem": {"criadoPor": "extracao"}}
        obsoleto_ciclo = dict(base["ciclo"], status="obsoleto")
        obsoleto = {"id": "conceito:obsoleto-wallet", "tipo": "conceito", "titulo": "Velho", "resumo": "Obsoleto.",
                    "tags": [], "fontes": fonte, "ciclo": obsoleto_ciclo, "origem": {"criadoPor": "teste"}}
        g = self.grafo()
        g["nos"] += [extraido, obsoleto]
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        r = self.kg_json("manutencao", "--inferir-dominios")
        self.assertEqual([c["id"] for c in r["classificados"]], ["servico:enginex-wallet"])
        self.assertNotIn("endpoint:wallet-extraido", [x["id"] for x in r["semClassificacao"]])
        self.assertNotIn("conceito:obsoleto-wallet", [x["id"] for x in r["semClassificacao"]])
        self.assertEqual(self.no("endpoint:wallet-extraido"), extraido)
        self.assertEqual(self.no("conceito:obsoleto-wallet"), obsoleto)

    def test_resultado_do_lote_nao_depende_da_ordem_dos_nos(self):
        # a ordem em que `grafo["nos"]` chega ao lote não muda o resultado (avaliação contra o estado do início da passada)
        from kglib import dominios as dom

        def montar():
            nos = [_no("servico:w", repos=["enginex-wallet"]), _no("conceito:c1", tags=["tarefa-x"]),
                   _no("conceito:c2", tags=["tarefa-x"]), _no("conceito:c3", tags=["tarefa-x"]),
                   _no("conceito:decl", dominio="infraestrutura", tags=["tarefa-x"], origem="declarado"),
                   _no("conceito:d2", dominio="infraestrutura", tags=["tarefa-x"], origem="declarado"),
                   _no("conceito:d3", dominio="infraestrutura", tags=["tarefa-x"], origem="declarado"),
                   _no("conceito:v", repos=["enginex-payment"])]
            arestas = [_aresta("conceito:c1", "servico:w"), _aresta("conceito:c2", "servico:w"),
                       _aresta("conceito:v", "conceito:c1"), _aresta("conceito:v", "conceito:c2")]
            return {"nos": nos, "arestas": arestas}

        def rodar(inverter):
            g = montar()
            if inverter:
                g["nos"].reverse()
            r = dom.inferir_lote(g, SCHEMA_INFERENCIA, "t", "s", None)
            return r, {n["id"]: (n.get("dominio"), n.get("dominioOrigem")) for n in g["nos"]}

        (r1, estado1), (r2, estado2) = rodar(False), rodar(True)
        self.assertEqual(r1, r2)
        self.assertEqual(estado1, estado2)
        self.assertTrue(r1["classificados"])

    def test_lote_nao_conta_classificados_da_propria_execucao(self):
        # seis nós de wallet viram carteira pelo repositório; o nó "alvo", da mesma tarefa, não pode ser empurrado por eles
        g = {"nos": [_no(f"conceito:w{i}", repos=["enginex-wallet"], tags=["tarefa-x"]) for i in range(6)]
                    + [_no("conceito:alvo", tags=["tarefa-x"])], "arestas": []}
        r = dominios.inferir_lote(g, SCHEMA_INFERENCIA, "t", "s", None)
        self.assertEqual(len(r["classificados"]), 6)
        self.assertEqual([x["id"] for x in r["semClassificacao"]], ["conceito:alvo"])
        self.assertNotIn("dominio", g["nos"][-1])


class ConflitoRepositorioTarefaTest(unittest.TestCase):
    """O repositório não vence uma tarefa com maioria clara; conflito sem vitória clara não é classificado."""

    def inferir(self, no, outros):
        return dominios.inferir({"nos": [no, *outros], "arestas": []}, no, SCHEMA_INFERENCIA)

    def irmaos(self, *dominios_):
        return [_no(f"conceito:i{i}", dominio=d, origem="declarado", tags=["tarefa-x"]) for i, d in enumerate(dominios_)]

    def test_tarefa_com_maioria_clara_vence_o_repositorio(self):
        alvo = _no("conceito:x", repos=["enginex-wallet"], tags=["tarefa-x"])
        r = self.inferir(alvo, self.irmaos("infraestrutura", "infraestrutura", "infraestrutura"))
        self.assertEqual(r["dominio"], "infraestrutura")
        self.assertFalse(r["conflito"])
        self.assertTrue(r["motivo"].startswith("repositório enginex-wallet diverge; tarefa tarefa-x: 3 nós em infraestrutura"))
        self.assertNotIn("repo", r["sinais"])

    def test_tarefa_sem_maioria_clara_nao_classifica(self):
        alvo = _no("conceito:x", repos=["enginex-wallet"], tags=["tarefa-x"])
        # 3 em infraestrutura e 2 em plataforma: 60% < 70%
        r = self.inferir(alvo, self.irmaos("infraestrutura", "infraestrutura", "infraestrutura", "plataforma", "plataforma"))
        self.assertIsNone(r["dominio"])
        self.assertTrue(r["conflito"])
        self.assertEqual({c["dominio"] for c in r["candidatos"]}, {"carteira", "infraestrutura"})

    def test_tarefa_pequena_nao_vence_o_repositorio(self):
        alvo = _no("conceito:x", repos=["enginex-wallet"], tags=["tarefa-x"])
        r = self.inferir(alvo, self.irmaos("infraestrutura", "infraestrutura"))
        self.assertIsNone(r["dominio"])
        self.assertTrue(r["conflito"])

    def test_tarefa_que_concorda_com_o_repositorio_nao_e_conflito(self):
        alvo = _no("conceito:x", repos=["enginex-wallet"], tags=["tarefa-x"])
        r = self.inferir(alvo, self.irmaos("carteira"))
        self.assertEqual(r["dominio"], "carteira")
        self.assertFalse(r["conflito"])

    def test_vizinho_inferido_na_tarefa_vale_metade(self):
        alvo = _no("conceito:x", repos=["enginex-wallet"], tags=["tarefa-x"])
        irmaos = [_no(f"conceito:i{i}", dominio="infraestrutura", origem="inferido", tags=["tarefa-x"]) for i in range(4)]
        r = self.inferir(alvo, irmaos)  # força 2/3: a tarefa não vence com força parcial
        self.assertIsNone(r["dominio"])
        self.assertTrue(r["conflito"])


class LimiaresTest(unittest.TestCase):
    """Fronteira exata dos limiares de aplicação: confiança 0.6 e vantagem 0.2."""

    def test_decidir_na_fronteira(self):
        self.assertTrue(dominios.decidir(0.6, 0.0))
        self.assertFalse(dominios.decidir(0.59, 0.0))
        self.assertTrue(dominios.decidir(0.8, 0.6))
        self.assertFalse(dominios.decidir(0.79, 0.6))
        self.assertTrue(dominios.decidir(1.0, 0.8))
        self.assertFalse(dominios.decidir(1.0, 0.81))

    def _vizinhos_com_certeza(self, certeza):
        """Um vizinho declarado e outro inferido de carteira: força 1.5; confiança = 1.5 / certeza."""
        alvo = _no("conceito:x")
        v1, v2 = _no("servico:a", dominio="carteira", origem="declarado"), _no("servico:b", dominio="carteira", origem="inferido")
        grafo = {"nos": [alvo, v1, v2], "arestas": [_aresta("conceito:x", "servico:a"), _aresta("conceito:x", "servico:b")]}
        from unittest import mock
        with mock.patch.object(dominios, "VIZINHOS_CERTEZA", certeza):
            return dominios.inferir(grafo, alvo, SCHEMA_INFERENCIA)

    def test_confianca_exata_0_6_aplica_e_0_59_nao(self):
        r = self._vizinhos_com_certeza(2.5)  # 1.5 / 2.5 = 0.6
        self.assertEqual((r["dominio"], r["confianca"]), ("carteira", 0.6))
        r = self._vizinhos_com_certeza(1.5 / 0.59)  # 0.59
        self.assertIsNone(r["dominio"])
        self.assertEqual(r["candidatos"][0]["confianca"], 0.59)

    def test_vantagem_0_2_aplica_e_0_19_empata(self):
        # dois domínios com 1 vizinho declarado cada; a proximidade ajusta a partilha entre eles
        def com_partilha(prox_a, prox_b):
            alvo = _no("conceito:x")
            a, b = _no("servico:a", dominio="carteira", origem="declarado"), _no("servico:b", dominio="plataforma", origem="declarado")
            g = {"nos": [alvo, a, b], "arestas": [_aresta("conceito:x", "servico:a", prox=prox_a),
                                                  _aresta("conceito:x", "servico:b", prox=prox_b)]}
            return dominios.inferir(g, alvo, SCHEMA_INFERENCIA)
        # força 1.0; confianças 0.6 e 0.4: vantagem 0.2 → aplica
        r = com_partilha(0.6, 0.4)
        self.assertEqual((r["dominio"], r["confianca"]), ("carteira", 0.6))
        # 0.595 e 0.405: confiança 0.595 (< 0.6) e vantagem 0.19 → empata
        r = com_partilha(0.595, 0.405)
        self.assertIsNone(r["dominio"])
        self.assertEqual([c["dominio"] for c in r["candidatos"]], ["carteira", "plataforma"])
