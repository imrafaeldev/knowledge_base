## 1. Implementação e verificação

- [x] 1.1 Definir rubrica de classificação, DAG, estado e contratos de delegação; testar classificação persistida e override.
- [x] 1.2 Criar skills, prompts e comandos por harness, reutilizando núcleo MCP e instaladores; validar nomes e aliases nativos reais.
- [x] 1.3 Implementar orquestrador, resolução de perfis, contexto, despachos, leases, exclusão de escopo e retomada; testes com adapters falsos e integração nativa.
- [x] 1.4 Integrar escalonamento opcional, limites, auditoria de configuração efetiva e resultados; testar falhas, bloqueios e ausência de suporte.
- [x] 1.5 Integrar aprovações e gates de apply/verify/archive, ciclo UI, Canvas de progresso e histórico; testar fluxo completo nos três harnesses.

## 2. Gate de conclusão

- [x] 2.1 Executar testes de aceitação desta capacidade e suíte de regressão Python (`python3 -m unittest discover -s tests -p 'test_kg*.py'`); se alterar viewer, executar testes JS e ciclo de UI existente.
  - 2026-11-27: Python 893 testes, 1 falha que já existia na main (`test_dados_do_enginex_ficam_registrados`, depende dos dados atuais do enginex).
- [x] 2.2 Conferir todos os requisitos e cenários, registrar evidências e resolver falhas antes de arquivar.
