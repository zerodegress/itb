//! End-to-end tests that launch the real itb-daemon and itb binaries.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tempfile::TempDir;

const LEVEL_ID: &str = "01_water_kill";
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
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_ID, MODEL_NAME, 7);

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
    let daemon = Daemon::start();
    let base_url = daemon.base_url().to_string();
    let (session_a, session_b) = std::thread::scope(|scope| {
        let first = scope.spawn(|| create_session(&base_url, LEVEL_ID, "e2e-model-a", 11));
        let second = scope.spawn(|| create_session(&base_url, LEVEL_ID, "e2e-model-b", 22));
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
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_ID, MODEL_NAME, 3);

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
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_ID, MODEL_NAME, 4);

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
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_ID, MODEL_NAME, 5);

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
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_ID, MODEL_NAME, 42);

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
    assert_eq!(score["level_id"], json!(LEVEL_ID));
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
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_ID, MODEL_NAME, 13);

    let initial = status_json(&daemon, &creds);
    assert_eq!(initial["event_seq"], json!(0));
    let initial_unit = find_unit(&initial["state"], "mech_a");
    assert_eq!(initial_unit["pos"], json!({"x": 2, "y": 0}));
    assert_eq!(initial_unit["moved"], json!(false));

    let act = itb(&daemon, &creds, &["act", "mech_a", "--move", "2,1", "--json"]);
    assert_cli_ok(&act, "move-only act");
    let acted = parse_json(&act.stdout);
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
    assert_eq!(last_anchor(&undo.stdout, "undo stdout"), 2);

    let after_undo = status_json(&daemon, &creds);
    assert_eq!(after_undo["event_seq"], json!(2));
    assert_eq!(after_undo["state"]["status"], json!("PLAYING"));
    assert_eq!(after_undo["state"]["illegal_commands"], json!(0));
    let restored = find_unit(&after_undo["state"], "mech_a");
    assert_eq!(restored["pos"], json!({"x": 2, "y": 0}));
    assert_eq!(restored["moved"], json!(false));
    assert_eq!(restored["acted"], json!(false));
    assert!(restored["move_origin"].is_null());
    assert_eq!(restored["hp"], json!(3));

    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 2, "expected act and undo events: {events:?}");
    assert_eq!(events[0]["event_type"], json!("act"));
    assert_event_has_required_fields(&events[1]);
    assert_eq!(events[1]["event_type"], json!("undo"));
    assert_eq!(events[1]["event_seq"], json!(2));
    assert_eq!(events[1]["tags"], json!([]));
    assert_eq!(events[1]["payload"]["unit_id"], json!("mech_a"));
    assert_eq!(events[1]["payload"]["new_tags"], json!([]));
    assert_eq!(events[1]["board_snapshot"], after_undo["state"]);

    let json_undo = itb(&daemon, &creds, &["undo", "mech_a", "--json"]);
    assert_cli_failed(&json_undo, "undo without a move");
    assert!(
        json_undo.stderr.contains("has not moved"),
        "undo failure must explain the missing move: {}",
        json_undo.describe()
    );
    assert!(
        json_undo.stderr.contains("[event_seq=3]"),
        "undo failure must carry the anchor: {}",
        json_undo.describe()
    );

    let act = itb(
        &daemon,
        &creds,
        &["act", "mech_a", "--move", "2,1", "--attack", "2,2"],
    );
    assert_cli_ok(&act, "winning act");
    assert_eq!(last_anchor(&act.stdout, "winning act stdout"), 4);
    let end = itb(&daemon, &creds, &["end"]);
    assert_cli_ok(&end, "end after undo");
    assert!(
        end.stdout.contains("WIN"),
        "end after undo must report WIN: {}",
        end.describe()
    );
    assert_eq!(last_anchor(&end.stdout, "end stdout"), 5);
    let finished = status_json(&daemon, &creds);
    assert_eq!(finished["state"]["status"], json!("WIN"));
    assert_eq!(finished["event_seq"], json!(5));
    let score = fetch_score(daemon.base_url(), &creds.session_id);
    assert_eq!(score["win"], json!(true));
    assert_eq!(score["illegal_calls"], json!(1), "undo without move is illegal: {score}");
}

