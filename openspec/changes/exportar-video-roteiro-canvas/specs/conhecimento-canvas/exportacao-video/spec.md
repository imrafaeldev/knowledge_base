## ADDED Requirements

### Requirement: Botão de exportação de vídeo no player
O player do roteiro SHALL oferecer o botão "Exportar vídeo" entre os controles quando o navegador suportar `MediaRecorder` e `captureStream` de `<canvas>` com WebM. Sem suporte, o botão MUST aparecer desabilitado com explicação textual acessível, sem quebrar o player. O botão SHALL ser operável por teclado, ter nome acessível e alvo de toque mínimo igual ao dos demais controles.

#### Scenario: Navegador com suporte
- **WHEN** o leitor abre um canvas com roteiro em navegador que suporta a captura
- **THEN** o botão "Exportar vídeo" está habilitado junto aos controles do roteiro

#### Scenario: Navegador sem suporte
- **WHEN** o navegador não oferece `MediaRecorder` ou WebM
- **THEN** o botão aparece desabilitado e uma mensagem explica o motivo

### Requirement: Gravação da reprodução do roteiro
Ao acionar o botão, o leitor SHALL reiniciar a cena atual no primeiro passo, reproduzi-la automaticamente até o fim do caminho linear com a velocidade escolhida no player, gravar o diagrama animado e ao final iniciar o download de um arquivo `.webm`. O vídeo SHALL refletir as transições do roteiro (visibilidade, câmera e comentários) conforme exibidas na tela, tomando como fundo a cor da superfície do tema ativo, com resolução fixa durante toda a gravação e o diagrama ajustado a ela sem distorção. Painel de explicações, controles e demais elementos da página MUST NOT aparecer no vídeo. O nome do arquivo SHALL derivar do título do canvas e da cena, em formato seguro para sistemas de arquivos. A gravação MUST NOT alterar o documento nem o grafo persistido.

#### Scenario: Exportar uma cena linear
- **WHEN** o usuário aciona "Exportar vídeo" em uma cena de vários passos
- **THEN** o roteiro toca do primeiro ao último passo e um arquivo WebM com a animação é baixado

#### Scenario: Cena termina em escolha de ramo
- **WHEN** o caminho linear atinge um passo com `ramificar`
- **THEN** a gravação termina nesse passo e o leitor informa que os ramos não foram incluídos

### Requirement: Controle, progresso e estado do player durante a gravação
Durante a gravação o leitor SHALL anunciar o início, o término e falhas por região viva, e o botão SHALL tornar-se "Parar gravação"; parar SHALL encerrar a gravação e entregar o vídeo gravado até então, e sair do roteiro ou desmontar o player SHALL cancelar sem download. Ao término, cancelamento ou falha, o leitor MUST liberar recursos de captura, restaurar o estado do player anterior (passo, cena e visão do diagrama) e permitir nova gravação. Gravações simultâneas MUST NOT ser iniciadas. Com movimento reduzido ativo, a gravação SHALL ocorrer com as mudanças instantâneas, sem forçar animações.

#### Scenario: Parar antes do fim
- **WHEN** o usuário aciona "Parar gravação" no meio do roteiro
- **THEN** o vídeo parcial é baixado e o player volta ao estado anterior à gravação

#### Scenario: Falha de gravação
- **WHEN** a captura falha ou o arquivo resultante fica vazio
- **THEN** nenhum download é iniciado, o erro é anunciado e o player permanece utilizável
