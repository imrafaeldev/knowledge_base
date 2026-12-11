"""Geradores de blocos do canvas (change canvas-geradores-e-lint): `kg canvas gerar` e a ferramenta MCP `canvas_gerar`."""

import json
import os
import re
import sys
from unittest import mock

from kg_apoio import RAIZ_REAL, WorkspaceTeste
from test_kg_mcp import MCPTest

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import armazenamento, canvas_dsl, canvas_geradores  # noqa: E402
from kglib.canvas_dsl import ErroDSL  # noqa: E402

FIXTURE = RAIZ_REAL / "tests" / "fixtures" / "canvas" / "benchmark-wallet.json"
WALLET = "servico:enginex-wallet"
REGRA = "regra-negocio:saque-exige-kyc-aprovado"


def ids_de(valor):
    """Ids de blocos (objetos com 'id' e 'tipo') na ordem do documento."""
    achados = []
    if isinstance(valor, dict):
        if "id" in valor and "tipo" in valor:
            achados.append((valor["id"], valor["tipo"]))
        for v in valor.values():
            achados.extend(ids_de(v))
    elif isinstance(valor, list):
        for v in valor:
            achados.extend(ids_de(v))
    return achados


def preencher(valor):
    """Troca cada marcador pelo conteúdo: o número original nos de 'valor numérico', um texto nos demais."""
    if isinstance(valor, str):
        def troca(m):
            original = re.search(r"\(original: (.*)\)$", m.group(1))
            return "\0" + original.group(1) + "\0" if "valor numérico" in m.group(1) and original else "texto novo"
        r = canvas_dsl.MARCADOR.sub(troca, valor)
        if r.startswith("\0"):
            return float(r.strip("\0"))
        return r
    if isinstance(valor, list):
        return [preencher(x) for x in valor]
    if isinstance(valor, dict):
        return {k: preencher(x) for k, x in valor.items()}
    return valor


class GeradoresBase(WorkspaceTeste):
    def escrever(self, nome, conteudo):
        p = self.tmp / nome
        p.write_text(json.dumps(conteudo, ensure_ascii=False), encoding="utf-8")
        return str(p)

    def gerar(self, **p):
        """Chama o gerador em processo (mesmo ambiente do workspace de teste)."""
        with mock.patch.dict(os.environ, self.env):
            raiz = armazenamento.raiz_workspace()
            return canvas_geradores.gerar(raiz, armazenamento.carregar_schema(raiz), p)

    def erro(self, **p):
        with self.assertRaises(ErroDSL) as c:
            self.gerar(**p)
        return c.exception

    def criar_com(self, blocos, cid="com-gerado", **extra):
        """Grava um canvas com os blocos gerados (pelo caminho real de gravação) e devolve a resposta."""
        documento = {"versao": 1, "titulo": "Com blocos gerados", "blocos": blocos, **extra}
        return self.kg_json("canvas", "criar", "--de-json", self.escrever(f"{cid}.json", documento), "--id", cid)


