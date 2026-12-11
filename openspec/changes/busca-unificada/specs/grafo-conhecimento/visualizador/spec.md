## MODIFIED Requirements

### Requirement: Busca
O visualizador SHALL oferecer um campo de busca textual com as mesmas regras, a mesma ordem e os mesmos trechos da busca da CLI (ver `grafo-conhecimento/busca`), restrito a nós (`natureza: "no"`), mas pontuado sobre o mesmo corpus da CLI (nós e canvases). Os resultados aparecem em lista com o trecho destacado, e um clique centraliza e seleciona o nó. A lista SHALL terminar com o link "Ver todos os resultados", que abre a página de busca (`grafo-conhecimento/pagina-de-busca`) com a consulta atual.

#### Scenario: Buscar e focar
- **WHEN** o usuário digita `rollover` e clica no primeiro resultado
- **THEN** o grafo centraliza nesse nó, destaca a vizinhança imediata e esmaece o restante

#### Scenario: Ver todos
- **WHEN** o usuário digita `saque` e escolhe "Ver todos os resultados"
- **THEN** abre `busca.html?q=saque`

### Requirement: Rotas de canvas somente leitura
O servidor do visualizador SHALL servir, sempre sem cache:
- `GET /canvas/indice.json`: o resumo de cada canvas do projeto (`id`, `titulo`, `descricao`, `tags`, `revisao`, `atualizadoEm`, `atualizadoPor`, `nos`, `estado` e os campos de resumo das demais capacidades);
- `GET /canvas/<id>.json`: o documento completo;
- `GET /canvas/textos.json`: o texto pesquisável de cada canvas (`id`, `titulo`, `descricao`, `tags`, `estado`, `nos`, o texto geral e, para cada seção, `id`, `titulo` e o texto).

O build estático SHALL gerar o mesmo `canvas/textos.json`. Um id inválido ou inexistente MUST responder 404 sem expor caminhos do disco. Escritas continuam recusadas com 405.

#### Scenario: Canvas inexistente
- **WHEN** o navegador pede `/canvas/../graph.json` ou `/canvas/nao-existe.json`
- **THEN** o servidor responde 404

#### Scenario: Índice reflete gravações sem reiniciar
- **WHEN** um agente cria um canvas com o servidor no ar
- **THEN** a próxima leitura de `/canvas/indice.json` e de `/canvas/textos.json` já o inclui

#### Scenario: Textos iguais aos da CLI
- **WHEN** o navegador lê `/canvas/textos.json`
- **THEN** o conteúdo é o mesmo corpus de canvases que a CLI usa na busca
