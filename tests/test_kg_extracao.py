"""Extração estrutural (spec grafo-conhecimento/extracao-estrutural) sobre mini-repositórios de fixture."""

import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

from kg_apoio import SCRIPT, WorkspaceTeste
from kglib import ErroKG
from kglib import extracao
from kglib.extracao import migracoes_sql, rotas_go, topicos_kafka

# r.Post("/withdrawals", ...) fica exatamente na linha 42
ROTAS_WALLET = "package http\n" + "\n" * 37 + """func Rotas(r chi.Router, h *Handler) {
	r.Get("/health", h.Saude)
	r.Route("/api/v1", func(r chi.Router) {
		r.Post("/withdrawals", h.CriarSaque)
		r.Group(func(r chi.Router) {
			r.With(auth).Get("/balances/{userId}", h.Saldo)
		})
		r.Get(caminhoDinamico, h.Dinamica)
	})
	r.Handle("/metrics", metrics.Handler())
}
"""

MIGRATION_WALLET = """-- carteira
SET search_path TO wallet, public;
CREATE TABLE IF NOT EXISTS saldos (
    id UUID PRIMARY KEY
);
CREATE TABLE reservas (id UUID);
CREATE TEMP TABLE rascunho (id INT);
"""
MIGRATION_WALLET_2 = """SET search_path TO wallet, public;
ALTER TABLE reservas RENAME TO reservas_v2;
CREATE TABLE ledger_2026 PARTITION OF ledger FOR VALUES FROM (1) TO (2);
CREATE TABLE temporaria (id INT);
DROP TABLE IF EXISTS temporaria;
"""
MIGRATION_WALLET_DOWN = "DROP TABLE saldos;\n"

CONSUMIDOR_WALLET = """package consumidor

import (
	commonkafka "github.com/x/enginex-commons/pkg/kafka"
	"github.com/segmentio/kafka-go"
)

const (
	TopicPaymentConfirmed = commonkafka.TopicPaymentConfirmed
)

func NovoConsumidor(brokers []string) *commonkafka.Consumer {
	return commonkafka.NewConsumer(commonkafka.ConsumerConfig{
		Brokers: brokers,
		Topic:   TopicPaymentConfirmed,
		GroupID: "wallet",
	})
}

func NovoLeitor(c Config) *kafka.Reader {
	return kafka.NewReader(kafka.ReaderConfig{Topic: c.Topic})
}
"""

PRODUTOR_PAYMENT = """package produtor

import commonkafka "github.com/x/enginex-commons/pkg/kafka"

func NovoProdutor(brokers []string) *commonkafka.Producer {
	return commonkafka.NewProducer(commonkafka.ProducerConfig{
		Brokers: brokers,
		Topic:   commonkafka.TopicPaymentConfirmed,
	})
}

func NovoDLQ(brokers []string) *commonkafka.DLQProducer {
	return commonkafka.NewDLQProducer(brokers, commonkafka.TopicPaymentConfirmed+commonkafka.DLQSuffix)
}
"""

EVENTOS_COMMONS = """package kafka

const (
	TopicPaymentConfirmed = "payment.confirmed" // pagamento confirmado
	TopicUserEvents       = "user-events"
	TopicPrefixOdds       = "odds:"
	DLQSuffix             = ".dlq"
)
"""

CONFIG = {"extratores": ["rotas-go", "migracoes-sql", "topicos-kafka"],
          "repos": ["enginex-wallet", "enginex-payment"],
          "opcoes": {"topicos-kafka": {"constantesDe": ["enginex-commons"]}}}


def escrever(base, arquivos):
    for rel, texto in arquivos.items():
        caminho = Path(base) / rel
        caminho.parent.mkdir(parents=True, exist_ok=True)
        caminho.write_text(texto, encoding="utf-8")


class ExtracaoTeste(WorkspaceTeste):
    def setUp(self):
        super().setUp()
        self.projetos = self.tmp / "enginex-projects"
        self.wallet = self.projetos / "enginex-wallet"
        escrever(self.wallet, {"internal/http/rotas.go": ROTAS_WALLET,
                               "internal/http/rotas_test.go": ROTAS_WALLET.replace("withdrawals", "teste"),
                               "migrations/001_inicial.up.sql": MIGRATION_WALLET,
                               "migrations/002_renomeia.up.sql": MIGRATION_WALLET_2,
                               "migrations/001_inicial.down.sql": MIGRATION_WALLET_DOWN,
                               "internal/kafka/consumidor.go": CONSUMIDOR_WALLET})
        escrever(self.projetos / "enginex-payment", {"README.md": "# Payment\n\nPagamentos.\n",
                                                     "internal/kafka/produtor.go": PRODUTOR_PAYMENT})
        escrever(self.projetos / "enginex-commons", {"pkg/kafka/eventos.go": EVENTOS_COMMONS})
        self.configurar(CONFIG)
        for repo, resumo, dominio in (("enginex-wallet", "Ledger financeiro.", "carteira"),
                                      ("enginex-payment", "Pagamentos.", "pagamentos")):
            arquivo = "CLAUDE.md" if repo == "enginex-wallet" else "README.md"
            self.kg("adicionar-no", "--tipo", "servico", "--id", f"servico:{repo}", "--titulo", repo, "--resumo", resumo,
                    "--fonte", f"codigo:{repo}:{arquivo}", "--dominio", dominio)

    def configurar(self, cfg):
        caminho = self.dados / "schema.json"
        schema = json.loads(caminho.read_text(encoding="utf-8"))
        schema.pop("extracao", None)
        if cfg is not None:
            schema["extracao"] = cfg
        schema["dominios"] = [{"id": "carteira", "nome": "Carteira"}, {"id": "pagamentos", "nome": "Pagamentos"}]
        caminho.write_text(json.dumps(schema, ensure_ascii=False, indent=2), encoding="utf-8")

    def extrair(self, *args, **kw):
        return self.kg_json("extrair", *args, **kw)

    def arestas(self):
        return {a["id"]: a for a in self.grafo()["arestas"]}


