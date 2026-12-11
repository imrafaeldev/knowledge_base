## Context

`mcp.chamar_ferramenta` despacha para `servico` e serializa o retorno. As leituras devolvem estruturas completas. Canvases têm `revisao`; nós não têm marcador de versão.

## Goals / Non-Goals

**Goals:** reduzir contexto sem quebrar ninguém; uma camada única aplicada a todas as leituras.

**Non-Goals:** linguagem de consulta (filtros arbitrários por campo); compressão; mudar o padrão das respostas.

## Decisions

1. **Pós-processamento central** (`resposta.aplicar(resultado, opcoes)`) depois do `servico`, em vez de mudar cada função: projeção, compactação e truncamento são transformações puras do JSON.
2. **Etag = SHA-256 (12 hex) do JSON canônico do item** (chaves ordenadas), sem os campos derivados na leitura (`statusEfetivo`, `apoioSuspeito`, sugestões). Para canvas inclui a revisão. Não exige gravar nada.
3. **Cursor = base64 de `{posicao, assinatura}`**, onde a assinatura é o carimbo `geradoEm` do grafo (e a data de modificação do diretório de canvases); se não bater, a página segue pela posição e a resposta marca `grafoAlterado`.
4. **`secao` no serviço**, não no pós-processamento, porque precisa do erro com a lista de seções.
5. **Campos de topo apenas** na projeção (sem caminhos aninhados), mantendo a regra simples e previsível para os agentes.

## Risks / Trade-offs

- [Agente usa etag de um formato e lê em outro] → o etag é do conteúdo gravado, independente de projeção e formato.
- [Mais parâmetros nas ferramentas confundem] → as descrições do MCP ganham uma linha de "leitura econômica" e a skill mostra o padrão recomendado.
