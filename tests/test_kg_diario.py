"""Diário de mudanças (spec grafo-conhecimento/diario): um evento por item afetado, só nomes de campos, atômico."""

import json
import os
import sys
from unittest import mock

from kg_apoio import RAIZ_REAL, WorkspaceTeste
from test_kg_extracao import ExtracaoTeste

sys.path.insert(0, str(RAIZ_REAL / "scripts"))
from kglib import armazenamento, diario  # noqa: E402
from kglib.canvas_dsl import ErroDSL  # noqa: E402

DOC = {"versao": 1, "titulo": "Fluxo de saque", "blocos": [{"id": "a", "tipo": "markdown", "texto": "Olá"}]}
SEGREDO = "AKIAABCDEFGHIJKLMNOP"


class DiarioBase(WorkspaceTeste):
    def eventos(self, mes="2026-01"):
        arquivo = self.dados / "diario" / f"{mes}.jsonl"
        if not arquivo.exists():
            return []
        return [json.loads(l) for l in arquivo.read_text(encoding="utf-8").splitlines()]

    def arquivos(self):
        pasta = self.dados / "diario"
        return sorted(p.name for p in pasta.glob("*.jsonl")) if pasta.is_dir() else []

    def doc_json(self, d=None):
        caminho = self.tmp / "doc.json"
        caminho.write_text(json.dumps(d or DOC), encoding="utf-8")
        return str(caminho)

    def no_simples(self, titulo, **extra):
        args = ["adicionar-no", "--tipo", "conceito", "--titulo", titulo, "--resumo", "Resumo.", "--fonte", "conversa:x"]
        for k, v in extra.items():
            args += [f"--{k}", v]
        return self.kg(*args, agora=extra.pop("agora", None))


