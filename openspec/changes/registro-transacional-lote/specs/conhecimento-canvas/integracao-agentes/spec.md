## ADDED Requirements

### Requirement: Ferramenta de registro em lote
O servidor MCP SHALL expor `kg_registrar` com `operacoes`, `tarefa`, `por`, `nota`, `simular` e `segredo_confirmado` (este último aplicado apenas às operações que o declaram individualmente). A resposta de sucesso MUST ser compacta: `criados` (ids), `refs` (mapeamento), `alterados` (ids), `revalidados` (ids e resultado) e `avisos`, sem os objetos completos.

#### Scenario: Registro ao final da tarefa
- **WHEN** um agente envia por `kg_registrar` quatro nós e cinco arestas
- **THEN** recebe numa só resposta os ids criados, o mapeamento das referências e os avisos