class GeradorNosTest(GeradoresBase):
    def test_tabela_e_grafo_dos_nos_pedidos(self):
        self.criar_base()
        r = self.gerar(gerador="nos", nos=[WALLET, REGRA])
        tabela, grafo = r["blocos"]
        self.assertEqual((tabela["id"], tabela["tipo"], grafo["id"], grafo["tipo"]), ("nos-tabela", "tabela", "nos-grafo", "grafo"))
        self.assertEqual(tabela["colunas"], ["Título", "Tipo", "Resumo", "Status"])
        self.assertEqual([l[0] for l in tabela["linhas"]], ["enginex-wallet", "Saque exige KYC aprovado"])
        self.assertEqual([l[1] for l in tabela["linhas"]], ["servico", "regra-negocio"])
        self.assertIn("Ledger financeiro", tabela["linhas"][0][2])
        self.assertEqual(grafo["nos"], [WALLET, REGRA])
        self.assertEqual(r["nos"], [WALLET, REGRA])
        self.assertEqual(r["avisos"], [])
        resposta = self.criar_com(r["blocos"], nos=r["nos"])
        self.assertEqual(resposta["canvas"]["revisao"], 1)

    def test_cinco_ids_tabela_com_cinco_linhas_e_grafo_com_cinco_nos(self):
        self.criar_base()
        extras = []
        for i in range(3):
            self.kg("adicionar-no", "--tipo", "conceito", "--id", f"conceito:n{i}", "--titulo", f"N{i}", "--resumo", "r", "--fonte", "conversa:x")
            extras.append(f"conceito:n{i}")
        ids = [WALLET, REGRA, *extras]
        r = self.gerar(gerador="nos", nos=ids)
        tabela, grafo = r["blocos"]
        self.assertEqual((tabela["tipo"], len(tabela["linhas"]), grafo["tipo"], grafo["nos"]), ("tabela", 5, "grafo", ids))
        self.criar_com(r["blocos"], nos=ids)

    def test_no_suspeito_ou_obsoleto_avisa_e_nao_sai_como_verificado(self):
        self.criar_base()
        self.kg("revalidar", WALLET, "--resultado", "invalido")  # o nó fica obsoleto
        self.assertEqual(self.no(WALLET)["ciclo"]["status"], "obsoleto")
        r = self.gerar(gerador="nos", nos=[WALLET, REGRA])
        self.assertEqual(r["avisos"][0]["nivel"], "gerador")
        self.assertIn(f"{WALLET} (obsoleto)", r["avisos"][0]["mensagem"])
        self.assertNotIn(REGRA, r["avisos"][0]["mensagem"])
        rel = self.gerar(gerador="relacoes", no=WALLET)
        procs = {n["no"]: n["procedencia"] for n in rel["blocos"][0]["nos"]}
        self.assertEqual(procs[WALLET], "inferido")
        self.assertTrue(any("obsoleto" in a["mensagem"] for a in rel["avisos"]))
        # suspeito: o mesmo tratamento
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:s", "--titulo", "S", "--resumo", "r", "--fonte", "conversa:x")
        g = self.grafo()
        next(n for n in g["nos"] if n["id"] == "conceito:s")["ciclo"]["status"] = "suspeito"
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        r = self.gerar(gerador="nos", nos=["conceito:s"])
        self.assertIn("conceito:s (suspeito)", r["avisos"][0]["mensagem"])

    def test_prefixo_evita_colisao_e_cartoes(self):
        self.criar_base()
        a = self.gerar(gerador="nos", nos=[WALLET], prefixo="a")
        b = self.gerar(gerador="nos", nos=[REGRA], prefixo="b", cartoes=True, titulo="Regras")
        self.assertEqual([x["id"] for x in b["blocos"]], ["b-tabela", "b-cartoes", "b-grafo"])
        self.assertEqual(b["blocos"][0]["titulo"], "Regras")
        self.assertEqual(b["blocos"][1]["itens"][0]["no"], REGRA)
        self.criar_com(a["blocos"] + b["blocos"], nos=[WALLET, REGRA])
        e = self.erro(gerador="nos", nos=[WALLET], prefixo="Inválido!")
        self.assertEqual((e.codigo, e.caminho), ("DSL_ESQUEMA_INVALIDO", "prefixo"))

    def test_no_inexistente_aponta_o_item(self):
        self.criar_base()
        e = self.erro(gerador="nos", nos=[WALLET, "servico:nao-existe"])
        self.assertEqual((e.codigo, e.caminho), ("DSL_REFERENCIA_INVALIDA", "nos[1]"))
        self.assertTrue(e.dica)
        self.assertEqual(self.erro(gerador="nos", nos=[]).caminho, "nos")
        self.assertEqual(self.erro(gerador="nos", nos=["sem-formato"]).caminho, "nos[0]")

    def test_parametros_desconhecidos(self):
        e = self.erro(gerador="nada")
        self.assertEqual((e.codigo, e.caminho), ("DSL_ESQUEMA_INVALIDO", "gerador"))
        self.assertIn("nos", e.dica)
        e = self.erro(gerador="nos", nos=[WALLET], tarefa="x")
        self.assertEqual(e.caminho, "tarefa")
        self.assertIn("Parâmetros aceitos", e.dica)