class ConfiguracaoTest(ExtracaoTeste):
    def test_projeto_sem_configuracao_nao_altera_o_grafo(self):
        self.configurar(None)
        antes = self.bytes_grafo()
        r = self.extrair()
        self.assertFalse(r["configurado"])
        self.assertIn("extracao", r["dica"])
        self.assertEqual(self.bytes_grafo(), antes)
        self.assertIn("não está configurada", self.kg("extrair").stdout)
        self.assertFalse((self.dados / "extracao.json").exists())

    def test_configuracao_invalida(self):
        base = {"tiposNo": ["servico", "endpoint", "tabela", "evento"],
                "tiposRelacao": ["expoe", "persiste-em", "publica", "consome", "relacionado-a"]}
        casos = [
            ({"extratores": ["rotas-go", "python"], "repos": ["a"]}, "extracao.extratores[1]"),
            ({"extratores": [], "repos": ["a"]}, "extracao.extratores"),
            ({"extratores": ["rotas-go"]}, "extracao"),
            ({"extratores": ["rotas-go"], "repos": "a"}, "extracao.repos"),
            ({"extratores": ["rotas-go"], "repos": ["a", "a"]}, "extracao.repos[1]"),
            ({"extratores": ["rotas-go"], "repos": [{"repo": "a", "extratores": ["migracoes-sql"]}]}, "extracao.repos[0].extratores"),
            ({"extratores": ["rotas-go"], "repos": ["../fora"]}, "extracao.repos[0].repo"),
            ({"extratores": ["rotas-go"], "repos": ["a"], "ignorar": "vendor/"}, "extracao.ignorar"),
            ({"extratores": ["rotas-go"], "repos": ["a"], "opcoes": {"rotas-go": {"x": 1}}}, "extracao.opcoes.rotas-go.x"),
            ({"extratores": ["topicos-kafka"], "repos": ["a"],
              "opcoes": {"topicos-kafka": {"padraoConstante": "("}}}, "extracao.opcoes.topicos-kafka.padraoConstante"),
            ({"extratores": ["rotas-go"], "repos": ["a"], "outro": 1}, "extracao.outro"),
            ({"extratores": ["rotas-go"], "repos": ["a", {"repo": "b", "servico": "servico:a"}]}, "extracao.repos[1].servico"),
        ]
        for cfg, caminho in casos:
            with self.subTest(caminho=caminho):
                with self.assertRaises(extracao.ErroExtracao) as e:
                    extracao.configuracao({**base, "extracao": cfg})
                self.assertEqual((e.exception.codigo, e.exception.caminho), ("EXTRACAO_CONFIG_INVALIDA", caminho))
        with self.assertRaises(extracao.ErroExtracao) as e:
            extracao.configuracao({"tiposNo": ["servico"], "tiposRelacao": [], "extracao": {"extratores": ["rotas-go"], "repos": ["a"]}})
        self.assertIn("endpoint", e.exception.mensagem)
        cfg = extracao.configuracao({**base, "extracao": {"extratores": ["rotas-go"], "repos": ["a"], "ignorar": ["gen/"]}})
        self.assertEqual(cfg["repos"][0]["servico"], "servico:a")
        self.assertIn("*_test.go", cfg["repos"][0]["ignorar"])
        self.assertIn("gen/", cfg["repos"][0]["ignorar"])
        # pela CLI: erro em JSON com codigo, caminho e dica, sem tocar no grafo
        self.configurar({"extratores": ["rotas-go", "python"], "repos": ["enginex-wallet"]})
        antes = self.bytes_grafo()
        r = self.kg("extrair", "--json", esperar=1)
        erro = json.loads(r.stderr)
        self.assertEqual((erro["codigo"], erro["caminho"]), ("EXTRACAO_CONFIG_INVALIDA", "extracao.extratores[1]"))
        self.assertIn("rotas-go", erro["dica"])
        self.assertEqual(self.bytes_grafo(), antes)

    def test_repositorio_sem_no_de_servico_e_repo_desconhecido(self):
        self.configurar({**CONFIG, "repos": CONFIG["repos"] + ["enginex-commons", "enginex-fantasma"]})
        r = self.extrair()
        ignorados = {i["repo"]: i["motivo"] for i in r["ignorados"]}
        self.assertIn("servico:enginex-commons", ignorados["enginex-commons"])
        self.assertIn("servico:enginex-fantasma", ignorados["enginex-fantasma"])
        self.assertEqual(set(r["repos"]), {"enginex-wallet", "enginex-payment"})
        self.assertFalse(any(f.get("repo") == "enginex-commons" for n in self.grafo()["nos"] for f in n["fontes"]))
        r = self.kg("extrair", "--repo", "enginex-x", "--json", esperar=1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "EXTRACAO_REPO_DESCONHECIDO")


class OrigemDoDominioTest(ExtracaoTeste):
    """O extraído herda do serviço dono o domínio e o `dominioOrigem` (spec modelo, inferência de domínio)."""

    def _origem_do_servico(self, origem):
        g = self.grafo()
        for n in g["nos"]:
            if n["id"] == "servico:enginex-wallet":
                if origem:
                    n["dominioOrigem"] = origem
                else:
                    n.pop("dominioOrigem", None)
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")

    def test_extraido_herda_a_origem_inferida_do_dono(self):
        self._origem_do_servico("inferido")
        self.extrair()
        no = self.no("endpoint:enginex-wallet-post-api-v1-withdrawals")
        self.assertEqual((no["dominio"], no["dominioOrigem"]), ("carteira", "inferido"))

    def test_extraido_herda_declarado_e_dono_antigo_sem_origem(self):
        self.extrair()  # o serviço foi criado com --dominio: declarado
        self.assertEqual(self.no("endpoint:enginex-wallet-post-api-v1-withdrawals")["dominioOrigem"], "declarado")
        self._origem_do_servico(None)
        self.extrair()
        self.assertNotIn("dominioOrigem", self.no("endpoint:enginex-wallet-post-api-v1-withdrawals"))

    def test_origem_muda_junto_com_o_dominio_do_dono(self):
        self._origem_do_servico("inferido")
        self.extrair()
        self._origem_do_servico("declarado")
        r = self.extrair()
        self.assertIn("endpoint:enginex-wallet-post-api-v1-withdrawals", r["repos"]["enginex-wallet"]["atualizados"])
        no = self.no("endpoint:enginex-wallet-post-api-v1-withdrawals")
        self.assertEqual(no["dominioOrigem"], "declarado")
        self.assertEqual(no["ciclo"]["revisoes"], 0, "classificar não revalida")
        self.assertFalse(self.extrair()["repos"]["enginex-wallet"]["atualizados"], "idempotente")

    def test_extraido_nao_e_classificado_pelo_lote(self):
        g = self.grafo()
        for n in g["nos"]:
            if n["id"] == "servico:enginex-wallet":
                del n["dominio"], n["dominioOrigem"]
        (self.dados / "graph.json").write_text(json.dumps(g), encoding="utf-8")
        self.extrair()
        self.assertNotIn("dominio", self.no("endpoint:enginex-wallet-post-api-v1-withdrawals"))
        self.assertNotIn("endpoint:enginex-wallet-post-api-v1-withdrawals",
                         [x["id"] for x in self.kg_json("manutencao", "--inferir-dominios")["semClassificacao"]])


