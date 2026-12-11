"""Motor de busca unificada (spec grafo-conhecimento/busca): funções puras, sem CLI."""

import time
import unittest

import kg_apoio  # noqa: F401  (põe scripts/ no sys.path)
from kglib import busca

AGORA = busca.ciclo.parse_data("2026-01-10T00:00:00Z")


def ciclo(status="ativo", nivel=0):
    return {"criadoEm": "2026-01-01T00:00:00Z", "validadoEm": "2026-01-01T00:00:00Z",
            "proximaRevisao": "2026-02-01T00:00:00Z", "nivel": nivel, "sequenciaEstavel": 0, "revisoes": 0,
            "status": status, "historico": []}


def no(nid, titulo, resumo, tags=(), detalhes=None, apelidos=None, nivel=0, status="ativo", dominio=None):
    n = {"id": nid, "tipo": nid.split(":")[0], "titulo": titulo, "resumo": resumo, "tags": list(tags),
         "fontes": [{"tipo": "conversa", "referencia": "t"}], "ciclo": ciclo(status, nivel)}
    if detalhes:
        n["detalhes"] = detalhes
    if apelidos:
        n["apelidos"] = apelidos
    if dominio:
        n["dominio"] = dominio
    return n


def aresta(origem, destino, descricao, status="ativo"):
    return {"id": f"{origem}--x--{destino}", "origem": origem, "destino": destino, "tipo": "depende-de",
            "descricao": descricao, "proximidade": 0.5, "ciclo": ciclo(status)}


GRAFO = {
    "nos": [
        no("servico:enginex-wallet", "enginex-wallet", "Ledger financeiro; saldos no TigerBeetle.",
           tags=["servico", "ledger"], apelidos=["Carteira digital"], nivel=3, dominio="carteira"),
        no("conceito:benchmark-testes-wallet", "Benchmark de testes do wallet",
           "Benchmark dos testes do wallet e do payment.", tags=["benchmark"]),
        no("conceito:notificacoes-push", "Notificações push", "Envio de notificações para o jogador."),
        no("regra-negocio:saque-exige-kyc", "Saque exige KYC", "Saque só é permitido com KYC aprovado.",
           tags=["saque", "kyc"], nivel=2),
        no("conceito:antigo", "Fluxo antigo de saque", "Obsoleto.", status="obsoleto"),
        no("conceito:emoji", "Emoji", "Texto com emoji 😀 e a palavra rollover no meio de uma frase longa "
           "que precisa ser cortada porque passa do limite de cento e sessenta caracteres do trecho, sim, "
           "passa bastante desse limite para o teste."),
    ],
    "arestas": [
        aresta("conceito:benchmark-testes-wallet", "servico:enginex-wallet", "Mede a suíte do wallet."),
        aresta("regra-negocio:saque-exige-kyc", "servico:enginex-wallet", "O wallet valida o KYC antes de debitar."),
        aresta("conceito:notificacoes-push", "servico:enginex-wallet", "Avisa o débito por push.", status="obsoleto"),
    ],
}

CANVAS = {
    "id": "fluxo-de-saque", "titulo": "Fluxo de saque", "descricao": "Como o saque passa pela carteira.",
    "tags": ["saque", "tarefa-ie-1"], "estado": "atual", "nos": ["servico:enginex-wallet"],
    "texto": "Visão geral do fluxo.",
    "secoes": [
        {"id": "validacao", "titulo": "Validação", "texto": "O rollback acontece quando o KYC falha."},
        {"id": "liquidacao", "titulo": "Liquidação", "texto": "O PIX liquida o saque em segundos."},
    ],
}


def buscar(consulta, **kw):
    kw.setdefault("canvases", [CANVAS])
    kw.setdefault("agora", AGORA)
    return busca.buscar_tudo(GRAFO, consulta, **kw)


def ids(r):
    return [x["id"] for x in r["resultados"]]


class RadicalTest(unittest.TestCase):
    def test_exemplos_do_design(self):
        casos = {"wallets": "wallet", "notificacoes": "notificacao", "padroes": "padrao", "canais": "canal",
                 "reais": "real", "niveis": "nivel", "policies": "policy", "mensagens": "mensagem",
                 "operadores": "operador", "lugares": "lugar", "processes": "process", "tokens": "token",
                 "transactions": "transaction", "status": "status", "bonus": "bonus", "mais": "mais",
                 "seis": "seis", "kyc": "kyc", "dados": "dado", "classes": "class"}
        for termo, esperado in casos.items():
            with self.subTest(termo):
                self.assertEqual(busca.radical(termo), esperado)

    def test_normalizar_e_termos(self):
        self.assertEqual(busca.termos("Notificações: AÇÃO-rápida_x"), ["notificacoes", "acao", "rapida", "x"])
        self.assertEqual(busca.radicais("Wallets e saldos"), ["wallet", "e", "saldo"])

    def test_distancia(self):
        self.assertEqual(busca.distancia("walet", "wallet", 1), 1)
        self.assertEqual(busca.distancia("wlalet", "wallet", 2), 1)  # transposição conta 1
        self.assertEqual(busca.distancia("wxllxt", "wallet", 2), 2)  # duas trocas
        self.assertEqual(busca.distancia("abcd", "badc", 2), 2)      # duas transposições
        self.assertEqual(busca.distancia("abc", "xyz", 1), 2)        # passou do limite: limite + 1
        self.assertEqual(busca.distancia("wallet", "wallet", 1), 0)

    def test_arredondar(self):
        self.assertEqual(busca.arredondar(1.23455), 1.2346)
        self.assertEqual(busca.arredondar(2.00004), 2.0)


