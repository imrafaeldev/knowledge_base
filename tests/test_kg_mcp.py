import json
import os
import shutil
import signal
import subprocess
import sys
import threading
import time
from unittest.mock import patch
import urllib.request

from kg_apoio import RAIZ_REAL, SCRIPT, WorkspaceTeste
from test_kg_servidor import porta_livre

DOC = {"versao": 1, "titulo": "Fluxo de saque", "blocos": [{"id": "a", "tipo": "markdown", "texto": "Olá"}]}


class MCPTest(WorkspaceTeste):
    def conversar(self, *mensagens, env=None):
        entrada = "".join((m if isinstance(m, str) else json.dumps(m)) + "\n" for m in mensagens)
        ambiente = dict(self.env)
        for k, v in (env or {}).items():  # None remove a variável do ambiente do servidor
            if v is None:
                ambiente.pop(k, None)
            else:
                ambiente[k] = v
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=entrada, capture_output=True, text=True,
                           env=ambiente, timeout=30)
        return [json.loads(l) for l in r.stdout.splitlines()], r

    def chamar(self, nome, argumentos, env=None):
        resp, _ = self.conversar({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": nome, "arguments": argumentos}}, env=env)
        res = resp[0]["result"]
        return json.loads(res["content"][0]["text"]), res["isError"]

    def chamar_varias(self, *chamadas, env=None):
        """Várias tools/call no MESMO processo do servidor: a memória de lacunas vale entre elas."""
        mensagens = [{"jsonrpc": "2.0", "id": i + 1, "method": "tools/call",
                     "params": {"name": n, "arguments": a}} for i, (n, a) in enumerate(chamadas)]
        resp, _ = self.conversar(*mensagens, env=env)
        return [json.loads(x["result"]["content"][0]["text"]) for x in resp]

    def test_lacunas_de_busca_viram_sugestao_de_apelido(self):
        # spec modelo, "Apelidos sugeridos": a busca que falta um termo e o nó certo achado em seguida
        self.criar_base()
        r = self.chamar_varias(
            ("kg_buscar", {"consulta": "carteira do saque"}),
            ("kg_mostrar", {"id": "servico:enginex-wallet"}),
        )
        sug = r[1].get("apelidosSugeridos") or []
        self.assertIn("carteira", [x["apelido"] for x in sug])
        self.assertTrue(any("busca desta sessão" in x["motivo"] for x in sug if x["apelido"] == "carteira"))
        # aceitar a sugestão grava o apelido; daí ele para de ser sugerido
        r2, erro = self.chamar("kg_atualizar_no", {"id": "servico:enginex-wallet", "apelidos": ["carteira"], "por": "teste"})
        self.assertFalse(erro)
        self.assertIn("carteira", r2["apelidos"])
        r3, _ = self.chamar("kg_mostrar", {"id": "servico:enginex-wallet"})
        self.assertFalse(any(x["apelido"] == "carteira" for x in r3.get("apelidosSugeridos", [])))

    def test_sinonimos_pelo_mcp(self):
        self.criar_base()
        r, erro = self.chamar("kg_sinonimos", {"acao": "adicionar", "grupo": ["carteira", "wallet"]})
        self.assertFalse(erro)
        self.assertEqual(r["sinonimos"], [["carteira", "wallet"]])
        r, _ = self.chamar("kg_sinonimos", {"acao": "listar"})
        self.assertEqual(r["sinonimos"], [["carteira", "wallet"]])
        e, erro = self.chamar("kg_sinonimos", {"acao": "adicionar", "grupo": ["wallet", "conta"]})
        self.assertTrue(erro)
        self.assertIn("já está no grupo", e["mensagem"])
        r, _ = self.chamar("kg_sinonimos", {"acao": "remover", "grupo": ["wallet"]})
        self.assertEqual(r["removido"], ["carteira", "wallet"])

    def test_inicializacao_lista_e_erros_de_protocolo(self):
        resp, r = self.conversar(
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26", "capabilities": {}}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "tools/list"},
            {"jsonrpc": "2.0", "id": 3, "method": "resources/list"},
            "isto não é json",
            {"jsonrpc": "2.0", "id": 4, "method": "ping"})
        self.assertEqual([x.get("id") for x in resp], [1, 2, 3, None, 4], "notificação sem resposta")
        self.assertEqual(resp[0]["result"]["protocolVersion"], "2025-03-26")
        self.assertEqual(resp[0]["result"]["serverInfo"]["name"], "kg")
        self.assertEqual(resp[0]["result"]["serverInfo"]["version"], "1.2.0")
        nomes = {t["name"] for t in resp[1]["result"]["tools"]}
        self.assertEqual(nomes, {"kg_buscar", "kg_contexto", "kg_sobre_arquivo", "kg_mostrar", "kg_vizinhos", "kg_pendentes", "kg_saude", "kg_util", "kg_sessao", "kg_mudancas",
                                 "kg_adicionar_no", "kg_atualizar_no", "kg_ligar", "kg_retipar", "kg_revalidar", "kg_manutencao", "kg_extrair", "kg_nada_a_registrar",
                                 "kg_fundir", "kg_registrar", "kg_sinonimos", "kg_metricas", "kg_medir", "kg_medicoes",
                                 "kg_tarefa_dossie", "kg_tarefa_vincular", "kg_tarefa_relatorio", "kg_tarefa_encerrar", "canvas_criar", "canvas_obter", "canvas_atualizar",
                                 "canvas_listar", "canvas_buscar", "canvas_remover", "canvas_validar", "canvas_gerar", "canvas_diff", "canvas_deep",
                                 "canvas_exportar", "canvas_abrir", "kg_projetos",
                                 # specs, Changes, orquestração, configuração e migração (fase 0)
                                 "kg_spec_listar", "kg_spec_obter", "kg_change_listar", "kg_change_obter",
                                 "kg_change_criar", "kg_change_revisar", "kg_change_canvas",
                                 "kg_change_publicar_canvas", "kg_change_diff", "kg_change_validar",
                                 "kg_change_simular", "kg_change_impacto", "kg_change_conflitos",
                                 "kg_change_resolver", "kg_change_rebase", "kg_change_propor", "kg_change_aprovar",
                                 "kg_change_iniciar", "kg_change_tarefa", "kg_change_classificar", "kg_change_fase",
                                 "kg_change_evidencia", "kg_change_conformidade", "kg_change_verificar",
                                 "kg_change_arquivar", "kg_change_cancelar", "kg_change_abrir", "kg_drift",
                                 "kg_orquestrar_plano", "kg_orquestrar_despachar", "kg_orquestrar_resultado",
                                 "kg_orquestrar_retomar", "kg_orquestrar_reconciliar", "kg_config_abrir",
                                 "kg_config_mostrar", "kg_migrar_openspec", "kg_migrar_situacao"})
        self.assertTrue(all("inputSchema" in t and t["description"] for t in resp[1]["result"]["tools"]))
        self.assertIn("resources", resp[2]["result"])  # antes -32601; a mudança recursos-prompts-mcp o implementou
        self.assertEqual(resp[3]["error"]["code"], -32700)
        self.assertEqual(resp[4]["result"], {})
        self.assertEqual(r.returncode, 0)

    def test_kg_mudancas_pelo_mcp_igual_a_cli(self):
        self.criar_base()
        dados, erro = self.chamar("kg_mudancas", {"desde": "7d", "natureza": ["aresta"]}, env={"KG_AGORA": "2026-01-02T00:00:00Z"})
        self.assertFalse(erro)
        self.assertEqual(dados, self.kg_json("mudancas", "--desde", "7d", "--natureza", "aresta", agora="2026-01-02T00:00:00Z"))
        self.assertEqual([e["operacao"] for e in dados["eventos"]], ["ligar"])
        # escrita pelo MCP também entra no diário, com a sessão do processo
        self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Via MCP", "resumo": "r", "fontes": ["conversa:mcp"],
                                       "tarefa": "ie-9"}, env={"KG_AGENTE": "claude", "KG_SESSAO": "s-mcp"})
        e = self.chamar("kg_mudancas", {"tarefa": ["ie-9"]}, env={"KG_AGORA": "2026-01-02T00:00:00Z"})[0]["eventos"][0]
        self.assertEqual((e["operacao"], e["por"], e["sessao"], e["tarefa"]), ("criar", "claude", "s-mcp", "ie-9"))
        dados, erro = self.chamar("kg_mudancas", {"desde": "ontem"})
        self.assertTrue(erro)
        self.assertEqual(dados["codigo"], "DIARIO_PERIODO_INVALIDO")

    def test_grafo_pelo_mcp_igual_a_cli(self):
        self.criar_base()
        dados, erro = self.chamar("kg_buscar", {"consulta": "saque kyc"})
        self.assertFalse(erro)
        self.assertEqual(dados, self.kg_json("buscar", "saque", "kyc"))
        no, erro = self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Ledger", "resumo": "Registro financeiro.",
                                                   "fontes": ["conversa:mcp"]}, env={"KG_AGENTE": "claude"})
        self.assertEqual(no["id"], "conceito:ledger")
        _, erro = self.chamar("kg_ligar", {"origem": "conceito:ledger", "tipo": "parte-de", "destino": "servico:enginex-wallet",
                                           "descricao": "O ledger é parte da carteira."})
        self.assertFalse(erro)
        r, _ = self.chamar("kg_revalidar", {"id": "conceito:ledger", "resultado": "inalterado", "nota": "conferido"},
                           env={"KG_AGENTE": "claude"})
        self.assertEqual(r["item"]["ciclo"]["historico"][-1]["por"], "claude")
        self.assertEqual(self.chamar("kg_mostrar", {"id": "conceito:ledger"})[0], self.kg_json("mostrar", "conceito:ledger"))
        e, erro = self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Ledger", "resumo": "x", "fontes": ["conversa:y"]})
        self.assertTrue(erro)
        self.assertIn("já existe", e["mensagem"])

    def test_sugestao_e_retipar_pelo_mcp(self):
        self.criar_base()
        self.chamar("kg_adicionar_no", {"tipo": "tabela", "titulo": "saldos", "resumo": "Saldos.", "fontes": ["conversa:mcp"]})
        r, erro = self.chamar("kg_ligar", {"origem": "servico:enginex-wallet", "tipo": "relacionado-a", "destino": "tabela:saldos",
                                           "descricao": "o serviço grava o saldo"})
        self.assertFalse(erro)
        self.assertEqual((r["tipo"], r["sugestoesTipo"][0]["tipo"]), ("relacionado-a", "persiste-em"))
        self.assertIn("kg retipar", r["aviso"])
        v, _ = self.chamar("kg_vizinhos", {"id": "servico:enginex-wallet"})
        self.assertEqual(v[-1]["aresta"]["tipoSugerido"], "persiste-em")
        n, erro = self.chamar("kg_retipar", {"id": r["id"], "tipo": "persiste-em", "por": "claude"})
        self.assertFalse(erro)
        self.assertEqual(n["id"], "servico:enginex-wallet|persiste-em|tabela:saldos")
        self.assertEqual(n["ciclo"]["historico"][-1]["por"], "claude")
        e, erro = self.chamar("kg_retipar", {"id": r["id"], "tipo": "persiste-em"})
        self.assertTrue(erro)
        self.assertIn("não encontrada", e["mensagem"])

    def _mapear_wallet(self):
        caminho = self.dados / "schema.json"
        sch = json.loads(caminho.read_text(encoding="utf-8"))
        for d in sch["dominios"]:
            if d["id"] == "carteira":
                d["repos"] = ["enginex-wallet"]
        caminho.write_text(json.dumps(sch), encoding="utf-8")

    def test_inferencia_de_dominio_pelo_mcp(self):
        self.criar_base()  # o serviço wallet fica sem domínio: o schema ainda não mapeava o repositório
        self._mapear_wallet()
        no, erro = self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Saldo", "resumo": "Neutro.",
                                                   "fontes": ["codigo:enginex-wallet:CLAUDE.md"]})
        self.assertFalse(erro)
        self.assertEqual((no["dominio"], no["dominioOrigem"], no["dominioInferido"]["dominio"]), ("carteira", "inferido", "carteira"))
        self.assertIn("repositório enginex-wallet", no["dominioInferido"]["motivo"])
        isolado, _ = self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Isolado", "resumo": "Neutro.",
                                                     "fontes": ["codigo:enginex-wallet:CLAUDE.md"], "sem_dominio": True})
        self.assertEqual((isolado.get("dominio"), isolado["dominioOrigem"]), (None, "nenhum"))
        # leitura: sugestão sem gravar
        self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Declarado", "resumo": "Neutro.", "dominio": "carteira",
                                        "fontes": ["conversa:x"]})
        self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Solto", "resumo": "Neutro.", "fontes": ["conversa:x"]})
        self.chamar("kg_ligar", {"origem": "conceito:solto", "tipo": "depende-de", "destino": "conceito:declarado", "descricao": "usa"})
        antes = self.bytes_grafo()
        m, erro = self.chamar("kg_mostrar", {"id": "conceito:solto"})
        self.assertFalse(erro)
        self.assertEqual(m["dominioSugerido"][0]["dominio"], "carteira")
        self.assertEqual(self.bytes_grafo(), antes)

    def test_kg_manutencao_inferir_dominios(self):
        self.criar_base()
        self._mapear_wallet()
        antes = self.grafo()
        r, erro = self.chamar("kg_manutencao", {"inferir_dominios": True}, env={"KG_AGENTE": None})
        self.assertFalse(erro, r)
        self.assertEqual({(c["id"], c["dominio"]) for c in r["classificados"]},
                         {("servico:enginex-wallet", "carteira"), ("regra-negocio:saque-exige-kyc-aprovado", "carteira")})
        self.assertEqual(r["semClassificacao"], [])
        depois = self.grafo()
        self.assertEqual(len([1 for n, m in zip(antes["nos"], depois["nos"]) if n != m]), 2)
        self.assertEqual(self.no("servico:enginex-wallet")["origem"]["atualizadoPor"], "kg-manutencao")
        self.assertEqual(self.chamar("kg_manutencao", {"inferir_dominios": True})[0]["classificados"], [])
        # sem argumentos: a manutenção padrão (mesmo JSON da CLI), sem exigir autor
        padrao, erro = self.chamar("kg_manutencao", {}, env={"KG_AGENTE": None})
        self.assertFalse(erro)
        self.assertEqual(set(padrao), set(self.kg_json("manutencao")))

    def test_registrar_lote_pelo_mcp(self):
        self.criar_base()
        lote = {"operacoes": [
            {"op": "criar_no", "ref": "$limite", "tipo": "regra-negocio", "titulo": "Limite diário de saque",
             "resumo": "O saque diário tem limite por usuário.", "fontes": ["conversa:limite"]},
            {"op": "ligar", "origem": "servico:enginex-wallet", "tipo": "aplica-regra", "destino": "$limite",
             "descricao": "O serviço limita o saque diário."},
            {"op": "revalidar", "id": "regra-negocio:saque-exige-kyc-aprovado", "resultado": "inalterado"},
        ], "tarefa": "IE-900", "por": "claude"}
        r, erro = self.chamar("kg_registrar", lote)
        self.assertFalse(erro)
        # resposta compacta: ids, mapeamento de refs e revalidações, sem os objetos completos
        self.assertEqual(r["criados"], ["regra-negocio:limite-diario-de-saque"])
        self.assertEqual(r["refs"], {"$limite": "regra-negocio:limite-diario-de-saque"})
        self.assertEqual(r["revalidados"], [{"id": "regra-negocio:saque-exige-kyc-aprovado", "resultado": "inalterado"}])
        self.assertNotIn("nos", r)
        self.assertIn("tarefa-ie-900", self.no("regra-negocio:limite-diario-de-saque")["tags"])
        # erro: todos os caminhos de uma vez e nada gravado
        antes = self.bytes_grafo()
        e, erro = self.chamar("kg_registrar", {"operacoes": [
            {"op": "criar_no", "tipo": "coisa", "titulo": "Tipo ruim", "resumo": "Falha de tipo.", "fontes": ["conversa:x"],
             "ilhado_permitido": "teste"},
            {"op": "ligar", "origem": "$nunca", "tipo": "relacionado-a", "destino": "servico:enginex-wallet",
             "descricao": "ref desconhecida"},
        ], "por": "claude"})
        self.assertTrue(erro)
        self.assertEqual(e["codigo"], "LOTE_COM_ERROS")
        self.assertEqual([x["caminho"] for x in e["erros"]], ["operacoes[0]", "operacoes[1].origem"])
        self.assertEqual(self.bytes_grafo(), antes)
        # simular não exige autor e não grava (lote distinto: o nó do lote válido já existe agora)
        antes = self.bytes_grafo()
        r, erro = self.chamar("kg_registrar", {"operacoes": [
            {"op": "criar_no", "ref": "$sim", "tipo": "conceito", "titulo": "Conferido sem gravar",
             "resumo": "Simulação do lote sem efeito.", "fontes": ["conversa:sim"]},
            {"op": "ligar", "origem": "$sim", "tipo": "relacionado-a", "destino": "servico:enginex-wallet",
             "descricao": "Ligação simulada."},
        ], "simular": True}, env={"KG_AGENTE": None})
        self.assertFalse(erro)
        self.assertEqual(r["criados"], ["conceito:conferido-sem-gravar"])
        self.assertEqual(self.bytes_grafo(), antes)

    def test_duplicatas_e_fusao_pelo_mcp(self):
        pool = {"tipo": "conceito", "id": "conceito:pool-de-dominios", "titulo": "Pool de domínios por tenant",
                "resumo": "Cada tenant tem um pool de domínios com um ativo e reservas prontas para troca.",
                "fontes": ["conversa:a"]}
        gemeo = {"tipo": "conceito", "id": "conceito:pool-dominios-tenant", "titulo": "Pool de domínios do tenant",
                 "resumo": "Cada tenant tem um pool de domínios: um ativo e reservas prontas para a troca.",
                 "fontes": ["conversa:b"]}
        self.assertFalse(self.chamar("kg_adicionar_no", pool)[1])
        antes = self.bytes_grafo()
        e, erro = self.chamar("kg_adicionar_no", gemeo)
        self.assertTrue(erro)
        self.assertEqual(e["codigo"], "NO_PROVAVEL_DUPLICADO")
        self.assertEqual([c["id"] for c in e["candidatos"]], ["conceito:pool-de-dominios"])
        self.assertIn("kg_atualizar_no", e["dica"])
        self.assertEqual(self.bytes_grafo(), antes)
        n, erro = self.chamar("kg_adicionar_no", {**gemeo, "distinto_de": ["conceito:pool-de-dominios"], "nota": "outro tenant"})
        self.assertFalse(erro)
        self.assertEqual(n["distintoDe"], ["conceito:pool-de-dominios"])
        self.assertEqual(self.no("conceito:pool-de-dominios")["distintoDe"], ["conceito:pool-dominios-tenant"])
        # parecido (0.79): criado com aviso e apontado na leitura
        n, erro = self.chamar("kg_adicionar_no", {"tipo": "conceito", "id": "conceito:pool-de-reserva",
                                                  "titulo": "Pool de domínios de reserva", "fontes": ["conversa:c"],
                                                  "resumo": "Cada tenant tem domínios de reserva prontos para troca do ativo."})
        self.assertFalse(erro)
        self.assertIn("conceito:pool-de-dominios", [c["id"] for c in n["possiveisDuplicatas"]])
        self.assertTrue(any("possível duplicata" in a for a in n["avisos"]))
        d, _ = self.chamar("kg_mostrar", {"id": "conceito:pool-de-reserva"})
        self.assertIn("conceito:pool-de-dominios", [c["id"] for c in d["possiveisDuplicatas"]])
        m, erro = self.chamar("kg_manutencao", {"duplicatas": True})
        self.assertFalse(erro)
        self.assertEqual(m["duplicatas"], self.kg_json("manutencao", "--duplicatas")["duplicatas"])
        self.assertTrue(m["duplicatas"])
        # distinção declarada depois, por atualização
        _, erro = self.chamar("kg_atualizar_no", {"id": "conceito:pool-de-reserva", "distinto_de": ["conceito:pool-dominios-tenant"],
                                                  "nota": "reserva é outro conceito"})
        self.assertFalse(erro)
        self.assertIn("conceito:pool-de-reserva", self.no("conceito:pool-dominios-tenant")["distintoDe"])
        # fusão
        r, erro = self.chamar("kg_fundir", {"manter": "conceito:pool-de-dominios", "absorver": "conceito:pool-de-reserva",
                                            "nota": "mesmo fato"}, env={"KG_AGENTE": "claude"})
        self.assertFalse(erro)
        self.assertEqual(r["absorvido"]["fundidoEm"], "conceito:pool-de-dominios")
        self.assertEqual(r["mantido"]["ciclo"]["historico"][-1]["por"], "claude")
        d, _ = self.chamar("kg_mostrar", {"id": "conceito:pool-de-reserva"})
        self.assertEqual((d["fundidoEm"], d["statusEfetivo"]), ("conceito:pool-de-dominios", "obsoleto"))
        e, erro = self.chamar("kg_fundir", {"manter": "conceito:pool-de-dominios", "absorver": "conceito:pool-de-reserva"})
        self.assertEqual((erro, e["codigo"], e["caminho"]), (True, "FUSAO_NO_OBSOLETO", "absorver"))
    def test_revalidar_e_canvas_com_suspeita_propagada(self):
        self.criar_base()
        regra = "regra-negocio:saque-exige-kyc-aprovado"
        self.chamar("canvas_criar", {"documento": dict(DOC, nos=["servico:enginex-wallet"]), "id": "carteira-saque"})
        r, erro = self.chamar("kg_revalidar", {"id": regra, "resultado": "alterado", "por": "claude"})
        self.assertFalse(erro)
        self.assertEqual(r["suspeitasPropagadas"], ["servico:enginex-wallet|aplica-regra|" + regra, "servico:enginex-wallet"])
        self.assertEqual(self.no("servico:enginex-wallet")["ciclo"]["suspeitoPor"][0]["por"], "claude")
        c, _ = self.chamar("canvas_obter", {"id": "carteira-saque"})
        self.assertEqual([x["id"] for x in c["apoioSuspeito"]], ["servico:enginex-wallet"])
        self.assertEqual(c["estado"], "atual")
        lista, _ = self.chamar("canvas_listar", {})
        self.assertEqual(lista[0]["apoioSuspeito"][0]["divergencias"], ["dependencia: " + regra])
        # a regra mudou de fato: confirmá-la depois não retira a suspeita, só revalidar o próprio wallet
        r, _ = self.chamar("kg_revalidar", {"id": regra, "resultado": "inalterado", "por": "claude"})
        self.assertEqual(r["suspeitasRetiradas"], [])
        self.chamar("kg_revalidar", {"id": "servico:enginex-wallet", "resultado": "inalterado", "por": "claude"})
        c, _ = self.chamar("canvas_obter", {"id": "carteira-saque"})
        self.assertEqual(c["apoioSuspeito"], [])

    def test_canvas_pelo_mcp_lido_pela_cli_e_autoria(self):
        c, erro = self.chamar("canvas_criar", {"documento": DOC}, env={"KG_AGENTE": "codex"})
        self.assertFalse(erro)
        self.assertEqual(c["canvas"]["criadoPor"], "codex")
        mostrado = self.kg_json("canvas", "mostrar", "fluxo-de-saque")
        self.assertEqual(mostrado.pop("apoioSuspeito"), [])  # calculado na leitura, nunca gravado
        mostrado.pop("etag")  # toda leitura traz (spec 'respostas enxutas'); o conteúdo é o que se compara
        self.assertEqual(mostrado, c["canvas"])
        _, erro = self.chamar("canvas_atualizar", {"id": "fluxo-de-saque", "revisao": 1, "patch": {"descricao": "d"}, "por": "cursor"})
        self.assertFalse(erro)
        e, erro = self.chamar("canvas_atualizar", {"id": "fluxo-de-saque", "revisao": 1, "patch": {"descricao": "x"}})
        self.assertTrue(erro)
        self.assertEqual(e["codigo"], "CANVAS_REVISAO_CONFLITANTE")
        e, erro = self.chamar("canvas_criar", {"documento": {**DOC, "titulo": "Outro", "revisao": 3}})
        self.assertEqual((e["codigo"], e["caminho"]), ("DSL_CAMPO_DO_SISTEMA", "revisao"))
        self.assertEqual(self.chamar("canvas_obter", {"id": "fluxo-de-saque"})[0]["atualizadoPor"], "cursor")
        self.assertEqual([x["id"] for x in self.chamar("canvas_listar", {})[0]], ["fluxo-de-saque"])
        self.assertTrue(self.chamar("canvas_validar", {"documento": DOC})[0]["valido"])
        e, erro = self.chamar("canvas_obter", {})
        self.assertEqual((erro, e["codigo"]), (True, "MCP_ARGUMENTO_INVALIDO"))
        _, erro = self.chamar("ferramenta_que_nao_existe", {})
        self.assertTrue(erro)

    def test_sessao_estavel_no_processo_e_auditoria(self):
        def chamada(i, nome, argumentos):
            return {"jsonrpc": "2.0", "id": i, "method": "tools/call", "params": {"name": nome, "arguments": argumentos}}

        resp, _ = self.conversar(
            chamada(1, "kg_adicionar_no", {"tipo": "conceito", "titulo": "Pool de domínios", "resumo": "Domínios por tenant.",
                                           "fontes": ["conversa:mcp"]}),
            chamada(2, "canvas_criar", {"documento": DOC, "nos": ["conceito:pool-de-dominios"]}),
            chamada(3, "kg_sessao", {}),
            env={"KG_AGENTE": "claude", "KG_SESSAO": None})
        no, canvas, auditoria = (json.loads(r["result"]["content"][0]["text"]) for r in resp)
        sessao = no["origem"]["sessao"]
        self.assertRegex(sessao, r"^s-[0-9a-f]{8}$")
        self.assertEqual(no["origem"], {"criadoPor": "claude", "sessao": sessao})
        self.assertEqual(canvas["canvas"]["historico"][-1]["sessao"], sessao, "mesma sessão no nó e no canvas")
        self.assertEqual(auditoria["sessao"], sessao)
        self.assertEqual([(i["natureza"], i["id"], i["operacao"]) for i in auditoria["itens"]],
                         [("canvas", "fluxo-de-saque", "criado"), ("no", "conceito:pool-de-dominios", "criado")])
        # outro processo, outra sessão; KG_SESSAO, quando o host fornece, vale para o processo inteiro
        outro, _ = self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Outro", "resumo": "r", "fontes": ["conversa:x"]},
                               env={"KG_SESSAO": None})
        self.assertNotEqual(outro["origem"]["sessao"], sessao)
        fixo, _ = self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Fixo", "resumo": "r", "fontes": ["conversa:x"]},
                              env={"KG_SESSAO": "s-host"})
        self.assertEqual(fixo["origem"]["sessao"], "s-host")
        r, erro = self.chamar("kg_sessao", {"id": sessao})
        self.assertFalse(erro)
        self.assertEqual(r["total"], 2)

    def test_escrita_sem_autor_recusada_pelo_mcp(self):
        e, erro = self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "X", "resumo": "r", "fontes": ["conversa:x"]},
                              env={"KG_AGENTE": None})
        self.assertTrue(erro)
        self.assertEqual(e["codigo"], "AUTORIA_AUSENTE")
        self.assertIn("KG_AGENTE", e["dica"])
        self.assertFalse((self.dados / "graph.json").exists())
        e, erro = self.chamar("canvas_criar", {"documento": DOC}, env={"KG_AGENTE": None})
        self.assertEqual((erro, e["codigo"]), (True, "AUTORIA_AUSENTE"))
        for invalido in (["claude"], 7):
            e, erro = self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "X", "resumo": "r", "fontes": ["conversa:x"],
                                                      "por": invalido})
            self.assertEqual((erro, e["codigo"], e["caminho"]), (True, "AUTORIA_INVALIDA", "por"))
            self.assertIn("texto", e["dica"])
        self.assertFalse((self.dados / "graph.json").exists())
        _, erro = self.chamar("kg_adicionar_no", {"tipo": "conceito", "titulo": "Ledger", "resumo": "r", "fontes": ["conversa:x"],
                                                  "por": "cursor"}, env={"KG_AGENTE": None})
        self.assertFalse(erro, "'por' explícito basta")
        # leitura não exige autor nem filtra pelo KG_AGENTE do servidor
        r, erro = self.chamar("kg_buscar", {"consulta": "ledger"}, env={"KG_AGENTE": "claude"})
        self.assertEqual((erro, [x["id"] for x in r["resultados"]]), (False, ["conceito:ledger"]))
        r, _ = self.chamar("kg_buscar", {"consulta": "ledger", "por": ["claude"]})
        self.assertEqual(r["resultados"], [])
        r, _ = self.chamar("kg_pendentes", {"janela_dias": 30, "por": ["cursor"]})
        self.assertEqual([x["id"] for x in r], ["conceito:ledger"])

    def test_canvas_abrir_reusa_servidor_e_recusa_outro_programa(self):
        shutil.copytree(RAIZ_REAL / "knowledge" / "viewer", self.tmp / "knowledge" / "viewer")
        self.chamar("canvas_criar", {"documento": DOC})
        porta = porta_livre()
        proc = subprocess.Popen([sys.executable, str(SCRIPT), "servir", "--porta", str(porta), "--host", "127.0.0.1"],
                                env=self.env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        proc.stdout.readline()
        try:
            r, erro = self.chamar("canvas_abrir", {"id": "fluxo-de-saque", "porta": porta})
            self.assertFalse(erro, r)
            self.assertEqual(r["url"], f"http://127.0.0.1:{porta}/teste/index.html#c=fluxo-de-saque")
            self.assertFalse(r["servidorIniciado"])
            r, _ = self.chamar("canvas_abrir", {"id": "fluxo-de-saque", "porta": porta, "secao": "validacao", "foco": True})
            self.assertEqual(r["url"], f"http://127.0.0.1:{porta}/teste/index.html#c=fluxo-de-saque&secao=validacao&foco=1")
            r, _ = self.chamar("canvas_abrir", {"id": "fluxo-de-saque", "porta": porta, "perfil": "guiado"})
            self.assertEqual(r["url"], f"http://127.0.0.1:{porta}/teste/index.html#c=fluxo-de-saque&foco=1", "perfil legado convertido")
            e, erro = self.chamar("canvas_abrir", {"id": "nao-existe", "porta": porta})
            self.assertTrue(erro)
            self.assertIn("outro projeto", e["mensagem"])
        finally:
            proc.terminate()
            proc.communicate(timeout=5)

    def test_canvas_abrir_inicia_servidor_local(self):
        shutil.copytree(RAIZ_REAL / "knowledge" / "viewer", self.tmp / "knowledge" / "viewer")
        porta = porta_livre()
        r, erro = self.chamar("canvas_abrir", {"porta": porta})
        self.assertFalse(erro, r)
        self.assertTrue(r["servidorIniciado"])
        self.assertEqual(r["url"], f"http://127.0.0.1:{porta}/teste/index.html")
        try:
            with urllib.request.urlopen(f"http://127.0.0.1:{porta}/canvas/indice.json", timeout=5) as resp:
                self.assertEqual(json.loads(resp.read()), [])
        finally:
            os.kill(r["pid"], signal.SIGTERM)  # encerra só o servidor que este teste iniciou

    def test_kg_contexto_igual_a_cli_e_sem_autor(self):
        """Leitura: não exige autor (KG_AGENTE ausente) e devolve o mesmo pacote da CLI."""
        self.criar_base()
        dados, erro = self.chamar("kg_contexto", {"consulta": "saque kyc", "orcamento": 800}, env={"KG_AGENTE": None})
        self.assertFalse(erro)
        self.assertEqual(dados, self.kg_json("contexto", "saque", "kyc", "--orcamento", "800"))
        self.assertLessEqual(dados["tokensEstimados"], 800)

    def test_kg_contexto_entrada_vazia(self):
        dados, erro = self.chamar("kg_contexto", {})
        self.assertTrue(erro)
        self.assertEqual(dados["codigo"], "CONTEXTO_ENTRADA_VAZIA")
        self.assertTrue(dados["dica"])


class RecursosEPromptsTest(WorkspaceTeste):
    """Resources e prompts do servidor MCP (spec 'Resources do kg', 'Assinatura' e 'Prompts dos fluxos')."""

    def conversar_protocolo(self, *mensagens):
        entrada = "".join(json.dumps(m) + "\n" for m in mensagens)
        r = subprocess.run([sys.executable, str(SCRIPT), "mcp"], input=entrada, capture_output=True, text=True,
                           env=self.env, timeout=30)
        return [json.loads(l) for l in r.stdout.splitlines()]

    def msg(self, mid, metodo, params=None):
        return {"jsonrpc": "2.0", "id": mid, "method": metodo, **({"params": params} if params is not None else {})}

    def setUp(self):
        super().setUp()
        self.criar_base()
        doc = {"versao": 1, "titulo": "Fluxo de saque", "secoes": [
            {"id": "riscos", "titulo": "Riscos", "blocos": [{"id": "b1", "tipo": "markdown", "texto": "Risco alto."}]}]}
        (self.dados / "c.json").write_text(json.dumps(doc))
        self.kg("canvas", "criar", "--de-json", str(self.dados / "c.json"), "--id", "fluxo")

    def test_initialize_anuncia_resources_e_prompts(self):
        r = self.conversar_protocolo(self.msg(1, "initialize", {"protocolVersion": "2025-03-26", "capabilities": {}}))
        caps = r[0]["result"]["capabilities"]
        self.assertEqual((caps["resources"]["subscribe"], caps["resources"]["listChanged"]), (True, True))
        self.assertIn("prompts", caps)

    def test_list_read_templates_e_uri_invalida(self):
        r = self.conversar_protocolo(self.msg(1, "resources/list"))
        uris = [x["uri"] for x in r[0]["result"]["resources"]]
        self.assertIn("kg://teste/canvas/fluxo", uris)
        self.assertIn("kg://teste/no/servico:enginex-wallet", uris)
        self.assertIn("kg://teste/no/regra-negocio:saque-exige-kyc-aprovado", uris)  # não obsoleto: listado
        r = self.conversar_protocolo(self.msg(1, "resources/read", {"uri": "kg://teste/no/servico:enginex-wallet"}))
        c = r[0]["result"]["contents"][0]
        self.assertEqual(c["mimeType"], "text/markdown")
        for trecho in ("# enginex-wallet", "## Fontes", "## Relações", "status efetivo"):
            self.assertIn(trecho, c["text"])
        r = self.conversar_protocolo(self.msg(1, "resources/read", {"uri": "kg://teste/canvas/fluxo/secao/riscos"}))
        doc = json.loads(r[0]["result"]["contents"][0]["text"])
        self.assertEqual((doc["revisao"], [s["id"] for s in doc["secoes"]]), (1, ["riscos"]))
        r = self.conversar_protocolo(self.msg(1, "resources/read", {"uri": "kg://teste/saude"}))
        self.assertIn("nos", json.loads(r[0]["result"]["contents"][0]["text"]))
        r = self.conversar_protocolo(self.msg(1, "resources/read", {"uri": "kg://teste/coisa/x"}))
        self.assertIn("Formatos aceitos", r[0]["error"]["message"])
        r = self.conversar_protocolo(self.msg(1, "resources/read", {"uri": "kg://outro/no/x"}))
        self.assertIn("projeto inexistente", r[0]["error"]["message"])
        r = self.conversar_protocolo(self.msg(1, "resources/templates/list"))
        self.assertEqual(len(r[0]["result"]["templates"]), 5)

    def test_paginacao_do_resources_list(self):
        for i in range(3):
            self.kg("adicionar-no", "--tipo", "conceito", "--id", f"conceito:pag-{i}",
                    "--titulo", f"Paginacao {i}", "--resumo", f"Paginacao {i} do teste de resources.",
                    "--fonte", "conversa:x")
        r = self.conversar_protocolo(self.msg(1, "resources/list"))
        total = len(r[0]["result"]["resources"])
        self.assertGreaterEqual(total, 5)

    def test_prompts_list_e_get_com_resources(self):
        r = self.conversar_protocolo(self.msg(1, "prompts/list"))
        self.assertEqual([p["name"] for p in r[0]["result"]["prompts"]],
                         ["kg-comecar", "kg-registrar", "kg-explicar", "kg-revisar-canvas",
                          "kg-explore", "kg-propose", "kg-apply", "kg-verify", "kg-archive"])
        obrigatorios = {p["name"]: {a["name"] for a in p["arguments"] if a.get("required")} for p in r[0]["result"]["prompts"]}
        self.assertEqual(obrigatorios["kg-comecar"], {"descricao"})
        r = self.conversar_protocolo(self.msg(1, "prompts/get", {"name": "kg-comecar",
                                                                "arguments": {"descricao": "saque kyc"}}))
        m = r[0]["result"]["messages"]
        self.assertIn("Começar uma tarefa", m[0]["content"]["text"])
        anexados = [x for x in m[1:] if x["content"]["type"] == "resource"]
        self.assertTrue(anexados, "busca incorporada como resources")
        self.assertTrue(all(x["content"]["resource"]["uri"].startswith("kg://teste/no/") for x in anexados))
        r = self.conversar_protocolo(self.msg(1, "prompts/get", {"name": "kg-revisar-canvas", "arguments": {"id": "fluxo"}}))
        m = r[0]["result"]["messages"]
        self.assertIn("Estado: atual", m[0]["content"]["text"])
        self.assertEqual(m[1]["content"]["resource"]["uri"], "kg://teste/canvas/fluxo")
        for nome, args in (("kg-comecar", {}), ("kg-registrar", {}), ("kg-explicar", {}), ("kg-revisar-canvas", {})):
            r = self.conversar_protocolo(self.msg(1, "prompts/get", {"name": nome, "arguments": args}))
            self.assertIn("obrigatório ausente", r[0]["error"]["message"], nome)

    def test_assinatura_notifica_mudanca_de_outro_processo(self):
        """Outro agente grava; o servidor assinado notifica `resources/updated` em até 2 s (spec)."""
        proc = subprocess.Popen([sys.executable, str(SCRIPT), "mcp"], stdin=subprocess.PIPE,
                                 stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, env=self.env)
        linhas = []

        def ler():
            for linha in proc.stdout:
                linhas.append(linha)

        threading.Thread(target=ler, daemon=True).start()
        try:
            for m in (self.msg(1, "initialize", {"protocolVersion": "2025-03-26", "capabilities": {}}),
                      self.msg(2, "resources/subscribe", {"uri": "kg://teste/canvas/fluxo"})):
                proc.stdin.write(json.dumps(m) + "\n")
            proc.stdin.flush()
            time.sleep(0.6)
            # outro processo (não o servidor) grava a revisão 2 do canvas assinado
            (self.dados / "p.json").write_text(json.dumps({"titulo": "Fluxo de saque v2"}))
            self.kg("canvas", "atualizar", "fluxo", "--revisao", "1", "--de-json", str(self.dados / "p.json"))
            esperando = time.time() + 6
            while time.time() < esperando and not any("resources/updated" in l for l in linhas):
                time.sleep(0.2)
            updates = [json.loads(l) for l in linhas if "resources/updated" in l]
            self.assertTrue(updates, "notificação de mudança em até ~2 s + tolerância")
            self.assertEqual(updates[0]["params"]["uri"], "kg://teste/canvas/fluxo")
            self.assertEqual(updates[0].get("jsonrpc"), "2.0")
        finally:
            proc.kill()

    def test_assinatura_notifica_list_changed_ao_criar_no(self):
        """Outro processo cria um nó; o servidor com assinatura emite `list_changed` (spec 'Assinatura de resources')."""
        proc = subprocess.Popen([sys.executable, str(SCRIPT), "mcp"], stdin=subprocess.PIPE,
                                stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, env=self.env)
        linhas = []

        def ler():
            for linha in proc.stdout:
                linhas.append(linha)

        threading.Thread(target=ler, daemon=True).start()
        try:
            for m in (self.msg(1, "initialize", {"protocolVersion": "2025-03-26", "capabilities": {}}),
                      self.msg(2, "resources/subscribe", {"uri": "kg://teste/canvas/fluxo"})):
                proc.stdin.write(json.dumps(m) + "\n")
            proc.stdin.flush()
            time.sleep(0.3)
            self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:novo-do-outro-agente",
                    "--titulo", "Novo conceito", "--resumo", "Criado por outro processo.",
                    "--fonte", "conversa:x")
            esperando = time.time() + 6
            while time.time() < esperando and not any("list_changed" in l for l in linhas):
                time.sleep(0.2)
            self.assertTrue(any("notifications/resources/list_changed" in l for l in linhas),
                            "criação de nó por outro processo notifica list_changed")
        finally:
            proc.kill()

    def test_limite_de_assinaturas_e_cancelamento(self):
        """101 URIs distintas excedem o limite (erro); re-assinar a mesma URI é refresh; unsubscribe libera."""
        from kglib import ErroKG as ErroKGLib
        from kglib import mcp

        uri = "kg://teste/canvas/fluxo"
        mensagens = [self.msg(1, "initialize", {"protocolVersion": "2025-03-26", "capabilities": {}})]
        mensagens += [self.msg(100 + i, "resources/subscribe", {"uri": uri}) for i in range(100)]
        mensagens.append(self.msg(999, "resources/subscribe", {"uri": uri}))
        r = self.conversar_protocolo(*mensagens)  # a mesma URI: tudo refresh, nada excede
        self.assertFalse(any(x.get("error") for x in r))
        mcp._ASSINATURAS.update({f"kg://teste/no/x{i}": "" for i in range(100)})
        try:
            with patch.dict(os.environ, self.env):
                with self.assertRaises(ErroKGLib):
                    mcp._assinar(uri)
        finally:
            mcp._ASSINATURAS.clear()
        r = self.conversar_protocolo(self.msg(1, "resources/unsubscribe", {"uri": uri}))
        self.assertEqual(r[0]["result"], {})

    def test_metodo_desconhecido_dentro_de_resources(self):
        r = self.conversar_protocolo(self.msg(1, "resources/foo"))
        self.assertEqual(r[0]["error"]["code"], -32601)

    def test_kg_comecar_destoca_vencido_e_eco_a_descricao(self):
        self.kg("adicionar-no", "--tipo", "conceito", "--id", "conceito:vencido-do-teste",
                "--titulo", "Conceito vencido", "--resumo", "Fato antigo sobre saque.",
                "--fonte", "conversa:x", agora="2020-01-01T00:00")
        r = self.conversar_protocolo(self.msg(1, "prompts/get", {"name": "kg-comecar",
                                                                "arguments": {"descricao": "saque vencido"}}))
        texto = r[0]["result"]["messages"][0]["content"]["text"]
        self.assertIn("Tarefa: saque vencido", texto)
        self.assertIn("Atenção", texto)
        self.assertIn("conceito:vencido-do-teste", texto)
