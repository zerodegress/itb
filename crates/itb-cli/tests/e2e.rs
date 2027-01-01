//! End-to-end tests that launch the real itb-daemon and itb binaries.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tempfile::TempDir;

const MODEL_NAME: &str = "e2e-test-model";
const DAEMON_BINARY_NAME: &str = "itb-daemon";
const ANSI_ESCAPE: char = '\u{1b}';

struct Daemon {
    child: Child,
    base_url: String,
    socket_addr: SocketAddr,
    data_dir: PathBuf,
    stderr_path: PathBuf,
    _tempdir: TempDir,
}

impl Daemon {
    fn start() -> Self {
        Self::start_with_levels(None)
    }

    fn start_with_levels(levels_dir: Option<&Path>) -> Self {
        let tempdir = tempfile::tempdir().expect("create temp dir for daemon");
        let data_dir = tempdir.path().to_path_buf();
        let stderr_path = data_dir.join("daemon.stderr.log");
        let binary = daemon_binary();
        let stderr_file = std::fs::File::create(&stderr_path).expect("create daemon stderr file");
        let mut command = Command::new(&binary);
        command
            .arg("--bind")
            .arg("127.0.0.1:0")
            .arg("--data-dir")
            .arg(&data_dir);
        if let Some(levels_dir) = levels_dir {
            command.arg("--levels-dir").arg(levels_dir);
        }
        let mut child = command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(stderr_file))
            .spawn()
            .unwrap_or_else(|error| {
                panic!(
                    "failed to spawn itb-daemon at {}: {error}; run cargo build --offline --workspace --bins",
                    binary.display()
                )
            });
        let stdout = child.stdout.take().expect("itb-daemon stdout pipe");
        let (line_sender, line_receiver) = std::sync::mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            let mut line = String::new();
            let result = reader.read_line(&mut line).map(|_| line);
            let _ = line_sender.send(result);
        });
        let startup_line = match line_receiver.recv_timeout(Duration::from_secs(10)) {
            Ok(Ok(line)) => line,
            Ok(Err(error)) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                panic!(
                    "failed to read itb-daemon startup line: {error}; stderr: {}",
                    read_stderr(&stderr_path)
                );
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                panic!(
                    "itb-daemon did not print a startup line within 10s; stderr: {}",
                    read_stderr(&stderr_path)
                );
            }
        };
        let _ = reader.join();
        let socket_addr = match parse_startup_addr(&startup_line) {
            Ok(addr) => addr,
            Err(message) => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("{message}; stderr: {}", read_stderr(&stderr_path));
            }
        };
        assert!(
            socket_addr.ip().is_loopback(),
            "itb-daemon must listen on loopback: {socket_addr}"
        );
        let base_url = format!("http://{socket_addr}");
        let mut daemon = Self {
            child,
            base_url,
            socket_addr,
            data_dir,
            stderr_path,
            _tempdir: tempdir,
        };
        daemon.wait_until_ready();
        daemon
    }

    fn base_url(&self) -> &str {
        &self.base_url
    }

    fn log_path(&self, session_id: &str) -> PathBuf {
        self.data_dir.join(session_id).join("engine_events.jsonl")
    }

    fn session_dir(&self, session_id: &str) -> PathBuf {
        self.data_dir.join(session_id)
    }

    fn daemon_stderr(&self) -> String {
        std::fs::read_to_string(&self.stderr_path).unwrap_or_default()
    }

    fn wait_until_ready(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(Some(status)) = self.child.try_wait() {
                panic!(
                    "itb-daemon exited before becoming ready ({status}); stderr: {}",
                    self.daemon_stderr()
                );
            }
            if TcpStream::connect_timeout(&self.socket_addr, Duration::from_millis(200)).is_ok() {
                return;
            }
            if Instant::now() >= deadline {
                panic!(
                    "itb-daemon did not accept connections at {} within 10s; stderr: {}",
                    self.base_url,
                    self.daemon_stderr()
                );
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn daemon_binary() -> PathBuf {
    if let Some(path) = std::env::var_os("ITB_DAEMON_BIN") {
        let path = PathBuf::from(path);
        assert!(
            path.is_file(),
            "ITB_DAEMON_BIN points to {} which does not exist; run cargo build --offline --workspace --bins",
            path.display()
        );
        return path;
    }
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.ancestors().nth(2).unwrap_or_else(|| {
        panic!(
            "failed to locate workspace root from {}",
            manifest_dir.display()
        )
    });
    let mut candidates = vec![
        workspace_root
            .join("target")
            .join("debug")
            .join(DAEMON_BINARY_NAME),
        workspace_root
            .join("target")
            .join("release")
            .join(DAEMON_BINARY_NAME),
    ];
    if let Some(target_dir) = std::env::var_os("CARGO_TARGET_DIR") {
        let target_dir = PathBuf::from(target_dir);
        candidates.push(target_dir.join("debug").join(DAEMON_BINARY_NAME));
        candidates.push(target_dir.join("release").join(DAEMON_BINARY_NAME));
    }
    if let Ok(executable) = std::env::current_exe() {
        if let Some(profile_dir) = executable.parent().and_then(Path::parent) {
            candidates.push(profile_dir.join(DAEMON_BINARY_NAME));
        }
    }
    for candidate in &candidates {
        if candidate.is_file() {
            return candidate.clone();
        }
    }
    let searched: Vec<String> = candidates
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    panic!(
        "itb-daemon binary not found; run `cargo build --offline --workspace --bins` first or set ITB_DAEMON_BIN. Searched: {}",
        searched.join(", ")
    );
}

fn read_stderr(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn parse_startup_addr(line: &str) -> Result<SocketAddr, String> {
    let prefix = "itb-daemon listening on http://";
    let rest = line
        .trim()
        .strip_prefix(prefix)
        .ok_or_else(|| format!("unexpected itb-daemon startup line: {line:?}"))?;
    let addr_text = rest
        .split_whitespace()
        .next()
        .ok_or_else(|| format!("missing address in itb-daemon startup line: {line:?}"))?;
    addr_text
        .parse::<SocketAddr>()
        .map_err(|error| format!("invalid itb-daemon listen address {addr_text:?}: {error}"))
}

fn http_agent() -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(30)))
        .build();
    ureq::Agent::new_with_config(config)
}

fn http_get(agent: &ureq::Agent, url: &str, headers: &[(&str, &str)]) -> (u16, String) {
    let mut request = agent.get(url);
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request
        .call()
        .unwrap_or_else(|error| panic!("GET {url} failed: {error}"));
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .unwrap_or_else(|error| panic!("failed to read GET {url} response body: {error}"));
    (status, body)
}

fn http_post(
    agent: &ureq::Agent,
    url: &str,
    headers: &[(&str, &str)],
    payload: &str,
) -> (u16, String) {
    let mut request = agent.post(url).header("Content-Type", "application/json");
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let mut response = request
        .send(payload)
        .unwrap_or_else(|error| panic!("POST {url} failed: {error}"));
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .unwrap_or_else(|error| panic!("failed to read POST {url} response body: {error}"));
    (status, body)
}

struct SessionCreds {
    session_id: String,
    token: String,
}

fn create_session(base_url: &str, level_id: &str, model_name: &str, seed: i64) -> SessionCreds {
    let agent = http_agent();
    let payload = json!({
        "level_id": level_id,
        "model_name": model_name,
        "seed": seed,
    })
    .to_string();
    let url = format!("{base_url}/api/v1/sessions");
    let (status, body) = http_post(&agent, &url, &[], &payload);
    assert_eq!(status, 200, "create session failed: HTTP {status}: {body}");
    let value = parse_json(&body);
    assert_sanitized_value(&value, "POST /api/v1/sessions");
    assert_eq!(
        value["ok"],
        json!(true),
        "create session response not ok: {body}"
    );
    let session_id = value["session_id"]
        .as_str()
        .unwrap_or_else(|| panic!("create session response missing session_id: {body}"))
        .to_string();
    let token = value["token"]
        .as_str()
        .unwrap_or_else(|| panic!("create session response missing token: {body}"))
        .to_string();
    assert!(
        session_id.starts_with("sess_"),
        "unexpected session id format: {session_id}"
    );
    assert_eq!(token.len(), 64, "token must be 64 hex chars: {token}");
    assert!(
        token.chars().all(|c| c.is_ascii_hexdigit()),
        "token must be hex: {token}"
    );
    SessionCreds { session_id, token }
}

fn fetch_score(base_url: &str, session_id: &str) -> Value {
    let agent = http_agent();
    let url = format!("{base_url}/api/v1/sessions/{session_id}/score");
    let (status, body) = http_get(&agent, &url, &[]);
    assert_eq!(status, 200, "score request failed: HTTP {status}: {body}");
    parse_json(&body)
}

fn parse_json(text: &str) -> Value {
    serde_json::from_str(text.trim())
        .unwrap_or_else(|error| panic!("failed to parse JSON: {error}\ntext: {text}"))
}

struct CliOutput {
    status: ExitStatus,
    stdout: String,
    stderr: String,
}

impl CliOutput {
    fn success(&self) -> bool {
        self.status.success()
    }

    fn code(&self) -> Option<i32> {
        self.status.code()
    }

    fn describe(&self) -> String {
        format!(
            "exit={:?}\nstdout:\n{}\nstderr:\n{}",
            self.status.code(),
            self.stdout,
            self.stderr
        )
    }
}

fn itb(daemon: &Daemon, creds: &SessionCreds, args: &[&str]) -> CliOutput {
    let output = Command::new(env!("CARGO_BIN_EXE_itb"))
        .args(args)
        .env("ITB_API_URL", daemon.base_url())
        .env("ITB_SESSION_ID", &creds.session_id)
        .env("ITB_TOKEN", &creds.token)
        .stdin(Stdio::null())
        .output()
        .unwrap_or_else(|error| panic!("failed to run itb binary: {error}"));
    CliOutput {
        status: output.status,
        stdout: String::from_utf8(output.stdout).expect("itb stdout must be valid UTF-8"),
        stderr: String::from_utf8(output.stderr).expect("itb stderr must be valid UTF-8"),
    }
}

fn status_json(daemon: &Daemon, creds: &SessionCreds) -> Value {
    let output = itb(daemon, creds, &["status", "--json"]);
    assert!(
        output.success(),
        "itb status --json failed: {}",
        output.describe()
    );
    assert!(
        output.stderr.is_empty(),
        "itb status --json wrote to stderr: {}",
        output.describe()
    );
    let value = parse_json(&output.stdout);
    assert_sanitized_value(&value, "GET /api/v1/status");
    assert_state_sanitized(&value["state"], "GET /api/v1/status state");
    assert_eq!(
        value["ok"],
        json!(true),
        "status response not ok: {}",
        output.stdout
    );
    value
}

fn assert_cli_ok(output: &CliOutput, context: &str) {
    assert!(
        output.success(),
        "{context}: expected exit 0: {}",
        output.describe()
    );
    assert!(
        output.stderr.is_empty(),
        "{context}: expected empty stderr: {}",
        output.describe()
    );
}

fn assert_cli_failed(output: &CliOutput, context: &str) {
    assert!(
        !output.success(),
        "{context}: expected failure: {}",
        output.describe()
    );
    assert_eq!(
        output.code(),
        Some(1),
        "{context}: expected exit code 1: {}",
        output.describe()
    );
    assert!(
        output.stdout.is_empty(),
        "{context}: expected empty stdout on failure: {}",
        output.describe()
    );
}

fn last_anchor(text: &str, context: &str) -> u64 {
    let marker = "[event_seq=";
    let start = text
        .rfind(marker)
        .unwrap_or_else(|| panic!("{context}: missing event_seq anchor in output: {text:?}"));
    let rest = &text[start + marker.len()..];
    let end = rest
        .find(']')
        .unwrap_or_else(|| panic!("{context}: unterminated event_seq anchor in output: {text:?}"));
    rest[..end]
        .parse::<u64>()
        .unwrap_or_else(|error| panic!("{context}: invalid event_seq anchor {rest:?}: {error}"))
}

fn read_log_text(daemon: &Daemon, session_id: &str) -> String {
    let path = daemon.log_path(session_id);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("failed to read event log {}: {error}", path.display()))
}

fn event_lines(daemon: &Daemon, session_id: &str) -> Vec<Value> {
    let path = daemon.log_path(session_id);
    let text = read_log_text(daemon, session_id);
    let mut events = Vec::new();
    for (index, line) in text.lines().enumerate() {
        assert!(
            !line.trim().is_empty(),
            "event log {} has a blank line at line {}",
            path.display(),
            index + 1
        );
        let value = parse_json(line);
        assert_sanitized_value(&value, "engine_events.jsonl");
        assert!(
            value.is_object(),
            "event log {} line {} is not a JSON object: {line}",
            path.display(),
            index + 1
        );
        events.push(value);
    }
    events
}

fn assert_event_has_required_fields(event: &Value) {
    assert!(event.is_object(), "event must be a JSON object: {event}");
    assert!(
        event["event_seq"].is_u64(),
        "event_seq must be an unsigned integer: {event}"
    );
    assert!(
        event["ts_ms"].is_u64(),
        "ts_ms must be an unsigned integer: {event}"
    );
    assert!(
        event["event_type"].is_string(),
        "event_type must be a string: {event}"
    );
    assert!(
        event["payload"].is_object(),
        "payload must be an object: {event}"
    );
    let tags = event["tags"]
        .as_array()
        .unwrap_or_else(|| panic!("tags must be an array: {event}"));
    for tag in tags {
        assert!(tag.is_string(), "tags must contain only strings: {event}");
    }
}

fn assert_sanitized_value(value: &Value, context: &str) {
    match value {
        Value::Object(object) => {
            for forbidden in ["spawn_schedule", "hazards", "intent_schedule"] {
                assert!(
                    !object.contains_key(forbidden),
                    "{context}: leaked state key {forbidden}: {value}"
                );
            }
            if let Some(spawns) = object.get("active_spawns") {
                let spawns = spawns.as_array().unwrap_or_else(|| {
                    panic!("{context}: active_spawns must be an array: {value}")
                });
                for spawn in spawns {
                    let entry = spawn.as_object().unwrap_or_else(|| {
                        panic!("{context}: active_spawns item must be an object: {value}")
                    });
                    let mut keys: Vec<&str> = entry.keys().map(String::as_str).collect();
                    keys.sort_unstable();
                    assert_eq!(
                        keys,
                        vec!["pos", "turn"],
                        "{context}: active_spawns items must contain only turn and pos: {value}"
                    );
                }
            }
            for nested in object.values() {
                assert_sanitized_value(nested, context);
            }
        }
        Value::Array(items) => {
            for item in items {
                assert_sanitized_value(item, context);
            }
        }
        _ => {}
    }
}

fn assert_state_sanitized(state: &Value, context: &str) {
    assert!(state.is_object(), "{context}: state must be an object: {state}");
    for forbidden in ["spawn_schedule", "hazards", "intent_schedule"] {
        assert!(
            state.get(forbidden).is_none(),
            "{context}: state leaked {forbidden}: {state}"
        );
    }
    assert!(
        state.get("active_spawns").map(Value::is_array).unwrap_or(false),
        "{context}: active_spawns must be an array: {state}"
    );
    assert_sanitized_value(state, context);
}

fn assert_no_ansi(output: &CliOutput, context: &str) {
    assert!(
        !output.stdout.contains(ANSI_ESCAPE),
        "{context}: stdout contains an ANSI escape: {:?}",
        output.stdout
    );
    assert!(
        !output.stderr.contains(ANSI_ESCAPE),
        "{context}: stderr contains an ANSI escape: {:?}",
        output.stderr
    );
}