class TextosCanvasTest(unittest.TestCase):
    def test_secoes_separadas_do_texto_geral(self):
        doc = {"id": "c", "titulo": "Título X", "descricao": "Descrição Y", "tags": ["tag-z"], "nos": ["servico:a"],
               "versao": 1, "revisao": 3, "estado": "atual", "fontes": [{"tipo": "doc", "caminho": "segredo.md"}],
               "blocos": [{"id": "b1", "tipo": "texto", "texto": "Texto solto"}],
               "secoes": [{"id": "s1", "titulo": "Seção um", "pergunta": "Por quê?", "lead": "Lead da seção",
                           "blocos": [{"id": "b2", "tipo": "texto", "texto": "Corpo da seção"}]}]}
        t = busca.textos_canvas(doc)
        self.assertEqual(t["texto"], "Texto solto")
        self.assertEqual(t["secoes"], [{"id": "s1", "titulo": "Seção um", "texto": "Por quê? Lead da seção Corpo da seção"}])
        for fora in ("Título X", "Descrição Y", "tag-z", "servico:a", "segredo.md"):
            self.assertNotIn(fora, t["texto"])
        self.assertEqual((t["titulo"], t["descricao"], t["tags"], t["nos"], t["estado"]),
                         ("Título X", "Descrição Y", ["tag-z"], ["servico:a"], "atual"))


class MotorTest(unittest.TestCase):
    def test_plural_igual_ao_singular(self):
        self.assertEqual(ids(buscar("wallets")), ids(buscar("wallet")))

    def test_plural_portugues_com_acento(self):
        self.assertIn("conceito:notificacoes-push", ids(buscar("notificação")))

    def test_prefixo(self):
        self.assertIn("conceito:notificacoes-push", ids(buscar("notif")))

    def test_correcao_e_exato_primeiro(self):
        r = buscar("walet")
        self.assertIn("servico:enginex-wallet", ids(r))
        exato = buscar("wallet")["resultados"][0]["pontuacao"]
        self.assertGreater(exato, r["resultados"][0]["pontuacao"])

    def test_entidade_central_primeiro(self):
        self.assertEqual(ids(buscar("wallet"))[0], "servico:enginex-wallet")

    def test_apelido_e_sinonimo(self):
        self.assertEqual(ids(buscar("carteira digital"))[0], "servico:enginex-wallet")
        self.assertNotIn("servico:enginex-wallet", ids(buscar("ewallet")))
        r = buscar("ewallet", sinonimos=[["ewallet", "ledger"]])
        self.assertEqual(ids(r)[0], "servico:enginex-wallet")

    def test_canvas_pelo_conteudo_de_secao(self):
        r = buscar("rollback")
        canvas = next(x for x in r["resultados"] if x["natureza"] == "canvas")
        self.assertEqual(canvas["id"], "fluxo-de-saque")
        self.assertEqual([s["id"] for s in canvas["secoes"]], ["validacao"])
        self.assertEqual(canvas["secoes"][0]["link"], "#c=fluxo-de-saque&secao=validacao")
        self.assertEqual(canvas["secoes"][0]["trecho"], "O «rollback» acontece quando o KYC falha.")
        self.assertEqual(canvas["link"], "#c=fluxo-de-saque")

    def test_no_pela_descricao_de_aresta_ativa(self):
        self.assertIn("servico:enginex-wallet", ids(buscar("debitar")))
        # aresta obsoleta não contribui com texto
        self.assertEqual(ids(buscar("push", natureza=["no"])), ["conceito:notificacoes-push"])

    def test_parcial(self):
        r = buscar("notificacao xyzinexistente")
        self.assertTrue(r["parcial"])
        self.assertEqual(r["termosAusentes"], ["xyzinexistente"])
        self.assertEqual(ids(r), ["conceito:notificacoes-push"])

    def test_todos_os_termos_primeiro(self):
        r = buscar("saque kyc")
        self.assertFalse(r["parcial"])
        self.assertEqual(ids(r)[0], "regra-negocio:saque-exige-kyc")
        for x in r["resultados"]:
            self.assertNotEqual(x["id"], "conceito:benchmark-testes-wallet")

    def test_nada_encontrado(self):
        r = buscar("xyzinexistente qwertyuiop")
        self.assertEqual((r["resultados"], r["termosAusentes"], r["total"]), ([], ["xyzinexistente", "qwertyuiop"], 0))

    def test_filtros(self):
        so_nos = buscar("saque", natureza=["no"])
        self.assertTrue(all(x["natureza"] == "no" for x in so_nos["resultados"]))
        self.assertEqual(ids(so_nos), [i for i in ids(buscar("saque")) if ":" in i])
        self.assertEqual(ids(buscar("saque", tipos=["regra-negocio"])), ["regra-negocio:saque-exige-kyc"])
        self.assertEqual(ids(buscar("saque", tags=["tarefa-ie-1"])), ["fluxo-de-saque"])
        self.assertNotIn("conceito:antigo", ids(buscar("fluxo antigo")))
        self.assertIn("conceito:antigo", ids(buscar("fluxo antigo", incluir_obsoletos=True)))
        self.assertEqual(ids(buscar("fluxo antigo", status=["obsoleto"])), ["conceito:antigo"])

    def test_filtros_nao_mudam_pontuacao(self):
        todos = {x["id"]: x["pontuacao"] for x in buscar("saque")["resultados"]}
        for x in buscar("saque", natureza=["no"])["resultados"]:
            self.assertEqual(x["pontuacao"], todos[x["id"]])

    def test_consulta_vazia(self):
        r = buscar("", limite=None)
        self.assertEqual(r["total"], 6)  # 5 nós ativos + 1 canvas
        self.assertEqual(ids(r)[0], "servico:enginex-wallet")  # maior nível
        self.assertEqual(r["resultados"][0]["trecho"], "Ledger financeiro; saldos no TigerBeetle.")

    def test_contrato_de_saida(self):
        r = buscar("saque")
        self.assertEqual(set(r), {"resultados", "termosAusentes", "parcial", "total"})
        n = next(x for x in r["resultados"] if x["natureza"] == "no")
        self.assertTrue({"natureza", "id", "tipo", "titulo", "resumo", "status", "vencido", "nivel", "dominio",
                         "pontuacao", "trecho", "campoTrecho", "link"} <= set(n))
        self.assertEqual(n["link"], "#sel=" + n["id"])
        c = next(x for x in r["resultados"] if x["natureza"] == "canvas")
        self.assertTrue({"natureza", "id", "titulo", "resumo", "estado", "tags", "nos", "secoes", "pontuacao",
                         "trecho", "campoTrecho", "link"} <= set(c))

    def test_ordem_estavel(self):
        self.assertEqual(buscar("saque wallet"), buscar("saque wallet"))


