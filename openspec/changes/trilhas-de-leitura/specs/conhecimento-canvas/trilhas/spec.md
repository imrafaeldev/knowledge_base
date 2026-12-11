## Purpose

Permitir que agentes publiquem ordens de leitura sobre os canvases e nós do kg, e que quem consulta siga essas trilhas no visualizador com orientação e progresso.

## ADDED Requirements

### Requirement: Trilha como canvas
Um canvas SHALL poder declarar o campo de topo `trilha` com `publico` (`iniciante`, `intermediario` ou `avancado`), `dominio` opcional (do schema) e `passos`: lista de 2 a 30 itens, cada um com `id`, exatamente um alvo (`canvas`, com `secao` opcional, ou `no`), `porque` (texto de até 280 caracteres) e `minutos` opcional (1 a 120). Na gravação, cada canvas, seção e nó referenciado MUST existir, o nó MUST NOT estar obsoleto e uma trilha MUST NOT ser passo de outra trilha. Erros MUST seguir o formato de erro da DSL, com `codigo`, `caminho` e `dica`.

#### Scenario: Trilha válida
- **WHEN** um agente cria o canvas `trilha-carteira` com introdução e 5 passos (três canvases, uma seção de canvas e um nó)
- **THEN** o canvas é gravado e aparece no índice como trilha, com público, domínio, número de passos e tempo total

#### Scenario: Seção inexistente
- **WHEN** um passo aponta para `carteira-saque` seção `nao-existe`
- **THEN** a gravação falha com `DSL_REFERENCIA_INVALIDA` no caminho `trilha.passos[i].secao` e a dica lista as seções do canvas

### Requirement: Trilha desatualizada
A verificação de canvases SHALL marcar como desatualizada a trilha cujo passo aponte para canvas removido, seção que deixou de existir ou nó obsoleto, listando os passos afetados nas divergências. Um canvas referenciado que fica desatualizado MUST ser indicado no passo, sem tornar a trilha desatualizada.

#### Scenario: Canvas removido
- **WHEN** um canvas usado no passo 3 é removido
- **THEN** a trilha fica desatualizada com a divergência "passo 3: canvas removido"

### Requirement: Trilhas no visualizador
O visualizador SHALL listar as trilhas na barra lateral e na página de projetos, com título, domínio, público, número de passos e tempo total. Abrir uma trilha MUST mostrar a introdução e um condutor fixo com o passo atual, o `porque`, os controles anterior e próximo e o progresso (passos vistos de N). Cada passo MUST abrir no espaço de trabalho: canvas encaixado na seção indicada, ou nó focado no grafo. Trilha e passo MUST ficar na URL (`#t=<id>&passo=<n>`). O progresso MUST ser guardado só no navegador, como o checklist local, e a lista de trilhas MUST oferecer "continuar de onde parou". Uma trilha desatualizada MUST ser sinalizada no condutor.

#### Scenario: Seguir a trilha
- **WHEN** a pessoa abre `trilha-carteira` e clica em "próximo" duas vezes
- **THEN** o espaço de trabalho mostra o passo 3, o condutor indica "3 de 5" com o motivo do passo, e a URL tem `passo=3`

#### Scenario: Voltar depois
- **WHEN** a pessoa fecha o navegador no passo 3 e volta à lista de trilhas
- **THEN** a trilha oferece "continuar no passo 3"