class NosEArestasTest(ExtracaoTeste):
    def test_rota_em_go(self):
        r = self.extrair()
        nid = "endpoint:enginex-wallet-post-api-v1-withdrawals"
        self.assertIn(nid, r["repos"]["enginex-wallet"]["criados"])
        no = self.no(nid)
        self.assertEqual(no["titulo"], "POST /api/v1/withdrawals")
        self.assertIn("extraido", no["tags"])
        self.assertEqual(no["dominio"], "carteira")
        self.assertEqual(no["fontes"][0]["linhas"], [42, 42])
        self.assertEqual((no["fontes"][0]["repo"], no["fontes"][0]["caminho"]), ("enginex-wallet", "internal/http/rotas.go"))
        self.assertTrue(no["fontes"][0]["hash"].startswith("sha256:"))
        self.assertEqual(no["ciclo"]["historico"][-1]["nota"], "extração automática")
        self.assertIn("h.CriarSaque", no["resumo"])
        self.assertIn("Exposta por: enginex-wallet", no["resumo"])
        a = self.arestas()[f"servico:enginex-wallet|expoe|{nid}"]
        self.assertTrue(a["extraido"])
        self.assertEqual(a["proximidade"], 0.7)
        self.assertIn("CriarSaque", a["descricao"])
        ids = {n["id"] for n in self.grafo()["nos"]}
        self.assertIn("endpoint:enginex-wallet-get-api-v1-balances-userid", ids)
        self.assertIn("endpoint:enginex-wallet-get-health", ids)
        self.assertIn("endpoint:enginex-wallet-any-metrics", ids)
        self.assertNotIn("endpoint:enginex-wallet-post-api-v1-teste", ids, "arquivos _test.go são ignorados")
        self.assertEqual(self.kg_json("validar")["erros"], [])

    def test_rota_dinamica_vai_para_nao_interpretados(self):
        r = self.extrair()
        nao = r["repos"]["enginex-wallet"]["naoInterpretados"]
        rota = [n for n in nao if n["extrator"] == "rotas-go"]
        self.assertEqual(len(rota), 1)
        self.assertEqual((rota[0]["arquivo"], rota[0]["linha"]), ("internal/http/rotas.go", 46))
        self.assertIn("caminhoDinamico", rota[0]["trecho"])
        self.assertFalse(any("dinamica" in n["id"] or "caminhodinamico" in n["id"] for n in self.grafo()["nos"]))

    def test_tabelas_das_migrations(self):
        self.extrair()
        ids = {n["id"]: n for n in self.grafo()["nos"] if n["tipo"] == "tabela"}
        self.assertEqual(set(ids), {"tabela:wallet-saldos", "tabela:wallet-reservas-v2"})
        self.assertEqual(ids["tabela:wallet-saldos"]["titulo"], "wallet.saldos")
        self.assertEqual(ids["tabela:wallet-saldos"]["fontes"][0]["linhas"], [3, 3])
        self.assertEqual(ids["tabela:wallet-reservas-v2"]["fontes"][0]["caminho"], "migrations/002_renomeia.up.sql")
        self.assertIn("servico:enginex-wallet|persiste-em|tabela:wallet-saldos", self.arestas())

    def test_evento_entre_servicos(self):
        r = self.extrair()
        eventos = [n for n in self.grafo()["nos"] if n["tipo"] == "evento"]
        self.assertEqual(sorted(n["id"] for n in eventos), ["evento:payment-confirmed", "evento:payment-confirmed-dlq"])
        arestas = self.arestas()
        self.assertIn("servico:enginex-payment|publica|evento:payment-confirmed", arestas)
        self.assertIn("servico:enginex-wallet|consome|evento:payment-confirmed", arestas)
        self.assertIn("servico:enginex-payment|publica|evento:payment-confirmed-dlq", arestas)
        no = self.no("evento:payment-confirmed")
        self.assertEqual(no["titulo"], "payment.confirmed")
        self.assertEqual(no["dominio"], "pagamentos", "domínio de quem publica, não de quem consome")
        self.assertIn("Publicado por: enginex-payment", no["resumo"])
        self.assertIn("Consumido por: enginex-wallet", no["resumo"])
        self.assertEqual({f["repo"] for f in no["fontes"]}, {"enginex-payment", "enginex-wallet"})
        nao = [n for n in r["repos"]["enginex-wallet"]["naoInterpretados"] if n["extrator"] == "topicos-kafka"]
        self.assertEqual([n["linha"] for n in nao], [21], "Topic: c.Topic não é resolvível")
        # o evento liga os dois serviços pelo grafo
        viz = self.kg_json("vizinhos", "servico:enginex-payment", "--profundidade", "2")
        self.assertIn("servico:enginex-wallet", {v["no"]["id"] for v in viz})