class EscritasGeramEventosTest(DiarioBase):
    def test_criacao_de_no_com_autor_sessao_e_tarefa(self):
        self.no_simples("Pool de dominios", tarefa="ie-600")
        e, = self.eventos()
        self.assertEqual(e, {"em": "2026-01-01T00:00:00Z", "operacao": "criar", "id": "conceito:pool-de-dominios",
                             "natureza": "no", "por": "teste", "sessao": "s-teste", "tarefa": "ie-600"})
        self.assertEqual(self.arquivos(), ["2026-01.jsonl"])

    def test_escrita_recusada_nao_deixa_evento(self):
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Vaza", "--resumo", f"chave {SEGREDO}", "--fonte", "conversa:x",
                esperar=1)
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Sem fonte", "--resumo", "r", esperar=1)
        self.assertEqual(self.arquivos(), [])
        self.assertFalse((self.dados / "graph.json").exists())

    def test_sem_autor_nao_grava_nada(self):
        env = dict(self.env)
        env.pop("KG_AGENTE")
        self.env = env
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "X", "--resumo", "r", "--fonte", "conversa:x", esperar=1)
        self.assertEqual(self.arquivos(), [])

    def test_evento_nao_guarda_valores_so_nomes_de_campos(self):
        self.no_simples("Pool")
        self.kg("atualizar-no", "conceito:pool", "--resumo", "Texto novo e distintivo ZZZ.", "--dominio", "carteira")
        bruto = (self.dados / "diario" / "2026-01.jsonl").read_text(encoding="utf-8")
        self.assertNotIn("ZZZ", bruto)
        self.assertNotIn("carteira", bruto)
        atualizar = [e for e in self.eventos() if e["operacao"] == "atualizar"]
        self.assertEqual(len(atualizar), 1)
        self.assertIn("resumo", atualizar[0]["campos"])
        self.assertIn("dominio", atualizar[0]["campos"])

    def test_atualizar_sem_mudanca_nao_gera_evento(self):
        self.no_simples("Pool")
        self.kg("atualizar-no", "conceito:pool", "--resumo", "Resumo.")
        self.assertEqual([e["operacao"] for e in self.eventos()], ["criar"])

    def test_ligar_criacao_e_atualizacao_da_aresta(self):
        self.criar_base()
        ev = self.eventos()
        self.assertEqual([(e["operacao"], e["natureza"]) for e in ev], [("criar", "no"), ("criar", "no"), ("ligar", "aresta")])
        self.kg("ligar", "servico:enginex-wallet", "aplica-regra", "regra-negocio:saque-exige-kyc-aprovado",
                "--descricao", "Descrição nova.", "--proximidade", "0.8")
        ultimo = self.eventos()[-1]
        self.assertEqual((ultimo["operacao"], ultimo["natureza"]), ("ligar", "aresta"))
        self.assertIn("descricao", ultimo["campos"])

    def test_retipar_evento_no_id_novo(self):
        self.criar_base()
        antigo = "servico:enginex-wallet|aplica-regra|regra-negocio:saque-exige-kyc-aprovado"
        self.kg("retipar", antigo, "--tipo", "relacionado-a")
        ultimo = self.eventos()[-1]
        self.assertEqual((ultimo["operacao"], ultimo["id"], ultimo["campos"]),
                         ("atualizar", antigo.replace("aplica-regra", "relacionado-a"), ["tipo"]))
        self.assertEqual(len(self.eventos()), 4)

    def test_revalidar_com_resultado_e_obsoletar_propagado(self):
        self.criar_base()
        antes = len(self.eventos())
        self.kg("revalidar", "regra-negocio:saque-exige-kyc-aprovado", "--resultado", "invalido")
        novos = self.eventos()[antes:]
        por_id = {e["id"]: e for e in novos}
        no = por_id["regra-negocio:saque-exige-kyc-aprovado"]
        self.assertEqual((no["operacao"], no["resultado"]), ("revalidar", "invalido"))
        self.assertIn("status", no["campos"])
        aresta, = [e for e in novos if e["natureza"] == "aresta"]
        self.assertEqual((aresta["operacao"], aresta["campos"]), ("obsoletar", ["status"]))
        self.assertNotIn("resultado", aresta)

    def test_revalidar_inalterado(self):
        self.criar_base()
        self.kg("revalidar", "servico:enginex-wallet", "--resultado", "inalterado")
        e = self.eventos()[-1]
        self.assertEqual((e["operacao"], e["resultado"], e["por"]), ("revalidar", "inalterado", "teste"))

    def test_manutencao_em_lote_um_evento_por_item(self):
        for i in range(12):
            self.no_simples(f"Item {i:02d}")
        self.kg("manutencao", agora="2026-03-01T00:00:00Z")
        manut = [e for e in self.eventos("2026-03") if e["operacao"] == "manutencao"]
        self.assertEqual(len(manut), 12)
        self.assertTrue(all(e["campos"] == ["status"] and e["natureza"] == "no" for e in manut))
        self.assertEqual(self.arquivos(), ["2026-01.jsonl", "2026-03.jsonl"], "arquivos mensais")

    def test_verificar_fontes_suspeito_e_manutencao(self):
        self.criar_base()
        antes = len(self.eventos())
        (self.tmp / "enginex-projects" / "enginex-wallet" / "internal" / "withdraw" / "service.go").write_text(
            "package withdraw\n\n\n\n// mudou\nfunc X() {}\nfunc Y() {}\nfunc Z() {}\n", encoding="utf-8")
        self.kg("verificar-fontes")
        novos = self.eventos()[antes:]
        self.assertTrue(novos)
        self.assertTrue(all(e["operacao"] == "manutencao" and "status" in e["campos"] for e in novos))

    def test_semear_gera_eventos_de_criacao(self):
        r = self.kg("semear", "--json")
        criados = json.loads(r.stdout)["criados"]
        ev = self.eventos()
        self.assertEqual(len(ev), len(criados) + len([e for e in ev if e["operacao"] == "ligar"]))
        self.assertTrue(all(e["por"] == "teste" for e in ev))
        self.assertTrue(any(e["operacao"] == "criar" for e in ev))

    def test_canvas_criar_atualizar_remover(self):
        self.kg("canvas", "criar", "--de-json", self.doc_json(), "--id", "fluxo")
        self.kg("canvas", "atualizar", "fluxo", "--revisao", "1", "--de-json", self.doc_json({"titulo": "Outro título"}))
        self.kg("canvas", "atualizar", "fluxo", "--revisao", "2", "--de-json", self.doc_json({"titulo": "Outro título"}))
        self.kg("canvas", "remover", "fluxo", "--revisao", "2")
        ev = self.eventos()
        self.assertEqual([(e["operacao"], e["natureza"], e["id"]) for e in ev],
                         [("criar", "canvas", "fluxo"), ("atualizar", "canvas", "fluxo"), ("remover", "canvas", "fluxo")])
        self.assertEqual(ev[1]["campos"], ["titulo"])
        self.assertTrue(all(e["por"] == "teste" and e["sessao"] == "s-teste" for e in ev))

    def test_canvas_recusado_nao_deixa_evento(self):
        self.kg("canvas", "criar", "--de-json", self.doc_json({**DOC, "blocos": [{"id": "a", "tipo": "nao-existe"}]}), esperar=1)
        self.kg("canvas", "criar", "--de-json", self.doc_json(), "--id", "fluxo")
        self.kg("canvas", "atualizar", "fluxo", "--revisao", "7", "--de-json", self.doc_json({"titulo": "x"}), esperar=1)
        self.kg("canvas", "remover", "fluxo", "--revisao", "7", esperar=1)
        self.assertEqual([e["operacao"] for e in self.eventos()], ["criar"])

    def test_canvas_verificar_registra_manutencao_dos_desatualizados(self):
        self.criar_base()
        doc = {**DOC, "nos": ["servico:enginex-wallet"]}
        self.kg("canvas", "criar", "--de-json", self.doc_json(doc), "--id", "fluxo")
        self.kg("atualizar-no", "servico:enginex-wallet", "--resumo", "Outro resumo do ledger.")
        antes = len(self.eventos())
        self.kg("canvas", "verificar")
        e = self.eventos()[antes:]
        self.assertEqual(len(e), 1)
        self.assertEqual((e[0]["operacao"], e[0]["natureza"], e[0]["id"]), ("manutencao", "canvas", "fluxo"))
        self.assertIn("estado", e[0]["campos"])


