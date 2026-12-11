## 1. Registro

- [x] 1.1 Criar `scripts/kglib/uso.py` (contadores diários, poda de 180 dias, escrita atômica com trava, `KG_TELEMETRIA=0`, falha silenciosa) com testes em `tests/test_kg_uso.py`
- [x] 1.2 Ganchos de `devolvido` e `lido` nas leituras de `servico.py` e de `usado` nas escritas, com conjunto de lidos por sessão no MCP; testes dos cenários
- [x] 1.3 Contar lacunas na busca dos agentes; teste
- [x] 1.4 Acrescentar `data/*/.uso/` ao `.gitignore`

## 2. Avaliação

- [x] 2.1 Expor `kg_util` e `kg util` (util/inutil/enganoso, motivo, orientação de revalidação); testes de MCP

## 3. Manutenção e ranking

- [x] 3.1 Ordenação por uso em `busca.pendentes` e os quatro novos campos em `busca.saude`; testes
- [x] 3.2 Reforço opcional `busca.reforcoUso` validado no schema, aplicado só na busca dos agentes; teste que confirma ranking idêntico com o fator ausente e a fixture de paridade intacta

## 4. Documentação

- [x] 4.1 Documentar o registro, a privacidade, `KG_TELEMETRIA`, `kg_util` e os campos de saúde no README e na skill ("marque como enganoso e revalide o que encontrar errado"); rodar a suíte Python