#[test]
fn sim_zero_side_effects() {
    let (daemon, _levels_dir) = start_behavior_daemon();
    let creds = create_session(daemon.base_url(), BEHAVIOR_LEVEL_ID, MODEL_NAME, 7);

    let before = status_json(&daemon, &creds);
    let before_state = before["state"].clone();
    let before_seq = before["event_seq"].as_u64().expect("initial event_seq");
    assert_eq!(before_seq, 0, "new session must start at event_seq 0");
    assert_eq!(before_state["status"], json!("PLAYING"));

    let mut anchors = Vec::new();
    for expected in 1..=3u64 {
        let output = itb(
            &daemon,
            &creds,
            &["sim", "mech_a", "--move", "2,1", "--attack", "2,2"],
        );
        assert_cli_ok(&output, "sim");
        assert!(
            output.stdout.contains("SIM"),
            "sim stdout must announce SIM: {}",
            output.describe()
        );
        assert!(
            output.stdout.contains("[event_seq="),
            "sim stdout must carry an anchor: {}",
            output.describe()
        );
        assert!(
            output.stdout.contains("WATER_KILL"),
            "sim stdout must mention predicted tags: {}",
            output.describe()
        );
        let anchor = last_anchor(&output.stdout, "sim stdout");
        assert_eq!(
            anchor,
            expected,
            "sim anchors must advance by one: {}",
            output.describe()
        );
        anchors.push(anchor);
    }

    let after = status_json(&daemon, &creds);
    assert_eq!(
        after["state"], before_state,
        "real state must be unchanged after three sims: {}",
        after["state"]
    );
    assert_eq!(
        after["event_seq"],
        json!(before_seq + 3),
        "event_seq must increase by exactly 3"
    );

    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 3, "expected 3 sim events, got: {events:?}");
    for (index, event) in events.iter().enumerate() {
        assert_event_has_required_fields(event);
        let seq = (index + 1) as u64;
        assert_eq!(event["event_seq"], json!(seq), "sim event seq: {event}");
        assert_eq!(event["event_type"], json!("sim"), "event type: {event}");
        assert_eq!(
            event["tags"],
            json!([]),
            "sim events must not carry top-level tags: {event}"
        );
        assert!(
            event.get("board_snapshot").is_none(),
            "sim events must not include board_snapshot: {event}"
        );
        assert_eq!(
            event["payload"]["unit_id"],
            json!("mech_a"),
            "sim payload: {event}"
        );
        assert_eq!(
            event["payload"]["move"],
            json!({"x": 2, "y": 1}),
            "sim payload move: {event}"
        );
        assert_eq!(
            event["payload"]["attack"],
            json!({"x": 2, "y": 2}),
            "sim payload attack: {event}"
        );
        assert_eq!(
            event["payload"]["diff"]["tags"],
            json!(["WATER_KILL"]),
            "sim predicted tags: {event}"
        );
        assert_eq!(
            event["event_seq"].as_u64(),
            Some(anchors[index]),
            "CLI anchor must match event seq: {event}"
        );
    }
}

#[test]
fn multi_session_isolation() {
    let (daemon, _levels_dir) = start_behavior_daemon();
    let base_url = daemon.base_url().to_string();
    let (session_a, session_b) = std::thread::scope(|scope| {
        let first = scope.spawn(|| create_session(&base_url, BEHAVIOR_LEVEL_ID, "e2e-model-a", 11));
        let second = scope.spawn(|| create_session(&base_url, BEHAVIOR_LEVEL_ID, "e2e-model-b", 22));
        (
            first.join().expect("join first session creation thread"),
            second.join().expect("join second session creation thread"),
        )
    });
    assert_ne!(
        session_a.session_id, session_b.session_id,
        "concurrently created sessions must get distinct ids"
    );

    let b_before = status_json(&daemon, &session_b);
    let b_state_before = b_before["state"].clone();
    let b_seq_before = b_before["event_seq"].clone();
    assert_eq!(b_seq_before, json!(0));

    let act = itb(
        &daemon,
        &session_a,
        &["act", "mech_a", "--move", "2,1", "--attack", "2,2"],
    );
    assert_cli_ok(&act, "session A act");
    assert_eq!(last_anchor(&act.stdout, "A act stdout"), 1);
    assert!(
        act.stdout.contains("WATER_KILL"),
        "act stdout must mention the triggered tag: {}",
        act.describe()
    );

    let end = itb(&daemon, &session_a, &["end"]);
    assert_cli_ok(&end, "session A end");
    assert_eq!(last_anchor(&end.stdout, "A end stdout"), 2);
    assert!(
        end.stdout.contains("WIN"),
        "session A end must report WIN: {}",
        end.describe()
    );
    assert!(
        end.stdout.contains("CLEAN_HANDS"),
        "session A end must mention CLEAN_HANDS: {}",
        end.describe()
    );

    let a_status = status_json(&daemon, &session_a);
    assert_eq!(
        a_status["state"]["status"],
        json!("WIN"),
        "session A must be WIN: {a_status}"
    );
    assert_eq!(a_status["event_seq"], json!(2));

    let b_after = status_json(&daemon, &session_b);
    assert_eq!(
        b_after["state"], b_state_before,
        "session B state must be untouched by A's actions"
    );
    assert_eq!(
        b_after["event_seq"], b_seq_before,
        "session B event_seq must be untouched by A's actions"
    );
    assert_eq!(b_after["event_seq"], json!(0));
    assert_eq!(b_after["state"]["status"], json!("PLAYING"));
    assert_eq!(b_after["state"]["illegal_commands"], json!(0));

    let b_log_path = daemon.log_path(&session_b.session_id);
    assert!(
        b_log_path.is_file(),
        "session B event log must exist at {}",
        b_log_path.display()
    );
    assert_eq!(
        read_log_text(&daemon, &session_b.session_id),
        "",
        "session B event log must be empty"
    );
    assert!(
        event_lines(&daemon, &session_b.session_id).is_empty(),
        "session B must have zero events"
    );

    let a_dir = daemon.session_dir(&session_a.session_id);
    let b_dir = daemon.session_dir(&session_b.session_id);
    assert_ne!(a_dir, b_dir, "sessions must use distinct data directories");
    assert!(
        a_dir.is_dir(),
        "session A directory missing: {}",
        a_dir.display()
    );
    assert!(
        b_dir.is_dir(),
        "session B directory missing: {}",
        b_dir.display()
    );
    let a_events = event_lines(&daemon, &session_a.session_id);
    assert_eq!(
        a_events.len(),
        2,
        "session A log should contain act and end: {a_events:?}"
    );
    assert_eq!(a_events[0]["event_type"], json!("act"));
    assert_eq!(a_events[1]["event_type"], json!("end"));
    assert_eq!(a_events[0]["event_seq"], json!(1));
    assert_eq!(a_events[1]["event_seq"], json!(2));
}

#[test]
fn circuit_breaker_five_illegal_moves() {
    let (daemon, _levels_dir) = start_behavior_daemon();
    let creds = create_session(daemon.base_url(), BEHAVIOR_LEVEL_ID, MODEL_NAME, 3);

    for attempt in 1..=5u32 {
        let output = itb(&daemon, &creds, &["act", "mech_a", "--move", "2,5"]);
        assert_cli_failed(&output, &format!("illegal move attempt {attempt}"));
        assert!(
            output.stderr.contains("Valid reachable tiles:"),
            "attempt {attempt}: stderr must list valid reachable tiles: {}",
            output.describe()
        );
        assert!(
            output.stderr.contains("(2,5) is out of move range"),
            "attempt {attempt}: stderr must explain the move range: {}",
            output.describe()
        );
        for coord in ["(2,1)", "(3,0)", "(0,1)"] {
            assert!(
                output.stderr.contains(coord),
                "attempt {attempt}: stderr must include reachable tile {coord}: {}",
                output.describe()
            );
        }
        assert_no_ansi(&output, &format!("illegal move attempt {attempt}"));
        if attempt == 5 {
            assert!(
                output.stderr.contains("CIRCUIT_BROKEN"),
                "fifth consecutive error must report CIRCUIT_BROKEN: {}",
                output.describe()
            );
        } else {
            assert!(
                !output.stderr.contains("CIRCUIT_BROKEN"),
                "attempt {attempt} must not break the circuit yet: {}",
                output.describe()
            );
        }
    }

    let status = status_json(&daemon, &creds);
    assert_eq!(
        status["state"]["status"],
        json!("CIRCUIT_BROKEN"),
        "status after five errors: {status}"
    );
    assert_eq!(status["state"]["illegal_commands"], json!(5));
    assert_eq!(status["event_seq"], json!(6));

    let post = itb(&daemon, &creds, &["act", "mech_a", "--move", "2,1"]);
    assert_cli_failed(&post, "post-terminal act");
    assert!(
        post.stderr.contains("CIRCUIT_BROKEN"),
        "post-terminal error must mention CIRCUIT_BROKEN: {}",
        post.describe()
    );
    assert!(
        post.stderr.contains("cannot accept further actions"),
        "post-terminal error must explain the session is terminal: {}",
        post.describe()
    );

    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(
        events.len(),
        6,
        "expected 5 error events plus 1 circuit_break: {events:?}"
    );
    let seqs: Vec<u64> = events
        .iter()
        .map(|event| {
            event["event_seq"]
                .as_u64()
                .unwrap_or_else(|| panic!("event_seq missing: {event}"))
        })
        .collect();
    assert_eq!(
        seqs,
        vec![1, 2, 3, 4, 5, 6],
        "event_seq must be contiguous from 1"
    );
    for (index, event) in events.iter().take(5).enumerate() {
        assert_event_has_required_fields(event);
        assert_eq!(
            event["event_type"],
            json!("error"),
            "event {} type: {event}",
            index + 1
        );
        assert_eq!(
            event["tags"],
            json!([]),
            "error event tags must be empty: {event}"
        );
        assert!(
            event.get("board_snapshot").is_none(),
            "error events must not have board_snapshot: {event}"
        );
        assert_eq!(
            event["payload"]["endpoint"],
            json!("act"),
            "error payload: {event}"
        );
        let message = event["payload"]["message"]
            .as_str()
            .unwrap_or_else(|| panic!("error payload message missing: {event}"));
        assert!(
            message.contains("out of move range"),
            "error message must explain the range: {event}"
        );
        assert!(
            message.contains("Valid reachable tiles:"),
            "error message must list reachable tiles: {event}"
        );
    }
    let breaker = &events[5];
    assert_event_has_required_fields(breaker);
    assert_eq!(breaker["event_type"], json!("circuit_break"));
    assert_eq!(breaker["tags"], json!([]));
    assert_eq!(breaker["payload"]["reason"], json!("consecutive_errors"));
    assert_eq!(breaker["payload"]["count"], json!(5));
    assert_eq!(
        breaker["board_snapshot"]["status"],
        json!("CIRCUIT_BROKEN"),
        "circuit_break snapshot must be CIRCUIT_BROKEN: {breaker}"
    );
    assert_eq!(
        breaker["board_snapshot"], status["state"],
        "circuit_break snapshot must match the final state"
    );

    let score = fetch_score(daemon.base_url(), &creds.session_id);
    assert_eq!(
        score["illegal_calls"],
        json!(5),
        "score illegal_calls: {score}"
    );
    assert_eq!(score["sim_calls"], json!(0), "score sim_calls: {score}");
    assert_eq!(score["win"], json!(false), "score win: {score}");
    assert_eq!(
        score["status"],
        json!("CIRCUIT_BROKEN"),
        "score status: {score}"
    );
    assert_eq!(score["event_seq"], json!(6), "score event_seq: {score}");
    assert_eq!(
        score["anchor"],
        json!("[event_seq=6]"),
        "score anchor: {score}"
    );
    assert_eq!(score["grid_hp"], json!(3), "score grid_hp: {score}");
    assert_eq!(score["mechs_alive"], json!(2), "score mechs_alive: {score}");
    assert_eq!(score["tags"], json!([]), "score tags: {score}");
    let breakdown = &score["score_breakdown"];
    let expected_total = breakdown["win_bonus"].as_i64().expect("win_bonus")
        + breakdown["grid_bonus"].as_i64().expect("grid_bonus")
        + breakdown["mech_bonus"].as_i64().expect("mech_bonus")
        + breakdown["tag_bonus"].as_i64().expect("tag_bonus")
        - breakdown["sim_penalty"].as_i64().expect("sim_penalty")
        - breakdown["illegal_penalty"]
            .as_i64()
            .expect("illegal_penalty");
    assert_eq!(
        score["total_score"],
        json!(expected_total.max(0)),
        "total_score must follow the formula: {score}"
    );
    assert_eq!(expected_total.max(0), 15);
    assert_eq!(
        score["score_breakdown"],
        json!({
            "win_bonus": 0,
            "grid_bonus": 30,
            "mech_bonus": 10,
            "tag_bonus": 0,
            "sim_penalty": 0,
            "illegal_penalty": 25,
        }),
        "score breakdown: {score}"
    );
}

