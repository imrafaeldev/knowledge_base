// Entrada do painel: a tela não tem como adivinhar a porta nem o token do `kg config abrir`; quem abriu cola o
// endereço que o comando mostra (`http://127.0.0.1:<porta>/#t=<token>`), só loopback.
import { useId, useState } from "react";
import { parsePanelAddress } from "../../api";
import { Notice } from "../../components/ui";
import { T } from "../../i18n";

const K = T.config.connect;

export function ConnectForm({ onConnect, notice }: { onConnect: (base: string, token: string) => void; notice?: boolean }) {
  const id = useId();
  const [text, setText] = useState("");
  const [error, setError] = useState("");
  const submit = (e: React.FormEvent) => {
    e.preventDefault();
    const parsed = parsePanelAddress(text);
    if (!parsed) return setError(K.invalid);
    if (!parsed.token) return setError(K.noTokenInAddress);
    setError("");
    onConnect(parsed.base, parsed.token);
  };
  return (
    <form className="cf-conectar" onSubmit={submit}>
      {notice && <Notice tone="atencao">{K.noToken}</Notice>}
      <p className="muted">{K.intro}</p>
      <p>{K.steps}</p>
      <div className="cf-acoes">
        <label htmlFor={id}>{K.address}</label>
        <input
          id={id}
          type="text"
          className="cf-endereco"
          autoComplete="off"
          spellCheck={false}
          placeholder={K.placeholder}
          value={text}
          aria-invalid={error ? true : undefined}
          onChange={(e) => {
            setText(e.target.value);
            setError("");
          }}
        />
        <button type="submit" className="primario" disabled={!text.trim()}>
          {K.submit}
        </button>
      </div>
      {error && (
        <p className="cf-erro-linha" role="alert">
          {error}
        </p>
      )}
    </form>
  );
}
