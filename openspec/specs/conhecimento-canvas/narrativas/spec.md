# conhecimento-canvas/narrativas Specification

## Purpose
Permite contar passo a passo como algo acontece sobre um diagrama do canvas (o que aparece, o que se move, o que muda de estado), com reprodução controlável e uma versão estática equivalente.

## Requirements

### Requirement: Roteiro de cenas e passos
O documento SHALL aceitar `roteiro: {cenas: [...]}`, com 1 a 12 cenas (`id`, `titulo?`, `passos`) e 1 a 40 passos por cena (`id`, `explicacao`, `operacoes`). As operações são `revelar` (`alvo`), `focar` (`alvo`), `transferir` (`de`, `para`, `rotulo?`), `transformar` (`alvo`, `estado` em `ocioso|ativo|sucesso|atencao|erro|concluido`), `ramificar` (`opcoes` com `rotulo` e `passo`) e `explicar` (`texto`, `procedencia?`). Um alvo é `{bloco, no}` ou `{bloco, aresta}` e MUST apontar para um nó ou uma aresta existente de um bloco `diagrama` do documento. Os destinos de `ramificar` MUST ser passos existentes. Ids de cenas e de passos MUST ser únicos no roteiro.

#### Scenario: Alvo inexistente
- **WHEN** uma operação `revelar` aponta `{bloco: "fluxo", no: "fila"}` e o diagrama `fluxo` não tem o nó `fila`
- **THEN** a validação falha com `DSL_REFERENCIA_INVALIDA` no caminho da operação

#### Scenario: Ramo para passo inexistente
- **WHEN** uma opção de `ramificar` aponta para o passo `retry`, que não existe
- **THEN** a validação falha com `DSL_REFERENCIA_INVALIDA`

### Requirement: Reprodução controlável
O leitor SHALL associar o roteiro aos diagramas citados e oferecer uma linha do tempo com tocar, pausar, avançar, voltar, reiniciar, velocidade (0,5×, 1× e 2×) e a lista de passos. Cada passo SHALL exibir sua explicação e as operações (`transferir` como um marcador que percorre a aresta, `transformar` como o estado do nó com rótulo textual). Os passos de `ramificar` SHALL oferecer as opções como botões que levam ao passo escolhido. Os controles SHALL ser operáveis por teclado e anunciar o passo atual.

#### Scenario: Escolher um ramo
- **WHEN** a reprodução chega a um passo com `ramificar` e o usuário escolhe a opção "falha"
- **THEN** o leitor vai para o passo apontado por essa opção

### Requirement: Passo reconstruível
O estado visual de qualquer passo SHALL ser reconstruído aplicando, desde o início da cena, as operações acumuladas, sem depender dos quadros exibidos antes. Ir direto a um passo, voltar ou reiniciar MUST produzir o mesmo estado que chegar a ele pela reprodução.

#### Scenario: Pular para o passo 4
- **WHEN** o usuário escolhe o passo 4 na lista, a partir do passo 1
- **THEN** os nós revelados e os estados são os mesmos de quem avançou do 1 ao 4

### Requirement: Movimento reduzido e versão estática
Com movimento reduzido (do sistema ou do leitor), o leitor MUST NOT animar: cada passo mostra imediatamente seu estado final. A versão estática SHALL listar todas as cenas e passos com suas explicações, de modo que nenhuma informação dependa da animação. Fora da reprodução, o diagrama é exibido completo.

#### Scenario: Movimento reduzido
- **WHEN** a preferência de movimento reduzido está ativa e o usuário avança um passo
- **THEN** o estado final do passo aparece no mesmo quadro, sem marcador em movimento
