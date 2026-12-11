//! Tests of the harness configuration: ports of `tests/test_kg_harness.py` over a throwaway HOME with fake
//! executables, plus differential tests against the real Python implementation (both directions).

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use serde_json::{Value, json};
use tempfile::TempDir;

use super::adapters::{Adapters, Fault, Scope};
use super::capabilities::{self, RoleEntry};
use super::config::{ConfigStore, SaveRequest};
use super::texts::Texts;
use super::{HARNESSES, HarnessEnv, ROLES};

const SCRIPTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../scripts");

struct Fx {
    _tmp: TempDir,
    root: PathBuf,
    home: PathBuf,
    project_dir: PathBuf,
    env: HarnessEnv,
}

fn write_exec(path: &Path, text: &str) {
    use std::io::Write;
    let mut file = std::fs::File::create(path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
    file.sync_all().unwrap();
    drop(file);
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

impl Fx {
    /// Fake `claude`, `codex` and `opencode` executables and the Codex catalog in a disposable HOME.
    fn new() -> Self {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        let home = root.join("home");
        let bin = root.join("bin");
        let project_dir = root.join("projeto-cliente");
        for d in [&home, &bin, &project_dir, &home.join(".codex")] {
            std::fs::create_dir_all(d).unwrap();
        }
        let catalog = json!({"location": {}, "data": [
            {"id": "m-grande", "providerID": "prov-a", "variants": [{"id": "low"}, {"id": "high"}], "enabled": true},
            {"id": "m-pequeno", "providerID": "prov-b", "variants": [{"id": "low"}], "enabled": true},
            {"id": "m-fora", "providerID": "prov-c", "variants": [], "enabled": false}]});
        let file = root.join("oc-catalogo.json");
        std::fs::write(&file, catalog.to_string()).unwrap();
        for (name, version) in [
            ("claude", "9.1.0 (Claude Code)"),
            ("codex", "codex-cli 9.2.0"),
            ("opencode", "opencode v9.3.0"),
        ] {
            write_exec(
                &bin.join(name),
                &format!(
                    "#!/bin/sh\nif [ \"$1\" = \"api\" ]; then cat \"{}\"; else echo \"{version}\"; fi\n",
                    file.display()
                ),
            );
        }
        std::fs::write(
            home.join(".codex/models_cache.json"),
            json!({"models": [
                {"slug": "gpt-teste", "visibility": "list",
                 "supported_reasoning_levels": [{"effort": "low"}, {"effort": "high"}, {"effort": "xhigh"}]},
                {"slug": "gpt-mini", "visibility": "list", "supported_reasoning_levels": [{"effort": "low"}]}]})
            .to_string(),
        )
        .unwrap();
        let mut env = HarnessEnv::isolated(&home);
        env.path = format!("{}:/usr/bin:/bin", bin.display()).into();
        Self {
            _tmp: tmp,
            root,
            home,
            project_dir,
            env,
        }
    }

    fn store(&self) -> ConfigStore {
        ConfigStore::new(self.env.clone())
    }

    fn adapters(&self) -> Adapters {
        Adapters::new(self.env.clone(), Texts::bundled())
    }

    fn profile(&self, harness: &str) -> Value {
        profile(harness, &[])
    }

    fn save(&self, harness: &str, roles: Value) -> super::Result<super::config::SaveResult> {
        self.store().save(&SaveRequest {
            harness: harness.into(),
            roles: Some(roles),
            directory: Some(self.project_dir.clone()),
            ..Default::default()
        })
    }

    fn folder(&self, harness: &str) -> PathBuf {
        self.adapters()
            .base(harness, Scope::Project, Some(&self.project_dir))
            .unwrap()
    }

    fn apply(&self, harness: &str) -> super::Result<super::adapters::Applied> {
        self.adapters().apply(
            harness,
            None,
            Scope::Project,
            Some(&self.project_dir),
            None,
            false,
        )
    }

    fn python_command(&self, code: &str) -> Command {
        let mut command = Command::new("python3");
        command
            .arg("-c")
            .arg(format!(
                "import sys, json\nsys.path.insert(0, {SCRIPTS:?})\n{code}"
            ))
            .env_clear()
            .env("PATH", &self.env.path)
            .env("HOME", &self.home)
            .env("PYTHONDONTWRITEBYTECODE", "1")
            .env("PYTHONIOENCODING", "utf-8");
        command
    }

    /// Runs Python's own implementation against the same HOME and executables.
    fn python(&self, code: &str) -> Value {
        let output = self.python_command(code).output().unwrap();
        assert!(
            output.status.success(),
            "python failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        serde_json::from_slice(&output.stdout).unwrap_or_else(|e| {
            panic!(
                "python printed no JSON ({e}): {}",
                String::from_utf8_lossy(&output.stdout)
            )
        })
    }
}

fn profile(harness: &str, replace: &[(&str, Value)]) -> Value {
    let base = match harness {
        "claude" => json!({"provedor": "anthropic", "modelo": "sonnet", "esforco": "medium"}),
        "codex" => json!({"provedor": "openai", "modelo": "gpt-teste", "esforco": "high"}),
        _ => json!({"provedor": "prov-a", "modelo": "m-grande", "esforco": "high"}),
    };
    let mut roles: serde_json::Map<String, Value> = ROLES
        .iter()
        .map(|r| (r.to_string(), base.clone()))
        .collect();
    for (role, value) in replace {
        roles.insert(role.to_string(), value.clone());
    }
    Value::Object(roles)
}

fn role(provider: &str, model: &str, effort: &str) -> Value {
    json!({"provedor": provider, "modelo": model, "esforco": effort})
}

fn shown(fx: &Fx) -> Value {
    fx.store().show(None).unwrap()
}

// ------------------------------------------------------------------ capabilities and profiles

#[test]
fn capabilities_are_discovered_per_harness() {
    let fx = Fx::new();
    let c: Vec<_> = HARNESSES
        .iter()
        .map(|h| capabilities::discover(&fx.env, h, Some(&fx.project_dir), true).unwrap())
        .collect();
    let by = |h: &str| c.iter().find(|x| x.harness == h).unwrap();
    assert_eq!(
        [
            by("claude").version.clone().unwrap(),
            by("codex").version.clone().unwrap(),
            by("opencode").version.clone().unwrap()
        ],
        ["9.1.0", "9.2.0", "9.3.0"]
    );
    assert_eq!(
        by("claude")
            .providers
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["anthropic"]
    );
    assert_eq!(
        by("codex").providers[0].models[0].efforts,
        ["low", "high", "xhigh"]
    );
    assert_eq!(
        by("opencode")
            .providers
            .iter()
            .map(|p| p.id.as_str())
            .collect::<Vec<_>>(),
        ["prov-a", "prov-b"]
    );
    assert_eq!(by("codex").commands.format, "$kg:<nome>");
}

#[test]
fn absent_harness_is_reported_as_such_and_nothing_is_invented() {
    let fx = Fx::new();
    let mut env = fx.env.clone();
    env.path = "/nonexistent".into();
    std::fs::remove_file(fx.home.join(".codex/models_cache.json")).unwrap();
    for harness in HARNESSES {
        let c = capabilities::discover(&env, harness, Some(&fx.project_dir), true).unwrap();
        assert!(!c.installed, "{harness}");
        assert_eq!(c.version, None);
    }
    let open = capabilities::discover(&env, "opencode", Some(&fx.project_dir), true).unwrap();
    assert!(open.providers.is_empty());
    assert_eq!(open.free_input_overall, Some(true));
    assert!(!open.warnings.is_empty());
    let codex = capabilities::discover(&env, "codex", Some(&fx.project_dir), true).unwrap();
    assert!(codex.providers[0].models.is_empty());
    assert!(!codex.warnings.is_empty());
}

#[test]
fn opencode_catalog_empty_on_first_answer_is_asked_again() {
    let fx = Fx::new();
    let counter = fx.root.join("chamadas");
    let file = fx.root.join("oc-catalogo.json");
    write_exec(
        &fx.root.join("bin/opencode"),
        &format!(
            "#!/bin/sh\nif [ \"$1\" = \"api\" ]; then if [ -f \"{c}\" ]; then cat \"{f}\"; else : > \"{c}\"; echo '{{\"data\": []}}'; fi; else echo \"opencode v9.3.0\"; fi\n",
            c = counter.display(),
            f = file.display()
        ),
    );
    capabilities::clear_cache();
    let c = capabilities::discover(&fx.env, "opencode", Some(&fx.project_dir), false).unwrap();
    let ids: Vec<_> = c.providers.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, ["prov-a", "prov-b"]);
}

