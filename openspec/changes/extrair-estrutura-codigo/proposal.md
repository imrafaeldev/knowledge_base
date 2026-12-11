## Why

O grafo do enginex é quase só prosa: 114 conceitos, 48 pesquisas, 1 endpoint e nenhuma tabela ou evento. As perguntas que um agente mais faz antes de mexer em código ("quem consome este evento?", "que serviço grava nesta tabela?", "onde está a rota de saque?") não têm resposta no kg e exigem varrer os repositórios a cada tarefa. Essa estrutura pode ser extraída mecanicamente do código, com fonte e hash, e mantida atualizada pela própria verificação de fontes.

## What Changes

- Novo comando `kg extrair [--repo <nome>] [--simular]` (MCP: `kg_extrair`) que roda **extratores** sobre os repositórios do projeto e cria ou atualiza nós `endpoint`, `tabela` e `evento`, ligados ao `servico` dono por `expoe`, `persiste-em`, `publica` e `consome`.
- Extratores embutidos, só com a biblioteca padrão (expressões regulares sobre o código): rotas HTTP em Go (`net/http`, chi, gin, echo), tabelas em migrations SQL (`CREATE TABLE` / `ALTER TABLE`) e tópicos Kafka declarados como constantes ou passados a produtores e consumidores.
- Cada projeto escolhe extratores e padrões no `schema.json` (`extracao`), porque os padrões do EngineX não valem para outros projetos.
- **Idempotente e incremental:** cada nó extraído tem uma chave estável e fonte com linhas e hash; uma nova extração atualiza o que mudou, relocaliza o que se moveu e marca como `obsoleto` o que sumiu do código. Nós extraídos levam a tag `extraido` e a nota "extração automática" no histórico.
- Um evento publicado por um serviço e consumido por outro passa a ligar os dois pelo próprio grafo.
- Conhecimento escrito por agentes **nunca** é sobrescrito: a extração só altera nós marcados `extraido` e só acrescenta arestas.

## Capabilities

### New Capabilities

- `grafo-conhecimento/extracao-estrutural`: extração determinística e incremental de endpoints, tabelas e eventos do código para o grafo.

### Modified Capabilities

(nenhuma)

## Impact

- Novo pacote `scripts/kglib/extracao/` (orquestração + um módulo por extrator), `scripts/kglib/servico.py`, `scripts/kglib/mcp.py`, `scripts/kg.py`.
- Schema: seção opcional `extracao` (`extratores`, `repos`, `ignorar`, padrões extras). `data/enginex/schema.json` ganha a configuração dos repos Go.
- Grafo do enginex cresce (estimativa a confirmar na implementação: dezenas de endpoints, tabelas e tópicos); o visualizador já filtra por tipo.
- Testes: novo `tests/test_kg_extracao.py` com mini-repositórios de fixture.
