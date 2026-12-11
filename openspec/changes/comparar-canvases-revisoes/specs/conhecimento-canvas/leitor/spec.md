## ADDED Requirements

### Requirement: Diferenças entre revisões no leitor
O histórico do canvas no leitor SHALL permitir escolher duas revisões disponíveis e exibir o documento da mais recente com as diferenças marcadas: blocos e seções inseridos, removidos (exibidos riscados no lugar em que estavam) e alterados, com os trechos de texto inseridos e removidos destacados. As marcas MUST ser distinguíveis sem cor (rótulo ou ícone) e anunciadas a leitores de tela. A visão MUST ser só leitura e MUST ficar no estado da URL.

#### Scenario: Ver o que mudou
- **WHEN** a pessoa abre o histórico do canvas e escolhe as revisões 4 e 5
- **THEN** o documento da revisão 5 aparece com as seções e blocos alterados marcados e os trechos novos destacados

### Requirement: Comparação lado a lado de dois canvases
O leitor SHALL comparar dois canvases em colunas, alinhando as seções que têm o mesmo `id` ou o mesmo título normalizado, com rolagem sincronizada e as seções sem par exibidas na sua coluna com a indicação "só neste canvas". A comparação MUST ser aberta pela ação "Comparar com..." do leitor ou por `#comparar=<a>,<b>` na URL. Em telas estreitas, MUST alternar entre os dois documentos por abas, mantendo a seção atual.

#### Scenario: Benchmarks de dois serviços
- **WHEN** a pessoa compara `change-benchmark-testes-wallet` com `change-benchmark-testes-payment`
- **THEN** as seções de mesmo título aparecem lado a lado e a rolagem de uma coluna acompanha a outra

#### Scenario: Celular
- **WHEN** a comparação é aberta numa tela de 390 px
- **THEN** os dois canvases ficam em abas, e trocar de aba mantém a seção atual