#[test]
fn profiles_are_isolated_per_harness() {
    let fx = Fx::new();
    for h in HARNESSES {
        fx.save(h, fx.profile(h)).unwrap();
    }
    let before = shown(&fx)["perfis"].clone();
    fx.save(
        "opencode",
        json!({"medio": role("prov-b", "m-pequeno", "low")}),
    )
    .unwrap();
    let after = shown(&fx)["perfis"].clone();
    assert_eq!(
        (&after["claude"], &after["codex"]),
        (&before["claude"], &before["codex"])
    );
    assert_eq!(after["opencode"]["medio"]["modelo"], "m-pequeno");
    assert_eq!(after["opencode"]["alto"]["modelo"], "m-grande");
}

#[test]
fn no_inheritance_between_harnesses_and_override_is_explicit_per_project() {
    let fx = Fx::new();
    let store = fx.store();
    fx.save("claude", fx.profile("claude")).unwrap();
    assert!(store.resolve("codex", None, None).unwrap().is_empty());
    let request = |roles: Value| SaveRequest {
        harness: "claude".into(),
        roles: Some(roles),
        project: Some("meu".into()),
        directory: Some(fx.project_dir.clone()),
        ..Default::default()
    };
    store
        .save(&request(json!({"alto": role("anthropic", "opus", "high")})))
        .unwrap();
    let r = store.resolve("claude", Some("meu"), None).unwrap();
    assert_eq!(
        (r["alto"].entry.model.as_str(), r["alto"].origin.as_str()),
        ("opus", "projeto:meu")
    );
    assert_eq!(r["medio"].origin, "global");
    assert_eq!(
        store.resolve("claude", Some("outro"), None).unwrap()["alto"]
            .entry
            .model,
        "sonnet"
    );
    store.save(&request(json!({"alto": null}))).unwrap();
    assert_eq!(shown(&fx)["projetosComOverride"], json!([]));
}

#[test]
fn mixed_providers_in_opencode() {
    let fx = Fx::new();
    let roles = profile(
        "opencode",
        &[("simples", role("prov-b", "m-pequeno", "low"))],
    );
    fx.save("opencode", roles).unwrap();
    let r = fx.store().resolve("opencode", None, None).unwrap();
    let providers: std::collections::BTreeSet<_> = [&r["simples"], &r["complexo"]]
        .iter()
        .map(|x| x.entry.provider.clone())
        .collect();
    assert_eq!(
        providers,
        ["prov-a".to_string(), "prov-b".to_string()].into()
    );
}

