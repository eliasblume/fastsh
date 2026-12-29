//! Exercise startup and the wire format in a separate process for each configuration.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

#[test]
fn quiet_mcp_keeps_diagnostics_and_records_only_configured_names() {
    let dir = std::env::temp_dir().join(format!("fastsh-prefs-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let config = dir.join("config.json");
    let ledger = dir.join("metrics.jsonl");
    std::fs::write(
        &config,
        r#"{
        "show_timings": false,
        "metric_labels": [
            {"prefix":["echo"], "label":"say"},
            {"prefix":["echo","probe"], "label":"probe-run"}
        ]
    }"#,
    )
    .unwrap();

    let mut child = Command::new(env!("CARGO_BIN_EXE_fastsh"))
        .arg("mcp")
        .env("FASTSH_CONFIG", &config)
        .env("FASTSH_METRICS_PATH", &ledger)
        .env_remove("FASTSH_NO_METRICS")
        .env_remove("FASTSH_ROOT")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let output = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(output).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let receive = |id: u32| loop {
        let line = rx.recv_timeout(Duration::from_secs(15)).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        if reply["id"] == id {
            assert!(reply.get("error").is_none(), "{reply}");
            break reply;
        }
    };
    writeln!(
        input,
        "{}",
        json!({
            "jsonrpc":"2.0", "id":1, "method":"initialize", "params":{
                "protocolVersion":"2024-11-05", "capabilities":{},
                "clientInfo":{"name":"preferences-test","version":"1"}
            }
        })
    )
    .unwrap();
    receive(1);
    writeln!(
        input,
        "{}",
        json!({"jsonrpc":"2.0","method":"notifications/initialized"})
    )
    .unwrap();
    let mut call = |id: u32, name: &str, args: Value| {
        writeln!(
            input,
            "{}",
            json!({
                "jsonrpc":"2.0", "id":id, "method":"tools/call",
                "params":{"name":name,"arguments":args}
            })
        )
        .unwrap();
        receive(id)["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let run = call(2, "run", json!({"cmd":"echo probe private-argument"}));
    assert_eq!(run.trim_end(), "probe private-argument");
    let literal = call(3, "run", json!({"cmd":"echo '[123ms · external]'"}));
    assert_eq!(literal.trim_end(), "[123ms · external]");
    let batch = call(
        4,
        "run_batch",
        json!({"cmds":["pwd","true","ls","printf hi","echo probe","exit 7"]}),
    );
    assert!(
        batch.contains("probe") && batch.contains("exit 7") && batch.contains("1 failed"),
        "{batch}"
    );
    let session = call(
        5,
        "session",
        json!({"action":"start","cmd":"echo probe","wait_for":"@exit","timeout_ms":5000}),
    );
    assert!(
        session.contains("session s") && session.contains("exited 0"),
        "{session}"
    );
    let capped = call(
        6,
        "run",
        json!({"cmd":format!("echo {}", "界".repeat(300)), "max_output_bytes":150}),
    );
    assert!(!capped.is_empty() && capped.len() <= 150, "{capped}");
    let error = call(7, "session", json!({"action":"read","id":"missing"}));
    assert!(error.contains("[error]"), "{error}");
    for text in [batch, session, capped, error] {
        assert!(!text.contains("ms · "), "{text}");
    }
    drop(input);
    assert!(child.wait().unwrap().success());
    let lines = std::fs::read_to_string(&ledger).unwrap();
    assert!(!lines.contains("private-argument"));
    let events: Vec<Value> = lines
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(events[0]["slowest_op"], "probe-run");
    assert_eq!(events[1]["slowest_op"], "say");
    assert!(events[2]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .any(|op| op == "probe-run"));
    assert_eq!(events[3]["slowest_op"], "probe-run");
    assert!(events[3]["ops"]
        .as_array()
        .unwrap()
        .iter()
        .any(|op| op == "session:start"));
    std::fs::remove_file(config).unwrap();
    std::fs::remove_file(ledger).unwrap();
    std::fs::remove_file(dir.join("metrics.jsonl.lock")).unwrap();
    std::fs::remove_dir(dir).unwrap();
}
