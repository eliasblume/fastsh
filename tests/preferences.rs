//! Exercise startup and the wire format in a separate process for each configuration.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

fn with_mcp<T>(
    name: &str,
    preferences: Value,
    exercise: impl FnOnce(&mut dyn FnMut(u32, &str, Value) -> String) -> T,
) -> (T, String) {
    let dir = std::env::temp_dir().join(format!("fastsh-{name}-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let config = dir.join("config.json");
    let ledger = dir.join("metrics.jsonl");
    std::fs::write(&config, preferences.to_string()).unwrap();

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
    let result = exercise(&mut call);
    drop(input);
    assert!(child.wait().unwrap().success());
    let lines = std::fs::read_to_string(&ledger).unwrap();
    std::fs::remove_file(config).unwrap();
    std::fs::remove_file(ledger).unwrap();
    std::fs::remove_file(dir.join("metrics.jsonl.lock")).unwrap();
    std::fs::remove_dir(dir).unwrap();
    (result, lines)
}

#[test]
fn quiet_mcp_keeps_diagnostics_and_records_only_configured_names() {
    let preferences = json!({
        "show_timings": false,
        "metric_labels": [
            {"prefix":["echo"], "label":"say"},
            {"prefix":["echo","probe"], "label":"probe-run"}
        ]
    });
    let (_, lines) = with_mcp("prefs", preferences, |call| {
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
    });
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
}

#[test]
fn managed_daemon_lifetime() {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::Foundation::{
        SetHandleInformation, HANDLE_FLAG_INHERIT, WAIT_OBJECT_0, WAIT_TIMEOUT,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
    };

    // Use this test binary for both roles. No installed interpreters, network or visible windows.
    let exe = std::env::current_exe().unwrap();
    let role = "FASTSH_DAEMON_TEST_ROLE";
    if let Ok(mode) = std::env::var(role) {
        if mode == "wait" {
            std::thread::sleep(Duration::from_secs(30));
            return;
        }
        // Redirecting stdio alone leaves inherited copies of the launcher's
        // pipe handles open. A detached server must release both pipes.
        for handle in [
            std::io::stdout().as_raw_handle(),
            std::io::stderr().as_raw_handle(),
        ] {
            assert_ne!(
                unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) },
                0
            );
        }
        for _ in 0..if mode == "two" { 2 } else { 1 } {
            let child = Command::new(&exe)
                .args(["--exact", "managed_daemon_lifetime"])
                .env(role, "wait")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            println!("fixture-pid={}", child.id());
            // The one-shot launcher must return without waiting on the daemon.
            drop(child);
        }
        std::io::stdout().flush().unwrap();
        std::process::exit(match mode.as_str() {
            "fail" => 7,
            "retry" => 1,
            _ => 0,
        });
    }

    let path = exe.to_string_lossy().replace('\\', "/");
    let path = path.strip_prefix("//?/").unwrap_or(&path);
    let system = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
    let exercise = |call: &mut dyn FnMut(u32, &str, Value) -> String, opt_in: bool| {
        let launch = |mode: &str| {
            format!(r#"{role}={mode} "{path}" --exact managed_daemon_lifetime --nocapture"#)
        };
        for (id, mode) in [(2, "two"), (3, "fail")] {
            let reply = call(id, "run", json!({"cmd":launch(mode)}));
            assert!(
                reply.contains("closed ") && reply.contains("background helper"),
                "{reply}"
            );
        }
        let retry = call(4, "run", json!({"cmd":launch("retry")}));
        assert!(retry.contains("exit 1"), "{retry}");
        let reply = if opt_in {
            retry
        } else {
            assert!(retry.contains("background helper"), "{retry}");
            call(5, "run", json!({"cmd":launch("one")}))
        };
        assert!(!reply.contains("closed "), "{reply}");
        let pid: u32 = reply
            .split_once("fixture-pid=")
            .unwrap_or_else(|| panic!("{reply}"))
            .1
            .split_whitespace()
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let raw = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
        assert!(!raw.is_null());
        let process = unsafe { OwnedHandle::from_raw_handle(raw) };
        call(6, "run", json!({"cmd":"echo still-alive"}));
        assert_eq!(
            unsafe { WaitForSingleObject(process.as_raw_handle(), 0) },
            WAIT_TIMEOUT
        );
        process
    };
    let binary = std::path::Path::new(path);
    let pattern = binary
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("*")
        .join(binary.file_name().unwrap());
    for (name, program, opt_in) in [
        ("daemon", binary, false),
        ("wildcard", pattern.as_path(), false),
        ("retry", pattern.as_path(), true),
    ] {
        let mut rule = json!({"program":program,"workers":[system.join("conhost.exe")]});
        if opt_in {
            rule["keep_on_exit_codes"] = json!([1]);
        }
        let (process, _) = with_mcp(name, json!({"managed_daemons":[rule]}), |call| {
            exercise(call, opt_in)
        });
        assert_eq!(
            unsafe { WaitForSingleObject(process.as_raw_handle(), 5000) },
            WAIT_OBJECT_0
        );
    }
}
