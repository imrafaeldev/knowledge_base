## Purpose

Guardar números medidos (durações, contagens, taxas) como dados estruturados ligados aos nós, com unidade, data, ambiente e fonte, para que agentes possam consultá-los, compará-los e exibi-los sem redigitar.

## ADDED Requirements

### Requirement: Catálogo de métricas
O `schema.json` dos dados SHALL poder declarar `metricas`, cada uma com `id` (kebab-case), `nome`, `unidade` e `sentido` (`menor-melhor` ou `maior-melhor`). Toda medição MUST usar uma métrica do catálogo, e a unidade da medição MUST ser igual à da métrica. `kg validar` MUST falhar para métrica repetida ou medição com métrica desconhecida.

#### Scenario: Métrica fora do catálogo
- **WHEN** um agente registra uma medição com `metrica: tempo-suite` e o catálogo só tem `duracao-suite`
- **THEN** a operação falha sem alterar o grafo e lista as métricas válidas

### Requirement: Registro de medições
O sistema SHALL acrescentar medições a um nó existente. Cada medição MUST ter `metrica`, `alvo` (id de nó existente; padrão: o próprio nó), `valor` numérico, `em` (data ISO), `ambiente` (texto curto) e `fonte` (mesma notação das fontes de nós), e pode ter `condicoes` (pares chave-valor de texto) e `nota`. Acrescentar medições MUST NOT contar como revalidação do nó e MUST passar pela verificação de segredos. Uma medição idêntica (mesma métrica, alvo, `em`, ambiente e condições) MUST substituir a anterior em vez de duplicar.

#### Scenario: Benchmark da wallet
- **WHEN** o agente registra no nó `pesquisa:benchmark-testes-wallet` a medição `duracao-suite` de `servico:enginex-wallet`, 312.4 s, em 2026-11-19, ambiente `ci`, condições `{commons: "v0.19.4"}`
- **THEN** o nó passa a ter a medição e o ciclo do nó não muda

#### Scenario: Reenvio da mesma medição
- **WHEN** a mesma medição é enviada de novo com valor 311.9
- **THEN** o nó continua com uma medição para essa chave, com valor 311.9

### Requirement: Consulta de séries
O sistema SHALL consultar medições de todo o grafo filtrando por `metrica` (obrigatória), `alvos`, `tarefa`, `ambiente`, `condicoes` e período, e devolver para cada alvo a série ordenada por data, o último valor, a variação absoluta e percentual em relação à medição anterior e o melhor valor segundo o `sentido` da métrica, com o nó e a fonte de cada ponto. Medições de nós obsoletos MUST ficar de fora, salvo pedido explícito.

#### Scenario: Evolução por serviço
- **WHEN** o agente consulta `duracao-suite` dos alvos `servico:enginex-wallet` e `servico:enginex-payment` desde 2026-11-01
- **THEN** recebe duas séries ordenadas, com último valor, variação e melhor valor de cada uma