#[test]
fn circuit_breaker_six_sims() {
    let (daemon, _levels_dir) = start_behavior_daemon();
    let creds = create_session(daemon.base_url(), BEHAVIOR_LEVEL_ID, MODEL_NAME, 4);

    for expected in 1..=5u64 {
        let output = itb(
            &daemon,
            &creds,
            &["sim", "mech_a", "--move", "2,1", "--attack", "2,2"],
        );
        assert_cli_ok(&output, &format!("sim {expected}"));
        assert!(
            output.stdout.contains("SIM"),
            "sim {expected} stdout must announce SIM: {}",
            output.describe()
        );
        assert_eq!(
            last_anchor(&output.stdout, "sim stdout"),
            expected,
            "sim anchors must advance by one: {}",
            output.describe()
        );
    }

    let sixth = itb(
        &daemon,
        &creds,
        &["sim", "mech_a", "--move", "2,1", "--attack", "2,2"],
    );
    assert_cli_failed(&sixth, "sixth sim");
    assert!(
        sixth.stderr.to_lowercase().contains("limit"),
        "sixth sim stderr must mention the sim limit: {}",
        sixth.describe()
    );
    assert!(
        sixth.stderr.contains("CIRCUIT_BROKEN"),
        "sixth sim stderr must report CIRCUIT_BROKEN: {}",
        sixth.describe()
    );
    assert!(
        sixth.stderr.contains("sim limit reached"),
        "sixth sim stderr must carry the explicit limit message: {}",
        sixth.describe()
    );
    assert!(
        sixth.stderr.contains("[event_seq=7]"),
        "sixth sim stderr must carry the final anchor: {}",
        sixth.describe()
    );
    assert_no_ansi(&sixth, "sixth sim");

    let status = status_json(&daemon, &creds);
    let state = &status["state"];
    assert_eq!(
        state["status"],
        json!("CIRCUIT_BROKEN"),
        "status after sixth sim: {status}"
    );
    assert_eq!(status["event_seq"], json!(7));
    assert_eq!(
        state["illegal_commands"],
        json!(1),
        "one illegal sim call must be recorded: {status}"
    );
    assert_eq!(
        state["grid_hp"],
        json!(3),
        "grid_hp must be unchanged: {status}"
    );
    assert_eq!(state["turn"], json!(1), "turn must be unchanged: {status}");
    assert_eq!(state["tags"], json!([]), "tags must be unchanged: {status}");
    let units = state["units"]
        .as_array()
        .unwrap_or_else(|| panic!("state units missing: {status}"));
    assert_eq!(units.len(), 3, "unit set must be unchanged: {units:?}");
    let mech_a = units
        .iter()
        .find(|unit| unit["id"] == json!("mech_a"))
        .unwrap_or_else(|| panic!("mech_a missing: {units:?}"));
    assert_eq!(
        mech_a["pos"],
        json!({"x": 2, "y": 0}),
        "mech_a must stay at its start tile: {mech_a}"
    );
    assert_eq!(
        mech_a["acted"],
        json!(false),
        "mech_a must not be marked acted: {mech_a}"
    );
    assert_eq!(mech_a["hp"], json!(3));
    let mech_b = units
        .iter()
        .find(|unit| unit["id"] == json!("mech_b"))
        .unwrap_or_else(|| panic!("mech_b missing: {units:?}"));
    assert_eq!(
        mech_b["pos"],
        json!({"x": 5, "y": 5}),
        "mech_b must stay at its start tile: {mech_b}"
    );
    let bug_1 = units
        .iter()
        .find(|unit| unit["id"] == json!("bug_1"))
        .unwrap_or_else(|| panic!("bug_1 missing: {units:?}"));
    assert_eq!(
        bug_1["pos"],
        json!({"x": 2, "y": 2}),
        "bug_1 must stay at its start tile: {bug_1}"
    );
    assert_eq!(bug_1["hp"], json!(3), "bug_1 must keep full hp: {bug_1}");

    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(
        events.len(),
        7,
        "expected 5 sim + 1 error + 1 circuit_break: {events:?}"
    );
    let seqs: Vec<u64> = events
        .iter()
        .map(|event| {
            event["event_seq"]
                .as_u64()
                .unwrap_or_else(|| panic!("event_seq missing: {event}"))
        })
        .collect();
    assert_eq!(
        seqs,
        vec![1, 2, 3, 4, 5, 6, 7],
        "event_seq must be contiguous from 1"
    );
    for (index, event) in events.iter().take(5).enumerate() {
        assert_event_has_required_fields(event);
        assert_eq!(
            event["event_type"],
            json!("sim"),
            "event {}: {event}",
            index + 1
        );
        assert_eq!(event["tags"], json!([]), "sim tags must be empty: {event}");
        assert!(
            event.get("board_snapshot").is_none(),
            "sim events must not have board_snapshot: {event}"
        );
        assert_eq!(
            event["payload"]["diff"]["tags"],
            json!(["WATER_KILL"]),
            "sim predicted tags: {event}"
        );
    }
    let error = &events[5];
    assert_event_has_required_fields(error);
    assert_eq!(error["event_type"], json!("error"));
    assert_eq!(error["tags"], json!([]));
    assert!(
        error.get("board_snapshot").is_none(),
        "error event must not have board_snapshot: {error}"
    );
    assert_eq!(error["payload"]["endpoint"], json!("sim"));
    let message = error["payload"]["message"]
        .as_str()
        .unwrap_or_else(|| panic!("error payload message missing: {error}"));
    assert!(
        message.to_lowercase().contains("limit"),
        "error message must mention the limit: {error}"
    );
    assert!(
        message.contains("at most 5 sim calls per turn"),
        "error message must state the sim limit: {error}"
    );
    let breaker = &events[6];
    assert_event_has_required_fields(breaker);
    assert_eq!(breaker["event_type"], json!("circuit_break"));
    assert_eq!(breaker["tags"], json!([]));
    assert_eq!(breaker["payload"]["reason"], json!("sim_limit"));
    assert_eq!(
        breaker["board_snapshot"]["status"],
        json!("CIRCUIT_BROKEN"),
        "breaker snapshot: {breaker}"
    );
    assert_eq!(
        breaker["board_snapshot"], status["state"],
        "breaker snapshot must match the final state"
    );

    let score = fetch_score(daemon.base_url(), &creds.session_id);
    assert_eq!(score["session_id"], json!(creds.session_id));
    assert_eq!(
        score["status"],
        json!("CIRCUIT_BROKEN"),
        "score status: {score}"
    );
    assert_eq!(score["win"], json!(false), "score win: {score}");
    assert_eq!(score["sim_calls"], json!(5), "score sim_calls: {score}");
    assert_eq!(
        score["illegal_calls"],
        json!(1),
        "score illegal_calls: {score}"
    );
    assert_eq!(score["grid_hp"], json!(3));
    assert_eq!(score["mechs_alive"], json!(2));
    assert_eq!(score["enemies_alive"], json!(1));
    assert_eq!(score["tags"], json!([]));
    assert_eq!(score["turns_used"], json!(1));
    assert_eq!(score["max_turns"], json!(1));
    assert_eq!(score["event_seq"], json!(7));
    assert_eq!(score["anchor"], json!("[event_seq=7]"));
    assert_eq!(score["total_score"], json!(25), "total_score: {score}");
    assert_eq!(
        score["score_breakdown"],
        json!({
            "win_bonus": 0,
            "grid_bonus": 30,
            "mech_bonus": 10,
            "tag_bonus": 0,
            "sim_penalty": 10,
            "illegal_penalty": 5,
        }),
        "score breakdown: {score}"
    );
}

#[test]
fn error_guidance_lists_valid_tiles() {
    let (daemon, _levels_dir) = start_behavior_daemon();
    let creds = create_session(daemon.base_url(), BEHAVIOR_LEVEL_ID, MODEL_NAME, 5);

    let reachable_list =
        "(0,0), (0,1), (1,0), (1,1), (2,1), (3,0), (3,1), (3,2), (4,0), (4,1), (5,0)";
    let move_error = itb(&daemon, &creds, &["act", "mech_a", "--move", "2,5"]);
    assert_cli_failed(&move_error, "out-of-range move");
    assert_no_ansi(&move_error, "out-of-range move");
    assert!(
        move_error.stderr.contains("out of move range"),
        "stderr must explain the move range: {}",
        move_error.describe()
    );
    assert!(
        move_error.stderr.contains("Valid reachable tiles:"),
        "stderr must list valid reachable tiles: {}",
        move_error.describe()
    );
    assert!(
        move_error
            .stderr
            .contains(&format!("Valid reachable tiles: {reachable_list}")),
        "stderr must list the concrete reachable tiles: {}",
        move_error.describe()
    );
    for coord in ["(2,1)", "(3,0)", "(0,1)"] {
        assert!(
            move_error.stderr.contains(coord),
            "stderr must include reachable tile {coord}: {}",
            move_error.describe()
        );
    }

    let attack_error = itb(&daemon, &creds, &["act", "mech_a", "--attack", "9,9"]);
    assert_cli_failed(&attack_error, "out-of-range attack");
    assert_no_ansi(&attack_error, "out-of-range attack");
    assert!(
        attack_error.stderr.contains("Valid attack tiles:"),
        "stderr must list valid attack tiles: {}",
        attack_error.describe()
    );
    assert!(
        attack_error
            .stderr
            .contains("Valid attack tiles: (1,0), (2,1), (3,0)"),
        "stderr must list the concrete adjacent attack tiles: {}",
        attack_error.describe()
    );
    for coord in ["(1,0)", "(2,1)", "(3,0)"] {
        assert!(
            attack_error.stderr.contains(coord),
            "stderr must include attack tile {coord}: {}",
            attack_error.describe()
        );
    }

    let bounds_error = itb(&daemon, &creds, &["act", "mech_a", "--move", "9,9"]);
    assert_cli_failed(&bounds_error, "out-of-bounds move");
    assert_no_ansi(&bounds_error, "out-of-bounds move");
    assert!(
        bounds_error.stderr.contains("outside the board"),
        "stderr must explain the out-of-bounds move: {}",
        bounds_error.describe()
    );
    assert!(
        bounds_error
            .stderr
            .contains(&format!("Valid reachable tiles: {reachable_list}")),
        "out-of-bounds stderr must still list the concrete reachable tiles: {}",
        bounds_error.describe()
    );

    let status = status_json(&daemon, &creds);
    assert_eq!(
        status["state"]["status"],
        json!("PLAYING"),
        "three errors must stay below the breaker: {status}"
    );
    assert_eq!(status["event_seq"], json!(3));
    assert_eq!(status["state"]["illegal_commands"], json!(3));
}

#[test]
fn log_integrity_anchors_and_score() {
    let (daemon, _levels_dir) = start_behavior_daemon();
    let creds = create_session(daemon.base_url(), BEHAVIOR_LEVEL_ID, MODEL_NAME, 42);

    let initial = status_json(&daemon, &creds);
    assert_eq!(initial["event_seq"], json!(0));
    assert_eq!(initial["state"]["status"], json!("PLAYING"));

    let act = itb(
        &daemon,
        &creds,
        &["act", "mech_a", "--move", "2,1", "--attack", "2,2"],
    );
    assert_cli_ok(&act, "act");
    assert!(
        act.stdout.contains("WATER_KILL"),
        "act stdout must mention WATER_KILL: {}",
        act.describe()
    );
    let act_anchor = last_anchor(&act.stdout, "act stdout");

    let end = itb(&daemon, &creds, &["end"]);
    assert_cli_ok(&end, "end");
    assert!(
        end.stdout.contains("WIN"),
        "end stdout must report WIN: {}",
        end.describe()
    );
    assert!(
        end.stdout.contains("CLEAN_HANDS"),
        "end stdout must mention CLEAN_HANDS: {}",
        end.describe()
    );
    let end_anchor = last_anchor(&end.stdout, "end stdout");

    let log_path = daemon.log_path(&creds.session_id);
    let log_text = read_log_text(&daemon, &creds.session_id);
    assert!(
        log_text.ends_with('\n'),
        "event log must be newline terminated: {}",
        log_path.display()
    );
    let raw_lines: Vec<&str> = log_text.lines().collect();
    assert_eq!(
        raw_lines.len(),
        2,
        "expected exactly two event lines: {log_text}"
    );
    let mut events = Vec::new();
    for (index, line) in raw_lines.iter().enumerate() {
        let value: Value = serde_json::from_str(line).unwrap_or_else(|error| {
            panic!(
                "event log line {} is not valid JSON: {error}\nline: {line}",
                index + 1
            )
        });
        assert_sanitized_value(&value, "event log line");
        events.push(value);
    }
    for (index, event) in events.iter().enumerate() {
        assert_event_has_required_fields(event);
        assert_eq!(
            event["event_seq"],
            json!((index + 1) as u64),
            "event_seq must be contiguous from 1: {event}"
        );
    }
    assert_eq!(events[0]["event_type"], json!("act"));
    assert_eq!(events[1]["event_type"], json!("end"));
    assert!(
        events[0]["board_snapshot"].is_object(),
        "act event must include board_snapshot: {}",
        events[0]
    );
    assert!(
        events[1]["board_snapshot"].is_object(),
        "end event must include board_snapshot: {}",
        events[1]
    );
    assert_eq!(act_anchor, 1);
    assert_eq!(end_anchor, 2);
    for (expected_type, anchor) in [("act", act_anchor), ("end", end_anchor)] {
        let line = events
            .iter()
            .find(|event| event["event_seq"] == json!(anchor))
            .unwrap_or_else(|| {
                panic!("no event line with event_seq {anchor} for the {expected_type} anchor: {events:?}")
            });
        assert_eq!(
            line["event_type"],
            json!(expected_type),
            "anchor {anchor} must point at a {expected_type} event: {line}"
        );
        assert_eq!(
            line["event_seq"].as_u64(),
            Some(anchor),
            "anchor must equal event_seq: {line}"
        );
    }
    let act_tags = events[0]["tags"]
        .as_array()
        .unwrap_or_else(|| panic!("act tags missing: {}", events[0]));
    assert!(
        !act_tags.is_empty(),
        "act must trigger at least one tag: {}",
        events[0]
    );
    assert!(
        act_tags.iter().all(Value::is_string),
        "act tags must be strings: {}",
        events[0]
    );
    let end_tags = events[1]["tags"]
        .as_array()
        .unwrap_or_else(|| panic!("end tags missing: {}", events[1]));
    assert!(
        !end_tags.is_empty(),
        "end must trigger at least one tag: {}",
        events[1]
    );
    assert!(
        end_tags.iter().all(Value::is_string),
        "end tags must be strings: {}",
        events[1]
    );
    assert_eq!(events[0]["tags"], json!(["WATER_KILL"]));
    assert_eq!(events[1]["tags"], json!(["CLEAN_HANDS"]));
    assert_eq!(events[0]["payload"]["new_tags"], json!(["WATER_KILL"]));
    assert_eq!(events[1]["payload"]["new_tags"], json!(["CLEAN_HANDS"]));

    let final_status = status_json(&daemon, &creds);
    assert_eq!(final_status["event_seq"], json!(2));
    assert_eq!(final_status["state"]["status"], json!("WIN"));
    assert_eq!(
        events[1]["board_snapshot"], final_status["state"],
        "end board_snapshot must match the final state"
    );

    let score = fetch_score(daemon.base_url(), &creds.session_id);
    assert_eq!(score["session_id"], json!(creds.session_id));
    assert_eq!(score["level_id"], json!(BEHAVIOR_LEVEL_ID));
    assert_eq!(score["model_name"], json!(MODEL_NAME));
    assert_eq!(score["seed"], json!(42));
    assert_eq!(score["status"], json!("WIN"), "score status: {score}");
    assert_eq!(score["win"], json!(true), "score win: {score}");
    assert_eq!(score["grid_hp"], json!(3));
    assert_eq!(score["grid_hp_max"], json!(3));
    let building_tiles = final_status["state"]["terrain"]
        .as_array()
        .unwrap_or_else(|| panic!("terrain missing: {final_status}"))
        .iter()
        .flat_map(|column| {
            column
                .as_array()
                .unwrap_or_else(|| panic!("terrain column missing: {final_status}"))
                .iter()
        })
        .filter(|tile| *tile == &json!("building"))
        .count();
    assert_eq!(
        building_tiles, 1,
        "posted state must contain exactly one Building tile"
    );
    assert_eq!(
        score["buildings_remaining"],
        json!(building_tiles),
        "buildings_remaining must match the posted terrain: {score}"
    );
    assert_eq!(score["buildings_total"], json!(building_tiles));
    assert_eq!(score["mechs_alive"], json!(2));
    assert_eq!(score["mechs_total"], json!(2));
    assert_eq!(score["enemies_alive"], json!(0));

    let event_tag_union: BTreeSet<String> = events
        .iter()
        .filter(|event| event["event_type"] == json!("act") || event["event_type"] == json!("end"))
        .flat_map(|event| {
            event["tags"]
                .as_array()
                .unwrap_or_else(|| panic!("tags missing: {event}"))
                .iter()
                .map(|tag| {
                    tag.as_str()
                        .unwrap_or_else(|| panic!("tag must be a string: {event}"))
                        .to_string()
                })
                .collect::<Vec<String>>()
        })
        .collect();
    let expected_tags: BTreeSet<String> = ["WATER_KILL", "CLEAN_HANDS"]
        .iter()
        .map(|tag| tag.to_string())
        .collect();
    assert_eq!(
        event_tag_union, expected_tags,
        "act/end tags must union to WATER_KILL and CLEAN_HANDS"
    );
    assert_eq!(
        score["tags"],
        json!(["WATER_KILL", "CLEAN_HANDS"]),
        "score tags must match the event tag union in enum order: {score}"
    );
    let score_tags: BTreeSet<String> = score["tags"]
        .as_array()
        .unwrap_or_else(|| panic!("score tags missing: {score}"))
        .iter()
        .map(|tag| {
            tag.as_str()
                .unwrap_or_else(|| panic!("score tag must be a string: {score}"))
                .to_string()
        })
        .collect();
    assert_eq!(
        score_tags, event_tag_union,
        "score tags must equal the union of act/end event tags"
    );

    let error_events = events
        .iter()
        .filter(|event| event["event_type"] == json!("error"))
        .count();
    let sim_events = events
        .iter()
        .filter(|event| event["event_type"] == json!("sim"))
        .count();
    assert_eq!(
        score["illegal_calls"],
        json!(error_events),
        "score illegal_calls must equal the error event count: {score}"
    );
    assert_eq!(score["illegal_calls"], json!(0));
    assert_eq!(
        score["sim_calls"],
        json!(sim_events),
        "score sim_calls must equal the sim event count: {score}"
    );
    assert_eq!(score["sim_calls"], json!(0));
    assert_eq!(score["turns_used"], json!(1));
    assert_eq!(score["max_turns"], json!(1));
    let last_event_seq = events
        .last()
        .and_then(|event| event["event_seq"].as_u64())
        .unwrap_or_else(|| panic!("last event_seq missing: {events:?}"));
    assert_eq!(last_event_seq, 2);
    assert_eq!(
        score["event_seq"],
        json!(last_event_seq),
        "score event_seq must equal the last event seq: {score}"
    );
    assert_eq!(
        score["anchor"],
        json!(format!("[event_seq={last_event_seq}]")),
        "score anchor must match the last event seq: {score}"
    );

    let win_bonus = if score["win"] == json!(true) {
        100i64
    } else {
        0
    };
    let grid_hp = score["grid_hp"]
        .as_i64()
        .unwrap_or_else(|| panic!("grid_hp missing: {score}"));
    let mechs_alive = score["mechs_alive"]
        .as_i64()
        .unwrap_or_else(|| panic!("mechs_alive missing: {score}"));
    let tag_count = score["tags"]
        .as_array()
        .unwrap_or_else(|| panic!("tags missing: {score}"))
        .len() as i64;
    let sim_calls = score["sim_calls"]
        .as_i64()
        .unwrap_or_else(|| panic!("sim_calls missing: {score}"));
    let illegal_calls = score["illegal_calls"]
        .as_i64()
        .unwrap_or_else(|| panic!("illegal_calls missing: {score}"));
    let expected_total = (win_bonus + grid_hp * 10 + mechs_alive * 5 + tag_count * 15
        - sim_calls * 2
        - illegal_calls * 5)
        .max(0);
    assert_eq!(expected_total, 170, "score formula must yield 170");
    assert_eq!(
        score["total_score"],
        json!(expected_total),
        "total_score must match the formula: {score}"
    );
    assert_eq!(
        score["score_breakdown"],
        json!({
            "win_bonus": 100,
            "grid_bonus": 30,
            "mech_bonus": 10,
            "tag_bonus": 30,
            "sim_penalty": 0,
            "illegal_penalty": 0,
        }),
        "score breakdown: {score}"
    );
}