class GeradorRelacoesTest(GeradoresBase):
    def test_diagrama_com_descricoes_e_procedencia(self):
        self.criar_base()
        r = self.gerar(gerador="relacoes", no=WALLET)
        (d,) = r["blocos"]
        self.assertEqual((d["id"], d["tipo"]), ("relacoes-diagrama", "diagrama"))
        self.assertEqual({n["no"] for n in d["nos"]}, {WALLET, REGRA})
        centro = next(n for n in d["nos"] if n["no"] == WALLET)
        self.assertEqual((centro["importancia"], centro["procedencia"]), ("primaria", "verificado"), "nó com fonte")
        (a,) = d["arestas"]
        self.assertEqual(a["rotulo"], "O serviço de saque valida o KYC antes de debitar o ledger.")
        self.assertIn("aplica-regra", a["detalhes"])
        self.assertEqual(a["procedencia"], "inferido", "aresta sem fonte")
        self.assertEqual(r["nos"][0], WALLET)
        self.criar_com(r["blocos"], nos=r["nos"])

    def test_aresta_com_fonte_e_dois_saltos(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:kyc", "--titulo", "KYC", "--resumo", "Verificação.",
                "--fonte", "conversa:x")
        self.kg("ligar", REGRA, "relacionado-a", "conceito:kyc", "--descricao", "A regra depende do KYC.", "--fonte", "conversa:y")
        um = self.gerar(gerador="relacoes", no=WALLET)["blocos"][0]
        dois = self.gerar(gerador="relacoes", no=WALLET, profundidade=2, prefixo="r2")["blocos"][0]
        self.assertEqual(len(um["nos"]), 2)
        self.assertEqual(len(dois["nos"]), 3)
        self.assertEqual({a["procedencia"] for a in dois["arestas"]}, {"inferido", "verificado"})
        self.assertTrue(all(i["id"].startswith("r2-") for i in dois["nos"] + dois["arestas"]))
        self.criar_com([um, dois], cid="dois-diagramas", nos=[WALLET])

    def test_limite_de_arestas_prioriza_tipos_especificos_e_avisa(self):
        self.criar_base()
        for i in range(3):
            self.kg("adicionar-no", "--tipo", "conceito", "--id", f"conceito:c{i}", "--titulo", f"C{i}", "--resumo", "r", "--fonte", "conversa:x")
            self.kg("ligar", WALLET, "relacionado-a", f"conceito:c{i}", "--descricao", f"liga c{i}")
        with mock.patch.object(canvas_geradores, "LIMITE_ARESTAS", 2):
            r = self.gerar(gerador="relacoes", no=WALLET)
        d = r["blocos"][0]
        self.assertEqual(len(d["arestas"]), 2)
        self.assertIn("aplica-regra", " ".join(a["detalhes"] for a in d["arestas"]), "tipo específico antes de relacionado-a")
        self.assertEqual(len(d["nos"]), 3, "nós sem aresta mantida saem do diagrama")
        self.assertEqual((r["avisos"][0]["nivel"], r["avisos"][0]["caminho"]), ("gerador", "profundidade"))
        self.assertIn("4 relações", r["avisos"][0]["mensagem"])

    def test_erros_de_parametro(self):
        self.criar_base()
        self.assertEqual(self.erro(gerador="relacoes", no="servico:nao-existe").codigo, "DSL_REFERENCIA_INVALIDA")
        self.assertEqual(self.erro(gerador="relacoes", no=WALLET, profundidade=3).caminho, "profundidade")
        self.assertEqual(self.erro(gerador="relacoes").caminho, "no")


