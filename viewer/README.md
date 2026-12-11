# kg-viewer (Wrangler Static Assets, só leitura)

Snapshot estático de `knowledge/viewer` + `data/<projeto>/`, um subdir por
projeto (`/<projeto>/index.html`, `graph.json`, `schema.json`, `canvas/`).

```sh
./viewer/build.sh                    # gera viewer/dist
cd viewer && wrangler dev             # valida local
cd viewer && wrangler deploy          # publica (precisa de `wrangler login`)
```

Regere o snapshot (`build.sh` + redeploy) sempre que o grafo mudar.