class IncrementalTest(ExtracaoTeste):
    def test_reexecucao_sem_mudancas(self):
        self.extrair()
        antes = self.bytes_grafo()
        r = self.extrair(agora="2026-01-02T00:00:00Z")
        self.assertEqual((r["totais"]["criados"], r["totais"]["atualizados"], r["totais"]["arestas"],
                          r["totais"]["obsoletos"]), (0, 0, 0, 0))
        self.assertEqual(self.bytes_grafo(), antes)
        # um commit novo no repositório (sem mudar os arquivos extraídos) também não muda nada
        git = ["git", "-C", str(self.wallet), "-c", "user.email=t@t", "-c", "user.name=t"]
        subprocess.run(git + ["add", "."], check=True)
        subprocess.run(git + ["commit", "-qm", "rotas"], check=True)
        r = self.extrair(agora="2026-01-03T00:00:00Z")
        self.assertEqual(r["totais"]["atualizados"], 0)
        self.assertEqual(self.bytes_grafo(), antes)

    def test_rota_relocalizada(self):
        self.extrair()
        caminho = self.wallet / "internal/http/rotas.go"
        caminho.write_text(caminho.read_text().replace("package http\n", "package http\n\n// novo comentário\n"))
        r = self.extrair(agora="2026-01-02T00:00:00Z")
        nid = "endpoint:enginex-wallet-post-api-v1-withdrawals"
        self.assertIn(nid, r["repos"]["enginex-wallet"]["relocalizados"])
        self.assertEqual(r["totais"]["atualizados"], 0)
        no = self.no(nid)
        self.assertEqual(no["fontes"][0]["linhas"], [44, 44])
        self.assertEqual(no["ciclo"]["revisoes"], 0, "relocalizar não é revisão")

    def test_rota_alterada_atualiza_o_no(self):
        self.extrair()
        caminho = self.wallet / "internal/http/rotas.go"
        caminho.write_text(caminho.read_text().replace("h.CriarSaque", "h.NovoSaque"))
        r = self.extrair(agora="2026-01-02T00:00:00Z")
        nid = "endpoint:enginex-wallet-post-api-v1-withdrawals"
        self.assertIn(nid, r["repos"]["enginex-wallet"]["atualizados"])
        no = self.no(nid)
        self.assertIn("h.NovoSaque", no["resumo"])
        self.assertEqual(no["ciclo"]["historico"][-1], {"em": "2026-01-02T00:00:00Z", "resultado": "alterado",
                                                        "por": "teste", "sessao": "s-teste", "nota": "extração automática"})
        self.assertEqual(no["origem"], {"criadoPor": "teste", "sessao": "s-teste", "atualizadoPor": "teste",
                                        "atualizadoEm": "2026-01-02T00:00:00Z", "sessaoAtualizacao": "s-teste"})

    def test_rota_removida(self):
        caminho = self.wallet / "internal/http/rotas.go"
        sem_dinamica = ROTAS_WALLET.replace("\t\tr.Get(caminhoDinamico, h.Dinamica)\n", "")
        caminho.write_text(sem_dinamica)
        self.extrair()
        caminho.write_text(sem_dinamica.replace('\t\tr.Post("/withdrawals", h.CriarSaque)\n', ""))
        r = self.extrair(agora="2026-01-02T00:00:00Z")
        nid = "endpoint:enginex-wallet-post-api-v1-withdrawals"
        aid = f"servico:enginex-wallet|expoe|{nid}"
        self.assertIn(nid, r["repos"]["enginex-wallet"]["obsoletos"])
        self.assertIn(aid, r["repos"]["enginex-wallet"]["obsoletos"])
        no = self.no(nid)
        self.assertEqual(no["ciclo"]["status"], "obsoleto")
        self.assertEqual(no["ciclo"]["historico"][-1]["nota"], "não encontrado na extração")
        self.assertEqual(self.arestas()[aid]["ciclo"]["status"], "obsoleto")
        # a rota volta: o nó e a aresta voltam a ficar ativos
        caminho.write_text(sem_dinamica)
        r = self.extrair(agora="2026-01-03T00:00:00Z")
        self.assertEqual(self.no(nid)["ciclo"]["status"], "ativo")
        self.assertEqual(self.arestas()[aid]["ciclo"]["status"], "ativo")

    def test_rota_some_com_rota_dinamica_fica_suspeita(self):
        """Incerteza nunca obsoleta: com rota não interpretada no repo, a que sumiu pode ter virado expressão."""
        self.extrair()
        caminho = self.wallet / "internal/http/rotas.go"
        caminho.write_text(ROTAS_WALLET.replace('r.Post("/withdrawals", h.CriarSaque)', 'r.Post(rotaSaque, h.CriarSaque)'))
        r = self.extrair(agora="2026-01-02T00:00:00Z")
        nid = "endpoint:enginex-wallet-post-api-v1-withdrawals"
        aid = f"servico:enginex-wallet|expoe|{nid}"
        rw = r["repos"]["enginex-wallet"]
        self.assertEqual(rw["obsoletos"], [])
        self.assertEqual(rw["obsolescenciaAdiada"], sorted([nid, aid]))
        for item in (self.no(nid), self.arestas()[aid]):
            self.assertEqual(item["ciclo"]["status"], "suspeito")
            self.assertIn("não interpretou 2 item(ns)", item["ciclo"]["divergencias"][0])
        antes = self.bytes_grafo()
        self.extrair(agora="2026-01-03T00:00:00Z")
        self.assertEqual(self.bytes_grafo(), antes, "reexecução incerta não mexe de novo")
        caminho.write_text(ROTAS_WALLET)
        r = self.extrair(agora="2026-01-04T00:00:00Z")
        self.assertEqual(self.no(nid)["ciclo"]["status"], "ativo")
        self.assertEqual(self.arestas()[aid]["ciclo"]["status"], "ativo")

    def test_dependencia_constantes_ausente(self):
        self.extrair()
        shutil.rmtree(self.projetos / "enginex-commons")
        r = self.extrair(agora="2026-01-02T00:00:00Z")
        self.assertIn({"repo": "enginex-commons", "dependencia": "enginex-commons"},
                      [{k: i[k] for k in ("repo", "dependencia") if k in i} for i in r["ignorados"]])
        rp = r["repos"]["enginex-payment"]
        self.assertEqual(rp["dependenciasAusentes"], ["enginex-commons"])
        aid = "servico:enginex-payment|publica|evento:payment-confirmed"
        self.assertNotIn(aid, rp["obsoletos"])
        self.assertIn(aid, rp["obsolescenciaAdiada"])
        a = self.arestas()[aid]
        self.assertEqual(a["ciclo"]["status"], "suspeito")
        self.assertIn("enginex-commons (constantesDe) não está no disco", a["ciclo"]["divergencias"][0])
        self.assertEqual(self.no("evento:payment-confirmed")["ciclo"]["status"], "ativo")
        self.assertNotEqual(self.no("evento:payment-confirmed-dlq")["ciclo"]["status"], "obsoleto")

    def test_extrator_desativado_nao_obsoleta(self):
        self.extrair()
        self.configurar({**CONFIG, "repos": [{"repo": "enginex-wallet", "extratores": ["rotas-go"]}, "enginex-payment"]})
        r = self.extrair(agora="2026-01-02T00:00:00Z")
        self.assertEqual(r["repos"]["enginex-wallet"]["obsoletos"], [])
        self.assertEqual(r["repos"]["enginex-wallet"]["obsolescenciaAdiada"], [])
        self.assertEqual(self.no("tabela:wallet-saldos")["ciclo"]["status"], "ativo")
        self.assertEqual(self.arestas()["servico:enginex-wallet|consome|evento:payment-confirmed"]["ciclo"]["status"], "ativo")

    def test_aresta_de_agente_fica_suspeita_quando_o_no_some(self):
        sem_dinamica = ROTAS_WALLET.replace("\t\tr.Get(caminhoDinamico, h.Dinamica)\n", "")
        caminho = self.wallet / "internal/http/rotas.go"
        caminho.write_text(sem_dinamica)
        self.extrair()
        nid = "endpoint:enginex-wallet-post-api-v1-withdrawals"
        self.kg("adicionar-no", "--tipo", "regra-negocio", "--titulo", "Saque exige KYC", "--resumo", "KYC antes do saque.",
                "--fonte", "conversa:agente")
        self.kg("ligar", "regra-negocio:saque-exige-kyc", "aplica-regra", nid, "--descricao", "A rota aplica a regra.")
        caminho.write_text(sem_dinamica.replace('\t\tr.Post("/withdrawals", h.CriarSaque)\n', ""))
        r = self.extrair(agora="2026-01-02T00:00:00Z")
        aid = f"regra-negocio:saque-exige-kyc|aplica-regra|{nid}"
        self.assertIn(aid, r["repos"]["enginex-wallet"]["suspeitos"])
        a = self.arestas()[aid]
        self.assertEqual(a["ciclo"]["status"], "suspeito")
        self.assertIn("nó de destino/origem não encontrado na extração", a["ciclo"]["divergencias"][0])
        self.assertEqual(self.no(nid)["ciclo"]["status"], "obsoleto")
        # a rota volta: o nó extraído é reativado, a aresta do agente não
        caminho.write_text(sem_dinamica)
        self.extrair(agora="2026-01-03T00:00:00Z")
        self.assertEqual(self.no(nid)["ciclo"]["status"], "ativo")
        self.assertEqual(self.arestas()[aid]["ciclo"]["status"], "suspeito")

    def test_autoria_obrigatoria_e_proveniencia(self):
        env = dict(self.env)
        env.pop("KG_AGENTE")
        antes = self.bytes_grafo()
        r = subprocess.run([sys.executable, str(SCRIPT), "extrair", "--json"], capture_output=True, text=True, env=env)
        self.assertEqual(r.returncode, 1)
        self.assertEqual(json.loads(r.stderr)["codigo"], "AUTORIA_AUSENTE")
        self.assertEqual(self.bytes_grafo(), antes)
        r = subprocess.run([sys.executable, str(SCRIPT), "extrair", "--simular", "--json"], capture_output=True, text=True,
                           env=env)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertGreater(json.loads(r.stdout)["totais"]["criados"], 5)
        self.assertEqual(self.bytes_grafo(), antes, "simular não grava nem exige autor")
        env.update(KG_SESSAO="s-123")
        subprocess.run([sys.executable, str(SCRIPT), "extrair", "--por", "claude"], check=True, capture_output=True, env=env)
        no = self.no("tabela:wallet-saldos")
        self.assertEqual(no["origem"], {"criadoPor": "claude", "sessao": "s-123"})
        h = no["ciclo"]["historico"][-1]
        self.assertEqual((h["por"], h["sessao"], h["nota"]), ("claude", "s-123", "extração automática"))
        a = self.arestas()["servico:enginex-wallet|persiste-em|tabela:wallet-saldos"]
        self.assertEqual(a["procedencia"], {"criadoPor": "claude", "sessao": "s-123"})
        # validar não reclama de autoria nos itens extraídos; saude conta o agente
        avisos = self.kg_json("validar")["avisos"]
        self.assertFalse([x for x in avisos if "autoria" in x and ("endpoint:" in x or "tabela:" in x or "evento:" in x)])
        saude = self.kg_json("saude")
        criados = sum(1 for n in self.grafo()["nos"] + self.grafo()["arestas"]
                      if (n.get("origem") if "destino" not in n else n.get("procedencia") or {}).get("criadoPor") == "claude")
        self.assertEqual(saude["porAgente"]["claude"]["criados"], criados)
        self.assertEqual(saude["porAgente"]["claude"]["revalidados"], 0, "a nota de criação não é revalidação")
        ativ = self.kg_json("sessao", "s-123")
        self.assertEqual(ativ["porOperacao"], {"criado": criados})

    def test_relacionado_a_de_constante_e_sugestao_de_tipo(self):
        """O repo que só declara o tópico se liga por relacionado-a; saude e mostrar/vizinhos (sugestão de tipo) aceitam."""
        self.configurar({**CONFIG, "repos": CONFIG["repos"] + ["enginex-commons"]})
        self.kg("adicionar-no", "--tipo", "servico", "--id", "servico:enginex-commons", "--titulo", "enginex-commons",
                "--resumo", "Biblioteca comum.", "--fonte", "codigo:enginex-commons:pkg/kafka/eventos.go")
        self.extrair()
        aid = "servico:enginex-commons|relacionado-a|evento:user-events"
        self.assertIn(aid, self.arestas())
        s = self.kg_json("saude")
        self.assertGreater(s["proporcaoGenerica"], 0)
        mostrar = self.kg_json("mostrar", "evento:user-events")
        self.assertIn(aid, {r["id"] for r in mostrar["relacoes"]})
        self.assertTrue(self.kg_json("vizinhos", "evento:user-events"))
        self.assertTrue(self.kg_json("mostrar", aid))

    def test_consumidor_some_mas_o_evento_continua(self):
        self.extrair()
        (self.wallet / "internal/kafka/consumidor.go").unlink()
        r = self.extrair(agora="2026-01-02T00:00:00Z")
        aid = "servico:enginex-wallet|consome|evento:payment-confirmed"
        self.assertIn(aid, r["repos"]["enginex-wallet"]["obsoletos"])
        no = self.no("evento:payment-confirmed")
        self.assertEqual(no["ciclo"]["status"], "ativo")
        self.assertNotIn("Consumido por", no["resumo"])
        self.assertEqual({f["repo"] for f in no["fontes"]}, {"enginex-payment"})

    def test_no_escrito_por_agente_preservado(self):
        self.kg("adicionar-no", "--tipo", "evento", "--id", "evento:payment-confirmed", "--titulo", "Pagamento confirmado",
                "--resumo", "Evento emitido quando o PSP confirma o Pix.", "--fonte", "conversa:agente")
        self.kg("ligar", "servico:enginex-payment", "publica", "evento:payment-confirmed",
                "--descricao", "Escrita do agente.", "--proximidade", "0.9")
        self.extrair()
        no = self.no("evento:payment-confirmed")
        self.assertEqual((no["titulo"], no["resumo"]), ("Pagamento confirmado", "Evento emitido quando o PSP confirma o Pix."))
        self.assertNotIn("extraido", no["tags"])
        self.assertEqual({f.get("repo") for f in no["fontes"]}, {None, "enginex-payment", "enginex-wallet"})
        arestas = self.arestas()
        agente = arestas["servico:enginex-payment|publica|evento:payment-confirmed"]
        self.assertEqual((agente["descricao"], agente["proximidade"]), ("Escrita do agente.", 0.9))
        self.assertNotIn("extraido", agente)
        self.assertTrue(arestas["servico:enginex-wallet|consome|evento:payment-confirmed"]["extraido"])
        antes = self.bytes_grafo()
        self.extrair(agora="2026-01-02T00:00:00Z")
        self.assertEqual(self.bytes_grafo(), antes)
        # o código some: o nó do agente não fica obsoleto nem perde fontes
        (self.projetos / "enginex-payment" / "internal/kafka/produtor.go").unlink()
        (self.wallet / "internal/kafka/consumidor.go").unlink()
        self.extrair(agora="2026-01-03T00:00:00Z")
        no = self.no("evento:payment-confirmed")
        self.assertEqual(no["ciclo"]["status"], "ativo")
        self.assertEqual(len(no["fontes"]), 3)
        self.assertEqual(self.arestas()["servico:enginex-payment|publica|evento:payment-confirmed"]["ciclo"]["status"], "ativo")

    def test_no_adotado_nao_e_reescrito(self):
        self.extrair()
        nid = "endpoint:enginex-wallet-post-api-v1-withdrawals"
        self.kg("atualizar-no", nid, "--remover-tag", "extraido", "--resumo", "Saque Pix com KYC aprovado.")
        caminho = self.wallet / "internal/http/rotas.go"
        caminho.write_text(caminho.read_text().replace("h.CriarSaque", "h.NovoSaque"))
        fontes = self.no(nid)["fontes"]
        self.extrair(agora="2026-01-02T00:00:00Z")
        self.assertEqual(self.no(nid)["resumo"], "Saque Pix com KYC aprovado.")
        self.assertEqual(self.no(nid)["fontes"], fontes, "fonte do mesmo arquivo não é reescrita nem duplicada")

    def test_simular_nao_grava(self):
        antes = self.bytes_grafo()
        r = self.extrair("--simular")
        self.assertTrue(r["simulado"])
        self.assertGreater(r["totais"]["criados"], 5)
        self.assertEqual(self.bytes_grafo(), antes)
        self.assertFalse((self.dados / "extracao.json").exists())
        self.assertIsNone(self.kg_json("saude")["extracao"]["ultimaExecucao"])
        self.assertIn("simulação", self.kg("extrair", "--simular").stdout)

    def test_repo_especifico(self):
        r = self.extrair("--repo", "enginex-payment")
        self.assertEqual(set(r["repos"]), {"enginex-payment"})
        self.assertFalse(any(n["id"].startswith("endpoint:") for n in self.grafo()["nos"]))
        # extrair só a wallet depois não marca como obsoleto o que veio do payment
        self.extrair("--repo", "enginex-wallet", agora="2026-01-02T00:00:00Z")
        self.assertEqual(self.no("evento:payment-confirmed")["ciclo"]["status"], "ativo")
        self.assertIn("Publicado por: enginex-payment", self.no("evento:payment-confirmed")["resumo"])