class GeradorDadosTest(GeradoresBase):
    DADOS = {"gerador": "dados", "colunas": ["Suíte", "Base", "Candidato"],
             "linhas": [["wallet", 312, 298.5], ["user", 140, 150]], "unidade": "s"}

    def test_tabela_e_grafico_de_barras(self):
        r = self.gerar(**self.DADOS, titulo="Duração por suíte")
        tabela, grafico = r["blocos"]
        self.assertEqual(tabela["linhas"], [["wallet", 312, 298.5], ["user", 140, 150]])
        self.assertEqual(tabela["legenda"], "Unidade: s")
        self.assertEqual((grafico["tipo"], grafico["padrao"]), ("visual", "barras"))
        d = grafico["dados"]
        self.assertEqual((d["categorias"], d["unidade"]), (["wallet", "user"], "s"))
        self.assertEqual([(s["rotulo"], s["valores"], s["procedencia"]) for s in d["series"]],
                         [("Base", [312, 140], "inferido"), ("Candidato", [298.5, 150], "inferido")])
        self.criar_com(r["blocos"], nos=[], fontes=[])

    def test_grafico_de_linhas_nenhum_e_fontes(self):
        r = self.gerar(**{**self.DADOS, "grafico": "linhas", "fontes": ["doc:README.md"]})
        self.assertEqual(r["blocos"][1]["padrao"], "linhas")
        self.assertEqual(r["fontes"], ["doc:README.md"])
        self.assertEqual(r["blocos"][1]["dados"]["series"][0]["procedencia"], "verificado")
        so_tabela = self.gerar(**{**self.DADOS, "grafico": "nenhum"})
        self.assertEqual([b["tipo"] for b in so_tabela["blocos"]], ["tabela"])
        self.assertEqual(self.gerar(**{**self.DADOS, "procedencia": "hipotetico"})["blocos"][1]["dados"]["series"][0]["procedencia"], "hipotetico")

    def test_valor_nao_numerico_falha_na_celula_com_dica(self):
        e = self.erro(**{**self.DADOS, "linhas": [["wallet", 312, 298], ["user", "312 s", 150]]})
        self.assertEqual((e.codigo, e.caminho), ("DSL_ESQUEMA_INVALIDO", "linhas[1][1]"))
        self.assertIn("número e a unidade separados", e.dica)
        self.assertEqual(self.erro(**{**self.DADOS, "linhas": [["a", True, 1]]}).caminho, "linhas[0][1]")
        self.assertEqual(self.erro(**{**self.DADOS, "linhas": [["a", float("nan"), 1]]}).caminho, "linhas[0][1]")

    def test_limites_conferidos_antes_das_celulas(self):
        e = self.erro(**{**self.DADOS, "linhas": [[f"c{i}", "x", "y"] for i in range(13)]})
        self.assertEqual((e.codigo, e.caminho), ("DSL_LIMITE_EXCEDIDO", "linhas"), "limite antes do valor inválido")
        e = self.erro(**{**self.DADOS, "grafico": "nenhum", "linhas": [[f"c{i}", 1, 1] for i in range(101)]})
        self.assertEqual((e.codigo, e.caminho), ("DSL_LIMITE_EXCEDIDO", "linhas"))
        e = self.erro(**{**self.DADOS, "linhas": [["a", 1e12, 1]]})
        self.assertEqual((e.codigo, e.caminho), ("DSL_LIMITE_EXCEDIDO", "linhas[0][1]"))
        self.assertEqual(self.erro(**{**self.DADOS, "linhas": [["x" * 81, 1, 1]]}).caminho, "linhas[0][0]")
        e = self.erro(**{**self.DADOS, "colunas": ["a", "b", "c", "d", "e", "f"]})
        self.assertEqual((e.codigo, e.caminho), ("DSL_LIMITE_EXCEDIDO", "colunas"))

    def test_avisos_de_qualidade_dos_blocos_gerados(self):
        r = self.gerar(**{**self.DADOS, "linhas": [[f"c{i % 2}", i, i] for i in range(4)], "grafico": "nenhum"})
        self.assertEqual(r["avisos"], [])
        r = self.gerar(**{**self.DADOS, "linhas": [["a", 1, 2], ["a", 3, 4]]})
        self.assertTrue(any("rótulo repetido" in a["mensagem"] and a["nivel"] == "qualidade" for a in r["avisos"]), r["avisos"])

    def test_forma_e_limites(self):
        self.assertEqual(self.erro(**{**self.DADOS, "linhas": [["a", 1]]}).caminho, "linhas[0]")
        self.assertEqual(self.erro(**{**self.DADOS, "colunas": ["só"]}).caminho, "colunas")
        self.assertEqual(self.erro(**{**self.DADOS, "grafico": "pizza"}).caminho, "grafico")
        e = self.erro(**{**self.DADOS, "linhas": [[f"c{i}", i, i] for i in range(13)]})
        self.assertEqual((e.codigo, e.caminho), ("DSL_LIMITE_EXCEDIDO", "linhas"))
        self.assertEqual(self.erro(**{**self.DADOS, "grafico": "linhas", "linhas": [["a", 1, 2]]}).caminho, "linhas", "linhas pedem 2+ pontos")


