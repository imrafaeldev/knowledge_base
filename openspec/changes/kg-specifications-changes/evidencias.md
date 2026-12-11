# Evidências — kg-specifications-changes

Registradas em 2026-11-27 no branch `kg/fase-0`. Comandos: `python3 -m unittest discover -s tests -p 'test_kg*.py'` e,
no navegador, `cd tests/viewer && node --test --test-concurrency=1 test_changes.mjs`.

| Requisito / cenário | Evidência |
|---|---|
| Proposta não altera a baseline | `test_kg_normas.BaselineEDeltasTest.test_proposta_nao_altera_a_baseline_e_a_change_mostra_a_diferenca` |
| Projetos independentes | `…test_projetos_independentes_com_o_mesmo_id` |
| Delta inválido | `…test_delta_sobre_requisito_inexistente_recusa_com_diagnostico` |
| Renomeação | `…test_renomear_preserva_identidade_historico_e_rastreio` |
| Revisão alterada | `test_kg_normas.CicloDeVidaTest.test_alterar_requisito_aprovado_invalida_aprovacao_e_verificacao` |
| Arquivo prematuro | `…test_arquivo_prematuro_e_recusado` |
| Duas Changes concorrentes | `test_kg_normas.ConcorrenciaTest.test_duas_changes_no_mesmo_requisito_a_segunda_exige_rebase` |
| Falha de persistência | `test_kg_normas.TransacaoTest` (antes e depois do commit, em cada ponto, processo morto, erro de disco) |

## Limites

- Tarefa 1.1: os testes de domínio foram escritos **depois** da implementação, não antes.
- A aprovação humana é um registro (nome e resposta da pessoa) informado pelo agente; o kg recusa nomes de agentes,
  mas não autentica quem respondeu.
- Operações de Change têm auditoria própria (`estado.json`); não entram no diário do grafo nem em `kg sessao`.