class InterfaceTest(ExtracaoTeste):
    def test_mcp_igual_a_cli(self):
        entrada = json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                              "params": {"name": "kg_extrair", "arguments": {"simular": True, "repo": ["enginex-wallet"]}}}) + "\n"
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=entrada, capture_output=True, text=True,
                           env=self.env, timeout=60)
        res = json.loads(r.stdout.splitlines()[0])["result"]
        self.assertFalse(res["isError"])
        self.assertEqual(json.loads(res["content"][0]["text"]), self.extrair("--simular", "--repo", "enginex-wallet"))
        entrada = json.dumps({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}) + "\n"
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=entrada, capture_output=True, text=True,
                           env=self.env, timeout=60)
        ferramentas = {t["name"]: t for t in json.loads(r.stdout)["result"]["tools"]}
        self.assertIn("simular", ferramentas["kg_extrair"]["inputSchema"]["properties"])

    def test_texto_da_cli(self):
        r = self.kg("extrair")
        self.assertIn("enginex-wallet:", r.stdout)
        self.assertIn("não interpretado: internal/http/rotas.go:46", r.stdout)

    def test_saude_e_doutor(self):
        self.assertIsNone(self.kg_json("saude")["extracao"]["ultimaExecucao"])
        home = Path(tempfile.mkdtemp(prefix="kg-home-"))
        self.addCleanup(shutil.rmtree, home)
        env = dict(self.env, HOME=str(home))
        doutor = subprocess.run([sys.executable, str(SCRIPT), "doutor", "--json"], capture_output=True, text=True, env=env)
        self.assertIn("nunca rodou", json.loads(doutor.stdout)["extracao"]["aviso"])
        self.extrair()
        s = self.kg_json("saude")
        self.assertEqual(s["extracao"]["ultimaExecucao"], "2026-01-01T00:00:00Z")
        self.assertIn("extração estrutural: última em 2026-01-01T00:00:00Z", self.kg("saude").stdout)
        doutor = subprocess.run([sys.executable, str(SCRIPT), "doutor", "--json"], capture_output=True, text=True, env=env)
        self.assertIsNone(json.loads(doutor.stdout)["extracao"]["aviso"])
        env["KG_AGORA"] = "2026-02-15T00:00:00Z"
        doutor = subprocess.run([sys.executable, str(SCRIPT), "doutor"], capture_output=True, text=True, env=env)
        self.assertIn("a última extração estrutural tem 45 dias", doutor.stdout)