class ExtracaoEmLoteTest(ExtracaoTeste, DiarioBase):
    def test_extracao_gera_um_evento_por_item(self):
        antes = len(self.eventos())
        r = self.extrair()
        novos = self.eventos()[antes:]
        criados = [x for x in novos if x["operacao"] == "criar"]
        ligados = [x for x in novos if x["operacao"] == "ligar"]
        self.assertEqual(len(criados), r["totais"]["criados"])
        self.assertEqual(len(ligados), r["totais"]["arestas"])
        self.assertGreater(len(criados), 2)
        self.assertEqual(len({x["id"] for x in novos}), len(novos), "um evento por item")
        self.assertTrue(all(x["por"] == "teste" for x in novos))
        # segunda execução idempotente: nada muda, nenhum evento novo
        total = len(self.eventos())
        self.extrair()
        self.assertEqual(len(self.eventos()), total)

    def test_simulacao_nao_grava_evento(self):
        antes = len(self.eventos())
        self.extrair("--simular")
        self.assertEqual(len(self.eventos()), antes)


class AtomicidadeTest(DiarioBase):
    def setUp(self):
        super().setUp()
        self.old = {k: os.environ.get(k) for k in self.env}
        os.environ.update(self.env)

    def tearDown(self):
        for k, v in self.old.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v
        super().tearDown()

    def test_falha_ao_gravar_o_diario_nao_altera_o_grafo(self):
        self.no_simples("Primeiro")
        antes, ev = self.bytes_grafo(), self.eventos()
        with mock.patch.object(diario, "acrescentar", side_effect=OSError("disco cheio")):
            with self.assertRaises(OSError):
                with armazenamento.transacao(self.tmp, "2026-01-01T00:00:00Z") as g:
                    g["nos"].append({"id": "conceito:x", "ciclo": {"status": "ativo"}})
        self.assertEqual(self.bytes_grafo(), antes)
        self.assertEqual(self.eventos(), ev)
        self.assertEqual([p.name for p in self.dados.glob(".graph-*.tmp")], [])

    def test_falha_na_troca_do_grafo_desfaz_o_evento(self):
        self.no_simples("Primeiro")
        antes, ev = self.bytes_grafo(), self.eventos()
        with mock.patch("os.replace", side_effect=OSError("falha na troca")):
            with self.assertRaises(OSError):
                with armazenamento.transacao(self.tmp, "2026-01-01T00:00:00Z") as g:
                    g["nos"].append({"id": "conceito:x", "ciclo": {"status": "ativo"}})
        self.assertEqual(self.bytes_grafo(), antes)
        self.assertEqual(self.eventos(), ev, "evento sem mudança foi desfeito")

    def test_erro_dentro_da_transacao_nao_deixa_evento(self):
        with self.assertRaises(RuntimeError):
            with armazenamento.transacao(self.tmp, "2026-01-01T00:00:00Z") as g:
                g["nos"].append({"id": "conceito:x", "ciclo": {"status": "ativo"}})
                raise RuntimeError("falhou")
        self.assertEqual(self.arquivos(), [])

    def test_acrescentar_so_acrescenta_e_desfazer_apara(self):
        pasta = self.dados / "diario"
        e1 = diario.evento("criar", "conceito:a", "no", "2026-01-01T00:00:00Z")
        e2 = diario.evento("criar", "conceito:b", "no", "2026-02-01T00:00:00Z")
        diario.acrescentar(pasta, [e1])
        desfazer = diario.acrescentar(pasta, [e2, e1])
        self.assertEqual(self.arquivos(), ["2026-01.jsonl", "2026-02.jsonl"])
        desfazer()
        self.assertEqual(self.arquivos(), ["2026-01.jsonl"])
        self.assertEqual(len(self.eventos()), 1)