#[test]
fn unsupported_effort_is_not_written() {
    let fx = Fx::new();
    fx.save("codex", fx.profile("codex")).unwrap();
    let path = fx.store().path();
    let before = std::fs::read(&path).unwrap();
    let e = fx
        .save(
            "codex",
            json!({"medio": role("openai", "gpt-mini", "xhigh")}),
        )
        .unwrap_err();
    assert_eq!(e.code, "ESFORCO_NAO_SUPORTADO");
    assert!(e.message.contains("xhigh"));
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

#[test]
fn refused_combinations_say_why() {
    let fx = Fx::new();
    let cases = [
        (
            "codex",
            role("openai", "Luna", "low"),
            "MODELO_NAO_SUPORTADO",
        ),
        (
            "codex",
            role("anthropic", "gpt-teste", "low"),
            "PROVEDOR_NAO_SUPORTADO",
        ),
        (
            "claude",
            role("openai", "sonnet", "low"),
            "PROVEDOR_NAO_SUPORTADO",
        ),
        (
            "claude",
            role("anthropic", "Sonnet 5", "low"),
            "MODELO_INVALIDO",
        ),
        (
            "claude",
            role("anthropic", "gpt-teste", "low"),
            "MODELO_NAO_SUPORTADO",
        ),
        (
            "claude",
            role("anthropic", "haiku", "ultra"),
            "ESFORCO_NAO_SUPORTADO",
        ),
        (
            "opencode",
            role("prov-c", "m-fora", ""),
            "PROVEDOR_NAO_SUPORTADO",
        ),
        (
            "opencode",
            role("prov-a", "m-grande", ""),
            "ESFORCO_AUSENTE",
        ),
    ];
    for (harness, entry, code) in cases {
        let e = fx.save(harness, json!({"simples": entry})).unwrap_err();
        assert_eq!(e.code, code, "{harness} {entry}");
    }
    fx.save(
        "claude",
        json!({"simples": role("anthropic", "claude-haiku-5-5", "high")}),
    )
    .unwrap();
}

#[test]
fn credentials_are_neither_accepted_nor_echoed() {
    let fx = Fx::new();
    let e = fx
        .save(
            "claude",
            json!({"simples": {"provedor": "anthropic", "modelo": "sonnet", "esforco": "low",
                               "apiKey": "sk-segredo-123456"}}),
        )
        .unwrap_err();
    assert_eq!(e.code, "CONFIG_CAMPO_PROIBIDO");
    assert!(!format!("{e:?}").contains("sk-segredo-123456"));
    let token = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
    let e = fx
        .save("opencode", json!({"simples": role("prov-a", token, "")}))
        .unwrap_err();
    assert_eq!(e.code, "CONFIG_SEGREDO");
    assert!(!format!("{e:?}").contains("ghp_abc"));
    assert!(!fx.store().path().exists());
}

#[test]
fn optimistic_revision_private_file_and_policy() {
    let fx = Fx::new();
    let first = fx.save("claude", fx.profile("claude")).unwrap();
    assert_eq!(first.revision, 1);
    assert!(!fx.save("claude", fx.profile("claude")).unwrap().changed);
    let e = fx
        .store()
        .save(&SaveRequest {
            harness: "codex".into(),
            roles: Some(fx.profile("codex")),
            revision: Some(0),
            directory: Some(fx.project_dir.clone()),
            ..Default::default()
        })
        .unwrap_err();
    assert_eq!(e.code, "CONFIG_CONFLITANTE");
    assert_eq!(e.extra.as_ref().unwrap()["revisaoAtual"], 1);
    let mode = std::fs::metadata(fx.store().path())
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
    fx.store()
        .save(&SaveRequest {
            harness: "claude".into(),
            escalation: Some(json!({"habilitado": true})),
            parallelism: Some(json!(3)),
            ..Default::default()
        })
        .unwrap();
    let data = fx.store().read().unwrap();
    assert!(data.escalation.enabled);
    assert_eq!(data.parallelism, 3);
    for bad in [
        json!({"maxTentativas": 0}),
        json!({"extra": 1}),
        json!({"habilitado": 1}),
    ] {
        let e = fx
            .store()
            .save(&SaveRequest {
                harness: "claude".into(),
                escalation: Some(bad),
                ..Default::default()
            })
            .unwrap_err();
        assert_eq!(e.code, "CONFIG_INVALIDA");
    }
    for bad in [json!(0), json!(9), json!("2"), json!(true)] {
        let e = fx
            .store()
            .save(&SaveRequest {
                harness: "claude".into(),
                parallelism: Some(bad),
                ..Default::default()
            })
            .unwrap_err();
        assert_eq!(e.code, "CONFIG_INVALIDA");
    }
}

#[test]
fn without_catalog_an_explicit_entry_is_accepted_without_inventing_variants() {
    let fx = Fx::new();
    std::fs::remove_file(fx.home.join(".codex/models_cache.json")).unwrap();
    capabilities::clear_cache();
    let r = fx
        .save(
            "codex",
            json!({"simples": role("openai", "qualquer-modelo", "low")}),
        )
        .unwrap();
    assert!(r.warnings.iter().any(|a| a.contains("à mão")));
}

#[test]
fn corrupted_file_is_reported_not_overwritten() {
    let fx = Fx::new();
    std::fs::create_dir_all(fx.store().dir()).unwrap();
    std::fs::write(fx.store().path(), "{ não é json").unwrap();
    let e = fx.save("claude", fx.profile("claude")).unwrap_err();
    assert_eq!(e.code, "CONFIG_CORROMPIDA");
    assert_eq!(
        std::fs::read_to_string(fx.store().path()).unwrap(),
        "{ não é json"
    );
}

#[test]
fn unknown_harness_and_role_are_refused() {
    let fx = Fx::new();
    assert_eq!(
        fx.save("gemini", profile("claude", &[])).unwrap_err().code,
        "HARNESS_DESCONHECIDO"
    );
    assert_eq!(
        fx.save(
            "claude",
            json!({"chefe": role("anthropic", "sonnet", "low")})
        )
        .unwrap_err()
        .code,
        "CONFIG_INVALIDA"
    );
}

// ------------------------------------------------------------------ adapters

#[test]
fn native_format_of_the_five_agents() {
    let fx = Fx::new();
    for h in HARNESSES {
        fx.save(h, fx.profile(h)).unwrap();
        fx.apply(h).unwrap();
    }
    let claude = std::fs::read_to_string(fx.folder("claude").join("agents/kg-alto.md")).unwrap();
    assert!(claude.contains("name: kg-alto\n"));
    assert!(claude.contains("model: sonnet\neffort: medium\n"));
    let codex: toml::Table =
        std::fs::read_to_string(fx.folder("codex").join("agents/kg-alto.toml"))
            .unwrap()
            .parse()
            .unwrap();
    assert_eq!(codex["name"].as_str(), Some("kg-alto"));
    assert_eq!(codex["model"].as_str(), Some("gpt-teste"));
    assert_eq!(codex["model_reasoning_effort"].as_str(), Some("high"));
    assert!(!codex.contains_key("model_provider"));
    assert!(
        codex["developer_instructions"]
            .as_str()
            .unwrap()
            .contains("kg_about_file")
    );
    let oc =
        std::fs::read_to_string(fx.folder("opencode").join("agents/kg-orquestrador.md")).unwrap();
    assert!(oc.contains("model: \"prov-a/m-grande#high\""));
    assert!(oc.contains("mode: all"));
    for h in HARNESSES {
        let count = std::fs::read_dir(fx.folder(h).join("agents"))
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("kg-")
            })
            .count();
        assert_eq!(count, 5, "{h}");
    }
}

