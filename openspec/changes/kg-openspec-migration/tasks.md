## 1. Implementação e verificação

- [x] 1.1 Inventariar specs/changes/archive reais e construir fixtures de Markdown válido, irregular e capacidades aninhadas.
- [x] 1.2 Implementar parser, mapeamento estável, dry-run e relatório com preservação de conteúdo não mapeado.
- [x] 1.3 Implementar importação transacional/idempotente, geração de TOON/Canvas, backup e rollback; testar reimportação e conflito.
- [x] 1.4 Migrar em cópia descartável do próprio KG e comparar requisitos, cenários, tarefas e histórico; revisar lacunas sem inventar evidências.
- [ ] 1.5 Executar aceitação E2E nos três harnesses, testar todos os gates da fase 0 e regressões existentes; documentar cutover condicionado à aprovação humana.
  - Pendente: E2E rodou nos três harnesses, mas com correções entre os passos, sem repetição do zero, sem impacto no propose do OpenCode e sem exercitar o bloqueio por conflito dentro deles (ver e2e-2026-11-27.md); gates, regressões e documentação do cutover estão feitos.

## 2. Gate de conclusão

- [x] 2.1 Executar testes de aceitação desta capacidade e suíte de regressão Python (`python3 -m unittest discover -s tests -p 'test_kg*.py'`); se alterar viewer, executar testes JS e ciclo de UI existente.
  - 2026-11-27: Python 893 testes, 1 falha que já existia na main (`test_dados_do_enginex_ficam_registrados`, depende dos dados atuais do enginex).
- [x] 2.2 Conferir todos os requisitos e cenários, registrar evidências e resolver falhas antes de arquivar.
