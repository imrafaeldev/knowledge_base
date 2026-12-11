## 1. Sugeridor

- [x] 1.1 Criar `scripts/kglib/relacoes.py` com tabela de pares de tipos de nó, léxico de verbos PT/EN e `sugerir(grafo, origem, destino, descricao)`; testes unitários cobrindo serviço→tabela, serviço→evento (publica/consome), →regra-negocio e →decisao
- [x] 1.2 Rodar o sugeridor sobre as arestas `relacionado-a` de `data/enginex` com um script de apoio em `tests/apoio/` e registrar no PR a distribuição de confiança, ajustando pesos até ≥ 60% das sugestões acima do limiar fazerem sentido numa amostra de 30

## 2. Escrita

- [x] 2.1 Incluir `sugestoesTipo` e o aviso no retorno de `modelo.ligar`/`servico.ligar` e verificar em `tests/test_kg_modelo.py` que o tipo gravado é o pedido
- [x] 2.2 Implementar `modelo.retipar` (cópia do ciclo, entrada `alterado`, colisão) com testes dos dois cenários
- [x] 2.3 Expor `kg_retipar` no MCP e `kg retipar` na CLI (`--json`) e testar em `tests/test_kg_mcp.py`

## 3. Leitura e saúde

- [x] 3.1 Anotar `tipoSugerido` em `servico.mostrar` e `busca.vizinhos` sem gravar o grafo; teste que confere o arquivo intacto
- [x] 3.2 Adicionar `proporcaoGenerica`, `genericasCorrigiveis` e o aviso a `busca.saude`, com `relacoes.genericaMaxima` validado no schema; teste com fixture

## 4. Documentação

- [x] 4.1 Atualizar README e `skills/kg/SKILL.md` (aceitar `tipoSugerido` quando a descrição confirma; usar `kg_retipar`) e rodar a suíte Python completa
