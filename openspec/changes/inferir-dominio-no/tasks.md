## 1. Schema

- [x] 1.1 Validar `dominios[].repos` (lista de strings, sem repetição entre domínios) em `validar_schema`, com teste em `tests/test_kg_dominio.py`
- [x] 1.2 Mapear os repositórios `enginex-*` em `data/enginex/schema.json` e conferir com `kg validar`

## 2. Inferência

- [x] 2.1 Criar `scripts/kglib/dominios.py` com `inferir(grafo, no, schema)` devolvendo candidatos, confiança e motivo; testes por sinal (repo, vizinhos, tarefa, texto) e de empate
- [x] 2.2 Script em `tests/apoio/` de validação cruzada sobre os nós com domínio do enginex; ajustar pesos até acerto ≥ 85% entre os aplicados e registrar o número no PR
- [x] 2.3 Aplicar a inferência em `modelo.adicionar_no` e `modelo.ligar`, gravando `dominioOrigem`, e fazer `--sem-dominio` gravar `dominioOrigem: nenhum`; testes dos cenários do spec

## 3. Leitura e lote

- [x] 3.1 Incluir `dominioSugerido` em `servico.mostrar` para nós sem domínio, sem gravar; teste que confere o arquivo intacto
- [x] 3.2 Implementar `kg manutencao --inferir-dominios` com relatório `classificados`/`semClassificacao` e teste de CLI com `--json`
- [x] 3.3 Expor a manutenção no MCP como `kg_manutencao` (criando a ferramenta se ainda não existir) com o parâmetro `inferir_dominios`, testar em `tests/test_kg_mcp.py`, atualizar README e `skills/kg/SKILL.md` e rodar a suíte Python