class TrechoTest(unittest.TestCase):
    def test_acento_preservado(self):
        x = next(x for x in buscar("saque")["resultados"] if x["id"] == "regra-negocio:saque-exige-kyc")
        self.assertEqual((x["trecho"], x["campoTrecho"]), ("«Saque» só é permitido com KYC aprovado.", "resumo"))

    def test_corte_com_reticencias_e_emoji(self):
        x = buscar("passa limite")["resultados"][0]
        self.assertEqual(x["id"], "conceito:emoji")
        self.assertTrue(x["trecho"].startswith("…"))
        self.assertIn("«passa»", x["trecho"])
        self.assertLessEqual(len(x["trecho"]), busca.CONFIG["trecho"] + 2)
        y = buscar("emoji rollover")["resultados"][0]
        self.assertIn("😀", y["trecho"])
        self.assertTrue(y["trecho"].endswith("…"))


class DesempenhoTest(unittest.TestCase):
    def test_corpus_sintetico(self):
        # tamanhos ~1,5× a média real do enginex (nó ~530 caracteres, canvas ~5.500)
        palavras = ("wallet saldo saque deposito kafka evento ledger pix bonus aposta jogador operador "
                    "transacao notificacao reserva limite fluxo regra consulta relatorio").split()
        nos, arestas, canvases = [], [], []
        for i in range(2000):
            texto = " ".join(palavras[(i * 7 + k) % len(palavras)] for k in range(40))
            nos.append(no(f"conceito:n{i}", f"Nó {i} {palavras[i % len(palavras)]}", texto[:250],
                          tags=[palavras[i % 5]], detalhes=texto * 2))
            if i:
                arestas.append(aresta(f"conceito:n{i}", f"conceito:n{i // 2}", texto[:120]))
        for i in range(200):
            texto = " ".join(palavras[(i * 3 + k) % len(palavras)] for k in range(220))
            canvases.append({"id": f"c{i}", "titulo": f"Canvas {i}", "descricao": texto[:200], "tags": [],
                             "estado": "atual", "nos": [], "texto": texto,
                             "secoes": [{"id": f"s{j}", "titulo": f"Seção {j}", "texto": texto} for j in range(4)]})
        g = {"nos": nos, "arestas": arestas}
        inicio = time.perf_counter()
        r = busca.buscar_tudo(g, "wallet saldo", canvases=canvases, agora=AGORA)
        decorrido = time.perf_counter() - inicio
        self.assertGreater(r["total"], 0)
        # 0.4 s: ~0.29 s em máquina ociosa; a margem absorve carga concorrente sem esconder uma regressão de 2×
        self.assertLess(decorrido, 0.4, f"{decorrido * 1000:.0f} ms")


if __name__ == "__main__":
    unittest.main()
