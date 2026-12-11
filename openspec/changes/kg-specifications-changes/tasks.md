## 1. Implementação e verificação

- [x] 1.1 Definir modelo, IDs, invariantes, estados, revisões e erros; escrever testes de domínio antes da implementação.
  - Ressalva: os testes de domínio foram escritos depois da implementação.
- [x] 1.2 Implementar repositórios por projeto e mecanismo transacional recuperável com testes de interrupção, concorrência e idempotência.
- [x] 1.3 Implementar delta, simulação, rebase explícito, aprovação e consolidação com testes de operações inválidas.
- [x] 1.4 Expor operações comuns via CLI e MCP, auditoria e referências ao grafo; preservar compatibilidade das ferramentas existentes.
- [x] 1.5 Testar isolamento de projetos, segurança de caminhos e transições; documentar contratos e executar suíte Python.

## 2. Gate de conclusão

- [x] 2.1 Executar testes de aceitação desta capacidade e suíte de regressão Python (`python3 -m unittest discover -s tests -p 'test_kg*.py'`); se alterar viewer, executar testes JS e ciclo de UI existente.
  - 2026-11-27: Python 893 testes, 1 falha que já existia na main (`test_dados_do_enginex_ficam_registrados`, depende dos dados atuais do enginex).
- [x] 2.2 Conferir todos os requisitos e cenários, registrar evidências e resolver falhas antes de arquivar.
