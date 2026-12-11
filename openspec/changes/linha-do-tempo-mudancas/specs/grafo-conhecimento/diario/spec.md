## Purpose

Registrar cada escrita no kg num diário append-only e permitir consultar o que mudou num período, por agentes e pelo visualizador.

## ADDED Requirements

### Requirement: Evento por escrita
Toda operação que grava o grafo ou um canvas SHALL acrescentar ao diário do projeto um evento por item afetado, com `em`, `operacao` (`criar`, `atualizar`, `ligar`, `revalidar`, `obsoletar`, `remover`, `manutencao`), `id`, `natureza` (`no`, `aresta` ou `canvas`), `por`, `sessao` (quando houver), `tarefa` (quando houver) e `campos` (nomes dos campos alterados) e, em revalidações, `resultado`. O evento MUST ser gravado depois que a escrita principal for confirmada, MUST NOT conter valores de campos (só nomes) e MUST NOT ser gravado quando a escrita falha. O diário MUST ficar em arquivos mensais `diario/<AAAA-MM>.jsonl`, uma linha JSON por evento, só com acréscimos.

#### Scenario: Criação de nó
- **WHEN** um agente cria `conceito:pool-de-dominios` com `tarefa: ie-600`
- **THEN** o arquivo do mês ganha uma linha com `operacao: criar`, o id, `natureza: no`, autor, sessão e `tarefa: ie-600`

#### Scenario: Escrita recusada
- **WHEN** uma criação falha por segredo detectado
- **THEN** nenhum evento é acrescentado

#### Scenario: Revalidação em lote
- **WHEN** a manutenção marca 12 itens como vencidos
- **THEN** o diário ganha 12 eventos `manutencao` com `campos: ["status"]`

### Requirement: Consulta de mudanças
O sistema SHALL consultar o diário por período (`desde` como data ISO ou duração como `24h`, `7d`; `ate` opcional) e por domínio, tarefa, autor e natureza, devolvendo os eventos em ordem cronológica e um resumo com contagens por operação, tipo de nó e domínio, e a lista de itens distintos tocados. Itens tocados que não existem mais MUST aparecer com a marcação `removido`.

#### Scenario: O que mudou na semana em carteira
- **WHEN** o agente pede `kg mudancas --desde 7d --dominio carteira --json`
- **THEN** recebe os eventos dos últimos 7 dias em nós de `carteira` e o resumo por operação

### Requirement: Diário servido só para leitura
O servidor local SHALL expor o diário filtrado por período em uma rota JSON só leitura, por projeto, sem aceitar escrita.

#### Scenario: Visualizador pede as mudanças de 24 h
- **WHEN** o visualizador requisita `/diario.json?desde=24h`
- **THEN** o servidor devolve os eventos das últimas 24 horas do projeto atual