class ConsultaTest(DiarioBase):
    def montar(self):
        self.kg("adicionar-no", "--tipo", "conceito", "--titulo", "Antigo", "--resumo", "r", "--fonte", "conversa:x",
                "--dominio", "carteira", agora="2026-01-01T00:00:00Z")
        self.kg("adicionar-no", "--tipo", "regra-negocio", "--titulo", "Recente", "--resumo", "r", "--fonte", "conversa:x",
                "--dominio", "plataforma", "--tarefa", "ie-1", "--por", "outro", agora="2026-01-10T12:00:00Z")
        self.kg("revalidar", "conceito:antigo", "--resultado", "inalterado", agora="2026-01-10T13:00:00Z")

    def consulta(self, *args, agora="2026-01-11T00:00:00Z"):
        return self.kg_json("mudancas", *args, agora=agora)

    def dominios_no_schema(self):
        schema = json.loads((self.dados / "schema.json").read_text(encoding="utf-8"))
        schema["dominios"] = [{"id": "carteira", "nome": "Carteira"}, {"id": "plataforma", "nome": "Pagamentos"}]
        (self.dados / "schema.json").write_text(json.dumps(schema), encoding="utf-8")

    def test_periodo_por_duracao_e_por_data(self):
        self.montar()
        r = self.consulta("--desde", "24h")
        self.assertEqual([e["id"] for e in r["eventos"]], ["regra-negocio:recente", "conceito:antigo"])
        self.assertEqual(r["resumo"]["porOperacao"], {"criar": 1, "revalidar": 1})
        self.assertEqual(len(self.consulta("--desde", "7d", "--ate", "2026-01-05")["eventos"]), 0)
        self.assertEqual(len(self.consulta("--desde", "2026-01-01", "--ate", "2026-01-01")["eventos"]), 1, "ate sem hora = fim do dia")
        self.assertEqual(len(self.consulta("--desde", "30d")["eventos"]), 3)
        self.assertEqual(len(self.consulta()["eventos"]), 2, "padrão: 7 dias; o primeiro evento é mais antigo")

    def test_ordem_cronologica(self):
        self.montar()
        em = [e["em"] for e in self.consulta("--desde", "30d")["eventos"]]
        self.assertEqual(em, sorted(em))

    def test_filtros_dominio_tarefa_autor_natureza(self):
        self.montar()
        r = self.consulta("--desde", "30d", "--dominio", "carteira")
        self.assertEqual({e["id"] for e in r["eventos"]}, {"conceito:antigo"})
        self.assertEqual(r["resumo"]["porDominio"], {"carteira": 2})
        self.assertEqual([e["id"] for e in self.consulta("--desde", "30d", "--tarefa", "ie-1")["eventos"]], ["regra-negocio:recente"])
        self.assertEqual([e["id"] for e in self.consulta("--desde", "30d", "--por", "outro")["eventos"]], ["regra-negocio:recente"])
        self.assertEqual(self.consulta("--desde", "30d", "--natureza", "aresta")["eventos"], [])
        self.assertEqual(len(self.consulta("--desde", "30d", "--operacao", "revalidar")["eventos"]), 1)

    def test_resumo_por_tipo_e_itens_distintos(self):
        self.montar()
        res = self.consulta("--desde", "30d")["resumo"]
        self.assertEqual(res["total"], 3)
        self.assertEqual(res["porTipo"], {"conceito": 2, "regra-negocio": 1})
        self.assertEqual(len(res["itens"]), 2)
        antigo = next(i for i in res["itens"] if i["id"] == "conceito:antigo")
        self.assertEqual((antigo["operacoes"], antigo["eventos"], antigo["removido"]), (["criar", "revalidar"], 2, False))

    def test_item_que_nao_existe_mais_vem_marcado_removido(self):
        self.kg("canvas", "criar", "--de-json", self.doc_json(), "--id", "fluxo")
        self.kg("canvas", "remover", "fluxo", "--revisao", "1")
        res = self.consulta("--desde", "30d")["resumo"]
        item, = res["itens"]
        self.assertEqual((item["id"], item["natureza"], item["removido"]), ("fluxo", "canvas", True))
        self.assertIn("removido: fluxo", self.kg("mudancas", "--desde", "30d", agora="2026-01-11T00:00:00Z").stdout)

    def test_periodo_invalido_tem_codigo_e_dica(self):
        r = self.kg("mudancas", "--desde", "ontem", "--json", esperar=1)
        erro = json.loads(r.stderr)
        self.assertEqual(erro["codigo"], "DIARIO_PERIODO_INVALIDO")
        self.assertTrue(erro["dica"])

    def test_sem_diario_devolve_vazio(self):
        r = self.consulta()
        self.assertEqual((r["eventos"], r["resumo"]["total"]), ([], 0))
        self.assertIn("Nenhuma mudança", self.kg("mudancas", agora="2026-01-11T00:00:00Z").stdout)

    def test_texto_legivel_e_linhas_corrompidas_ignoradas(self):
        self.montar()
        with open(self.dados / "diario" / "2026-01.jsonl", "a", encoding="utf-8") as f:
            f.write("{linha quebrada\n")
        saida = self.kg("mudancas", "--desde", "30d", agora="2026-01-11T00:00:00Z").stdout
        self.assertIn("criar", saida)
        self.assertIn("3 eventos", saida)

    def test_merge_concatenado_continua_valido(self):
        self.montar()
        arq = self.dados / "diario" / "2026-01.jsonl"
        linhas = arq.read_text(encoding="utf-8").splitlines()
        arq.write_text("\n".join(reversed(linhas)) + "\n", encoding="utf-8")
        em = [e["em"] for e in self.consulta("--desde", "30d")["eventos"]]
        self.assertEqual(em, sorted(em))
