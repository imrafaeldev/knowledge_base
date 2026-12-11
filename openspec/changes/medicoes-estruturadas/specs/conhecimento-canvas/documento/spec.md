## ADDED Requirements

### Requirement: Gráfico alimentado por medições
Um bloco `visual` com padrão `barras`, `linhas` ou `area` SHALL aceitar `medicoes` em lugar de `dados`: uma consulta com `metrica`, e opcionalmente `alvos`, `tarefa`, `ambiente`, `desde`, `ate` e `agrupar` (`alvo`: uma categoria por alvo com o último valor; `data`: uma série por alvo ao longo do tempo). O bloco MUST ter exatamente um de `dados` ou `medicoes`. Na gravação, a métrica MUST existir no catálogo e os alvos no grafo. O leitor MUST resolver a consulta com o grafo atual e exibir a unidade da métrica e a procedência `verificado` com a fonte de cada ponto; se a consulta não devolver pontos, o bloco MUST mostrar um estado vazio que explica a consulta.

#### Scenario: Gráfico de duração por serviço
- **WHEN** um canvas declara um bloco `visual` `barras` com `medicoes: {metrica: "duracao-suite", tarefa: "ie-582", agrupar: "alvo"}`
- **THEN** o leitor mostra uma barra por serviço com o último valor medido, em segundos, e cada barra informa a fonte

#### Scenario: Os dois campos ao mesmo tempo
- **WHEN** o bloco declara `dados` e `medicoes`
- **THEN** a validação falha com `DSL_ESQUEMA_INVALIDO` no caminho do bloco e a dica pede um só

#### Scenario: Medição nova aparece sem editar o canvas
- **WHEN** um agente registra uma nova medição de `duracao-suite` para a wallet depois de o canvas ser gravado
- **THEN** a próxima leitura do canvas mostra o novo valor sem nova revisão do canvas
