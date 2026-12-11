## ADDED Requirements

### Requirement: Proporção de relações genéricas na saúde
O relatório de saúde SHALL incluir `proporcaoGenerica` (arestas não obsoletas do tipo `relacionado-a` divididas pelo total de arestas não obsoletas) e `genericasCorrigiveis` (quantas delas têm sugestão com confiança ≥ 0.6). Quando `proporcaoGenerica` excede `relacoes.genericaMaxima` do schema (padrão 0.3), o relatório MUST trazer um aviso.

#### Scenario: Grafo acima do limite
- **WHEN** 257 de 383 arestas ativas são `relacionado-a`
- **THEN** `kg saude` informa `proporcaoGenerica` ≈ 0.67 e um aviso de limite excedido