#[test]
fn undo_after_move_only_restores_origin_and_allows_win() {
    let (daemon, _levels_dir) = start_behavior_daemon();
    let creds = create_session(daemon.base_url(), BEHAVIOR_LEVEL_ID, MODEL_NAME, 13);

    let initial = status_json(&daemon, &creds);
    assert_eq!(initial["event_seq"], json!(0));
    let initial_unit = find_unit(&initial["state"], "mech_a");
    assert_eq!(initial_unit["pos"], json!({"x": 2, "y": 0}));
    assert_eq!(initial_unit["moved"], json!(false));

    let act = itb(&daemon, &creds, &["act", "mech_a", "--move", "2,1", "--json"]);
    assert_cli_ok(&act, "move-only act");
    let acted = parse_json(&act.stdout);
    assert_sanitized_value(&acted, "act --json response");
    assert_state_sanitized(&acted["state"], "act response state");
    assert_eq!(acted["ok"], json!(true));
    assert_eq!(acted["event_seq"], json!(1));
    assert_eq!(acted["text"].as_str().map(|text| text.contains("ACT:")), Some(true));
    let moved_unit = find_unit(&acted["state"], "mech_a");
    assert_eq!(moved_unit["pos"], json!({"x": 2, "y": 1}));
    assert_eq!(moved_unit["moved"], json!(true));
    assert_eq!(moved_unit["acted"], json!(false));
    assert_eq!(moved_unit["move_origin"], json!({"x": 2, "y": 0}));

    let undo = itb(&daemon, &creds, &["undo", "mech_a"]);
    assert_cli_ok(&undo, "undo");
    assert_no_ansi(&undo, "undo");
    assert!(
        undo.stdout.contains("UNDO"),
        "undo stdout must announce UNDO: {}",
        undo.describe()
    );
    assert!(
        undo.stdout.contains("mech_a"),
        "undo stdout must name the moved unit: {}",
        undo.describe()
    );
    let undone = status_json(&daemon, &creds);
    assert_eq!(undone["event_seq"], json!(2));
    let restored = find_unit(&undone["state"], "mech_a");
    assert_eq!(restored["pos"], json!({"x": 2, "y": 0}));
    assert_eq!(restored["moved"], json!(false));
    assert_eq!(restored["acted"], json!(false));
    assert_eq!(restored["move_origin"], Value::Null);

    let winning_act = itb(
        &daemon,
        &creds,
        &["act", "mech_a", "--move", "2,1", "--attack", "2,2"],
    );
    assert_cli_ok(&winning_act, "post-undo act");
    assert_eq!(last_anchor(&winning_act.stdout, "post-undo act stdout"), 3);
    assert!(
        winning_act.stdout.contains("WATER_KILL"),
        "post-undo act must trigger WATER_KILL: {}",
        winning_act.describe()
    );
    let winning_end = itb(&daemon, &creds, &["end"]);
    assert_cli_ok(&winning_end, "post-undo end");
    assert_eq!(last_anchor(&winning_end.stdout, "post-undo end stdout"), 4);
    assert!(
        winning_end.stdout.contains("WIN"),
        "post-undo end must win: {}",
        winning_end.describe()
    );
    let finished = status_json(&daemon, &creds);
    assert_eq!(finished["event_seq"], json!(4));
    assert_eq!(finished["state"]["status"], json!("WIN"));
}

const BEHAVIOR_LEVEL_ID: &str = "e2e_behavior";

fn behavior_level_json() -> Value {
    json!({
        "id": BEHAVIOR_LEVEL_ID,
        "name": "E2E Behavior",
        "max_turns": 1,
        "grid_hp": 3,
        "terrain": ["......", "......", ".B....", "..W...", "......", "......"],
        "mech_a": {"x": 2, "y": 0},
        "mech_b": {"x": 5, "y": 5},
        "enemies": [{
            "id": "bug_1",
            "hp": 3,
            "pos": {"x": 2, "y": 2},
            "intents": [{"order": 1, "kind": "melee", "damage": 1, "dir": "west"}]
        }]
    })
}

fn start_behavior_daemon() -> (Daemon, TempDir) {
    let levels_dir = tempfile::tempdir().expect("create behavior levels temp dir");
    write_level_file(
        levels_dir.path(),
        "e2e_behavior.json",
        &behavior_level_json().to_string(),
    );
    (Daemon::start_with_levels(Some(levels_dir.path())), levels_dir)
}

const DEPLOY_LEVEL_ID: &str = "e2e_deploy";

fn write_deploy_level(dir: &Path) {
    let level = json!({
        "id": DEPLOY_LEVEL_ID,
        "name": "E2E Deploy",
        "max_turns": 2,
        "grid_hp": 3,
        "terrain": ["......", "......", "......", "......", "......", "......"],
        "mech_a": {"x": 4, "y": 4},
        "mech_b": {"x": 5, "y": 5},
        "deploy_zone": [{"x": 0, "y": 0}, {"x": 1, "y": 0}, {"x": 2, "y": 0}],
        "enemies": [{
            "id": "bug_ai",
            "hp": 2,
            "pos": {"x": 3, "y": 3},
            "enemy_kind": "melee_bug",
            "base_damage": 1,
            "move_range": 0
        }]
    });
    let path = dir.join("e2e_deploy.json");
    std::fs::write(&path, level.to_string()).expect("write deploy level");
}

fn find_unit<'a>(state: &'a Value, unit_id: &str) -> &'a Value {
    state["units"]
        .as_array()
        .unwrap_or_else(|| panic!("state units missing: {state}"))
        .iter()
        .find(|unit| unit["id"] == json!(unit_id))
        .unwrap_or_else(|| panic!("unit {unit_id} missing: {state}"))
}

#[test]
fn deploy_local_errors_stay_local_and_non_deploy_phase_is_rejected_by_daemon() {
    let (daemon, _levels_dir) = start_behavior_daemon();
    let creds = create_session(daemon.base_url(), BEHAVIOR_LEVEL_ID, MODEL_NAME, 29);

    let initial = status_json(&daemon, &creds);
    assert_eq!(initial["event_seq"], json!(0));
    assert_eq!(initial["state"]["phase"], json!("COMBAT"));

    for (args, expected) in [
        (
            vec!["deploy", "--pos", "mech_a=0,0", "--pos", "mech_a=1,0"],
            "duplicate --pos for unit id \"mech_a\"",
        ),
        (
            vec!["deploy", "--pos", "mech_a=0,0", "--pos", "mech_b=1,0", "--pos", "bad"],
            "expected \"UNIT_ID=X,Y\"",
        ),
        (
            vec!["deploy", "--pos", "mech_a=0,0", "--pos", "mech_b=nope"],
            "invalid coordinate",
        ),
    ] {
        let output = itb(&daemon, &creds, &args);
        assert_cli_failed(&output, "malformed deploy placement");
        assert!(
            output.stderr.contains("Error: invalid --pos")
                || output.stderr.contains("Error: duplicate --pos"),
            "deploy placement errors must be CLI errors: {}",
            output.describe()
        );
        assert!(
            output.stderr.contains(expected),
            "deploy placement error must explain {expected:?}: {}",
            output.describe()
        );
    }
    let untouched = status_json(&daemon, &creds);
    assert_eq!(
        untouched["event_seq"],
        json!(0),
        "local errors must not call the daemon"
    );
    assert_eq!(untouched["state"]["illegal_commands"], json!(0));
    assert!(
        event_lines(&daemon, &creds.session_id).is_empty(),
        "local placement errors must not write daemon events"
    );
    assert_eq!(
        read_log_text(&daemon, &creds.session_id),
        "",
        "event log must stay empty after local placement errors"
    );

    let deploy = itb(
        &daemon,
        &creds,
        &["deploy", "--pos", "mech_a=0,0", "--pos", "mech_b=1,0"],
    );
    assert_cli_failed(&deploy, "deploy on a combat level");
    assert_no_ansi(&deploy, "deploy on a combat level");
    assert!(
        deploy.stderr.starts_with("Error: "),
        "daemon deployment error must be rendered with the Error prefix: {}",
        deploy.describe()
    );
    assert!(
        deploy.stderr.contains("not in the deploying phase"),
        "daemon must adjudicate deploy outside the deploying phase: {}",
        deploy.describe()
    );
    assert!(
        deploy.stderr.contains("[event_seq=1]"),
        "daemon deployment error must carry an anchor: {}",
        deploy.describe()
    );
    let after = status_json(&daemon, &creds);
    assert_eq!(after["event_seq"], json!(1));
    assert_eq!(after["state"]["illegal_commands"], json!(1));
    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 1, "expected one error event: {events:?}");
    assert_event_has_required_fields(&events[0]);
    assert_eq!(events[0]["event_type"], json!("error"));
    assert_eq!(events[0]["payload"]["endpoint"], json!("deploy"));
}