class GeradorLinhaTempoTest(GeradoresBase):
    def test_criacao_e_revalidacoes_da_tarefa(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:a", "--titulo", "A", "--resumo", "r", "--fonte", "conversa:x",
                "--tarefa", "ie-1", agora="2026-01-02T00:00:00Z")
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:b", "--titulo", "B", "--resumo", "r", "--fonte", "conversa:x",
                "--tarefa", "ie-1", agora="2026-01-03T00:00:00Z")
        self.kg("revalidar", "conceito:a", "--resultado", "inalterado", "--nota", "conferido", agora="2026-01-05T00:00:00Z")
        r = self.gerar(gerador="linha-tempo-tarefa", tarefa="ie-1")
        (b,) = r["blocos"]
        self.assertEqual((b["id"], b["padrao"], r["tag"]), ("linha-tempo-tarefa-linha-tempo", "linha-tempo", "tarefa-ie-1"))
        ev = b["dados"]["eventos"]
        self.assertEqual([e["rotulo"] for e in ev], ["Criação: A", "Criação: B", "Revalidação (inalterado): A"])
        self.assertEqual(ev[0]["quando"], "2026-01-02 00:00:00 UTC")
        self.assertIn("por teste", ev[0]["detalhes"])
        self.assertIn("conferido", ev[2]["detalhes"])
        self.assertIn("s-teste", ev[2]["detalhes"])
        self.assertEqual({e["procedencia"] for e in ev}, {"verificado"})
        self.assertEqual(sorted(r["nos"]), ["conceito:a", "conceito:b"])
        self.criar_com(r["blocos"], nos=r["nos"])

    def test_corte_com_mais_criacoes_que_o_limite(self):
        self.criar_base()
        for i in range(3):
            self.kg("adicionar-no", "--tipo", "conceito", "--id", f"conceito:c{i}", "--titulo", f"C{i}", "--resumo", "r",
                    "--fonte", "conversa:x", "--tarefa", "t", agora=f"2026-01-0{i + 2}T00:00:00Z")
        with mock.patch.object(canvas_geradores, "LIMITE_EVENTOS", 2):
            r = self.gerar(gerador="linha-tempo-tarefa", tarefa="t")
        self.assertEqual([e["rotulo"] for e in r["blocos"][0]["dados"]["eventos"]], ["Criação: C1", "Criação: C2"])
        self.assertIn("1 registros omitidos", r["avisos"][0]["mensagem"])
        self.assertIn("1 criações mais antigas", r["avisos"][0]["dica"])

    def test_no_obsoleto_sinalizado(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:a", "--titulo", "A", "--resumo", "r", "--fonte", "conversa:x", "--tarefa", "t")
        for _ in range(3):
            self.kg("revalidar", "conceito:a", "--resultado", "invalido")
        r = self.gerar(gerador="linha-tempo-tarefa", tarefa="t")
        self.assertTrue(any("conceito:a (obsoleto)" in a["mensagem"] for a in r["avisos"]), r["avisos"])
        self.assertTrue(all("nó obsoleto" in e["detalhes"] for e in r["blocos"][0]["dados"]["eventos"]))
        self.assertTrue(all(e["procedencia"] == "inferido" for e in r["blocos"][0]["dados"]["eventos"]))

    def test_corte_mantem_criacoes_e_avisa(self):
        self.criar_base()
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:a", "--titulo", "A", "--resumo", "r", "--fonte", "conversa:x",
                "--tarefa", "t", agora="2026-01-02T00:00:00Z")
        for dia in range(3, 6):
            self.kg("revalidar", "conceito:a", "--resultado", "inalterado", agora=f"2026-01-0{dia}T00:00:00Z")
        with mock.patch.object(canvas_geradores, "LIMITE_EVENTOS", 2):
            r = self.gerar(gerador="linha-tempo-tarefa", tarefa="t")
        ev = r["blocos"][0]["dados"]["eventos"]
        self.assertEqual(len(ev), 2)
        self.assertEqual(ev[0]["rotulo"], "Criação: A")
        self.assertIn("2 registros omitidos", r["avisos"][0]["mensagem"])

    def test_tarefa_sem_nos(self):
        self.criar_base()
        e = self.erro(gerador="linha-tempo-tarefa", tarefa="inexistente")
        self.assertEqual((e.codigo, e.caminho), ("DSL_REFERENCIA_INVALIDA", "tarefa"))
        self.assertEqual(self.erro(gerador="linha-tempo-tarefa").caminho, "tarefa")


