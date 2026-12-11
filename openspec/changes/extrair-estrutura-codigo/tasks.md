## 1. Base

- [x] 1.1 Validar a seção `extracao` do schema (extratores conhecidos, repos, ignorar) e testar configuração inválida em `tests/test_kg_extracao.py`
- [x] 1.2 Criar `scripts/kglib/extracao/__init__.py` com o contrato `Item`, a orquestração e o merge idempotente com o grafo (criação, atualização, relocalização, obsolescência, preservação de nós sem `extraido`); testes dos cenários de reexecução, remoção e nó preservado

## 2. Extratores

- [x] 2.1 Extrator de rotas Go (net/http, chi, gin, echo, grupos de prefixo) com fixture de mini-repositório e teste de `naoInterpretados`
- [x] 2.2 Extrator de migrations SQL (`CREATE/ALTER TABLE`, schema) com fixture
- [x] 2.3 Extrator de tópicos Kafka (constantes, produtores, consumidores) com fixture que cobre o evento entre dois serviços

## 3. Interface

- [x] 3.1 Comando `kg extrair [--repo] [--simular] [--json]` e ferramenta `kg_extrair` no MCP; testes de CLI e MCP
- [x] 3.2 Incluir `extracao.ultimaExecucao` em `kg saude` e o aviso de 30 dias em `kg doutor`

## 4. Dados e documentação

- [x] 4.1 Configurar `extracao` em `data/enginex/schema.json`, rodar `kg extrair --simular` sobre os repositórios disponíveis e conferir uma amostra de 20 itens contra o código antes de gravar
- [x] 4.2 Documentar no README e na skill (rodar `kg_extrair` ao começar a trabalhar num repositório; como adotar um nó extraído) e rodar a suíte Python