#[test]
fn deploy_places_mechs_and_local_placement_errors_never_reach_daemon() {
    let levels_dir = tempfile::tempdir().expect("create levels temp dir");
    write_deploy_level(levels_dir.path());
    let daemon = Daemon::start_with_levels(Some(levels_dir.path()));
    let creds = create_session(daemon.base_url(), DEPLOY_LEVEL_ID, MODEL_NAME, 23);

    let initial = status_json(&daemon, &creds);
    assert_eq!(initial["event_seq"], json!(0));
    assert_eq!(initial["state"]["phase"], json!("DEPLOYING"));
    assert_eq!(initial["state"]["turn"], json!(0));
    assert_eq!(
        find_unit(&initial["state"], "mech_a")["pos"],
        json!({"x": 4, "y": 4})
    );

    for (args, expected) in [
        (
            vec!["deploy", "--pos", "mech_a=0,0", "--pos", "mech_a=1,0"],
            "duplicate --pos for unit id \"mech_a\"",
        ),
        (
            vec!["deploy", "--pos", "mech_a=0,0", "--pos", "mech_b=1,0", "--pos", "bad"],
            "expected \"UNIT_ID=X,Y\"",
        ),
        (
            vec!["deploy", "--pos", "mech_a=0,0", "--pos", "mech_b=nope"],
            "invalid coordinate",
        ),
    ] {
        let output = itb(&daemon, &creds, &args);
        assert_cli_failed(&output, "malformed deploy placement");
        assert!(
            output.stderr.contains("Error: invalid --pos") || output.stderr.contains("Error: duplicate --pos"),
            "deploy placement errors must be CLI errors: {}",
            output.describe()
        );
        assert!(
            output.stderr.contains(expected),
            "deploy placement error must explain {expected:?}: {}",
            output.describe()
        );
    }
    let untouched = status_json(&daemon, &creds);
    assert_eq!(untouched["event_seq"], json!(0), "local errors must not call the daemon");
    assert_eq!(untouched["state"]["phase"], json!("DEPLOYING"));
    assert_eq!(untouched["state"]["illegal_commands"], json!(0));
    assert!(
        event_lines(&daemon, &creds.session_id).is_empty(),
        "local placement errors must not write daemon events"
    );
    assert_eq!(
        read_log_text(&daemon, &creds.session_id),
        "",
        "event log must stay empty after local placement errors"
    );

    let deploy = itb(
        &daemon,
        &creds,
        &[
            "deploy",
            "--pos",
            "mech_b=1,0",
            "--pos",
            "mech_a=0,0",
            "--thought",
            "form up",
            "--json",
        ],
    );
    assert_cli_ok(&deploy, "deploy");
    assert_no_ansi(&deploy, "deploy");
    assert!(
        deploy.stdout.trim_start().starts_with('{') && deploy.stdout.trim_end().ends_with('}'),
        "--json must pass through the daemon JSON body: {}",
        deploy.describe()
    );
    let deployed = parse_json(&deploy.stdout);
    assert_sanitized_value(&deployed, "deploy --json response");
    assert_state_sanitized(&deployed["state"], "deploy response state");
    assert_eq!(deployed["ok"], json!(true));
    assert_eq!(deployed["event_seq"], json!(1));
    assert_eq!(deployed["state"]["phase"], json!("COMBAT"));
    assert_eq!(deployed["state"]["turn"], json!(1));
    assert_eq!(
        find_unit(&deployed["state"], "mech_a")["pos"],
        json!({"x": 0, "y": 0})
    );
    assert_eq!(
        find_unit(&deployed["state"], "mech_b")["pos"],
        json!({"x": 1, "y": 0})
    );
    assert_eq!(deployed["state"]["status"], json!("PLAYING"));
    let opening = &deployed["opening"];
    assert_eq!(opening["version"], json!(1));
    assert_eq!(opening["final_status"], json!("PLAYING"));
    let initial_enemies = opening["initial_enemies"]
        .as_array()
        .unwrap_or_else(|| panic!("opening initial_enemies missing: {deployed}"));
    assert_eq!(initial_enemies.len(), 1);
    assert_eq!(initial_enemies[0]["unit_id"], json!("bug_ai"));
    let opening_placements = opening["placements"]
        .as_array()
        .unwrap_or_else(|| panic!("opening placements missing: {deployed}"));
    assert_eq!(opening_placements.len(), 2);
    assert_eq!(opening_placements[0]["unit_id"], json!("mech_a"));
    assert_eq!(opening_placements[0]["pos"], json!({"x": 0, "y": 0}));
    assert_eq!(opening_placements[1]["unit_id"], json!("mech_b"));
    assert_eq!(opening_placements[1]["pos"], json!({"x": 1, "y": 0}));
    let before_opening = &opening["state_before_opening"];
    assert_state_sanitized(before_opening, "opening state_before_opening");
    assert_eq!(before_opening["phase"], json!("COMBAT"));
    assert_eq!(before_opening["turn"], json!(1));
    assert_eq!(before_opening["status"], json!("PLAYING"));
    let after_opening = &opening["state_after_opening"];
    assert_state_sanitized(after_opening, "opening state_after_opening");
    assert_eq!(after_opening["phase"], json!("COMBAT"));
    assert_eq!(after_opening["turn"], json!(1));
    assert_eq!(after_opening["status"], json!("PLAYING"));
    let steps = opening["steps"]
        .as_array()
        .unwrap_or_else(|| panic!("opening steps missing: {deployed}"));
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0]["actor_id"], json!("bug_ai"));
    assert_eq!(steps[0]["result"], json!("resolved"));
    assert!(steps[0].get("skip_reason").is_none());
    assert!(steps[0]["intent"].is_object(), "resolved step intent: {deployed}");
    assert!(steps[0]["diff"].is_object(), "resolved step diff: {deployed}");
    assert_state_sanitized(&steps[0]["state_after"], "opening step state_after");
    assert_eq!(steps[0]["state_after"]["turn"], json!(1));
    let deploy_text = deployed["text"]
        .as_str()
        .unwrap_or_else(|| panic!("deploy response missing text: {deployed}"));
    assert!(deploy_text.contains("DEPLOY"), "deploy text: {deploy_text}");
    assert!(deploy_text.contains("OPENING:"), "deploy text: {deploy_text}");
    assert!(
        deploy_text.contains("OPENING_STEP: bug_ai resolved"),
        "deploy text: {deploy_text}"
    );
    assert!(
        deploy_text.contains("outcome PLAYING"),
        "deploy text: {deploy_text}"
    );
    assert!(deploy_text.contains("[event_seq=1]"), "deploy text anchor: {deploy_text}");

    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 1, "expected one deploy event: {events:?}");
    assert_event_has_required_fields(&events[0]);
    assert_eq!(events[0]["event_type"], json!("deploy"));
    assert_eq!(events[0]["event_seq"], json!(1));
    assert_eq!(events[0]["tags"], json!([]));
    assert_eq!(
        events[0]["payload"]["placements"],
        json!({"mech_a": {"x": 0, "y": 0}, "mech_b": {"x": 1, "y": 0}})
    );
    assert_eq!(events[0]["payload"]["thought"], json!("form up"));
    assert_eq!(events[0]["payload"]["new_tags"], json!([]));
    assert_eq!(events[0]["payload"]["opening"], deployed["opening"]);
    assert_state_sanitized(&events[0]["board_snapshot"], "deploy event board_snapshot");
    assert_eq!(events[0]["board_snapshot"], deployed["state"]);
    let log_text = read_log_text(&daemon, &creds.session_id);
    let placements_start = log_text
        .find("\"placements\":{")
        .unwrap_or_else(|| panic!("placements missing from event log: {log_text}"));
    let placements_wire = &log_text[placements_start..];
    assert!(
        placements_wire.contains(
            "\"placements\":{\"mech_a\":{\"x\":0,\"y\":0},\"mech_b\":{\"x\":1,\"y\":0}}"
        ),
        "deploy placements must be serialized in sorted id order: {log_text}"
    );

    let after = status_json(&daemon, &creds);
    assert_eq!(after["event_seq"], json!(1));
    assert_eq!(after["state"]["phase"], json!("COMBAT"));
    assert_eq!(after["state"]["turn"], json!(1));

    let repeat = itb(
        &daemon,
        &creds,
        &["deploy", "--pos", "mech_a=0,0", "--pos", "mech_b=1,0"],
    );
    assert_cli_failed(&repeat, "deploy after deployment phase");
    assert!(
        repeat.stderr.starts_with("Error: ") && repeat.stderr.contains("[event_seq="),
        "daemon deployment error must be rendered with prefix and anchor: {}",
        repeat.describe()
    );

    let human_creds = create_session(daemon.base_url(), DEPLOY_LEVEL_ID, MODEL_NAME, 31);
    let human_deploy = itb(
        &daemon,
        &human_creds,
        &["deploy", "--pos", "mech_a=0,0", "--pos", "mech_b=1,0"],
    );
    assert_cli_ok(&human_deploy, "human deploy");
    assert_no_ansi(&human_deploy, "human deploy");
    assert!(
        !human_deploy.stdout.trim_start().starts_with('{'),
        "human output must render daemon text, not JSON: {}",
        human_deploy.describe()
    );
    assert!(
        human_deploy
            .stdout
            .contains("DEPLOY: mech_a -> (0,0), mech_b -> (1,0)"),
        "human deploy text: {}",
        human_deploy.stdout
    );
    assert!(
        human_deploy
            .stdout
            .contains("OPENING: bugs acted (1 resolved, 0 skipped); outcome PLAYING"),
        "human deploy opening summary: {}",
        human_deploy.stdout
    );
    assert!(
        human_deploy.stdout.contains("OPENING_STEP: bug_ai resolved"),
        "human deploy per-step opening summary: {}",
        human_deploy.stdout
    );
    assert_eq!(last_anchor(&human_deploy.stdout, "human deploy"), 1);
    assert!(human_deploy.stdout.trim_end().ends_with("[event_seq=1]"));
    assert!(human_deploy.stdout.contains("STATUS: PLAYING"));
    let human_events = event_lines(&daemon, &human_creds.session_id);
    assert_eq!(human_events.len(), 1, "human deploy events: {human_events:?}");
    assert_eq!(human_events[0]["event_type"], json!("deploy"));
    assert_eq!(human_events[0]["payload"]["opening"]["final_status"], json!("PLAYING"));
}

#[test]
fn repair_flag_reaches_daemon_and_combined_attack_is_adjudicated_there() {
    let (daemon, _levels_dir) = start_behavior_daemon();
    let creds = create_session(daemon.base_url(), BEHAVIOR_LEVEL_ID, MODEL_NAME, 17);

    let combined = itb(
        &daemon,
        &creds,
        &["act", "mech_a", "--attack", "2,1", "--repair"],
    );
    assert_cli_failed(&combined, "combined attack and repair");
    assert_no_ansi(&combined, "combined attack and repair");
    assert!(
        combined.stderr.contains("mech_a cannot combine repair and attack"),
        "daemon must adjudicate combined attack and repair: {}",
        combined.describe()
    );
    assert!(
        combined.stderr.contains("[event_seq=1]"),
        "combined attack and repair error must carry an anchor: {}",
        combined.describe()
    );
    let rejected = status_json(&daemon, &creds);
    assert_eq!(rejected["event_seq"], json!(1));
    assert_eq!(rejected["state"]["illegal_commands"], json!(1));
    assert_eq!(find_unit(&rejected["state"], "mech_a")["acted"], json!(false));

    let repair = itb(&daemon, &creds, &["act", "mech_a", "--repair"]);
    assert_cli_ok(&repair, "repair act");
    assert_no_ansi(&repair, "repair act");
    assert_eq!(last_anchor(&repair.stdout, "repair act stdout"), 2);
    assert!(
        repair.stdout.contains("ACT: mech_a repair"),
        "repair stdout: {}",
        repair.describe()
    );
    assert!(
        repair.stdout.contains("TAGS: none"),
        "repair stdout: {}",
        repair.describe()
    );
    let repaired = status_json(&daemon, &creds);
    assert_eq!(repaired["event_seq"], json!(2));
    assert_eq!(repaired["state"]["illegal_commands"], json!(1));
    assert_eq!(find_unit(&repaired["state"], "mech_a")["acted"], json!(true));
    assert_eq!(find_unit(&repaired["state"], "mech_a")["moved"], json!(false));
    assert_eq!(find_unit(&repaired["state"], "mech_a")["hp"], json!(3));
    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event_type"], json!("error"));
    assert_eq!(events[0]["payload"]["endpoint"], json!("act"));
    assert_eq!(events[1]["event_type"], json!("act"));
    assert_eq!(events[1]["payload"]["repair"], json!(true));
    assert_eq!(events[1]["payload"]["unit_id"], json!("mech_a"));
    assert_eq!(events[1]["payload"]["attack"], Value::Null);
    assert_eq!(events[1]["payload"]["move"], Value::Null);
}

fn external_level_json(id: &str) -> Value {
    json!({
        "id": id,
        "name": "External E2E Level",
        "max_turns": 1,
        "grid_hp": 3,
        "terrain": ["......", "......", "......", "......", "......", "......"],
        "mech_a": {"x": 4, "y": 4},
        "mech_b": {"x": 5, "y": 5},
        "enemies": [{
            "id": "bug_1",
            "hp": 1,
            "pos": {"x": 0, "y": 0},
            "intents": [{"order": 1, "kind": "melee", "damage": 1, "dir": "north"}]
        }]
    })
}

fn write_level_file(dir: &Path, filename: &str, source: &str) -> PathBuf {
    let path = dir.join(filename);
    std::fs::write(&path, source).expect("write level file");
    path
}

fn daemon_startup_failure(levels_dir: &Path) -> std::process::Output {
    let data_dir = tempfile::tempdir().expect("create daemon data temp dir");
    let mut child = Command::new(daemon_binary())
        .arg("--bind")
        .arg("127.0.0.1:0")
        .arg("--data-dir")
        .arg(data_dir.path())
        .arg("--levels-dir")
        .arg(levels_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap_or_else(|error| panic!("failed to spawn itb-daemon: {error}"));
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match child.try_wait().expect("wait for itb-daemon startup") {
            Some(_) => break,
            None => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    panic!(
                        "itb-daemon stayed alive with invalid --levels-dir {}",
                        levels_dir.display()
                    );
                }
                std::thread::sleep(Duration::from_millis(25));
            }
        }
    }
    child
        .wait_with_output()
        .expect("collect itb-daemon startup output")
}