class GeradorModeloTest(GeradoresBase):
    def canvas_fixture(self, cid="change-benchmark-testes-wallet"):
        return self.kg_json("canvas", "criar", "--de-json", str(FIXTURE), "--id", cid)

    def test_modelo_mantem_ids_e_troca_textos_por_marcadores(self):
        self.canvas_fixture()
        original = json.loads(FIXTURE.read_text(encoding="utf-8"))
        r = self.gerar(gerador="modelo", canvas="change-benchmark-testes-wallet")
        self.assertEqual((r["gerador"], r["canvas"]), ("modelo", "change-benchmark-testes-wallet"))
        self.assertEqual(ids_de({"secoes": r["secoes"], "blocos": r["blocos"]}), ids_de(original))
        self.assertEqual([s["id"] for s in r["secoes"]], [s["id"] for s in original["secoes"]])
        self.assertTrue(r["marcadores"] > 20)
        self.assertEqual(r["marcadores"], len(canvas_dsl.marcadores(r)))
        self.assertTrue(r["topo"]["titulo"].startswith("[[preencher: titulo"))
        self.assertNotIn("Timeout de 10 minutos", json.dumps(r, ensure_ascii=False).replace("original: Timeout de 10 minutos", ""))
        for campo in ("nos", "fontes", "tags"):
            self.assertNotIn(campo, r["topo"])
        self.assertEqual(r["topo"].get("tema"), original.get("tema"))

    def test_fluxo_completo_gerar_preencher_e_gravar_documento_irmao(self):
        self.canvas_fixture()
        r = self.gerar(gerador="modelo", canvas="change-benchmark-testes-wallet")
        esqueleto = {**r["topo"], "secoes": r["secoes"], "blocos": r["blocos"]}
        if not esqueleto["blocos"]:
            esqueleto.pop("blocos")
        esqueleto.setdefault("versao", 1)
        # sem preencher: recusado com os caminhos
        resp = self.kg("canvas", "criar", "--de-json", self.escrever("irmao.json", esqueleto), "--id", "benchmark-user", "--json", esperar=1)
        e = json.loads(resp.stderr)
        self.assertEqual((e["codigo"], len(e["erros"])), ("DSL_MARCADOR_PENDENTE", r["marcadores"]))
        self.assertIn("e mais", e["mensagem"])
        # dois marcadores restantes: continua recusado e aponta só os dois
        meio = preencher(esqueleto)
        meio["titulo"] = "[[preencher: título do documento]]"
        meio["secoes"][0]["lead"] = "[[preencher: lead da primeira seção]]"
        resp = self.kg("canvas", "criar", "--de-json", self.escrever("meio.json", meio), "--id", "benchmark-user", "--json", esperar=1)
        e = json.loads(resp.stderr)
        self.assertEqual((e["codigo"], [x["caminho"] for x in e["erros"]]), ("DSL_MARCADOR_PENDENTE", ["titulo", "secoes[0].lead"]))
        # preenchido: grava, com os mesmos ids do modelo
        pronto = preencher(esqueleto)
        pronto["titulo"] = "Benchmark de testes — user"
        gravado = self.kg_json("canvas", "criar", "--de-json", self.escrever("pronto.json", pronto), "--id", "benchmark-user")
        self.assertEqual(gravado["canvas"]["id"], "benchmark-user")
        self.assertEqual(ids_de(gravado["canvas"]["secoes"]), ids_de(json.loads(FIXTURE.read_text(encoding="utf-8"))["secoes"]))

    def test_numeros_estrutura_e_roteiro(self):
        base = {"versao": 1, "titulo": "Medidas", "nos": [WALLET], "tags": ["x"], "blocos": [
            {"id": "m", "tipo": "metrica", "rotulo": "Duração", "valor": 312, "contexto": "p95", "tendencia": "baixa"},
            {"id": "t", "tipo": "tabela", "colunas": ["Suíte", "s"], "linhas": [["wallet", 312]]},
            {"id": "g", "tipo": "visual", "padrao": "barras", "dados": {"categorias": ["a", "b"], "unidade": "s", "series": [
                {"id": "s1", "rotulo": "Base", "valores": [1, 2], "procedencia": "verificado"}]}},
            {"id": "d", "tipo": "diagrama", "nos": [{"id": "api", "rotulo": "API", "no": WALLET}, {"id": "db", "rotulo": "DB"}],
             "arestas": [{"de": "api", "para": "db", "rotulo": "grava"}]},
            {"id": "ar", "tipo": "arvore", "raiz": {"rotulo": "raiz", "filhos": [{"rotulo": "f"}]}}],
            "roteiro": {"cenas": [{"id": "c", "passos": [{"id": "p1", "explicacao": "A API grava.", "operacoes": [
                {"op": "revelar", "alvo": {"bloco": "d", "no": "api"}}]}]}]}}
        self.criar_base()
        self.kg_json("canvas", "criar", "--de-json", self.escrever("m.json", base), "--id", "medidas")
        r = self.gerar(gerador="modelo", canvas="medidas")
        b = {x["id"]: x for x in r["blocos"]}
        self.assertTrue(b["m"]["valor"].startswith("[[preencher: blocos[0].valor — valor numérico (original: 312)"))
        self.assertEqual((b["m"]["tendencia"], b["t"]["colunas"][0].startswith("[[")), ("baixa", True))
        self.assertTrue(b["t"]["linhas"][0][1].startswith("[[preencher: blocos[1].linhas[0][1] — valor numérico"))
        self.assertTrue(b["g"]["dados"]["series"][0]["valores"][1].startswith("[[preencher"))
        self.assertEqual((b["g"]["padrao"], b["g"]["dados"]["series"][0]["id"], b["g"]["dados"]["series"][0]["procedencia"]),
                         ("barras", "s1", "verificado"))
        self.assertEqual(b["d"]["arestas"][0]["de"], "api", "referências internas mantidas")
        self.assertTrue(b["d"]["nos"][0]["no"].startswith("[[preencher"), "nó do grafo de origem não é herdado")
        self.assertTrue(b["ar"]["raiz"]["rotulo"].startswith("[[preencher"))
        passo = r["topo"]["roteiro"]["cenas"][0]["passos"][0]
        self.assertEqual(passo["operacoes"][0]["alvo"], {"bloco": "d", "no": "api"})
        self.assertTrue(passo["explicacao"].startswith("[[preencher"))
        # preenchido (números recuperados do original), o esqueleto volta a ser um documento válido
        pronto = preencher({**r["topo"], "versao": 1, "blocos": r["blocos"]})
        pronto["nos"] = [WALLET]
        pronto["blocos"][3]["nos"][0]["no"] = WALLET
        canvas_dsl.validar_documento(pronto, nos_existentes={WALLET})

    def test_canvas_inexistente_e_documentacao_nao_copiada(self):
        e = self.erro(gerador="modelo", canvas="nao-existe")
        self.assertEqual((e.codigo, e.caminho), ("DSL_REFERENCIA_INVALIDA", "canvas"))
        self.assertEqual(self.erro(gerador="modelo").caminho, "canvas")
        self.canvas_fixture()
        self.assertEqual(self.erro(gerador="modelo", canvas="change-benchmark-testes-wallet", prefixo="x").caminho, "prefixo")


