use std::io::{self, IsTerminal, Write};

use anyhow::{Context, Result, bail};
use kg_engine::harness::{
    HARNESSES, HarnessEnv, ROLES,
    config::ConfigStore,
    setup::{Setup, SetupStore},
};
use serde_json::{Map, Value, json};

pub async fn web(project: Option<String>) -> Result<()> {
    let directory = std::env::current_dir()?;
    let project = project.unwrap_or_else(|| {
        directory
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    });
    let adapters = kg_engine::harness::adapters::Adapters::new(
        HarnessEnv::from_process(),
        kg_engine::harness::texts::Texts::bundled(),
    );
    let panel = kg_server::config_panel::bind(
        std::sync::Arc::new(adapters),
        kg_server::config_panel::PanelOptions::new(project, directory),
    )
    .await?;
    eprintln!(
        "kg: http://127.0.0.1:{}/#t={}&wizard=1",
        panel.port(),
        panel.token()
    );
    panel
        .run(false, std::sync::Arc::new(tokio::sync::Notify::new()))
        .await?;
    Ok(())
}

pub async fn bootstrap(
    project: Option<String>,
    addr: std::net::SocketAddr,
    web: std::path::PathBuf,
) -> Result<()> {
    if !addr.ip().is_loopback() {
        bail!("a configuração inicial exige um endereço loopback; use --addr 127.0.0.1:7420");
    }
    if addr.port() == 0 {
        bail!("a configuração inicial exige uma porta fixa para retomar a aplicação");
    }
    if !web.join("index.html").is_file() {
        bail!("interface web não encontrada; execute npm --prefix apps/web ci e npm --prefix apps/web run build");
    }
    let directory = std::env::current_dir()?;
    let project = project.unwrap_or_else(|| directory.file_name().unwrap_or_default().to_string_lossy().into_owned());
    let adapters = kg_engine::harness::adapters::Adapters::new(HarnessEnv::from_process(), kg_engine::harness::texts::Texts::bundled());
    let mut options = kg_server::config_panel::PanelOptions::new(project, directory);
    options.host = addr.ip().to_string();
    options.port = addr.port();
    options.bootstrap_web = Some(web);
    let panel = kg_server::config_panel::bind(std::sync::Arc::new(adapters), options).await?;
    eprintln!("kg: configuração inicial em http://{}:{}", addr.ip(), panel.port());
    panel.run(false, std::sync::Arc::new(tokio::sync::Notify::new())).await?;
    Ok(())
}

fn prompt(label: &str) -> Result<String> {
    eprint!("{label}");
    io::stderr().flush()?;
    let mut value = String::new();
    if io::stdin().read_line(&mut value)? == 0 {
        bail!("configuração cancelada");
    }
    Ok(value.trim().to_string())
}