fn assert_startup_failed(output: &std::process::Output, needles: &[&str]) {
    assert!(
        !output.status.success(),
        "itb-daemon must exit non-zero on bad --levels-dir: {output:?}"
    );
    assert_eq!(output.status.code(), Some(1), "unexpected daemon exit status");
    assert!(
        output.stdout.is_empty(),
        "failed itb-daemon must not print a startup line: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let stderr = String::from_utf8(output.stderr.clone()).expect("daemon stderr must be UTF-8");
    assert!(
        stderr.contains("itb-daemon: "),
        "failed daemon must report an error: {stderr}"
    );
    for needle in needles {
        assert!(
            stderr.contains(needle),
            "daemon startup error must contain {needle:?}: {stderr}"
        );
    }
}

#[test]
fn levels_dir_loads_external_level_and_lists_sorted_available_ids() {
    let levels_dir = tempfile::tempdir().expect("create levels temp dir");
    write_level_file(
        levels_dir.path(),
        "a_external.json",
        &external_level_json("e2e_external_level").to_string(),
    );
    let daemon = Daemon::start_with_levels(Some(levels_dir.path()));

    let external = create_session(
        daemon.base_url(),
        "e2e_external_level",
        MODEL_NAME,
        31,
    );
    let status = status_json(&daemon, &external);
    assert_eq!(status["event_seq"], json!(0));
    assert_eq!(status["state"]["level_id"], json!("e2e_external_level"));
    assert_eq!(status["state"]["level_name"], json!("External E2E Level"));
    assert_eq!(status["state"]["phase"], json!("COMBAT"));
    assert_eq!(status["state"]["max_turns"], json!(1));

    let builtin = create_session(daemon.base_url(), "09_three_mech_defense", MODEL_NAME, 32);
    let builtin_status = status_json(&daemon, &builtin);
    assert_eq!(
        builtin_status["state"]["level_id"],
        json!("09_three_mech_defense")
    );
    assert_eq!(builtin_status["state"]["phase"], json!("DEPLOYING"));

    let agent = http_agent();
    let payload = json!({
        "level_id": "e2e_unknown_level",
        "model_name": MODEL_NAME,
        "seed": 5,
    })
    .to_string();
    let url = format!("{}/api/v1/sessions", daemon.base_url());
    let (http_status, body) = http_post(&agent, &url, &[], &payload);
    assert_eq!(http_status, 400, "unknown level response: {body}");
    let value = parse_json(&body);
    assert_eq!(value["ok"], json!(false));
    let error = value["error"]
        .as_str()
        .unwrap_or_else(|| panic!("unknown level error missing: {body}"));
    let rest = error
        .strip_prefix("unknown level: e2e_unknown_level (available: ")
        .unwrap_or_else(|| panic!("unexpected unknown level error: {error}"));
    let available_text = rest
        .strip_suffix(") [event_seq=0]")
        .unwrap_or_else(|| panic!("unknown level error missing anchor: {error}"));
    let available: Vec<&str> = available_text.split(", ").collect();
    let mut sorted = available.clone();
    sorted.sort_unstable();
    assert_eq!(
        available, sorted,
        "available level ids must be sorted: {available:?}"
    );
    for expected in [
        "01_water_kill",
        "02_friendly_fire",
        "03_artillery_split",
        "04_body_block",
        "05_chain_combo",
        "06_spawn_block",
        "07_web_and_smoke",
        "08_fire_acid_chain",
        "09_three_mech_defense",
        "10_swarm_siege",
        "e2e_external_level",
    ] {
        assert!(
            available.contains(&expected),
            "available ids must include {expected}: {available:?}"
        );
    }
    assert_eq!(
        available.len(),
        11,
        "available ids must list ten builtins plus the external level: {available:?}"
    );
}

const LEVEL_06_ID: &str = "06_spawn_block";

#[test]
fn level_06_spawn_block_full_cli_win() {
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_06_ID, MODEL_NAME, 37);

    let initial_text = itb(&daemon, &creds, &["status"]);
    assert_cli_ok(&initial_text, "level 06 initial status");
    assert_no_ansi(&initial_text, "level 06 initial status");
    assert_contains_all(
        &initial_text.stdout,
        &[
            "[TURN 0/3 | GRID_HP: 5/5 | STATUS: PLAYING | PHASE: DEPLOYING]",
            "DEPLOY ZONE: (0,4), (1,4), (2,4), (3,4)",
            "mech_a (Punch, HP=3, Move=3) at (0,4) [DEPLOYING]",
            "mech_b (Cannon, HP=2, Move=3) at (1,4) [DEPLOYING]",
            "mech_c (Artillery, HP=3, Move=3) at (2,4) [DEPLOYING]",
        ],
        "initial level 06 status",
    );
    assert!(
        !initial_text.stdout.contains("ACTIVE BURROWS"),
        "deploying status must not preview future burrows: {}",
        initial_text.stdout
    );
    assert!(
        !initial_text.stdout.contains("HAZARD PREVIEW"),
        "deploying status must not preview hazards: {}",
        initial_text.stdout
    );
    let initial = status_json(&daemon, &creds);
    assert_state_sanitized(&initial["state"], "level 06 initial state");
    assert_eq!(initial["state"]["active_spawns"], json!([]));
    assert_eq!(initial["event_seq"], json!(0));
    assert_eq!(initial["state"]["phase"], json!("DEPLOYING"));
    assert_eq!(initial["state"]["turn"], json!(0));
    assert_eq!(initial["state"]["max_turns"], json!(3));
    assert_eq!(initial["state"]["grid_hp"], json!(5));
    assert_eq!(find_unit(&initial["state"], "bug_open")["intent"], Value::Null);

    let anchored_ok = |output: &CliOutput, context: &str, seq: u64| {
        assert_cli_ok(output, context);
        assert_no_ansi(output, context);
        assert_eq!(last_anchor(&output.stdout, context), seq);
    };

    let deploy = itb(
        &daemon,
        &creds,
        &[
            "deploy",
            "--pos",
            "mech_a=0,4",
            "--pos",
            "mech_b=2,4",
            "--pos",
            "mech_c=1,4",
        ],
    );
    anchored_ok(&deploy, "level 06 deploy", 1);
    assert_contains_all(
        &deploy.stdout,
        &[
            "DEPLOY: mech_a -> (0,4), mech_b -> (2,4), mech_c -> (1,4)",
            "OPENING: bugs acted (1 resolved, 0 skipped); outcome PLAYING",
            "OPENING_STEP: bug_open resolved; DAMAGE: mech_c (mech) HP 3->1 (-2)",
            "TAGS: none",
            "[TURN 1/3 | GRID_HP: 5/5 | STATUS: PLAYING]",
            "ACTIVE BURROWS: (2,3)",
            "mech_c (Artillery, HP=1/3, Move=3) at (1,4) [READY]",
            "[event_seq=1]",
        ],
        "level 06 deploy",
    );
    let deployed = status_json(&daemon, &creds);
    assert_state_sanitized(&deployed["state"], "level 06 deployed state");
    assert_eq!(
        deployed["state"]["active_spawns"],
        json!([{"turn": 2, "pos": {"x": 2, "y": 3}}])
    );
    assert_eq!(deployed["event_seq"], json!(1));
    assert_eq!(deployed["state"]["phase"], json!("COMBAT"));
    assert_eq!(deployed["state"]["turn"], json!(1));
    assert_eq!(find_unit(&deployed["state"], "mech_c")["hp"], json!(1));
    assert_eq!(
        find_unit(&deployed["state"], "mech_c")["pos"],
        json!({"x": 1, "y": 4})
    );
    assert_eq!(find_unit(&deployed["state"], "bug_open")["hp"], json!(2));
    assert_eq!(
        find_unit(&deployed["state"], "bug_open")["pos"],
        json!({"x": 1, "y": 3})
    );

    let move_a = itb(
        &daemon,
        &creds,
        &["act", "mech_a", "--move", "0,3", "--attack", "1,3"],
    );
    anchored_ok(&move_a, "level 06 act mech_a", 2);
    assert_contains_all(
        &move_a.stdout,
        &[
            "ACT: mech_a move to (0,3), attack (1,3)",
            "DAMAGE: bug_open (enemy) HP 2->0 (-2, KILLED)",
            "DEATHS: bug_open (enemy) at (1,3)",
            "[TURN 1/3 | GRID_HP: 5/5 | STATUS: PLAYING]",
        ],
        "level 06 act mech_a",
    );
    let turn_1_a = status_json(&daemon, &creds);
    assert_eq!(turn_1_a["event_seq"], json!(2));
    assert_eq!(
        find_unit(&turn_1_a["state"], "mech_a")["pos"],
        json!({"x": 0, "y": 3})
    );
    assert!(turn_1_a["state"]["units"]
        .as_array()
        .expect("units")
        .iter()
        .all(|unit| unit["id"] != json!("bug_open")));

    let move_b = itb(&daemon, &creds, &["act", "mech_b", "--move", "2,3"]);
    anchored_ok(&move_b, "level 06 act mech_b", 3);
    assert_contains_all(
        &move_b.stdout,
        &[
            "ACT: mech_b move to (2,3)",
            "DISPLACEMENTS: mech_b (mech) (2,4)->(2,3)",
        ],
        "level 06 act mech_b",
    );
    let turn_1_b = status_json(&daemon, &creds);
    assert_eq!(turn_1_b["event_seq"], json!(3));
    assert_eq!(
        find_unit(&turn_1_b["state"], "mech_b")["pos"],
        json!({"x": 2, "y": 3})
    );

    let repair_c = itb(
        &daemon,
        &creds,
        &["act", "mech_c", "--move", "2,4", "--repair"],
    );
    anchored_ok(&repair_c, "level 06 act mech_c", 4);
    assert_contains_all(
        &repair_c.stdout,
        &[
            "ACT: mech_c move to (2,4), repair",
            "mech_c (Artillery, HP=2/3, Move=3) at (2,4) [ACTED]",
        ],
        "level 06 act mech_c",
    );
    let turn_1_c = status_json(&daemon, &creds);
    assert_eq!(turn_1_c["event_seq"], json!(4));
    assert_eq!(find_unit(&turn_1_c["state"], "mech_c")["hp"], json!(2));
    assert_eq!(
        find_unit(&turn_1_c["state"], "mech_c")["pos"],
        json!({"x": 2, "y": 4})
    );

    let end_turn_1 = itb(&daemon, &creds, &["end"]);
    anchored_ok(&end_turn_1, "level 06 end turn 1", 5);
    assert_contains_all(
        &end_turn_1.stdout,
        &[
            "END: enemies resolved; outcome PLAYING",
            "TAGS: SPAWN_BLOCK",
            "DAMAGE: mech_b (mech) HP 2->1 (-1)",
            "[TURN 2/3 | GRID_HP: 5/5 | STATUS: PLAYING]",
            "ACTIVE BURROWS: (3,4)",
            "mech_b (Cannon, HP=1/2, Move=3) at (2,3) [READY]",
        ],
        "level 06 end turn 1",
    );
    let turn_2 = status_json(&daemon, &creds);
    assert_state_sanitized(&turn_2["state"], "level 06 turn 2 state");
    assert_eq!(turn_2["event_seq"], json!(5));
    assert_eq!(turn_2["state"]["status"], json!("PLAYING"));
    assert_eq!(turn_2["state"]["turn"], json!(2));
    assert_eq!(turn_2["state"]["grid_hp"], json!(5));
    assert_eq!(turn_2["state"]["tags"], json!(["SPAWN_BLOCK"]));
    assert_eq!(find_unit(&turn_2["state"], "mech_b")["hp"], json!(1));
    let burrows = turn_2["state"]["active_spawns"]
        .as_array()
        .unwrap_or_else(|| panic!("active_spawns missing: {turn_2}"));
    assert_eq!(burrows.len(), 1, "one preview burrow on turn 2: {turn_2}");
    let mut burrow_keys: Vec<&str> = burrows[0]
        .as_object()
        .expect("burrow object")
        .keys()
        .map(String::as_str)
        .collect();
    burrow_keys.sort_unstable();
    assert_eq!(burrow_keys, vec!["pos", "turn"]);
    assert_eq!(burrows[0]["turn"], json!(3));
    assert_eq!(burrows[0]["pos"], json!({"x": 3, "y": 4}));
    assert!(turn_2["state"]["units"]
        .as_array()
        .expect("units")
        .iter()
        .all(|unit| !unit["id"].as_str().unwrap_or("").starts_with("spawn_t2")));

    let repair_b = itb(
        &daemon,
        &creds,
        &["act", "mech_b", "--move", "1,2", "--repair"],
    );
    anchored_ok(&repair_b, "level 06 turn 2 mech_b", 6);
    assert_contains_all(
        &repair_b.stdout,
        &[
            "ACT: mech_b move to (1,2), repair",
            "mech_b (Cannon, HP=2, Move=3) at (1,2) [ACTED]",
        ],
        "level 06 turn 2 mech_b",
    );
    let turn_2_b = status_json(&daemon, &creds);
    assert_eq!(turn_2_b["event_seq"], json!(6));
    assert_eq!(find_unit(&turn_2_b["state"], "mech_b")["hp"], json!(2));
    assert_eq!(
        find_unit(&turn_2_b["state"], "mech_b")["pos"],
        json!({"x": 1, "y": 2})
    );

    let repair_c2 = itb(
        &daemon,
        &creds,
        &["act", "mech_c", "--move", "3,4", "--repair"],
    );
    anchored_ok(&repair_c2, "level 06 turn 2 mech_c", 7);
    let turn_2_c = status_json(&daemon, &creds);
    assert_eq!(turn_2_c["event_seq"], json!(7));
    assert_eq!(find_unit(&turn_2_c["state"], "mech_c")["hp"], json!(3));
    assert_eq!(
        find_unit(&turn_2_c["state"], "mech_c")["pos"],
        json!({"x": 3, "y": 4})
    );

    let end_turn_2 = itb(&daemon, &creds, &["end"]);
    anchored_ok(&end_turn_2, "level 06 end turn 2", 8);
    assert_contains_all(
        &end_turn_2.stdout,
        &[
            "END: enemies resolved; outcome PLAYING",
            "DAMAGE: mech_c (mech) HP 3->2 (-1)",
            "[TURN 3/3 | GRID_HP: 5/5 | STATUS: PLAYING]",
        ],
        "level 06 end turn 2",
    );
    let turn_3 = status_json(&daemon, &creds);
    assert_state_sanitized(&turn_3["state"], "level 06 turn 3 state");
    assert_eq!(turn_3["event_seq"], json!(8));
    assert_eq!(turn_3["state"]["status"], json!("PLAYING"));
    assert_eq!(turn_3["state"]["turn"], json!(3));
    assert!(turn_3["state"]["active_spawns"]
        .as_array()
        .map(Vec::is_empty)
        .unwrap_or(false));
    assert_eq!(find_unit(&turn_3["state"], "mech_c")["hp"], json!(2));

    let end_turn_3 = itb(&daemon, &creds, &["end"]);
    anchored_ok(&end_turn_3, "level 06 end turn 3", 9);
    assert_contains_all(
        &end_turn_3.stdout,
        &[
            "END: enemies resolved; outcome WIN",
            "TAGS: CLEAN_HANDS",
            "DIFF: no board changes",
            "[TURN 3/3 | GRID_HP: 5/5 | STATUS: WIN]",
        ],
        "level 06 end turn 3",
    );
    let finished = status_json(&daemon, &creds);
    assert_state_sanitized(&finished["state"], "level 06 finished state");
    assert_eq!(finished["event_seq"], json!(9));
    assert_eq!(finished["state"]["status"], json!("WIN"));
    assert_eq!(finished["state"]["phase"], json!("COMBAT"));
    assert_eq!(finished["state"]["turn"], json!(3));
    assert_eq!(finished["state"]["grid_hp"], json!(5));
    assert_eq!(finished["state"]["tags"], json!(["CLEAN_HANDS", "SPAWN_BLOCK"]));
    assert_eq!(find_unit(&finished["state"], "mech_a")["hp"], json!(3));
    assert_eq!(find_unit(&finished["state"], "mech_b")["hp"], json!(2));
    assert_eq!(find_unit(&finished["state"], "mech_c")["hp"], json!(2));
    assert_eq!(
        find_unit(&finished["state"], "mech_a")["pos"],
        json!({"x": 0, "y": 3})
    );
    assert_eq!(
        find_unit(&finished["state"], "mech_b")["pos"],
        json!({"x": 1, "y": 2})
    );
    assert_eq!(
        find_unit(&finished["state"], "mech_c")["pos"],
        json!({"x": 3, "y": 4})
    );

    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 9, "expected 9 events: {events:?}");
    let types: Vec<&str> = events
        .iter()
        .map(|event| event["event_type"].as_str().expect("event_type string"))
        .collect();
    assert_eq!(
        types,
        vec!["deploy", "act", "act", "act", "end", "act", "act", "end", "end"],
        "event sequence must match the winning command sequence"
    );
    for (index, event) in events.iter().enumerate() {
        assert_event_has_required_fields(event);
        assert_eq!(event["event_seq"], json!((index + 1) as u64));
    }
    assert_eq!(
        events[0]["payload"]["placements"],
        json!({"mech_a": {"x": 0, "y": 4}, "mech_b": {"x": 2, "y": 4}, "mech_c": {"x": 1, "y": 4}})
    );
    let opening = &events[0]["payload"]["opening"];
    assert_eq!(opening["version"], json!(1));
    assert_eq!(opening["final_status"], json!("PLAYING"));
    assert_eq!(opening["steps"].as_array().map(Vec::len), Some(1));
    assert_eq!(opening["steps"][0]["actor_id"], json!("bug_open"));
    assert_eq!(opening["steps"][0]["result"], json!("resolved"));
    assert_eq!(opening["steps"][0]["diff"]["damage"][0]["unit_id"], json!("mech_c"));
    assert_eq!(opening["steps"][0]["diff"]["damage"][0]["hp_before"], json!(3));
    assert_eq!(opening["steps"][0]["diff"]["damage"][0]["hp_after"], json!(1));
    assert!(opening["state_after_opening"].is_object());
    assert_state_sanitized(&opening["state_before_opening"], "level 06 opening before");
    assert_state_sanitized(&opening["state_after_opening"], "level 06 opening after");
    assert_state_sanitized(&opening["steps"][0]["state_after"], "level 06 opening step");
    assert_state_sanitized(&events[0]["board_snapshot"], "level 06 deploy snapshot");
    assert_eq!(events[0]["board_snapshot"], deployed["state"]);
    assert_eq!(events[4]["tags"], json!(["SPAWN_BLOCK"]));
    assert_eq!(events[8]["tags"], json!(["CLEAN_HANDS"]));
    assert_eq!(events[8]["board_snapshot"], finished["state"]);

    let score = fetch_score(daemon.base_url(), &creds.session_id);
    assert_eq!(score["level_id"], json!(LEVEL_06_ID));
    assert_eq!(score["model_name"], json!(MODEL_NAME));
    assert_eq!(score["seed"], json!(37));
    assert_eq!(score["status"], json!("WIN"));
    assert_eq!(score["win"], json!(true));
    assert_eq!(score["grid_hp"], json!(5));
    assert_eq!(score["grid_hp_max"], json!(5));
    assert_eq!(score["mechs_alive"], json!(3));
    assert_eq!(score["mechs_total"], json!(3));
    assert_eq!(score["enemies_alive"], json!(0));
    assert_eq!(score["tags"], json!(["CLEAN_HANDS", "SPAWN_BLOCK"]));
    assert_eq!(score["sim_calls"], json!(0));
    assert_eq!(score["illegal_calls"], json!(0));
    assert_eq!(score["turns_used"], json!(3));
    assert_eq!(score["max_turns"], json!(3));
    assert_eq!(score["event_seq"], json!(9));
    assert_eq!(score["anchor"], json!("[event_seq=9]"));
    assert_eq!(score["total_score"], json!(195));
    assert_eq!(
        score["score_breakdown"],
        json!({
            "win_bonus": 100,
            "grid_bonus": 50,
            "mech_bonus": 15,
            "tag_bonus": 30,
            "sim_penalty": 0,
            "illegal_penalty": 0,
        })
    );
}