class CanvasGerarCLIeMCPTest(GeradoresBase):
    def test_cli_json_e_texto(self):
        self.criar_base()
        r = self.kg_json("canvas", "gerar", "nos", "--no", WALLET, "--no", REGRA, "--prefixo", "x", "--cartoes")
        self.assertEqual([b["id"] for b in r["blocos"]], ["x-tabela", "x-cartoes", "x-grafo"])
        r = self.kg_json("canvas", "gerar", "relacoes", "--no", WALLET, "--profundidade", "2")
        self.assertEqual(r["blocos"][0]["tipo"], "diagrama")
        r = self.kg_json("canvas", "gerar", "dados", "--de-json", self.escrever("d.json", GeradorDadosTest.DADOS), "--grafico", "linhas")
        self.assertEqual(r["blocos"][1]["padrao"], "linhas")
        texto = self.kg("canvas", "gerar", "nos", "--no", WALLET).stdout
        self.assertIn("nos-tabela (tabela)", texto)
        e = self.kg("canvas", "gerar", "dados", "--de-json", self.escrever("d.json", {"colunas": ["a", "b"], "linhas": [["x", "1 s"]]}),
                    "--json", esperar=1)
        self.assertEqual(json.loads(e.stderr)["caminho"], "linhas[0][1]")
        self.assertEqual(self.kg("canvas", "gerar", "relacoes", "--no", WALLET, "--no", REGRA, "--json", esperar=1).returncode, 1)

    def test_gerar_nao_grava_nada(self):
        self.criar_base()
        antes = self.bytes_grafo()
        self.kg("canvas", "gerar", "nos", "--no", WALLET)
        self.assertEqual(self.bytes_grafo(), antes)
        self.assertFalse(list((self.dados / "canvas").glob("*.json")) if (self.dados / "canvas").exists() else [])