#[test]
fn native_commands_use_the_real_names() {
    let fx = Fx::new();
    for h in HARNESSES {
        fx.save(h, fx.profile(h)).unwrap();
        fx.apply(h).unwrap();
    }
    for name in super::texts::FLOWS {
        assert!(
            fx.folder("claude")
                .join(format!("commands/kg/{name}.md"))
                .is_file()
        );
        assert!(
            fx.folder("opencode")
                .join(format!("commands/kg:{name}.md"))
                .is_file()
        );
        let skill = std::fs::read_to_string(
            fx.folder("codex")
                .join(format!("skills/kg-{name}/SKILL.md")),
        )
        .unwrap();
        assert!(skill.contains(&format!("name: \"kg:{name}\"")));
    }
    let apply = std::fs::read_to_string(fx.folder("claude").join("commands/kg/apply.md")).unwrap();
    assert!(apply.contains("model: sonnet\neffort: medium\n"));
    assert!(
        std::fs::read_to_string(fx.folder("opencode").join("commands/kg:apply.md"))
            .unwrap()
            .contains("agent: kg-orquestrador")
    );
    assert!(
        std::fs::read_to_string(fx.folder("opencode").join("commands/kg:explore.md"))
            .unwrap()
            .contains("agent: plan")
    );
}

#[test]
fn preview_diff_idempotence_and_stale_plan() {
    let fx = Fx::new();
    fx.save("claude", fx.profile("claude")).unwrap();
    let adapters = fx.adapters();
    let p = adapters
        .preview("claude", None, Scope::Project, Some(&fx.project_dir))
        .unwrap();
    assert!(p.files.iter().all(|a| a.action == "criar"));
    let alto = p.files.iter().find(|a| a.file.contains("kg-alto")).unwrap();
    assert!(alto.diff.contains("+model: sonnet"));
    assert!(!fx.folder("claude").exists(), "preview writes nothing");
    let applied = adapters
        .apply(
            "claude",
            None,
            Scope::Project,
            Some(&fx.project_dir),
            Some(&p.plan),
            false,
        )
        .unwrap();
    assert!(applied.changed);
    let again = fx.apply("claude").unwrap();
    assert!(!again.changed && again.altered.is_empty() && again.backups.is_empty());
    let e = adapters
        .apply(
            "claude",
            None,
            Scope::Project,
            Some(&fx.project_dir),
            Some(&p.plan),
            false,
        )
        .unwrap_err();
    assert_eq!(e.code, "PLANO_DESATUALIZADO");
}