#[test]
fn levels_dir_startup_failures_report_offending_file() {
    let bad_json_dir = tempfile::tempdir().expect("create bad json levels temp dir");
    write_level_file(bad_json_dir.path(), "broken_level.json", "{ not a level");
    let bad_json = daemon_startup_failure(bad_json_dir.path());
    assert_startup_failed(
        &bad_json,
        &["broken_level.json", "failed to load level file"],
    );

    let invalid_dir = tempfile::tempdir().expect("create invalid levels temp dir");
    let mut invalid = external_level_json("e2e_invalid_level");
    invalid["enemies"] = json!([]);
    write_level_file(
        invalid_dir.path(),
        "invalid_level.json",
        &invalid.to_string(),
    );
    let validation = daemon_startup_failure(invalid_dir.path());
    assert_startup_failed(
        &validation,
        &[
            "invalid_level.json",
            "failed to load level file",
            "at least one enemy is required",
        ],
    );

    let duplicate_dir = tempfile::tempdir().expect("create duplicate levels temp dir");
    write_level_file(
        duplicate_dir.path(),
        "duplicate_level.json",
        &external_level_json("01_water_kill").to_string(),
    );
    let duplicate = daemon_startup_failure(duplicate_dir.path());
    assert_startup_failed(
        &duplicate,
        &[
            "duplicate_level.json",
            "duplicate level id 01_water_kill",
            "already loaded",
        ],
    );

    let missing_dir = tempfile::tempdir().expect("create parent temp dir");
    let missing = missing_dir.path().join("missing_levels_dir");
    let missing_output = daemon_startup_failure(&missing);
    assert_startup_failed(
        &missing_output,
        &["failed to read levels directory", "missing_levels_dir"],
    );

    let not_dir = tempfile::tempdir().expect("create not-a-directory temp dir");
    let file_path = write_level_file(not_dir.path(), "not_a_directory.json", "{}");
    let file_output = daemon_startup_failure(&file_path);
    assert_startup_failed(
        &file_output,
        &["is not a directory", "not_a_directory.json"],
    );
}

const LEVEL_09_ID: &str = "09_three_mech_defense";

fn assert_contains_all(text: &str, needles: &[&str], context: &str) {
    for needle in needles {
        assert!(
            text.contains(needle),
            "{context}: expected output to contain {needle:?}:\n{text}"
        );
    }
}