pub async fn run(existing_url: Option<&str>) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        bail!("o wizard precisa de um terminal interativo; use --web para o painel local");
    }
    let env = HarnessEnv::from_process();
    let setup_store = SetupStore::new(env.clone());
    let config = ConfigStore::new(env);
    let previous = setup_store.read()?;
    let revision = previous.as_ref().map_or(0, |s| s.revision);
    let profile_revision = config.read()?.revision;
    let directory = std::env::current_dir()?;
    eprintln!("Configuração inicial do KG. Nada será salvo até a confirmação.");
    if previous.is_none() {
        eprintln!(
            "Instalações anteriores podem ter um banco configurado no host; confira-o antes de continuar."
        );
    }
    eprintln!(
        "Credenciais são armazenadas em {} com permissão privada (0600).",
        setup_store.path().display()
    );
    eprintln!(
        "Não há migração automática de dados. Variáveis de ambiente e argumentos explícitos têm precedência."
    );
    eprintln!("Para aplicar um harness, os cinco papéis precisam ter perfis válidos.");
    eprintln!(
        "Para Turso ou PostgreSQL, informe a URL em KG_SETUP_DATABASE_URL e, para Turso, o token em KG_SETUP_DATABASE_TOKEN."
    );
    let kind = prompt("Banco [manter/sqlite/turso/postgres/neon/supabase]: ")?;
    let (url, token) = match kind.as_str() {
        "manter" if previous.is_some() || existing_url.is_some() => (
            existing_url
                .map(str::to_string)
                .or_else(|| previous.as_ref().map(|s| s.database_url.clone()))
                .unwrap_or_else(kg_store::default_url),
            previous.as_ref().and_then(|s| s.database_token.clone()),
        ),
        "" | "manter" => {
            bail!("escolha um banco; configuração anterior não pôde ser identificada com segurança")
        }
        "sqlite" => {
            let path = prompt("Caminho SQLite: ")?;
            if path.is_empty() {
                bail!("informe o caminho SQLite");
            }
            (format!("sqlite:{path}"), None)
        }
        "turso" | "postgres" | "neon" | "supabase" => {
            let url = std::env::var("KG_SETUP_DATABASE_URL")
                .context("defina KG_SETUP_DATABASE_URL sem expor o valor no comando")?;
            let valid = if kind == "turso" {
                ["libsql://", "turso://", "https://"]
                    .iter()
                    .any(|prefix| url.starts_with(prefix))
            } else {
                url.starts_with("postgres://") || url.starts_with("postgresql://")
            };
            if !valid {
                bail!("a URL não corresponde ao tipo de banco escolhido");
            }
            if matches!(kind.as_str(), "neon" | "supabase")
                && !kg_store::postgres_tls_required(&url)
            {
                bail!("Neon e Supabase exigem sslmode=require, verify-ca ou verify-full na URL");
            }
            (
                url,
                std::env::var("KG_SETUP_DATABASE_TOKEN")
                    .ok()
                    .filter(|s| !s.is_empty()),
            )
        }
        _ => bail!("tipo de banco desconhecido"),
    };
    kg_store::test_connection(
        &url,
        kg_store::OpenOptions {
            auth_token: token.clone(),
            replica_path: None,
        },
    )
    .await
    .map_err(|error| {
        let message = match error {
            kg_store::StoreError::Connection(message) => message,
            _ => "teste de banco falhou; confira endereço, credenciais, TLS e rede",
        };
        anyhow::anyhow!(message)
    })?;
    eprintln!(
        "Teste de banco concluído. Para SQLite novo, a pasta foi verificada; o arquivo será criado no próximo uso."
    );
    let mut profiles = Map::new();
    for harness in HARNESSES {
        if prompt(&format!("Configurar perfis de {harness}? [s/N] "))?.to_lowercase() != "s" {
            continue;
        }
        let mut roles = Map::new();
        for role in ROLES {
            let model = prompt(&format!(
                "  {role}: provedor/modelo (vazio mantém o atual): "
            ))?;
            if model.is_empty() {
                continue;
            }
            let Some((provider, model)) = model.split_once('/') else {
                bail!("use provedor/modelo");
            };
            let effort = prompt("  esforço/variante (vazio se não aplicável): ")?;
            roles.insert(
                role.into(),
                json!({"provedor": provider, "modelo": model, "esforco": effort}),
            );
        }
        if !roles.is_empty() {
            profiles.insert(harness.into(), Value::Object(roles));
        }
    }
    let reports = setup_store.validate_profiles(&profiles, &directory)?;
    for (harness, report) in &reports {
        if report["valido"] != true {
            bail!("perfil inválido para {harness}: {}", report["problemas"]);
        }
        if let Some(warnings) = report["avisos"].as_array() {
            for warning in warnings {
                eprintln!(
                    "{harness}: {}",
                    warning.as_str().unwrap_or("aviso de validação")
                );
            }
        }
    }
    let backend = if url.starts_with("postgres://") || url.starts_with("postgresql://") {
        "PostgreSQL"
    } else if ["libsql://", "turso://", "https://"]
        .iter()
        .any(|prefix| url.starts_with(prefix))
    {
        "Turso"
    } else {
        "SQLite"
    };
    eprintln!(
        "Banco selecionado: {backend}. Serão atualizados {} perfil(is); os dados não serão migrados.",
        profiles.len()
    );
    for (harness, roles) in &profiles {
        if let Some(roles) = roles.as_object() {
            for (role, entry) in roles {
                eprintln!(
                    "  {harness}/{role}: {}/{} ({})",
                    entry["provedor"].as_str().unwrap_or_default(),
                    entry["modelo"].as_str().unwrap_or_default(),
                    entry["esforco"].as_str().unwrap_or_default(),
                );
            }
        }
    }
    if url == ":memory:" || url == "sqlite::memory:" {
        eprintln!("Atenção: o banco em memória é temporário e seus dados serão perdidos ao sair.");
    }
    if prompt("Confirmar? [s/N] ")?.to_lowercase() != "s" {
        eprintln!("Configuração cancelada.");
        return Ok(());
    }
    setup_store.commit(
        revision,
        profile_revision,
        Setup {
            revision,
            complete: false,
            database_url: url,
            database_token: token,
            pending_harnesses: Vec::new(),
            active_database: None,
        },
        &profiles,
        &directory,
    )?;
    let state = setup_store.read()?.expect("setup was saved");
    if state.complete {
        eprintln!("Configuração concluída.");
    } else {
        use kg_engine::harness::adapters::{Adapters, Scope};
        use kg_engine::harness::texts::Texts;
        let adapters = Adapters::new(HarnessEnv::from_process(), Texts::bundled());
        for harness in &state.pending_harnesses {
            match adapters.preview(harness, None, Scope::User, Some(&directory)) {
                Ok(plan) => {
                    eprintln!("{harness}: destino {}", plan.destination);
                    for file in &plan.files {
                        eprintln!("  {} {}", file.action, file.file);
                        if !file.diff.is_empty() {
                            eprintln!("{}", file.diff);
                        }
                    }
                    if !plan.conflicts.is_empty() {
                        eprintln!("Conflitos não serão substituídos; revise-os pelo painel.");
                        continue;
                    }
                    if prompt("Aplicar este plano? [s/N] ")?.to_lowercase() == "s" {
                        if let Err(error) = adapters.apply(
                            harness,
                            None,
                            Scope::User,
                            Some(&directory),
                            Some(&plan.plan),
                            false,
                        ) {
                            eprintln!("Não foi possível aplicar {harness}: {error}");
                        }
                    }
                }
                Err(error) => eprintln!("{harness}: {error}"),
            }
        }
        match setup_store.finish(&adapters, &directory) {
            Ok(()) => eprintln!("Configuração concluída."),
            Err(_) => eprintln!(
                "Setup pendente. Reabra `kg wizard --web` para completar e aplicar os perfis: {}.",
                state.pending_harnesses.join(", ")
            ),
        }
    }
    Ok(())
}