class CanvasGerarMCPTest(MCPTest):
    def test_canvas_gerar_pelo_mcp_igual_a_cli(self):
        self.criar_base()
        dados, erro = self.chamar("canvas_gerar", {"gerador": "nos", "nos": [WALLET, REGRA], "prefixo": "q"})
        self.assertFalse(erro)
        self.assertEqual(dados, self.kg_json("canvas", "gerar", "nos", "--no", WALLET, "--no", REGRA, "--prefixo", "q"))
        dados, erro = self.chamar("canvas_gerar", {"gerador": "dados", **GeradorDadosTest.DADOS})
        self.assertEqual([b["tipo"] for b in dados["blocos"]], ["tabela", "visual"])
        e, erro = self.chamar("canvas_gerar", {"gerador": "dados", "colunas": ["a", "b"], "linhas": [["x", "312 s"]]})
        self.assertTrue(erro)
        self.assertEqual((e["codigo"], e["caminho"]), ("DSL_ESQUEMA_INVALIDO", "linhas[0][1]"))
        self.assertIn("unidade", e["dica"])
        e, erro = self.chamar("canvas_gerar", {"gerador": "nos", "nos": [WALLET], "tarefa": "x"})
        self.assertEqual((erro, e["caminho"]), (True, "tarefa"))

    def test_canvas_gerar_nao_exige_autor_nem_grava(self):
        self.criar_base()
        antes = self.bytes_grafo()
        _, erro = self.chamar("canvas_gerar", {"gerador": "nos", "nos": [WALLET]}, env={"KG_AGENTE": None})
        self.assertFalse(erro, "leitura não exige autor")
        self.assertEqual(self.bytes_grafo(), antes)

    def test_canvas_validar_estrito_e_marcadores_pelo_mcp(self):
        doc = {"versao": 1, "titulo": "T", "blocos": [{"id": "a", "tipo": "markdown", "texto": "Mudou ontem."}]}
        r, erro = self.chamar("canvas_validar", {"documento": doc})
        self.assertFalse(erro)
        self.assertEqual([(a["nivel"], a["caminho"]) for a in r["avisos"] if a["nivel"] == "editorial"], [("editorial", "blocos[0].texto")])
        e, erro = self.chamar("canvas_validar", {"documento": doc, "estrito": True})
        self.assertEqual((erro, e["codigo"], e["caminho"]), (True, "DSL_EDITORIAL_ESTRITO", "blocos[0].texto"))
        self.assertEqual(e["erros"][0]["codigo"], "EDITORIAL_DATA_RELATIVA")
        doc["blocos"][0]["texto"] = "[[preencher: texto]]"
        e, erro = self.chamar("canvas_validar", {"documento": doc})
        self.assertEqual((erro, e["codigo"]), (True, "DSL_MARCADOR_PENDENTE"))
        e, erro = self.chamar("canvas_criar", {"documento": doc})
        self.assertEqual((erro, e["codigo"]), (True, "DSL_MARCADOR_PENDENTE"))
