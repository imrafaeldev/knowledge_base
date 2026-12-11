//! The real `kg mcp` binary, two processes on one database: a write of ANOTHER process to a
//! subscribed resource reaches the subscriber as a notification, and replies and notifications
//! never interleave on stdout (every line is one whole JSON message).

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

fn kg(home: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_kg"));
    c.args(args)
        .env_clear()
        .env("PATH", std::env::var("PATH").unwrap_or_default())
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env(
            "KG_DATABASE_URL",
            format!("sqlite:{}", home.join("kg.db").display()),
        )
        .env("KG_PROJECT", "demo")
        .env("KG_AGENT", "tester")
        .env("KG_SESSION", "s-e2e")
        .env("KG_APP_URL", "http://127.0.0.1:1");
    c
}

struct Mcp {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<String>,
    next_id: u64,
}

impl Mcp {
    fn start(home: &Path) -> Self {
        let mut child = kg(home, &["mcp"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn kg mcp");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut mcp = Self {
            child,
            stdin,
            lines,
            next_id: 0,
        };
        mcp.request("initialize", json!({"protocolVersion": "2025-06-18"}));
        mcp.notify("notifications/initialized");
        mcp
    }

    fn send(&mut self, v: Value) {
        writeln!(self.stdin, "{v}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn notify(&mut self, method: &str) {
        self.send(json!({"jsonrpc": "2.0", "method": method}));
    }

    /// The next whole message from the server, which must be valid JSON.
    fn read(&self, within: Duration) -> Option<Value> {
        let line = self.lines.recv_timeout(within).ok()?;
        Some(
            serde_json::from_str(&line)
                .unwrap_or_else(|e| panic!("interleaved or broken line {line:?}: {e}")),
        )
    }

    /// Sends a request and returns its reply, skipping the notifications that come first.
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        let deadline = Instant::now() + Duration::from_secs(20);
        while Instant::now() < deadline {
            if let Some(m) = self.read(Duration::from_secs(20))
                && m["id"] == id
            {
                return m;
            }
        }
        panic!("no reply to {method}");
    }

    fn tool(&mut self, name: &str, args: Value) -> Value {
        let r = self.request("tools/call", json!({"name": name, "arguments": args}));
        assert_eq!(r["result"]["isError"], false, "{name}: {r}");
        r
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A scratch directory, removed on drop (no extra dependency for one test).
struct Scratch(std::path::PathBuf);

impl Scratch {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "kg-mcp-e2e-{}-{}",
            std::process::id(),
            Instant::now().elapsed().as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_write_of_another_process_notifies_the_subscriber() {
    let home = Scratch::new();
    let out = kg(home.path(), &["project", "create", "demo"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let node = |title: &str, summary: &str| json!({"type": "concept", "title": title, "summary": summary, "sources": [{"kind": "conversation", "reference": "e2e"}]});
    let mut writer = Mcp::start(home.path());
    writer.tool("kg_add_node", node("Wallet", "Holds balances"));

    // process A subscribes to the node
    let mut a = Mcp::start(home.path());
    let caps = a.request("initialize", json!({"protocolVersion": "2025-06-18"}));
    assert_eq!(
        caps["result"]["capabilities"]["resources"]["subscribe"],
        true
    );
    let uri = "kg://demo/node/concept:wallet";
    assert_eq!(
        a.request("resources/subscribe", json!({"uri": uri}))["result"],
        json!({})
    );

    // process B (already running, another process) changes it
    writer.tool(
        "kg_update_node",
        json!({"id": "concept:wallet", "summary": "Holds balances and holds"}),
    );

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut updated = None;
    while updated.is_none() && Instant::now() < deadline {
        if let Some(m) = a.read(Duration::from_millis(250))
            && m["method"] == "notifications/resources/updated"
        {
            updated = Some(m);
        }
    }
    let n = updated.expect("resources/updated within 10 s");
    assert_eq!(n["params"]["uri"], uri);
    assert_eq!(n["jsonrpc"], "2.0");
    assert!(n.get("id").is_none());

    // the content read now is the new one
    let read = a.request("resources/read", json!({"uri": uri}));
    assert!(
        read["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("holds")
    );

    // replies and notifications share one queue: a burst of writes and pings never breaks a line
    for i in 0..20 {
        writer.tool(
            "kg_update_node",
            json!({"id": "concept:wallet", "summary": format!("Revision number {i}")}),
        );
        assert_eq!(a.request("ping", json!({}))["result"], json!({}));
    }
}
