## ADDED Requirements

### Requirement: Canvas em Markdown
O sistema SHALL converter um canvas, ou uma de suas seções, em Markdown (`kg canvas exportar <id> --formato md [--secao <id>]`, `canvas_exportar` no MCP e a rota só leitura `/canvas/<id>.md?secao=`). A conversão MUST ser determinística e MUST: manter título, descrição e seções como cabeçalhos; converter `markdown`, `lista`, `checklist`, `tabela`, `codigo`, `aviso`, `metrica`, `cartoes`, `etapas` e `comparacao` no equivalente Markdown; converter blocos visuais, diagramas e recortes do grafo no equivalente textual (entidades e relações em lista, dados de gráfico em tabela com a unidade, etapas numeradas), com a procedência de cada item e um link para o visualizador (o leitor não tem âncora de bloco: o link de um bloco aponta para a seção que o contém, ou para o canvas); e terminar com a lista de fontes e os nós citados. O resultado MUST NOT conter HTML: todo `<` que abriria uma tag fora de código é escapado, e URLs que não sejam http(s) seguras viram texto. A URL base dos links MUST ser http(s) com host, sem espaços nem `()[]<>`; senão a conversão falha com código e dica (`CANVAS_BASE_INVALIDA`). Uma seção inexistente MUST resultar em erro que lista as seções.

#### Scenario: Agente publica uma seção no PR
- **WHEN** um agente pede `canvas_exportar` do canvas `ie582-publicacao-melhorias-testes`, seção `resultado`, formato `md`
- **THEN** recebe o Markdown da seção, com tabelas e um link para ela no visualizador, pronto para o corpo do PR

#### Scenario: Gráfico vira tabela
- **WHEN** a seção tem um gráfico de barras com duas séries
- **THEN** o Markdown traz uma tabela com uma linha por categoria, uma coluna por série e a unidade no cabeçalho