class ExtratoresTest(unittest.TestCase):
    """Os extratores sozinhos, sobre diretórios temporários (sem grafo)."""

    def setUp(self):
        self.dir = Path(tempfile.mkdtemp(prefix="kg-extrator-"))
        self.addCleanup(shutil.rmtree, self.dir)

    def rodar(self, modulo, conteudo, **opcoes):
        escrever(self.dir, conteudo)
        cfg = {"ignorar": extracao.IGNORAR_PADRAO, "_cache": {}, "_repo": "svc", **opcoes}
        return modulo.extrair(self.dir, cfg)

    def test_rotas_net_http_gin_echo_e_grupos(self):
        codigo = '''package main

func main() {
	mux := http.NewServeMux()
	mux.HandleFunc("POST /pix/{id}", criar)
	mux.Handle("/static/", arquivos)
	http.HandleFunc("/legado", legado)
	resp, _ := http.Get("/nao-e-rota")
	g := gin.Default()
	v1 := g.Group("/v1")
	{
		v1.GET("/users/:id", obter)
		admin := v1.Group("/admin")
		admin.DELETE("/users/:id", mw, apagar)
	}
	g.Handle("PATCH", "/x", h)
	e := echo.New()
	api := e.Group(prefixo)
	api.PUT("/itens", atualizar)
	e.Any("/eco", eco)
	r := chi.NewRouter()
	r.Method("GET", "/metodo", h)
	r.With(a).Post(
		"/multilinha",
		h.Multi,
	)
	q := req.URL.Query().Get("cursor")
	r.Get("/" + nome, h)
}
'''
        itens, nao = self.rodar(rotas_go, {"main.go": codigo, "vendor/x/rotas.go": 'r.Get("/vendor", h)\n',
                                           "mocks/m.go": 'r.Get("/mock", h)\n'})
        titulos = {i.titulo: i for i in itens}
        self.assertEqual(set(titulos), {"POST /pix/{id}", "ANY /static/", "ANY /legado", "GET /v1/users/{id}",
                                        "DELETE /v1/admin/users/{id}", "PATCH /x", "PUT /itens", "ANY /eco",
                                        "GET /metodo", "POST /multilinha"})
        self.assertEqual(titulos["POST /pix/{id}"].chave, "endpoint:svc-post-pix-id")
        self.assertEqual(titulos["DELETE /v1/admin/users/{id}"].linhas, [14, 14])
        self.assertIn("apagar", titulos["DELETE /v1/admin/users/{id}"].resumo)
        self.assertTrue(titulos["PUT /itens"].extra.get("rotaParcial"))
        self.assertIn("Rota parcial", titulos["PUT /itens"].resumo)
        self.assertEqual(titulos["POST /multilinha"].linhas, [23, 24])
        self.assertEqual([(n.arquivo, n.linha) for n in nao], [("main.go", 28)])

    def test_rotas_falso_positivo_de_cliente_http(self):
        codigo = '''package c

func chamar(client *http.Client, api *resty.Client) {
	client.Get("/v1/remote")
	api.Post("/v1/outra", corpo)
	cache.Get("/chave")
}
'''
        itens, nao = self.rodar(rotas_go, {"c.go": codigo})
        self.assertEqual((itens, nao), ([], []))

    def test_rotas_colisao_de_id_e_parametros(self):
        codigo = '''package r

func rotas(r chi.Router, g *gin.Engine) {
	r.Get("/a-b", h1)
	r.Get("/a/b", h2)
	r.Get("/u/{id}", h3)
	g.GET("/u/:id", h4)
	r.Get("/u/id", h5)
	r.Get("/x/{id:[0-9]+}", h6)
}
'''
        itens, nao = self.rodar(rotas_go, {"r.go": codigo})
        por_titulo = {}
        for i in itens:
            por_titulo.setdefault(i.titulo, set()).add(i.chave)
        self.assertEqual(set(por_titulo), {"GET /a-b", "GET /a/b", "GET /u/{id}", "GET /u/id", "GET /x/{id}"})
        self.assertEqual(len(por_titulo["GET /u/{id}"]), 1, "{id} e :id são a mesma rota")
        chaves = [next(iter(v)) for v in por_titulo.values()]
        self.assertEqual(len(set(chaves)), 5)
        self.assertRegex(next(iter(por_titulo["GET /a-b"])), r"^endpoint:svc-get-a-b-[0-9a-f]{6}$")
        self.assertRegex(next(iter(por_titulo["GET /u/{id}"])), r"^endpoint:svc-get-u-id-[0-9a-f]{6}$")
        self.assertEqual(next(iter(por_titulo["GET /x/{id}"])), "endpoint:svc-get-x-id")
        self.assertEqual(nao, [])
        # sufixo estável: mesma rota, mesmo id em outra execução
        itens2, _ = self.rodar(rotas_go, {"r.go": codigo})
        self.assertEqual(sorted(i.chave for i in itens2), sorted(i.chave for i in itens))

    def test_rotas_ignoradas_por_opcao(self):
        itens, _ = self.rodar(rotas_go, {"a.go": 'func f(r chi.Router) {\n\tr.Get("/health", h)\n\tr.Get("/x", h)\n}\n'},
                              ignorarRotas=["/health*"])
        self.assertEqual([i.titulo for i in itens], ["GET /x"])

    def test_migracoes_com_schema_qualificado_e_comentarios(self):
        sql = """CREATE TABLE IF NOT EXISTS payment."Depositos" (id INT); -- CREATE TABLE falsa
/* CREATE TABLE comentada (id INT); */
INSERT INTO log VALUES ('CREATE TABLE em_texto (x INT)');
CREATE OR REPLACE FUNCTION f() RETURNS void AS $$ BEGIN CREATE TABLE em_funcao (x INT); END; $$ LANGUAGE plpgsql;
ALTER TABLE ONLY public.contas ADD COLUMN x INT;
DROP TABLE IF EXISTS a, b;
"""
        sessao = """SET search_path TO pg_catalog, carteira;
CREATE TABLE saldos (id INT);
CREATE FUNCTION g() RETURNS void
LANGUAGE plpgsql
SET search_path = pg_catalog
AS $$ BEGIN END; $$;
"""
        seguinte = "ALTER TABLE saldos ADD COLUMN x INT;\nCREATE TABLE extratos (id INT);\n"
        itens, nao = self.rodar(migracoes_sql, {"migrations/0001.sql": sql, "migrations/0002.sql": sessao,
                                                "migrations/0003.sql": seguinte,
                                                "scripts/fora.sql": "CREATE TABLE fora (x INT);"})
        self.assertEqual(sorted(i.chave for i in itens), ["tabela:carteira-extratos", "tabela:carteira-saldos", "tabela:contas",
                                                          "tabela:payment-depositos"])
        self.assertEqual(nao, [])
        itens, _ = self.rodar(migracoes_sql, {}, arquivos=["scripts/*.sql"])
        self.assertEqual([i.chave for i in itens], ["tabela:fora"])

    def test_migracoes_goose_sql_migrate_e_dbmate(self):
        arquivos = {
            "migrations/001_goose.sql": "-- +goose Up\nCREATE TABLE a (id INT);\n-- +goose Down\nDROP TABLE a;\nCREATE TABLE fantasma_a (x INT);\n",
            "migrations/002_migrate.sql": "-- +migrate Up\nCREATE TABLE b (id INT);\n-- +migrate Down\nDROP TABLE b;\n",
            "migrations/003_dbmate.sql": "-- migrate:up\nCREATE TABLE c (id INT);\n\n-- migrate:down\nDROP TABLE c;\n",
        }
        itens, _ = self.rodar(migracoes_sql, arquivos)
        self.assertEqual(sorted(i.chave for i in itens), ["tabela:a", "tabela:b", "tabela:c"])

    def test_mascara_linear_com_comentario_aberto(self):
        from kglib.extracao import _lexico as lx
        import time
        texto = "/*" + "a\n" * 50000 + "'" * 5000 + '"' * 5000
        ini = time.monotonic()
        for f in (lx.mascarar_go, lx.mascarar_sql):
            self.assertEqual(len(f(texto)), len(texto))
        self.assertEqual(lx.mascarar_sql("'a'' b' x"), "'xxxxx' x")
        self.assertEqual(lx.mascarar_go('x := "a{" /* {'), 'x := "xx"     ')
        self.assertLess(time.monotonic() - ini, 2)

    def test_kafka_literais_aliases_e_chamadas(self):
        codigo = '''package k

import (
	"strings"

	kgo "github.com/segmentio/kafka-go"
	"github.com/IBM/sarama"
)

const TopicLocal = "local.events"

func f() {
	w := kgo.NewWriter(kgo.WriterConfig{Topic: "escrita.events"})
	r := kgo.NewReader(kgo.ReaderConfig{GroupTopics: x, Topics: []string{TopicLocal, "outro.events"}})
	sarama.Subscribe("assinado.events")
	p := Report{Topic: m.Topic}
	cache.Subscribe(ctx, cache.InvalidationChannel)
	corpo := strings.NewReader("payload")
	bus.Subscribe("user.created")
	consumer.Subscribe("metodo.events")
	c := outro.ConsumerConfig{Topic: "outro.pacote"}
}
'''
        itens, nao = self.rodar(topicos_kafka, {"k.go": codigo})
        pares = sorted((i.chave, i.relacao) for i in itens)
        self.assertEqual(pares, [("evento:assinado-events", "consome"), ("evento:escrita-events", "publica"),
                                 ("evento:local-events", "consome"), ("evento:local-events", "relacionado-a"),
                                 ("evento:outro-events", "consome")])
        self.assertEqual(nao, [])

    def test_kafka_sem_import_de_kafka_nao_gera_evento(self):
        codigo = '''package eventos

import "strings"

func f() {
	r := strings.NewReader("payload")
	bus.Subscribe("user.created")
	x := NewConsumer(ConsumerConfig{Topic: "local.topic"})
}
'''
        itens, nao = self.rodar(topicos_kafka, {"e.go": codigo})
        self.assertEqual([i for i in itens if i.relacao != "relacionado-a"], [])
        self.assertEqual(nao, [])
        # constante de tópico de um pacote Kafka num publicador que não é do pacote Kafka (outbox): conta
        outbox = ('package o\n\nimport kafka "github.com/x/commons/pkg/kafka"\n\nconst TopicY = "y.events"\n\n'
                  'func f() {\n\tp := outbox.NewPublisher(store, kafka.TopicY)\n\tq := outbox.NewPublisher(store, "z.events")\n}\n')
        itens, _ = self.rodar(topicos_kafka, {"o/o.go": outbox})
        self.assertIn(("evento:y-events", "publica"), {(i.chave, i.relacao) for i in itens})
        self.assertNotIn("evento:z-events", {i.chave for i in itens}, "literal só com receptor Kafka")
        # dentro de um pacote Kafka, a chamada local conta
        itens, _ = self.rodar(topicos_kafka, {"kafka/c.go": codigo.replace("package eventos", "package kafka")})
        self.assertIn(("evento:local-topic", "consome"), {(i.chave, i.relacao) for i in itens})

    def test_kafka_argumento_em_outra_linha(self):
        codigo = 'package kafka\n\nconst TopicX = "x.events"\n\nfunc f() {\n\tp := NewPublisher(\n\t\tstore,\n\t\tTopicX,\n\t)\n}\n'
        itens, _ = self.rodar(topicos_kafka, {"k.go": codigo})
        publica = [i for i in itens if i.relacao == "publica"]
        self.assertEqual([(i.chave, i.linhas) for i in publica], [("evento:x-events", [8, 8])])


if __name__ == "__main__":
    unittest.main()
