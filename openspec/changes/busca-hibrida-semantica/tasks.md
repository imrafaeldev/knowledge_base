## 1. Associações

- [x] 1.1 Criar `scripts/kglib/semantica.py` com NPMI por radical, limites e cache por assinatura do corpus; testes de determinismo e de expansão em `tests/test_kg_semantica.py`
- [x] 1.2 Ponto de extensão em `busca.py` para ranking adicional e fusão RRF, com teste que confirma o modo `lexico` idêntico (fixture `tests/fixtures/kg_busca.json`)

## 2. Provedor

- [x] 2.1 Cliente de comando e de endpoint `/v1/embeddings` com tempo limite, recusa de host externo sem `KG_EMBEDDINGS_REMOTO=1` e cache JSONL por hash; testes com um comando de teste que gera vetores fixos
- [x] 2.2 Comando `kg semantica aquecer` e estado no `kg doutor`; testes

## 3. Interface

- [x] 3.1 Parâmetro `modo` em `kg_buscar` e `kg buscar --modo`, com `motivo`, `similaridade`, `termosAssociados` e avisos; testes de MCP
- [x] 3.2 Conferir com `tests/apoio/qualidade_busca.py` cinco perguntas em linguagem natural sobre o enginex nos modos `lexico` e `auto`, registrando no PR a diferença do top 5
- [x] 3.3 Acrescentar `data/*/.semantica/` ao `.gitignore`

## 4. Documentação

- [x] 4.1 Documentar modos, provedores, privacidade e cache no README; recomendar `modo: auto` na skill; rodar a suíte Python
