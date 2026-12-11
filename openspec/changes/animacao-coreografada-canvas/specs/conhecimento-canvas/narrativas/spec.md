## ADDED Requirements

### Requirement: Visibilidade e transições coreografadas
O roteiro SHALL aceitar `ocultar` com `alvo` de nó ou aresta e aceitar em `ocultar` e `revelar` os campos opcionais `transicao` (`fade` ou `instantanea`) e `duracao_ms` (inteiro de 0 a 5000; padrão 400 para fade). Sem transição explícita, roteiros existentes MUST manter o comportamento anterior. `ocultar` SHALL retirar o elemento visualmente e da interação e da árvore de acessibilidade; `revelar` SHALL restaurá-lo sem alterar o documento. Uma aresta SHALL permanecer invisível enquanto qualquer extremidade estiver oculta, preservando sua própria visibilidade para quando ambas voltarem. As operações de um passo SHALL iniciar juntas; conflitos no mesmo alvo SHALL ser resolvidos pela última operação declarada. Velocidade de reprodução SHALL afetar a duração das transições.

#### Scenario: Ocultar e restaurar um nó
- **WHEN** um passo oculta um nó com fade e um passo posterior o revela
- **THEN** o nó e suas arestas incidentes desaparecem durante a ocultação e voltam conforme o estado individual das arestas

#### Scenario: Referência ou duração inválida
- **WHEN** uma operação aponta para alvo inexistente ou declara duração fora dos limites
- **THEN** a validação rejeita a DSL com caminho e indicação da causa

### Requirement: Enquadramento semântico do diagrama
O roteiro SHALL aceitar `enquadrar` com `alvos` não vazio de nós ou arestas de um único bloco `diagrama` e `duracao_ms` opcional (inteiro de 0 a 5000, padrão 800); SHALL aceitar `enquadrar-tudo` com `bloco` de diagrama e a mesma duração. O leitor SHALL calcular o enquadramento a partir dos elementos, sem coordenadas na DSL, respeitando os limites do viewport e a velocidade de reprodução. Alvos desconhecidos, de blocos diferentes ou de tipo incorreto MUST ser rejeitados. `enquadrar-tudo` SHALL ajustar o diagrama inteiro ao viewport, sem ampliar além do tamanho real. A câmera permanece no enquadramento até outra operação de câmera ou saída do roteiro; ao sair, o diagrama retorna à vista normal (tamanho e zoom do leitor).

#### Scenario: Aproximar uma parte e retornar
- **WHEN** o roteiro enquadra dois nós do mesmo diagrama e depois executa `enquadrar-tudo`
- **THEN** o leitor aproxima a região que contém ambos e em seguida mostra o diagrama inteiro, ajustado à largura disponível

### Requirement: Comentários temporários associados a elementos
O roteiro SHALL aceitar `comentar` com `id`, `alvo`, `texto`, `transicao?` e `duracao_ms?`, e `remover-comentario` com `id`, `transicao?` e `duracao_ms?`. Transição aceita `fade` ou `instantanea`, duração é inteiro de 0 a 5000 e o padrão do fade é 400 ms. IDs de comentários MUST ser únicos entre operações `comentar` do roteiro e uma remoção MUST referenciar um ID declarado na mesma cena. Comentários SHALL permanecer até removidos ou até a saída do roteiro; comentários de alvo oculto SHALL permanecer em estado, mas não serão exibidos até o alvo voltar. O texto SHALL ser tratado como texto inerte.

#### Scenario: Comentário aparece e desaparece
- **WHEN** um passo comenta um nó e um passo posterior remove o comentário com fade
- **THEN** o comentário aparece junto ao nó e desaparece sem modificar o diagrama persistido

#### Scenario: Remoção desconhecida
- **WHEN** `remover-comentario` referencia um ID não declarado na cena
- **THEN** a validação rejeita a referência e informa seu caminho

### Requirement: Estado e acessibilidade das novas operações
Visibilidade explícita, enquadramento e comentários SHALL ser reconstruídos pelo mesmo caminho de predecessores da cena usado pelo roteiro existente, inclusive ao pular, voltar, reiniciar ou escolher ramo. Navegação direta SHALL apresentar o estado final sem exigir reprodução anterior; pausar, trocar de passo ou sair MUST cancelar transições pendentes sem deixar estado visual obsoleto. Com movimento reduzido, todas as mudanças SHALL ocorrer imediatamente. A versão estática SHALL apresentar também o texto dos comentários e descrever as mudanças relevantes sem depender de cor, zoom ou animação; controles existentes permanecem acessíveis. Fora da reprodução o diagrama completo SHALL ser restaurado.

#### Scenario: Pular para passo após ramo
- **WHEN** um passo alcançável por um ramo oculta um nó, enquadra outro e adiciona comentário e o usuário navega diretamente para ele
- **THEN** o estado final é igual ao obtido pelo caminho de predecessores aplicado na reprodução

#### Scenario: Movimento reduzido
- **WHEN** movimento reduzido está ativo e o passo contém fade e enquadramento
- **THEN** o estado final aparece imediatamente e o comentário continua disponível em texto