#[test]
fn repair_flag_reaches_daemon_and_combined_attack_is_adjudicated_there() {
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_ID, MODEL_NAME, 17);

    let combined = itb(
        &daemon,
        &creds,
        &["sim", "mech_a", "--attack", "2,2", "--repair", "--json"],
    );
    assert_cli_failed(&combined, "sim repair with attack");
    assert_no_ansi(&combined, "sim repair with attack");
    let combined_body = parse_json(&combined.stderr);
    assert_eq!(combined_body["ok"], json!(false));
    let combined_error = combined_body["error"]
        .as_str()
        .unwrap_or_else(|| panic!("missing error text: {}", combined.describe()));
    assert!(
        combined_error.contains("cannot combine repair and attack"),
        "daemon, not clap, must reject the combination: {}",
        combined.describe()
    );
    assert!(combined_error.ends_with("[event_seq=1]"), "anchor: {combined_error}");
    let after_error = status_json(&daemon, &creds);
    assert_eq!(after_error["event_seq"], json!(1));
    assert_eq!(after_error["state"]["illegal_commands"], json!(1));

    let sim = itb(&daemon, &creds, &["sim", "mech_a", "--repair", "--json"]);
    assert_cli_ok(&sim, "sim repair");
    let sim_body = parse_json(&sim.stdout);
    assert_eq!(sim_body["ok"], json!(true));
    assert_eq!(sim_body["event_seq"], json!(2));
    assert_eq!(
        find_unit(&sim_body["state"], "mech_a")["acted"],
        json!(true),
        "simulated repair marks the mech acted: {}",
        sim.describe()
    );
    let after_sim = status_json(&daemon, &creds);
    assert_eq!(after_sim["event_seq"], json!(2));
    assert_eq!(after_sim["state"]["illegal_commands"], json!(1));
    assert_eq!(after_sim["state"]["units"][0]["pos"], json!({"x": 2, "y": 0}));
    assert_eq!(
        find_unit(&after_sim["state"], "mech_a")["acted"],
        json!(false),
        "sim repair must not mark the real mech acted"
    );

    let act = itb(&daemon, &creds, &["act", "mech_a", "--repair"]);
    assert_cli_ok(&act, "act repair");
    assert!(
        act.stdout.contains("ACT:") && act.stdout.contains("repair"),
        "act repair stdout must announce the repair: {}",
        act.describe()
    );
    assert_eq!(last_anchor(&act.stdout, "act repair stdout"), 3);
    let after_act = status_json(&daemon, &creds);
    assert_eq!(after_act["event_seq"], json!(3));
    let repaired = find_unit(&after_act["state"], "mech_a");
    assert_eq!(repaired["acted"], json!(true));
    assert_eq!(repaired["hp"], json!(3));
    assert_eq!(repaired["pos"], json!({"x": 2, "y": 0}));

    let events = event_lines(&daemon, &creds.session_id);
    assert_eq!(events.len(), 3, "error, sim and act events: {events:?}");
    assert_eq!(events[0]["event_type"], json!("error"));
    assert_eq!(events[0]["payload"]["endpoint"], json!("sim"));
    assert_eq!(events[1]["event_type"], json!("sim"));
    assert_eq!(events[1]["payload"]["repair"], json!(true));
    assert_eq!(events[1]["tags"], json!([]));
    assert_eq!(events[2]["event_type"], json!("act"));
    assert_eq!(events[2]["payload"]["repair"], json!(true));
    assert_eq!(events[2]["payload"]["move"], Value::Null);
    assert_eq!(events[2]["payload"]["attack"], Value::Null);
    assert_event_has_required_fields(&events[2]);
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
    let daemon = Daemon::start();
    let creds = create_session(daemon.base_url(), LEVEL_ID, MODEL_NAME, 29);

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
#[ignore = "Phase 4: requires daemon --levels-dir and a deploy-zone level"]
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
    let deployed = parse_json(&deploy.stdout);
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
    let deploy_text = deployed["text"]
        .as_str()
        .unwrap_or_else(|| panic!("deploy response missing text: {deployed}"));
    assert!(deploy_text.contains("DEPLOY"), "deploy text: {deploy_text}");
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
}
