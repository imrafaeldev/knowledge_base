use std::process::Command;

#[test]
fn failed_connection_does_not_print_credentials() {
    let output = Command::new(env!("CARGO_BIN_EXE_kg"))
        .env(
            "KG_CONFIG_DIR",
            std::env::temp_dir().join(format!("kg-errors-test-{}", std::process::id())),
        )
        .args([
            "--database-url",
            "postgres://user:secret-password@localhost/db?sslmode=invalid-secret",
            "migrate",
        ])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("opening database"));
    assert!(!stderr.contains("secret-password"));
    assert!(!stderr.contains("invalid-secret"));
}

#[test]
fn migration_output_does_not_print_database_url() {
    let output = Command::new(env!("CARGO_BIN_EXE_kg"))
        .env(
            "KG_CONFIG_DIR",
            std::env::temp_dir().join(format!("kg-migrate-test-{}", std::process::id())),
        )
        .args(["--database-url", "sqlite::memory:", "migrate"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("[redacted]"));
    assert!(!stdout.contains("sqlite::memory:"));
}

#[test]
fn explicit_database_url_overrides_saved_setup() {
    let dir = std::env::temp_dir().join(format!(
        "kg-cli-setup-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("setup.json"),
        r#"{"revision":1,"complete":true,"database_url":"postgres://u:secret@localhost/db?sslmode=invalid"}"#,
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kg"))
        .env("KG_CONFIG_DIR", &dir)
        .env_remove("KG_DATABASE_URL")
        .args(["--database-url", "sqlite::memory:", "migrate"])
        .output()
        .unwrap();
    assert!(output.status.success());
    let output = Command::new(env!("CARGO_BIN_EXE_kg"))
        .env("KG_CONFIG_DIR", &dir)
        .env_remove("KG_DATABASE_URL")
        .args(["migrate"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("secret"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn local_panel_starts_without_opening_the_configured_database() {
    use std::io::{BufRead, BufReader};
    use std::process::Stdio;

    let mut child = Command::new(env!("CARGO_BIN_EXE_kg"))
        .env(
            "KG_DATABASE_URL",
            "postgres://u:secret@localhost/db?sslmode=invalid",
        )
        .env(
            "KG_CONFIG_DIR",
            std::env::temp_dir().join(format!("kg-panel-test-{}", std::process::id())),
        )
        .args(["wizard", "--web"])
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(line.contains("http://127.0.0.1:"));
    assert!(!line.contains("secret"));
}

#[test]
fn noninteractive_wizard_exits_instead_of_waiting_for_input() {
    let dir = std::env::temp_dir().join(format!("kg-wizard-nontty-{}", std::process::id()));
    let output = Command::new(env!("CARGO_BIN_EXE_kg"))
        .env("KG_CONFIG_DIR", dir)
        .args(["wizard"])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("terminal interativo"));
}

#[test]
fn pending_reconfiguration_keeps_previous_database_active() {
    let dir = std::env::temp_dir().join(format!("kg-pending-setup-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("setup.json"),
        r#"{"revision":2,"complete":false,"database_url":"sqlite::memory:","pending_harnesses":["claude"],"active_database":{"url":"postgres://u:secret@localhost/db?sslmode=invalid","token":null}}"#,
    ).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_kg"))
        .env("KG_CONFIG_DIR", &dir)
        .env_remove("KG_DATABASE_URL")
        .args(["migrate"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!String::from_utf8_lossy(&output.stderr).contains("secret"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn serving_the_default_database_opens_setup_only_while_unconfigured_and_empty() {
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;
    use std::process::Stdio;

    let dir = std::env::temp_dir().join(format!("kg-serve-empty-test-{}", std::process::id()));
    let web = dir.join("web");
    let data = dir.join("data");
    std::fs::create_dir_all(&web).unwrap();
    std::fs::write(web.join("index.html"), "<!doctype html>").unwrap();
    let kg = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_kg"));
        command
            .env("KG_CONFIG_DIR", dir.join("config"))
            .env("XDG_DATA_HOME", &data)
            .env("KG_LOG", "off")
            .env_remove("KG_DATABASE_URL");
        command
    };
    let start = || {
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let mut child = kg()
            .args(["serve", "--addr", &format!("127.0.0.1:{port}"), "--web"])
            .arg(&web)
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        let result = BufReader::new(child.stderr.take().unwrap()).read_line(&mut line);
        let _ = child.kill();
        child.wait().unwrap();
        result.unwrap();
        line
    };

    assert!(kg().arg("migrate").output().unwrap().status.success());
    assert!(data.join("kg/kg.db").is_file());
    let empty = start();
    assert!(empty.contains("configuração inicial"), "{empty}");

    assert!(kg().args(["project", "create", "existing"]).output().unwrap().status.success());
    let populated = start();
    assert!(populated.contains("(sqlite)"), "{populated}");

    std::fs::remove_dir_all(dir).unwrap();
}