#[test]
fn third_party_agent_is_preserved() {
    let fx = Fx::new();
    let agents = fx.folder("claude").join("agents");
    std::fs::create_dir_all(&agents).unwrap();
    let mine = agents.join("meu-agente.md");
    std::fs::write(&mine, "---\nname: meu-agente\n---\nmeu\n").unwrap();
    let homonym = agents.join("kg-medio.md");
    std::fs::write(&homonym, "---\nname: kg-medio\n---\nfeito à mão\n").unwrap();
    fx.save("claude", fx.profile("claude")).unwrap();
    let e = fx.apply("claude").unwrap_err();
    assert_eq!(e.code, "ARQUIVO_DE_TERCEIRO");
    assert_eq!(
        e.extra.as_ref().unwrap()["conflitos"],
        json!([homonym.display().to_string()])
    );
    assert_eq!(
        std::fs::read_to_string(&homonym).unwrap(),
        "---\nname: kg-medio\n---\nfeito à mão\n"
    );
    assert!(
        !agents.join("kg-alto.md").exists(),
        "nothing is applied halfway"
    );
    let adapters = fx.adapters();
    let r = adapters
        .apply(
            "claude",
            None,
            Scope::Project,
            Some(&fx.project_dir),
            None,
            true,
        )
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&r.backups[0]).unwrap(),
        "---\nname: kg-medio\n---\nfeito à mão\n"
    );
    assert_eq!(
        std::fs::read_to_string(&mine).unwrap(),
        "---\nname: meu-agente\n---\nmeu\n"
    );
    adapters
        .revert("claude", Scope::Project, Some(&fx.project_dir), false)
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(&homonym).unwrap(),
        "---\nname: kg-medio\n---\nfeito à mão\n"
    );
    assert!(!agents.join("kg-alto.md").exists());
}

#[test]
fn incomplete_or_no_longer_valid_profile_does_not_apply() {
    let fx = Fx::new();
    fx.save(
        "claude",
        json!({"alto": fx.profile("claude")["alto"].clone()}),
    )
    .unwrap();
    assert_eq!(fx.apply("claude").unwrap_err().code, "PERFIL_INCOMPLETO");
    fx.save("codex", fx.profile("codex")).unwrap();
    std::fs::write(
        fx.home.join(".codex/models_cache.json"),
        json!({"models": [{"slug": "outro", "supported_reasoning_levels": [{"effort": "low"}]}]})
            .to_string(),
    )
    .unwrap();
    capabilities::clear_cache();
    assert_eq!(fx.apply("codex").unwrap_err().code, "MODELO_NAO_SUPORTADO");
    assert!(!fx.folder("codex").exists());
}

fn snapshot(dir: &Path) -> std::collections::BTreeMap<PathBuf, String> {
    fn walk(dir: &Path, out: &mut std::collections::BTreeMap<PathBuf, String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.insert(p.clone(), std::fs::read_to_string(&p).unwrap());
            }
        }
    }
    let mut out = Default::default();
    walk(dir, &mut out);
    out
}

#[test]
fn failure_midway_restores_the_previous_state() {
    let fx = Fx::new();
    fx.save("claude", fx.profile("claude")).unwrap();
    fx.apply("claude").unwrap();
    let before = snapshot(&fx.folder("claude"));
    let all_opus: serde_json::Map<String, Value> = ROLES
        .iter()
        .map(|r| (r.to_string(), role("anthropic", "opus", "high")))
        .collect();
    fx.save("claude", Value::Object(all_opus)).unwrap();
    let adapters = fx.adapters().with_fault_hook(Arc::new(|_, i| {
        (i == 3).then(|| Fault::Fail("disco cheio".into()))
    }));
    let e = adapters
        .apply(
            "claude",
            None,
            Scope::Project,
            Some(&fx.project_dir),
            None,
            false,
        )
        .unwrap_err();
    assert_eq!(e.code, "APLICACAO_FALHOU");
    assert_eq!(e.extra.as_ref().unwrap()["restaurado"], true);
    assert_eq!(snapshot(&fx.folder("claude")), before);
}

#[test]
fn interrupted_process_is_recovered() {
    let fx = Fx::new();
    fx.save("claude", fx.profile("claude")).unwrap();
    let dying = fx
        .adapters()
        .with_fault_hook(Arc::new(|_, i| (i == 4).then_some(Fault::Abort)));
    let e = dying
        .apply(
            "claude",
            None,
            Scope::Project,
            Some(&fx.project_dir),
            None,
            false,
        )
        .unwrap_err();
    assert_eq!(e.code, "PROCESSO_INTERROMPIDO");
    let adapters = fx.adapters();
    let status = adapters
        .status("claude", Scope::Project, Some(&fx.project_dir), None)
        .unwrap();
    assert_eq!(status.state, "interrompido");
    let r = fx.apply("claude").unwrap();
    assert!(!r.recovered.unwrap().restored.is_empty());
    assert_eq!(
        adapters
            .status("claude", Scope::Project, Some(&fx.project_dir), None)
            .unwrap()
            .state,
        "ok"
    );
}

#[test]
fn doctor_points_divergences_and_revert_respects_edits() {
    let fx = Fx::new();
    fx.save("claude", fx.profile("claude")).unwrap();
    fx.apply("claude").unwrap();
    let file = fx.folder("claude").join("agents/kg-alto.md");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("editado\n");
    std::fs::write(&file, text).unwrap();
    let adapters = fx.adapters();
    let s = adapters
        .status("claude", Scope::Project, Some(&fx.project_dir), None)
        .unwrap();
    assert_eq!(s.state, "divergente");
    assert!(s.warnings.is_some_and(|w| !w.is_empty()));
    assert_eq!(
        adapters
            .revert("claude", Scope::Project, Some(&fx.project_dir), false)
            .unwrap_err()
            .code,
        "EDITADO_DEPOIS"
    );
    adapters
        .revert("claude", Scope::Project, Some(&fx.project_dir), true)
        .unwrap();
    assert!(snapshot(&fx.folder("claude")).is_empty());
    assert_eq!(
        adapters
            .revert("claude", Scope::Project, Some(&fx.project_dir), true)
            .unwrap_err()
            .code,
        "NADA_A_REVERTER"
    );
}

