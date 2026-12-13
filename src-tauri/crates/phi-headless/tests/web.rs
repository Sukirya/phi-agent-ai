use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Output};

use serde_json::{Value, json};

struct TestEnv {
    data_dir: PathBuf,
    workspace: PathBuf,
}

impl TestEnv {
    fn new(name: &str) -> Self {
        let root =
            std::env::temp_dir().join(format!("phi-headless-web-{name}-{}", uuid::Uuid::new_v4()));
        let data_dir = root.join("data");
        let workspace = root.join("workspace");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::create_dir_all(&workspace).unwrap();
        Self {
            data_dir,
            workspace,
        }
    }

    fn command(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_phi-headless"))
            .arg("--data-dir")
            .arg(&self.data_dir)
            .arg("--workspace")
            .arg(&self.workspace)
            .args(["--quiet"])
            .env("PHI_LANG", "en")
            .args(args)
            .output()
            .expect("phi-headless should start")
    }
}

struct SearchServer {
    port: u16,
}

impl SearchServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind search server");
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else {
                    break;
                };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                let mut content_length = 0usize;
                loop {
                    line.clear();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                        break;
                    }
                    let lower = line.to_ascii_lowercase();
                    if let Some(value) = lower.strip_prefix("content-length:") {
                        content_length = value.trim().parse().unwrap_or(0);
                    }
                }
                if content_length > 0 {
                    let mut body = vec![0u8; content_length];
                    let _ = reader.read_exact(&mut body);
                }
                let body = json!({
                    "results": [
                        {
                            "title": "Rust",
                            "url": "https://www.rust-lang.org/",
                            "content": "A language empowering everyone.",
                            "score": 0.9
                        }
                    ]
                })
                .to_string();
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        Self { port }
    }
}

fn last_json(stdout: &[u8]) -> Value {
    let text = String::from_utf8_lossy(stdout);
    let line = text
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .expect("expected JSON output");
    serde_json::from_str(line).expect("output should be JSON")
}

#[test]
fn web_search_requires_egress_and_uses_the_configured_provider() {
    let server = SearchServer::start();
    let env = TestEnv::new("search");

    let status = env.command(&["web", "status"]);
    assert!(status.status.success(), "{status:?}");
    let status = last_json(&status.stdout);
    assert_eq!(status["search"]["ready"], false);
    assert!(
        status["search"]["reason"]
            .as_str()
            .unwrap_or_default()
            .contains("egress")
    );

    let endpoint = format!("http://127.0.0.1:{}", server.port);
    let configure = env.command(&[
        "web",
        "configure",
        "--search-provider",
        "tavily",
        "--search-endpoint",
        &endpoint,
        "--grant-search-egress",
    ]);
    assert!(
        configure.status.success(),
        "configure failed: {}",
        String::from_utf8_lossy(&configure.stderr)
    );

    let output = env.command(&["web", "search", "rust"]);
    assert!(
        output.status.success(),
        "search failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value = last_json(&output.stdout);
    assert_eq!(value["provider"], "tavily");
    assert_eq!(value["results"][0]["title"], "Rust");
    assert_eq!(value["results"][0]["url"], "https://www.rust-lang.org/");
}

#[test]
fn web_fetch_rejects_private_addresses_after_egress_is_granted() {
    let env = TestEnv::new("fetch");
    let configure = env.command(&["web", "configure", "--grant-fetch-egress"]);
    assert!(configure.status.success(), "{configure:?}");

    let output = env.command(&["web", "fetch", "http://127.0.0.1:9/"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Private or local addresses are not allowed"),
        "unexpected stderr: {stderr}"
    );
}