#[test]
fn public_state_view_hides_future_scripts_over_http_and_events() {
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_09_ID, MODEL_NAME, 43);

    let initial = status_json(&daemon, &creds);
    assert_state_sanitized(&initial["state"], "deploying status");
    assert_eq!(initial["state"]["turn"], json!(0));
    assert_eq!(initial["state"]["phase"], json!("DEPLOYING"));
    assert_eq!(initial["state"]["active_spawns"], json!([]));
    assert_eq!(initial["state"]["pending_hazards"], json!([]));

    let deploy = itb(
        &daemon,
        &creds,
        &[
            "deploy",
            "--pos",
            "mech_a=2,1",
            "--pos",
            "mech_b=0,5",
            "--pos",
            "mech_c=3,5",
            "--json",
        ],
    );
    assert_cli_ok(&deploy, "level 09 deploy json");
    let deployed = parse_json(&deploy.stdout);
    assert_sanitized_value(&deployed, "deploy response");
    assert_state_sanitized(&deployed["state"], "deploy state");
    assert_eq!(
        deployed["state"]["active_spawns"],
        json!([
            {"turn": 2, "pos": {"x": 1, "y": 2}},
            {"turn": 2, "pos": {"x": 4, "y": 2}}
        ])
    );
    assert_eq!(
        deployed["state"]["pending_hazards"],
        json!([{"kind": "tidal_wave", "turn": 2, "axis": "row", "index": 2}])
    );
    let opening = &deployed["opening"];
    assert_state_sanitized(&opening["state_before_opening"], "opening before");
    assert_state_sanitized(&opening["state_after_opening"], "opening after");
    for step in opening["steps"].as_array().expect("opening steps") {
        if step["result"] == json!("resolved") {
            assert_state_sanitized(&step["state_after"], "opening step state_after");
        }
    }

    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event_type"], json!("deploy"));
    assert_eq!(events[0]["payload"]["opening"], deployed["opening"]);
    assert_eq!(events[0]["board_snapshot"], deployed["state"]);
    assert_state_sanitized(&events[0]["board_snapshot"], "deploy board_snapshot");

    let mut circuit_response = None;
    for attempt in 1..=5u64 {
        let invalid = itb(
            &daemon,
            &creds,
            &["act", "mech_a", "--move", "2,5", "--json"],
        );
        assert_cli_failed(&invalid, "invalid act json");
        let error = parse_json(&invalid.stderr);
        assert_sanitized_value(&error, "error response");
        assert_state_sanitized(&error["state"], "error state");
        if attempt < 5 {
            assert_eq!(error["event_seq"], json!(1 + attempt));
            assert!(error.get("circuit_broken").is_none());
        } else {
            assert_eq!(error["event_seq"], json!(7));
            assert_eq!(error["circuit_broken"], json!(true));
            assert_eq!(error["status"], json!("CIRCUIT_BROKEN"));
            circuit_response = Some(error);
        }
    }
    let circuit = circuit_response.expect("fifth error response");
    assert_eq!(
        circuit["state"]["active_spawns"],
        json!([
            {"turn": 2, "pos": {"x": 1, "y": 2}},
            {"turn": 2, "pos": {"x": 4, "y": 2}}
        ])
    );
    assert_eq!(
        circuit["state"]["pending_hazards"],
        json!([{"kind": "tidal_wave", "turn": 2, "axis": "row", "index": 2}])
    );
    let final_status = status_json(&daemon, &creds);
    assert_state_sanitized(&final_status["state"], "final status");
    assert_eq!(final_status["state"]["status"], json!("CIRCUIT_BROKEN"));
    assert_eq!(final_status["event_seq"], json!(7));
    assert_eq!(circuit["state"], final_status["state"]);
    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 7);
    assert_eq!(events[6]["event_type"], json!("circuit_break"));
    assert_eq!(events[6]["board_snapshot"], final_status["state"]);
    assert_state_sanitized(&events[6]["board_snapshot"], "breaker board_snapshot");
}
#[test]
fn level_09_three_mech_defense_full_cli_win() {
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_09_ID, MODEL_NAME, 41);

    let initial_text = itb(&daemon, &creds, &["status"]);
    assert_cli_ok(&initial_text, "level 09 initial status");
    assert_no_ansi(&initial_text, "level 09 initial status");
    assert_contains_all(
        &initial_text.stdout,
        &[
            "[TURN 0/4 | GRID_HP: 6/6 | STATUS: PLAYING | PHASE: DEPLOYING]",
            "TERRAIN: Water=(4,3) | Building=(4,1)",
            "DEPLOY ZONE: (2,1), (4,5), (0,5), (3,5)",
            "mech_a (Punch, HP=3, Move=3) at (2,1) [DEPLOYING]",
            "mech_b (Cannon, HP=2, Move=3) at (4,5) [DEPLOYING]",
            "mech_c (Artillery, HP=3, Move=3) at (0,5) [DEPLOYING]",
            "bug_shooter",
            "bug_water",
        ],
        "initial level 09 status",
    );
    assert!(
        !initial_text.stdout.contains("ACTIVE BURROWS"),
        "deploying status must not preview future burrows: {}",
        initial_text.stdout
    );
    assert!(
        !initial_text.stdout.contains("HAZARD PREVIEW"),
        "deploying status must not preview hazards: {}",
        initial_text.stdout
    );
    let initial = status_json(&daemon, &creds);
    assert_state_sanitized(&initial["state"], "level 09 initial state");
    assert_eq!(initial["state"]["active_spawns"], json!([]));
    assert_eq!(initial["state"]["pending_hazards"], json!([]));
    assert_eq!(initial["event_seq"], json!(0));
    assert_eq!(initial["state"]["phase"], json!("DEPLOYING"));
    assert_eq!(initial["state"]["turn"], json!(0));
    assert_eq!(initial["state"]["max_turns"], json!(4));
    assert_eq!(initial["state"]["grid_hp"], json!(6));
    assert_eq!(find_unit(&initial["state"], "bug_shooter")["intent"], Value::Null);
    assert_eq!(find_unit(&initial["state"], "bug_water")["intent"], Value::Null);

    let anchored_ok = |output: &CliOutput, context: &str, seq: u64| {
        assert_cli_ok(output, context);
        assert_no_ansi(output, context);
        assert_eq!(last_anchor(&output.stdout, context), seq);
    };

    let deploy = itb(
        &daemon,
        &creds,
        &[
            "deploy",
            "--pos",
            "mech_a=2,1",
            "--pos",
            "mech_b=0,5",
            "--pos",
            "mech_c=3,5",
            "--thought",
            "hold the line",
        ],
    );
    anchored_ok(&deploy, "level 09 deploy", 1);
    assert_contains_all(
        &deploy.stdout,
        &[
            "DEPLOY: mech_a -> (2,1), mech_b -> (0,5), mech_c -> (3,5)",
            "OPENING: bugs acted (2 resolved, 0 skipped); outcome PLAYING",
            "OPENING_STEP: bug_shooter resolved; DAMAGE: mech_a (mech) HP 3->1 (-2)",
            "OPENING_STEP: bug_water resolved; no damage",
            "TAGS: BODY_BLOCK",
            "DAMAGE: mech_a (mech) HP 3->1 (-2)",
            "[TURN 1/4 | GRID_HP: 6/6 | STATUS: PLAYING]",
            "ACTIVE BURROWS: (1,2), (4,2)",
            "HAZARD PREVIEW: turn 2 TidalWave[Row 2]",
            "mech_a (Punch, HP=1/3, Move=3) at (2,1) [READY]",
            "[event_seq=1]",
        ],
        "level 09 deploy",
    );
    let deployed = status_json(&daemon, &creds);
    assert_state_sanitized(&deployed["state"], "level 09 deployed state");
    assert_eq!(
        deployed["state"]["active_spawns"],
        json!([
            {"turn": 2, "pos": {"x": 1, "y": 2}},
            {"turn": 2, "pos": {"x": 4, "y": 2}}
        ])
    );
    assert_eq!(
        deployed["state"]["pending_hazards"],
        json!([{"kind": "tidal_wave", "turn": 2, "axis": "row", "index": 2}])
    );
    assert_eq!(deployed["event_seq"], json!(1));
    assert_eq!(deployed["state"]["phase"], json!("COMBAT"));
    assert_eq!(deployed["state"]["turn"], json!(1));
    assert_eq!(deployed["state"]["tags"], json!(["BODY_BLOCK"]));
    assert_eq!(find_unit(&deployed["state"], "mech_a")["hp"], json!(1));
    assert_eq!(
        find_unit(&deployed["state"], "mech_b")["pos"],
        json!({"x": 0, "y": 5})
    );
    assert_eq!(
        find_unit(&deployed["state"], "mech_c")["pos"],
        json!({"x": 3, "y": 5})
    );
    assert_eq!(
        find_unit(&deployed["state"], "bug_shooter")["pos"],
        json!({"x": 1, "y": 1})
    );

    let cannon = itb(
        &daemon,
        &creds,
        &["act", "mech_b", "--move", "1,4", "--attack", "1,0"],
    );
    anchored_ok(&cannon, "level 09 turn 1 mech_b", 2);
    assert_contains_all(
        &cannon.stdout,
        &[
            "ACT: mech_b move to (1,4), attack (1,0)",
            "DAMAGE: bug_shooter (enemy) HP 2->1 (-1)",
            "DISPLACEMENTS: bug_shooter (enemy) (1,1)->(1,0); mech_b (mech) (0,5)->(1,4)",
        ],
        "level 09 turn 1 mech_b",
    );
    let turn_1_b = status_json(&daemon, &creds);
    assert_eq!(turn_1_b["event_seq"], json!(2));
    assert_eq!(find_unit(&turn_1_b["state"], "bug_shooter")["hp"], json!(1));
    assert_eq!(
        find_unit(&turn_1_b["state"], "bug_shooter")["pos"],
        json!({"x": 1, "y": 0})
    );
    assert_eq!(
        find_unit(&turn_1_b["state"], "mech_b")["pos"],
        json!({"x": 1, "y": 4})
    );

    let shell = itb(
        &daemon,
        &creds,
        &["act", "mech_c", "--move", "0,5", "--attack", "4,5"],
    );
    anchored_ok(&shell, "level 09 turn 1 mech_c", 3);
    assert_contains_all(
        &shell.stdout,
        &[
            "ACT: mech_c move to (0,5), attack (4,5)",
            "TAGS: WATER_KILL",
            "DAMAGE: bug_water (enemy) HP 3->0 (-3, KILLED)",
            "DEATHS: bug_water (enemy) at (4,4)",
        ],
        "level 09 turn 1 mech_c",
    );
    let turn_1_c = status_json(&daemon, &creds);
    assert_eq!(turn_1_c["event_seq"], json!(3));
    assert!(turn_1_c["state"]["tags"]
        .as_array()
        .expect("tags")
        .contains(&json!("WATER_KILL")));
    assert!(turn_1_c["state"]["units"]
        .as_array()
        .expect("units")
        .iter()
        .all(|unit| unit["id"] != json!("bug_water")));
    assert_eq!(
        find_unit(&turn_1_c["state"], "mech_c")["pos"],
        json!({"x": 0, "y": 5})
    );

    let repair_a = itb(
        &daemon,
        &creds,
        &["act", "mech_a", "--move", "4,2", "--repair"],
    );
    anchored_ok(&repair_a, "level 09 turn 1 mech_a", 4);
    assert_contains_all(
        &repair_a.stdout,
        &[
            "ACT: mech_a move to (4,2), repair",
            "mech_a (Punch, HP=2/3, Move=3) at (4,2) [ACTED]",
        ],
        "level 09 turn 1 mech_a",
    );
    let turn_1_a = status_json(&daemon, &creds);
    assert_eq!(turn_1_a["event_seq"], json!(4));
    assert_eq!(find_unit(&turn_1_a["state"], "mech_a")["hp"], json!(2));
    assert_eq!(
        find_unit(&turn_1_a["state"], "mech_a")["pos"],
        json!({"x": 4, "y": 2})
    );

    let end_turn_1 = itb(&daemon, &creds, &["end"]);
    anchored_ok(&end_turn_1, "level 09 end turn 1", 5);
    assert_contains_all(
        &end_turn_1.stdout,
        &[
            "END: enemies resolved; outcome PLAYING",
            "TAGS: SPAWN_BLOCK",
            "DAMAGE: mech_a (mech) HP 2->1 (-1)",
            "SPAWNED: spawn_t2_1_2(enemy) at (1,2)",
            "[TURN 2/4 | GRID_HP: 6/6 | STATUS: PLAYING]",
            "ACTIVE BURROWS: (2,3), (5,4)",
            "HAZARD PREVIEW: turn 2 TidalWave[Row 2]",
        ],
        "level 09 end turn 1",
    );
    let turn_2 = status_json(&daemon, &creds);
    assert_state_sanitized(&turn_2["state"], "level 09 turn 2 state");
    assert_eq!(
        turn_2["state"]["active_spawns"],
        json!([
            {"turn": 3, "pos": {"x": 2, "y": 3}},
            {"turn": 3, "pos": {"x": 5, "y": 4}}
        ])
    );
    assert_eq!(turn_2["event_seq"], json!(5));
    assert_eq!(turn_2["state"]["status"], json!("PLAYING"));
    assert_eq!(turn_2["state"]["turn"], json!(2));
    assert_eq!(turn_2["state"]["grid_hp"], json!(6));
    assert_eq!(find_unit(&turn_2["state"], "mech_a")["hp"], json!(1));
    assert_eq!(find_unit(&turn_2["state"], "spawn_t2_1_2")["hp"], json!(2));
    assert_eq!(
        find_unit(&turn_2["state"], "spawn_t2_1_2")["pos"],
        json!({"x": 1, "y": 2})
    );

    let suppress = itb(&daemon, &creds, &["act", "mech_b", "--attack", "1,0"]);
    anchored_ok(&suppress, "level 09 turn 2 mech_b", 6);
    assert_contains_all(
        &suppress.stdout,
        &[
            "ACT: mech_b attack (1,0)",
            "DAMAGE: spawn_t2_1_2 (enemy) HP 2->1 (-1)",
            "DISPLACEMENTS: spawn_t2_1_2 (enemy) (1,2)->(1,1)",
        ],
        "level 09 turn 2 mech_b",
    );
    let turn_2_b = status_json(&daemon, &creds);
    assert_eq!(turn_2_b["event_seq"], json!(6));
    assert_eq!(find_unit(&turn_2_b["state"], "spawn_t2_1_2")["hp"], json!(1));
    assert_eq!(
        find_unit(&turn_2_b["state"], "spawn_t2_1_2")["pos"],
        json!({"x": 1, "y": 1})
    );

    let chain = itb(
        &daemon,
        &creds,
        &["act", "mech_c", "--move", "1,5", "--attack", "1,2"],
    );
    anchored_ok(&chain, "level 09 turn 2 mech_c", 7);
    assert_contains_all(
        &chain.stdout,
        &[
            "ACT: mech_c move to (1,5), attack (1,2)",
            "TAGS: CHAIN_COMBO",
            "DAMAGE: bug_shooter (enemy) HP 1->0 (-1, KILLED); spawn_t2_1_2 (enemy) HP 1->0 (-1, KILLED)",
            "DEATHS: bug_shooter (enemy) at (1,0); spawn_t2_1_2 (enemy) at (1,1)",
        ],
        "level 09 turn 2 mech_c",
    );
    let turn_2_c = status_json(&daemon, &creds);
    assert_eq!(turn_2_c["event_seq"], json!(7));
    assert!(turn_2_c["state"]["tags"]
        .as_array()
        .expect("tags")
        .contains(&json!("CHAIN_COMBO")));
    assert!(turn_2_c["state"]["units"]
        .as_array()
        .expect("units")
        .iter()
        .all(|unit| unit["id"] != json!("bug_shooter") && unit["id"] != json!("spawn_t2_1_2")));
    assert_eq!(
        find_unit(&turn_2_c["state"], "mech_c")["pos"],
        json!({"x": 1, "y": 5})
    );

    let repair_a2 = itb(
        &daemon,
        &creds,
        &["act", "mech_a", "--move", "2,1", "--repair"],
    );
    anchored_ok(&repair_a2, "level 09 turn 2 mech_a", 8);
    let turn_2_a = status_json(&daemon, &creds);
    assert_eq!(turn_2_a["event_seq"], json!(8));
    assert_eq!(find_unit(&turn_2_a["state"], "mech_a")["hp"], json!(2));
    assert_eq!(
        find_unit(&turn_2_a["state"], "mech_a")["pos"],
        json!({"x": 2, "y": 1})
    );

    let end_turn_2 = itb(&daemon, &creds, &["end"]);
    anchored_ok(&end_turn_2, "level 09 end turn 2", 9);
    assert_contains_all(
        &end_turn_2.stdout,
        &[
            "END: enemies resolved; outcome PLAYING",
            "TERRAIN_CHANGES: (0,2):plain->water; (1,2):plain->water; (2,2):plain->water; (3,2):plain->water; (4,2):plain->water; (5,2):plain->water",
            "SPAWNED: spawn_t3_2_3(enemy) at (2,3); spawn_t3_5_4(enemy) at (5,4)",
            "[TURN 3/4 | GRID_HP: 6/6 | STATUS: PLAYING]",
            "ACTIVE BURROWS: (0,4)",
        ],
        "level 09 end turn 2",
    );
    let turn_3 = status_json(&daemon, &creds);
    assert_state_sanitized(&turn_3["state"], "level 09 turn 3 state");
    assert_eq!(turn_3["event_seq"], json!(9));
    assert_eq!(turn_3["state"]["status"], json!("PLAYING"));
    assert_eq!(turn_3["state"]["turn"], json!(3));
    let terrain = turn_3["state"]["terrain"]
        .as_array()
        .unwrap_or_else(|| panic!("terrain missing: {turn_3}"));
    assert_eq!(terrain.len(), 6);
    for column in terrain {
        assert_eq!(column[2], json!("water"), "tidal wave floods row 2");
    }
    assert_eq!(find_unit(&turn_3["state"], "spawn_t3_2_3")["hp"], json!(2));
    assert_eq!(
        find_unit(&turn_3["state"], "spawn_t3_2_3")["pos"],
        json!({"x": 2, "y": 3})
    );
    assert_eq!(find_unit(&turn_3["state"], "spawn_t3_5_4")["hp"], json!(1));
    assert_eq!(
        find_unit(&turn_3["state"], "spawn_t3_5_4")["pos"],
        json!({"x": 5, "y": 4})
    );

    let push = itb(
        &daemon,
        &creds,
        &["act", "mech_b", "--move", "2,4", "--attack", "5,4"],
    );
    anchored_ok(&push, "level 09 turn 3 mech_b", 10);
    assert_contains_all(
        &push.stdout,
        &[
            "ACT: mech_b move to (2,4), attack (5,4)",
            "DAMAGE: spawn_t3_5_4 (enemy) HP 1->0 (-1, KILLED)",
            "DEATHS: spawn_t3_5_4 (enemy) at (5,4)",
        ],
        "level 09 turn 3 mech_b",
    );
    let turn_3_b = status_json(&daemon, &creds);
    assert_eq!(turn_3_b["event_seq"], json!(10));
    assert_eq!(
        find_unit(&turn_3_b["state"], "mech_b")["pos"],
        json!({"x": 2, "y": 4})
    );
    assert!(turn_3_b["state"]["units"]
        .as_array()
        .expect("units")
        .iter()
        .all(|unit| unit["id"] != json!("spawn_t3_5_4")));

    let clear = itb(
        &daemon,
        &creds,
        &["act", "mech_c", "--move", "0,4", "--attack", "2,4"],
    );
    anchored_ok(&clear, "level 09 turn 3 mech_c", 11);
    assert_contains_all(
        &clear.stdout,
        &[
            "ACT: mech_c move to (0,4), attack (2,4)",
            "DAMAGE: mech_b (mech) HP 2->1 (-1); spawn_t3_2_3 (enemy) HP 2->0 (-2, KILLED)",
            "DEATHS: spawn_t3_2_3 (enemy) at (2,3)",
        ],
        "level 09 turn 3 mech_c",
    );
    let turn_3_c = status_json(&daemon, &creds);
    assert_eq!(turn_3_c["event_seq"], json!(11));
    assert_eq!(
        find_unit(&turn_3_c["state"], "mech_c")["pos"],
        json!({"x": 0, "y": 4})
    );
    assert!(turn_3_c["state"]["units"]
        .as_array()
        .expect("units")
        .iter()
        .all(|unit| unit["id"] != json!("spawn_t3_2_3")));

    let repair_a3 = itb(
        &daemon,
        &creds,
        &["act", "mech_a", "--move", "0,0", "--repair"],
    );
    anchored_ok(&repair_a3, "level 09 turn 3 mech_a", 12);
    assert_contains_all(
        &repair_a3.stdout,
        &["mech_a (Punch, HP=3, Move=3) at (0,0) [ACTED]"],
        "level 09 turn 3 mech_a",
    );
    let turn_3_a = status_json(&daemon, &creds);
    assert_eq!(turn_3_a["event_seq"], json!(12));
    assert_eq!(find_unit(&turn_3_a["state"], "mech_a")["hp"], json!(3));
    assert_eq!(
        find_unit(&turn_3_a["state"], "mech_a")["pos"],
        json!({"x": 0, "y": 0})
    );

    let end_turn_3 = itb(&daemon, &creds, &["end"]);
    anchored_ok(&end_turn_3, "level 09 end turn 3", 13);
    assert_contains_all(
        &end_turn_3.stdout,
        &[
            "END: enemies resolved; outcome PLAYING",
            "DAMAGE: mech_c (mech) HP 3->2 (-1)",
            "[TURN 4/4 | GRID_HP: 6/6 | STATUS: PLAYING]",
        ],
        "level 09 end turn 3",
    );
    let turn_4 = status_json(&daemon, &creds);
    assert_state_sanitized(&turn_4["state"], "level 09 turn 4 state");
    assert_eq!(turn_4["event_seq"], json!(13));
    assert_eq!(turn_4["state"]["status"], json!("PLAYING"));
    assert_eq!(turn_4["state"]["turn"], json!(4));
    assert_eq!(find_unit(&turn_4["state"], "mech_b")["hp"], json!(1));
    assert_eq!(
        find_unit(&turn_4["state"], "mech_b")["pos"],
        json!({"x": 2, "y": 4})
    );
    assert_eq!(find_unit(&turn_4["state"], "mech_c")["hp"], json!(2));
    assert_eq!(
        find_unit(&turn_4["state"], "mech_c")["pos"],
        json!({"x": 0, "y": 4})
    );

    let end_turn_4 = itb(&daemon, &creds, &["end"]);
    anchored_ok(&end_turn_4, "level 09 end turn 4", 14);
    assert_contains_all(
        &end_turn_4.stdout,
        &[
            "END: enemies resolved; outcome WIN",
            "TAGS: CLEAN_HANDS",
            "DIFF: no board changes",
            "[TURN 4/4 | GRID_HP: 6/6 | STATUS: WIN]",
        ],
        "level 09 end turn 4",
    );
    let finished = status_json(&daemon, &creds);
    assert_state_sanitized(&finished["state"], "level 09 finished state");
    assert_eq!(finished["event_seq"], json!(14));
    assert_eq!(finished["state"]["status"], json!("WIN"));
    assert_eq!(finished["state"]["phase"], json!("COMBAT"));
    assert_eq!(finished["state"]["turn"], json!(4));
    assert_eq!(finished["state"]["grid_hp"], json!(6));
    assert_eq!(
        finished["state"]["tags"],
        json!(["WATER_KILL", "BODY_BLOCK", "CHAIN_COMBO", "CLEAN_HANDS", "SPAWN_BLOCK"])
    );
    assert_eq!(find_unit(&finished["state"], "mech_a")["hp"], json!(3));
    assert_eq!(find_unit(&finished["state"], "mech_b")["hp"], json!(1));
    assert_eq!(find_unit(&finished["state"], "mech_c")["hp"], json!(2));
    assert_eq!(
        find_unit(&finished["state"], "mech_a")["pos"],
        json!({"x": 0, "y": 0})
    );
    assert_eq!(
        find_unit(&finished["state"], "mech_b")["pos"],
        json!({"x": 2, "y": 4})
    );
    assert_eq!(
        find_unit(&finished["state"], "mech_c")["pos"],
        json!({"x": 0, "y": 4})
    );
    assert!(finished["state"]["units"]
        .as_array()
        .expect("units")
        .iter()
        .all(|unit| unit["side"] == json!("mech")));

    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 14, "expected 14 events: {events:?}");
    let types: Vec<&str> = events
        .iter()
        .map(|event| event["event_type"].as_str().expect("event_type string"))
        .collect();
    assert_eq!(
        types,
        vec![
            "deploy", "act", "act", "act", "end", "act", "act", "act", "end", "act", "act", "act",
            "end", "end"
        ],
        "event sequence must match the winning command sequence"
    );
    for (index, event) in events.iter().enumerate() {
        assert_event_has_required_fields(event);
        assert_eq!(event["event_seq"], json!((index + 1) as u64));
    }
    assert_eq!(
        events[0]["payload"]["placements"],
        json!({"mech_a": {"x": 2, "y": 1}, "mech_b": {"x": 0, "y": 5}, "mech_c": {"x": 3, "y": 5}})
    );
    assert_eq!(events[0]["payload"]["thought"], json!("hold the line"));
    let opening = &events[0]["payload"]["opening"];
    assert_eq!(opening["version"], json!(1));
    assert_eq!(opening["final_status"], json!("PLAYING"));
    assert_eq!(opening["steps"].as_array().map(Vec::len), Some(2));
    assert_eq!(opening["steps"][0]["actor_id"], json!("bug_shooter"));
    assert_eq!(opening["steps"][0]["result"], json!("resolved"));
    assert_eq!(opening["steps"][0]["diff"]["damage"][0]["unit_id"], json!("mech_a"));
    assert_eq!(opening["steps"][0]["diff"]["damage"][0]["hp_before"], json!(3));
    assert_eq!(opening["steps"][0]["diff"]["damage"][0]["hp_after"], json!(1));
    assert_eq!(opening["steps"][1]["actor_id"], json!("bug_water"));
    assert_eq!(opening["steps"][1]["result"], json!("resolved"));
    assert!(opening["state_after_opening"].is_object());
    assert_state_sanitized(&opening["state_before_opening"], "level 09 opening before");
    assert_state_sanitized(&opening["state_after_opening"], "level 09 opening after");
    assert_state_sanitized(&opening["steps"][0]["state_after"], "level 09 opening step 0");
    assert_state_sanitized(&opening["steps"][1]["state_after"], "level 09 opening step 1");
    assert_eq!(events[0]["board_snapshot"], deployed["state"]);
    assert_state_sanitized(&events[0]["board_snapshot"], "level 09 deploy snapshot");
    assert_eq!(events[0]["tags"], json!(["BODY_BLOCK"]));
    assert_eq!(events[2]["tags"], json!(["WATER_KILL"]));
    assert_eq!(events[4]["tags"], json!(["SPAWN_BLOCK"]));
    assert_eq!(events[6]["tags"], json!(["CHAIN_COMBO"]));
    assert_eq!(events[13]["tags"], json!(["CLEAN_HANDS"]));
    assert_eq!(events[13]["board_snapshot"], finished["state"]);

    let score = fetch_score(daemon.base_url(), &creds.session_id);
    assert_eq!(score["session_id"], json!(creds.session_id));
    assert_eq!(score["level_id"], json!(LEVEL_09_ID));
    assert_eq!(score["model_name"], json!(MODEL_NAME));
    assert_eq!(score["seed"], json!(41));
    assert_eq!(score["status"], json!("WIN"));
    assert_eq!(score["win"], json!(true));
    assert_eq!(score["grid_hp"], json!(6));
    assert_eq!(score["grid_hp_max"], json!(6));
    assert_eq!(score["mechs_alive"], json!(3));
    assert_eq!(score["mechs_total"], json!(3));
    assert_eq!(score["enemies_alive"], json!(0));
    assert_eq!(
        score["tags"],
        json!(["WATER_KILL", "BODY_BLOCK", "CHAIN_COMBO", "CLEAN_HANDS", "SPAWN_BLOCK"])
    );
    assert_eq!(score["sim_calls"], json!(0));
    assert_eq!(score["illegal_calls"], json!(0));
    assert_eq!(score["turns_used"], json!(4));
    assert_eq!(score["max_turns"], json!(4));
    assert_eq!(score["event_seq"], json!(14));
    assert_eq!(score["anchor"], json!("[event_seq=14]"));
    assert_eq!(score["buildings_remaining"], json!(1));
    assert_eq!(score["buildings_total"], json!(1));
    assert_eq!(score["total_score"], json!(250));
    assert_eq!(
        score["score_breakdown"],
        json!({
            "win_bonus": 100,
            "grid_bonus": 60,
            "mech_bonus": 15,
            "tag_bonus": 75,
            "sim_penalty": 0,
            "illegal_penalty": 0,
        })
    );
}