#[test]
fn restart_and_hook_notices() {
    let fx = Fx::new();
    fx.save("codex", fx.profile("codex")).unwrap();
    let warnings = fx.apply("codex").unwrap().warnings.join(" ");
    assert!(warnings.contains("/hooks"));
    assert!(warnings.contains("Reinicie"));
    assert!(warnings.contains("não está marcado como confiável"));
    std::fs::write(
        fx.home.join(".codex/config.toml"),
        format!(
            "[projects.\"{}\"]\ntrust_level = \"trusted\"\n",
            fx.project_dir.display()
        ),
    )
    .unwrap();
    let again = fx
        .adapters()
        .preview("codex", None, Scope::Project, Some(&fx.project_dir))
        .unwrap();
    assert!(
        !again
            .warnings
            .join(" ")
            .contains("não está marcado como confiável")
    );
}

#[test]
fn install_and_remove_only_touch_what_is_kgs() {
    let fx = Fx::new();
    let adapters = fx.adapters();
    let mine = fx.home.join(".claude/commands/kg/explore.md");
    std::fs::create_dir_all(mine.parent().unwrap()).unwrap();
    std::fs::write(&mine, "meu comando\n").unwrap();
    let mut log = Vec::new();
    for h in HARNESSES {
        adapters
            .install_commands(h, None, false, false, &mut log)
            .unwrap();
    }
    assert!(log.iter().any(|l| l.contains("pertence ao usuário")));
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), "meu comando\n");
    assert!(fx.home.join(".claude/commands/kg/propose.md").is_file());
    assert!(
        fx.home
            .join(".config/opencode/commands/kg:apply.md")
            .is_file()
    );
    assert!(fx.home.join(".codex/skills/kg-verify/SKILL.md").is_file());
    let mut log = Vec::new();
    adapters
        .install_commands("claude", None, false, true, &mut log)
        .unwrap();
    assert!(log[0].contains("pertence ao usuário") || log[0].contains("já atuais"));
    for h in HARNESSES {
        adapters.remove_managed(h, None, false, &mut log).unwrap();
    }
    assert_eq!(std::fs::read_to_string(&mine).unwrap(), "meu comando\n");
    assert!(!fx.home.join(".claude/commands/kg/propose.md").exists());
    let leftovers: Vec<_> = std::fs::read_dir(fx.home.join(".codex/skills"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn state_for_the_panel_covers_every_harness_and_scope() {
    let fx = Fx::new();
    fx.save("claude", fx.profile("claude")).unwrap();
    let state = super::panel::state(&fx.adapters(), "teste", &fx.project_dir, false).unwrap();
    assert_eq!(state["revisao"], 1);
    for h in HARNESSES {
        let entry = &state["harnesses"][h];
        assert!(entry["capacidades"]["provedores"].is_array());
        assert_eq!(entry["situacao"]["usuario"]["estado"], "nao-aplicado");
        assert_eq!(entry["situacao"]["projeto"]["estado"], "nao-aplicado");
    }
    assert_eq!(
        state["harnesses"]["claude"]["global"]["alto"]["origem"],
        "global"
    );
    assert_eq!(state["papeis"], json!(ROLES));
}

#[test]
fn panel_actions_validate_save_preview_apply_revert() {
    let fx = Fx::new();
    let adapters = fx.adapters();
    let run = |name: &str, body: Value| {
        super::panel::action(
            &adapters,
            name,
            body.as_object().unwrap(),
            "teste",
            &fx.project_dir,
        )
    };
    let saved = run(
        "salvar",
        json!({"harness": "claude", "revisao": 0, "papeis": fx.profile("claude")}),
    )
    .unwrap()
    .unwrap();
    assert_eq!(saved["revisao"], 1);
    let preview = run("preview", json!({"harness": "claude", "escopo": "projeto"}))
        .unwrap()
        .unwrap();
    let missing = run("aplicar", json!({"harness": "claude", "escopo": "projeto"})).unwrap_err();
    assert_eq!(missing.code, "PLANO_AUSENTE");
    run(
        "aplicar",
        json!({"harness": "claude", "escopo": "projeto", "plano": preview["plano"]}),
    )
    .unwrap();
    assert!(fx.folder("claude").join("agents/kg-simples.md").is_file());
    run(
        "reverter",
        json!({"harness": "claude", "escopo": "projeto"}),
    )
    .unwrap();
    assert!(run("nada", json!({})).unwrap().is_none());
    let bad = run(
        "salvar",
        json!({"harness": "codex", "revisao": 1,
               "papeis": {"medio": role("openai", "gpt-mini", "xhigh")}}),
    )
    .unwrap_err();
    assert_eq!(bad.code, "ESFORCO_NAO_SUPORTADO");
    let legacy = super::legacy_error(&bad);
    assert_eq!(legacy["codigo"], "ESFORCO_NAO_SUPORTADO");
    assert!(legacy["erros"].is_array());
}

// ------------------------------------------------------------------ concurrency

#[test]
fn simultaneous_saves_are_not_lost() {
    let fx = Fx::new();
    let roles = ["simples", "medio", "alto", "complexo"];
    let handles: Vec<_> = roles
        .iter()
        .map(|r| {
            let store = fx.store();
            let dir = fx.project_dir.clone();
            let r = r.to_string();
            std::thread::spawn(move || {
                for i in 0..15 {
                    store
                        .save(&SaveRequest {
                            harness: "claude".into(),
                            roles: Some(
                                json!({ r.clone(): role("anthropic", &format!("claude-x-{i}"), "low") }),
                            ),
                            directory: Some(dir.clone()),
                            ..Default::default()
                        })
                        .unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let data = fx.store().read().unwrap();
    assert_eq!(data.revision, 60);
    for r in roles {
        assert_eq!(data.profiles["claude"].roles[r].model, "claude-x-14");
    }
}

// ------------------------------------------------------------------ differential against Python

const PY_IMPORTS: &str = "from kglib.harness import config, adaptadores, capacidades, PAPEIS\nfrom pathlib import Path\n";

fn rust_roles(fx: &Fx, harness: &str) -> Value {
    serde_json::to_value(fx.store().resolve(harness, None, None).unwrap()).unwrap()
}

#[test]
fn profile_saved_by_python_is_read_by_rust_and_back() {
    let fx = Fx::new();
    let roles = serde_json::to_string(&fx.profile("claude")).unwrap();
    let dir = fx.project_dir.display().to_string();
    fx.python(&format!(
        "{PY_IMPORTS}config.salvar('claude', json.loads({roles:?}), diretorio=Path({dir:?}))\nconfig.salvar('claude', {{'alto': {{'provedor': 'anthropic', 'modelo': 'opus', 'esforco': 'high'}}}}, projeto='meu', diretorio=Path({dir:?}))\nconfig.salvar('claude', None, escalonamento={{'habilitado': True, 'maxTentativas': 3}}, paralelismo=4)\nprint('{{}}')"
    ));
    // Python -> Rust
    let store = fx.store();
    let data = store.read().unwrap();
    assert_eq!(data.revision, 3);
    assert!(data.escalation.enabled);
    assert_eq!((data.escalation.max_attempts, data.parallelism), (3, 4));
    assert_eq!(
        store.resolve("claude", Some("meu"), None).unwrap()["alto"]
            .entry
            .model,
        "opus"
    );
    assert_eq!(rust_roles(&fx, "claude")["medio"]["modelo"], "sonnet");
    // Rust -> Python
    store
        .save(&SaveRequest {
            harness: "claude".into(),
            roles: Some(json!({"simples": role("anthropic", "haiku", "low")})),
            revision: Some(3),
            directory: Some(fx.project_dir.clone()),
            ..Default::default()
        })
        .unwrap();
    let seen = fx.python(&format!(
        "{PY_IMPORTS}print(json.dumps(config.mostrar('meu')))"
    ));
    assert_eq!(seen["revisao"], 4);
    assert_eq!(seen["perfis"]["claude"]["simples"]["modelo"], "haiku");
    assert_eq!(seen["perfis"]["claude"]["alto"]["origem"], "projeto:meu");
    assert_eq!(seen["paralelismo"], 4);
    // Python's optimistic revision sees Rust's counter
    let conflict = fx.python(&format!(
        "{PY_IMPORTS}try:\n    config.salvar('claude', {{'medio': {{'provedor': 'anthropic', 'modelo': 'haiku', 'esforco': 'low'}}}}, revisao=3, diretorio=Path({dir:?}))\n    print(json.dumps({{}}))\nexcept Exception as e:\n    print(json.dumps(e.como_dict()))"
    ));
    assert_eq!(conflict["codigo"], "CONFIG_CONFLITANTE");
    assert_eq!(conflict["revisaoAtual"], 4);
}

#[test]
fn the_profile_file_is_byte_identical_to_pythons() {
    let fx_rust = Fx::new();
    let fx_py = Fx::new();
    let steps: [(&str, Value, Option<&str>); 3] = [
        ("claude", profile("claude", &[]), None),
        (
            "claude",
            json!({"alto": role("anthropic", "opus", "high")}),
            Some("meu"),
        ),
        ("codex", profile("codex", &[]), None),
    ];
    for (harness, roles, project) in &steps {
        fx_rust
            .store()
            .save(&SaveRequest {
                harness: harness.to_string(),
                roles: Some(roles.clone()),
                project: project.map(String::from),
                directory: Some(fx_rust.project_dir.clone()),
                ..Default::default()
            })
            .unwrap();
        let roles_json = serde_json::to_string(roles).unwrap();
        let project_arg = project.map_or("None".to_string(), |p| format!("{p:?}"));
        let dir = fx_py.project_dir.display().to_string();
        fx_py.python(&format!(
            "{PY_IMPORTS}config.salvar({harness:?}, json.loads({roles_json:?}), projeto={project_arg}, diretorio=Path({dir:?}))\nprint('{{}}')"
        ));
    }
    assert_eq!(
        std::fs::read_to_string(fx_rust.store().path()).unwrap(),
        std::fs::read_to_string(fx_py.store().path()).unwrap()
    );
}

#[test]
fn capabilities_match_pythons() {
    let fx = Fx::new();
    let dir = fx.project_dir.display().to_string();
    for harness in HARNESSES {
        let py = fx.python(&format!(
            "{PY_IMPORTS}print(json.dumps(capacidades.descobrir({harness:?}, Path({dir:?}), True)))"
        ));
        let rs = serde_json::to_value(
            capabilities::discover(&fx.env, harness, Some(&fx.project_dir), true).unwrap(),
        )
        .unwrap();
        assert_eq!(rs, py, "{harness}");
    }
}

#[test]
fn generated_agents_and_commands_match_pythons_byte_for_byte() {
    let fx = Fx::new();
    for harness in HARNESSES {
        fx.save(harness, fx.profile(harness)).unwrap();
        let py = fx.python(&format!(
            "{PY_IMPORTS}perfil = config.resolver({harness:?})\nfiles = dict(adaptadores.arquivos_agentes({harness:?}, perfil))\nfiles.update(adaptadores.arquivos_comandos({harness:?}, perfil))\nprint(json.dumps(files))"
        ));
        let profile = fx.store().resolve(harness, None, None).unwrap();
        let adapters = fx.adapters();
        let mut rs = adapters.agent_files(harness, &profile);
        rs.extend(adapters.command_files(harness, Some(&profile)));
        let rs = serde_json::to_value(rs).unwrap();
        assert_eq!(rs.as_object().unwrap().len(), 11, "{harness}");
        assert_eq!(rs, py, "{harness}");
    }
}

#[test]
fn an_application_by_one_is_seen_and_reverted_by_the_other() {
    let fx = Fx::new();
    let dir = fx.project_dir.display().to_string();
    fx.save("claude", fx.profile("claude")).unwrap();
    let adapters = fx.adapters();
    // Rust applies; Python sees it as ok, applies idempotently and reverts it
    adapters
        .apply(
            "claude",
            None,
            Scope::Project,
            Some(&fx.project_dir),
            None,
            false,
        )
        .unwrap();
    let seen = fx.python(&format!(
        "{PY_IMPORTS}print(json.dumps([adaptadores.situacao('claude', 'projeto', Path({dir:?})), adaptadores.aplicar('claude', None, 'projeto', Path({dir:?}))]))"
    ));
    assert_eq!(seen[0]["estado"], "ok");
    assert_eq!(seen[1]["mudou"], false);
    fx.python(&format!(
        "{PY_IMPORTS}adaptadores.reverter('claude', 'projeto', Path({dir:?}))\nprint('{{}}')"
    ));
    assert!(snapshot(&fx.folder("claude")).is_empty());
    // Python applies; Rust sees it as ok, applies idempotently and reverts it
    fx.python(&format!(
        "{PY_IMPORTS}adaptadores.aplicar('claude', None, 'projeto', Path({dir:?}))\nprint('{{}}')"
    ));
    let status = adapters
        .status("claude", Scope::Project, Some(&fx.project_dir), None)
        .unwrap();
    assert_eq!(status.state, "ok", "{:?}", status.problems);
    assert!(!fx.apply("claude").unwrap().changed);
    adapters
        .revert("claude", Scope::Project, Some(&fx.project_dir), false)
        .unwrap();
    assert!(snapshot(&fx.folder("claude")).is_empty());
}

#[test]
fn saves_of_python_and_rust_running_together_are_not_lost() {
    let fx = Fx::new();
    let dir = fx.project_dir.display().to_string();
    let ready = fx.root.join("python-pronto").display().to_string();
    let python = fx
        .python_command(&format!(
            "{PY_IMPORTS}Path({ready:?}).write_text('1')\nfor i in range(80):\n    config.salvar('claude', {{'complexo': {{'provedor': 'anthropic', 'modelo': f'claude-py-{{i}}', 'esforco': 'low'}}}}, diretorio=Path({dir:?}))\nprint('{{}}')"
        ))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    while !Path::new(&ready).exists() {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let handles: Vec<_> = ["simples", "medio", "alto"]
        .iter()
        .map(|r| {
            let (store, dir, r) = (fx.store(), fx.project_dir.clone(), r.to_string());
            std::thread::spawn(move || {
                for i in 0..60 {
                    store
                        .save(&SaveRequest {
                            harness: "claude".into(),
                            roles: Some(
                                json!({ r.clone(): role("anthropic", &format!("claude-rs-{i}"), "low") }),
                            ),
                            directory: Some(dir.clone()),
                            ..Default::default()
                        })
                        .unwrap();
                }
            })
        })
        .collect();
    for h in handles {
        h.join().unwrap();
    }
    let out = python.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let data = fx.store().read().unwrap();
    assert_eq!(
        data.revision, 260,
        "every save of both implementations counts"
    );
    let claude = &data.profiles["claude"].roles;
    assert_eq!(claude["complexo"].model, "claude-py-79");
    for r in ["simples", "medio", "alto"] {
        assert_eq!(claude[r].model, "claude-rs-59");
    }
}

#[test]
fn role_entries_serialize_with_legacy_names() {
    let value = serde_json::to_value(RoleEntry {
        provider: "a".into(),
        model: "b".into(),
        effort: "c".into(),
    })
    .unwrap();
    assert_eq!(
        value,
        json!({"provedor": "a", "modelo": "b", "esforco": "c"})
    );
}

#[test]
fn panel_state_matches_pythons() {
    let fx = Fx::new();
    fx.save("claude", fx.profile("claude")).unwrap();
    fx.save("codex", fx.profile("codex")).unwrap();
    fx.fx_apply_claude_user();
    let dir = fx.project_dir.display().to_string();
    let py = fx.python(&format!(
        "{PY_IMPORTS}from kglib.harness import painel\nprint(json.dumps(painel.estado('teste', Path({dir:?}))))"
    ));
    let rs = super::panel::state(&fx.adapters(), "teste", &fx.project_dir, false).unwrap();
    assert_eq!(rs, py);
}

impl Fx {
    fn fx_apply_claude_user(&self) {
        self.adapters()
            .apply(
                "claude",
                None,
                Scope::User,
                Some(&self.project_dir),
                None,
                false,
            )
            .unwrap();
    }
}
