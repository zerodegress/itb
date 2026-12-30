use super::*;
use axum::body::{to_bytes, Body};
use axum::http::{HeaderValue, Method, Request};
use serde_json::{json, Value};
use tower::ServiceExt;

fn test_state() -> (Arc<AppState>, tempfile::TempDir) {
    let directory = tempfile::tempdir().expect("temp dir");
    let state = Arc::new(AppState {
        data_dir: directory.path().to_path_buf(),
        sessions: Mutex::new(HashMap::new()),
    });
    (state, directory)
}

async fn send(
    router: &Router,
    method: Method,
    uri: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    for (name, value) in headers {
        builder = builder.header(*name, *value);
    }
    let request = builder
        .body(Body::from(body.to_string()))
        .expect("request builds");
    let response = router.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body reads");
    let value = serde_json::from_slice(&bytes).expect("json body");
    (status, value)
}

async fn create_session(router: &Router, level_id: &str) -> (String, String) {
    let body = json!({
        "level_id": level_id,
        "model_name": "test-model",
        "seed": 11,
    })
    .to_string();
    let (status, value) = send(router, Method::POST, "/api/v1/sessions", &[], &body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(0));
    let session_id = value["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let token = value["token"].as_str().expect("token").to_string();
    (session_id, token)
}

fn auth<'a>(session_id: &'a str, token: &'a str) -> Vec<(&'a str, &'a str)> {
    vec![("x-session-id", session_id), ("x-session-token", token)]
}

fn read_events(directory: &tempfile::TempDir, session_id: &str) -> Vec<Value> {
    let path = directory
        .path()
        .join(session_id)
        .join("engine_events.jsonl");
    let content = std::fs::read_to_string(path).expect("event log");
    content
        .lines()
        .map(|line| serde_json::from_str(line).expect("event line"))
        .collect()
}

fn make_session(directory: &tempfile::TempDir, max_turns: u32) -> Session {
    let level = itb_core::builtin_level("01_water_kill")
        .expect("level loads")
        .expect("level exists");
    let mut state = new_game(&level).expect("state builds");
    state.max_turns = max_turns;
    let session_id = "sess_test_reset".to_string();
    let session_dir = directory.path().join(&session_id);
    std::fs::create_dir_all(&session_dir).expect("session dir");
    let log_path = session_dir.join("engine_events.jsonl");
    std::fs::File::create(&log_path).expect("log file");
    Session {
        session_id,
        token: "a".repeat(64),
        level_id: "01_water_kill".to_string(),
        model_name: "test-model".to_string(),
        seed: 3,
        state,
        event_seq: 0,
        consecutive_errors: 0,
        illegal_calls: 0,
        sim_calls: 0,
        sim_calls_this_turn: 0,
        log_path,
    }
}

#[tokio::test]
async fn create_status_and_auth_errors() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    assert!(session_id.starts_with("sess_"));
    assert_eq!(token.len(), 64);
    assert!(token
        .chars()
        .all(|character| character.is_ascii_hexdigit() && !character.is_ascii_uppercase()));
    let log_path = directory
        .path()
        .join(&session_id)
        .join("engine_events.jsonl");
    assert!(log_path.exists());
    assert_eq!(std::fs::read_to_string(&log_path).expect("log"), "");

    let (status, value) = send(
        &router,
        Method::GET,
        "/api/v1/status",
        &auth(&session_id, &token),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(0));
    assert_eq!(value["state"]["status"], json!("PLAYING"));
    let text = value["text"].as_str().expect("text");
    assert!(text.ends_with("[event_seq=0]"));
    assert!(text.contains("STATUS: PLAYING"));

    let (status, value) = send(&router, Method::GET, "/api/v1/status", &[], "").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(value["ok"], json!(false));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("invalid or missing session credentials"));
    assert!(error.ends_with("[event_seq=0]"));

    let (status, value) = send(
        &router,
        Method::GET,
        "/api/v1/status",
        &auth(&session_id, "wrong"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));

    let bad = json!({"level_id": "missing", "model_name": "m", "seed": 1}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/sessions", &[], &bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));

    let bad = json!({"level_id": "01_water_kill", "model_name": " ", "seed": 1}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/sessions", &[], &bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));

    let bad = "{\"level_id\": 5}";
    let (status, value) = send(&router, Method::POST, "/api/v1/sessions", &[], bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));

    let (status, value) = send(&router, Method::GET, "/nope", &[], "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(value["ok"], json!(false));
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));

    let (status, _) = send(&router, Method::POST, "/api/v1/status", &[], "").await;
    assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED);

    let (status, value) = send(
        &router,
        Method::GET,
        "/api/v1/sessions/sess_missing/score",
        &[],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));
    assert_eq!(
        std::fs::read_dir(directory.path())
            .expect("data dir")
            .count(),
        1
    );
}

#[tokio::test]
async fn sim_is_isolated_and_logged() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);
    let (_, original) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    let original_state = original["state"].clone();
    let sim_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1},
        "attack": {"x": 2, "y": 2}
    })
    .to_string();
    for expected_seq in 1..=3u64 {
        let (status, value) = send(&router, Method::POST, "/api/v1/sim", &headers, &sim_body).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(value["ok"], json!(true));
        assert_eq!(value["event_seq"], json!(expected_seq));
        assert_eq!(value["tags"], json!([]));
        assert_eq!(value["diff"]["tags"], json!(["WATER_KILL"]));
        assert_eq!(value["diff"]["grid_hp_before"], json!(3));
        assert_eq!(value["diff"]["grid_hp_after"], json!(3));
        assert_eq!(value["diff"]["damage"][0]["unit_id"], json!("bug_1"));
        assert_eq!(value["diff"]["damage"][0]["hp_before"], json!(3));
        assert_eq!(value["diff"]["damage"][0]["hp_after"], json!(0));
        assert_eq!(value["diff"]["damage"][0]["killed"], json!(true));
        assert_eq!(value["diff"]["deaths"][0]["unit_id"], json!("bug_1"));
        assert_eq!(value["state"]["status"], json!("PLAYING"));
        let text = value["text"].as_str().expect("text");
        assert!(text.starts_with("SIM"));
        assert!(text.contains("TAGS: WATER_KILL (predicted)"));
        assert!(text.ends_with(&format!("[event_seq={expected_seq}]")));
        let units = value["state"]["units"].as_array().expect("units");
        assert!(units.iter().all(|unit| unit["id"] != json!("bug_1")));
        let mech = units
            .iter()
            .find(|unit| unit["id"] == json!("mech_a"))
            .expect("mech present");
        assert_eq!(mech["pos"], json!({"x": 2, "y": 1}));
        assert_eq!(mech["acted"], json!(true));
    }
    let (_, after) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(after["state"], original_state);
    assert_eq!(after["event_seq"], json!(3));
    let real_units = after["state"]["units"].as_array().expect("units");
    let bug = real_units
        .iter()
        .find(|unit| unit["id"] == json!("bug_1"))
        .expect("bug present");
    assert_eq!(bug["hp"], json!(3));
    assert_eq!(bug["pos"], json!({"x": 2, "y": 2}));
    let real_mech = real_units
        .iter()
        .find(|unit| unit["id"] == json!("mech_a"))
        .expect("mech present");
    assert_eq!(real_mech["pos"], json!({"x": 2, "y": 0}));
    assert_eq!(real_mech["acted"], json!(false));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 3);
    for (index, event) in events.iter().enumerate() {
        assert_eq!(event["event_seq"], json!(index as u64 + 1));
        assert_eq!(event["event_type"], json!("sim"));
        assert_eq!(event["tags"], json!([]));
        assert!(event.get("board_snapshot").is_none());
        assert_eq!(event["payload"]["diff"]["tags"], json!(["WATER_KILL"]));
        assert_eq!(event["payload"]["unit_id"], json!("mech_a"));
        assert!(event["payload"].get("thought").is_none());
    }

    let (status, score) = send(
        &router,
        Method::GET,
        &format!("/api/v1/sessions/{session_id}/score"),
        &[],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(score["sim_calls"], json!(3));
    assert_eq!(score["illegal_calls"], json!(0));
    assert_eq!(score["event_seq"], json!(3));
    assert_eq!(score["tags"], json!([]));
    assert_eq!(score["status"], json!("PLAYING"));
    assert_eq!(score["win"], json!(false));
    assert_eq!(score["total_score"], json!(34));
}

#[tokio::test]
async fn act_end_score_and_terminal() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);
    let act_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1},
        "attack": {"x": 2, "y": 2},
        "thought": "push into water"
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &act_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(1));
    assert_eq!(value["new_tags"], json!(["WATER_KILL"]));
    assert_eq!(value["tags"], json!(["WATER_KILL"]));
    assert_eq!(value["diff"]["tags"], json!(["WATER_KILL"]));
    assert_eq!(value["diff"]["damage"][0]["unit_id"], json!("bug_1"));
    assert_eq!(value["diff"]["damage"][0]["hp_after"], json!(0));
    assert_eq!(
        value["diff"]["displacements"][0]["unit_id"],
        json!("mech_a")
    );
    assert_eq!(
        value["diff"]["displacements"][0]["from"],
        json!({"x": 2, "y": 0})
    );
    assert_eq!(
        value["diff"]["displacements"][0]["to"],
        json!({"x": 2, "y": 1})
    );
    assert_eq!(value["diff"]["threat_building_before"], json!(1));
    assert_eq!(value["diff"]["threat_building_after"], json!(0));
    assert_eq!(value["diff"]["threat_ids_before"], json!(["bug_1"]));
    assert_eq!(value["diff"]["threat_ids_after"], json!([]));
    assert_eq!(value["state"]["status"], json!("PLAYING"));
    assert_eq!(value["state"]["tags"], json!(["WATER_KILL"]));
    let text = value["text"].as_str().expect("text");
    assert!(text.starts_with("ACT"));
    assert!(text.contains("TAGS: WATER_KILL"));
    assert!(text.contains("DAMAGE: bug_1"));
    assert!(text.ends_with("[event_seq=1]"));

    let (status, value) = send(&router, Method::POST, "/api/v1/end", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(2));
    assert_eq!(value["new_tags"], json!(["CLEAN_HANDS"]));
    assert_eq!(value["tags"], json!(["CLEAN_HANDS"]));
    assert_eq!(value["diff"]["tags"], json!(["CLEAN_HANDS"]));
    assert_eq!(value["state"]["status"], json!("WIN"));
    let text = value["text"].as_str().expect("text");
    assert!(text.starts_with("END"));
    assert!(text.contains("TAGS: CLEAN_HANDS"));
    assert!(text.contains("WIN"));
    assert!(text.ends_with("[event_seq=2]"));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event_type"], json!("act"));
    assert_eq!(events[0]["event_seq"], json!(1));
    assert_eq!(events[0]["tags"], json!(["WATER_KILL"]));
    assert_eq!(events[0]["payload"]["thought"], json!("push into water"));
    assert_eq!(events[0]["payload"]["new_tags"], json!(["WATER_KILL"]));
    assert_eq!(events[0]["board_snapshot"]["status"], json!("PLAYING"));
    assert!(events[0]["payload"].get("diff").is_some());
    assert_eq!(events[1]["event_type"], json!("end"));
    assert_eq!(events[1]["tags"], json!(["CLEAN_HANDS"]));
    assert_eq!(events[1]["payload"]["outcome"], json!("WIN"));
    assert_eq!(events[1]["payload"]["new_tags"], json!(["CLEAN_HANDS"]));
    assert_eq!(events[1]["board_snapshot"]["status"], json!("WIN"));

    let (status, score) = send(
        &router,
        Method::GET,
        &format!("/api/v1/sessions/{session_id}/score"),
        &[],
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(score["session_id"], json!(session_id));
    assert_eq!(score["level_id"], json!("01_water_kill"));
    assert_eq!(score["model_name"], json!("test-model"));
    assert_eq!(score["seed"], json!(11));
    assert_eq!(score["status"], json!("WIN"));
    assert_eq!(score["win"], json!(true));
    assert_eq!(score["grid_hp"], json!(3));
    assert_eq!(score["grid_hp_max"], json!(3));
    assert_eq!(score["buildings_remaining"], json!(1));
    assert_eq!(score["buildings_total"], json!(1));
    assert_eq!(score["mechs_alive"], json!(2));
    assert_eq!(score["mechs_total"], json!(2));
    assert_eq!(score["enemies_alive"], json!(0));
    assert_eq!(score["tags"], json!(["WATER_KILL", "CLEAN_HANDS"]));
    assert_eq!(score["illegal_calls"], json!(0));
    assert_eq!(score["sim_calls"], json!(0));
    assert_eq!(score["turns_used"], json!(1));
    assert_eq!(score["max_turns"], json!(1));
    assert_eq!(score["event_seq"], json!(2));
    assert_eq!(score["total_score"], json!(170));
    assert_eq!(
        score["score_breakdown"],
        json!({"win_bonus": 100, "grid_bonus": 30, "mech_bonus": 10, "tag_bonus": 30, "sim_penalty": 0, "illegal_penalty": 0})
    );
    assert_eq!(score["anchor"], json!("[event_seq=2]"));
    assert!(score.get("ok").is_none());

    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &act_body).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(value["ok"], json!(false));
    assert_eq!(value["event_seq"], json!(2));
    assert_eq!(value["status"], json!("WIN"));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("session is WIN and cannot accept further actions"));
    assert!(error.ends_with("[event_seq=2]"));

    let (status, value) = send(&router, Method::POST, "/api/v1/end", &headers, "").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=2]"));

    let (status, value) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(2));
    assert_eq!(value["state"]["status"], json!("WIN"));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 2);
}

#[tokio::test]
async fn five_illegal_calls_break_circuit() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);
    let bad_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 5}
    })
    .to_string();
    for attempt in 1..=5u64 {
        let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &bad_body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let error = value["error"].as_str().expect("error");
        assert!(error.contains("Valid reachable tiles:"));
        if attempt < 5 {
            assert_eq!(value["event_seq"], json!(attempt));
            assert!(error.ends_with(&format!("[event_seq={attempt}]")));
            assert!(value.get("circuit_broken").is_none());
        } else {
            assert_eq!(value["event_seq"], json!(6));
            assert_eq!(value["circuit_broken"], json!(true));
            assert_eq!(value["status"], json!("CIRCUIT_BROKEN"));
            assert!(error.contains("CIRCUIT_BROKEN"));
            assert!(error.ends_with("[event_seq=6]"));
        }
    }

    let (status, value) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(6));
    assert_eq!(value["state"]["status"], json!("CIRCUIT_BROKEN"));
    assert_eq!(value["state"]["illegal_commands"], json!(5));

    let valid_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1}
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &valid_body).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(value["event_seq"], json!(6));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("session is CIRCUIT_BROKEN"));
    assert!(error.ends_with("[event_seq=6]"));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 6);
    for (index, event) in events.iter().enumerate() {
        assert_eq!(event["event_seq"], json!(index as u64 + 1));
    }
    for event in events.iter().take(5) {
        assert_eq!(event["event_type"], json!("error"));
        assert_eq!(event["tags"], json!([]));
        assert!(event.get("board_snapshot").is_none());
        assert_eq!(event["payload"]["endpoint"], json!("act"));
        assert!(event["payload"]["message"]
            .as_str()
            .expect("message")
            .contains("Valid reachable tiles:"));
    }
    assert_eq!(events[5]["event_type"], json!("circuit_break"));
    assert_eq!(events[5]["payload"]["reason"], json!("consecutive_errors"));
    assert_eq!(events[5]["payload"]["count"], json!(5));
    assert_eq!(events[5]["tags"], json!([]));
    assert_eq!(
        events[5]["board_snapshot"]["status"],
        json!("CIRCUIT_BROKEN")
    );
    assert_eq!(events[5]["board_snapshot"]["illegal_commands"], json!(5));

    let (_, score) = send(
        &router,
        Method::GET,
        &format!("/api/v1/sessions/{session_id}/score"),
        &[],
        "",
    )
    .await;
    assert_eq!(score["illegal_calls"], json!(5));
    assert_eq!(score["sim_calls"], json!(0));
    assert_eq!(score["win"], json!(false));
    assert_eq!(score["status"], json!("CIRCUIT_BROKEN"));
    assert_eq!(score["event_seq"], json!(6));
    assert_eq!(score["tags"], json!([]));
    assert_eq!(score["total_score"], json!(15));
}

#[tokio::test]
async fn sixth_sim_breaks_circuit_without_replay() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);
    let sim_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1},
        "attack": {"x": 2, "y": 2}
    })
    .to_string();
    for expected_seq in 1..=5u64 {
        let (status, value) = send(&router, Method::POST, "/api/v1/sim", &headers, &sim_body).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(value["event_seq"], json!(expected_seq));
    }
    let (status, value) = send(&router, Method::POST, "/api/v1/sim", &headers, &sim_body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["event_seq"], json!(7));
    assert_eq!(value["status"], json!("CIRCUIT_BROKEN"));
    assert_eq!(value["circuit_broken"], json!(true));
    let error = value["error"].as_str().expect("error");
    assert!(error.to_lowercase().contains("limit"));
    assert!(error.contains("CIRCUIT_BROKEN"));
    assert!(error.ends_with("[event_seq=7]"));

    let (status, value) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(7));
    assert_eq!(value["state"]["status"], json!("CIRCUIT_BROKEN"));
    assert_eq!(value["state"]["grid_hp"], json!(3));
    assert_eq!(value["state"]["turn"], json!(1));
    assert_eq!(value["state"]["tags"], json!([]));
    assert_eq!(value["state"]["illegal_commands"], json!(1));
    let units = value["state"]["units"].as_array().expect("units");
    let mech = units
        .iter()
        .find(|unit| unit["id"] == json!("mech_a"))
        .expect("mech present");
    assert_eq!(mech["pos"], json!({"x": 2, "y": 0}));
    assert_eq!(mech["acted"], json!(false));
    let bug = units
        .iter()
        .find(|unit| unit["id"] == json!("bug_1"))
        .expect("bug present");
    assert_eq!(bug["pos"], json!({"x": 2, "y": 2}));
    assert_eq!(bug["hp"], json!(3));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 7);
    for event in events.iter().take(5) {
        assert_eq!(event["event_type"], json!("sim"));
        assert!(event.get("board_snapshot").is_none());
    }
    assert_eq!(events[5]["event_type"], json!("error"));
    assert_eq!(events[5]["payload"]["endpoint"], json!("sim"));
    assert!(events[5]["payload"]["message"]
        .as_str()
        .expect("message")
        .to_lowercase()
        .contains("limit"));
    assert!(events[5].get("board_snapshot").is_none());
    assert_eq!(events[6]["event_type"], json!("circuit_break"));
    assert_eq!(events[6]["payload"]["reason"], json!("sim_limit"));
    assert_eq!(
        events[6]["board_snapshot"]["status"],
        json!("CIRCUIT_BROKEN")
    );

    let (_, score) = send(
        &router,
        Method::GET,
        &format!("/api/v1/sessions/{session_id}/score"),
        &[],
        "",
    )
    .await;
    assert_eq!(score["sim_calls"], json!(5));
    assert_eq!(score["illegal_calls"], json!(1));
    assert_eq!(score["event_seq"], json!(7));
    assert_eq!(score["win"], json!(false));
    assert_eq!(score["tags"], json!([]));
    assert_eq!(score["total_score"], json!(25));
}

#[tokio::test]
async fn malformed_requests_are_logged_and_counted() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);

    let (status, value) = send(&router, Method::POST, "/api/v1/sim", &[], "{").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));
    assert!(read_events(&directory, &session_id).is_empty());

    let (status, value) = send(&router, Method::POST, "/api/v1/sim", &headers, "{").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["event_seq"], json!(1));
    assert!(value["error"]
        .as_str()
        .expect("error")
        .starts_with("invalid request body:"));

    let (status, value) = send(
        &router,
        Method::POST,
        "/api/v1/act",
        &headers,
        "{\"unit_id\": 5}",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["event_seq"], json!(2));

    let (status, value) = send(&router, Method::POST, "/api/v1/end", &headers, "not json").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["event_seq"], json!(3));

    let (status, value) = send(&router, Method::POST, "/api/v1/end", &headers, "  \n ").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(4));
    assert_eq!(value["new_tags"], json!([]));
    assert_eq!(value["state"]["status"], json!("WIN"));
    let text = value["text"].as_str().expect("text");
    assert!(text.contains("TAGS: none"));
    assert!(text.contains("WIN"));
    assert!(text.ends_with("[event_seq=4]"));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 4);
    assert_eq!(events[0]["event_type"], json!("error"));
    assert_eq!(events[0]["payload"]["endpoint"], json!("sim"));
    assert!(events[0]["payload"]["message"]
        .as_str()
        .expect("message")
        .contains("invalid request body"));
    assert_eq!(events[0]["payload"]["raw_body"], json!("{"));
    assert!(events[0].get("board_snapshot").is_none());
    assert_eq!(events[0]["tags"], json!([]));
    assert_eq!(events[1]["payload"]["endpoint"], json!("act"));
    assert_eq!(events[2]["payload"]["endpoint"], json!("end"));
    assert_eq!(events[3]["event_type"], json!("end"));
    assert_eq!(events[3]["tags"], json!([]));
    assert_eq!(events[3]["payload"]["outcome"], json!("WIN"));
    assert_eq!(events[3]["board_snapshot"]["tags"], json!([]));

    let (_, score) = send(
        &router,
        Method::GET,
        &format!("/api/v1/sessions/{session_id}/score"),
        &[],
        "",
    )
    .await;
    assert_eq!(score["illegal_calls"], json!(3));
    assert_eq!(score["sim_calls"], json!(0));
    assert_eq!(score["win"], json!(true));
    assert_eq!(score["tags"], json!([]));
    assert_eq!(score["grid_hp"], json!(2));
    assert_eq!(score["total_score"], json!(115));
    assert_eq!(score["score_breakdown"]["grid_bonus"], json!(20));
    assert_eq!(score["score_breakdown"]["illegal_penalty"], json!(15));
}

#[tokio::test]
async fn valid_act_resets_consecutive_errors() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);
    let bad_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 5}
    })
    .to_string();
    let act_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1},
        "attack": {"x": 2, "y": 2}
    })
    .to_string();
    for _ in 0..4 {
        let (status, _) = send(&router, Method::POST, "/api/v1/act", &headers, &bad_body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &act_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(5));
    for attempt in 0u64..4 {
        let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &bad_body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(value["event_seq"], json!(6 + attempt));
        assert!(value.get("circuit_broken").is_none());
    }
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &bad_body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["circuit_broken"], json!(true));
    assert_eq!(value["event_seq"], json!(11));
    let (_, status_value) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status_value["state"]["status"], json!("CIRCUIT_BROKEN"));
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 11);
    assert_eq!(events[4]["event_type"], json!("act"));
    assert_eq!(events[10]["event_type"], json!("circuit_break"));
    assert_eq!(events[10]["payload"]["reason"], json!("consecutive_errors"));
    assert_eq!(events[10]["payload"]["count"], json!(5));
}

#[tokio::test]
async fn sim_does_not_reset_consecutive_errors() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);
    let bad_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 5}
    })
    .to_string();
    let sim_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1},
        "attack": {"x": 2, "y": 2}
    })
    .to_string();
    for _ in 0..4 {
        let (status, _) = send(&router, Method::POST, "/api/v1/act", &headers, &bad_body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, value) = send(&router, Method::POST, "/api/v1/sim", &headers, &sim_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(5));
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &bad_body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["circuit_broken"], json!(true));
    assert_eq!(value["event_seq"], json!(7));
    assert!(value["error"]
        .as_str()
        .expect("error")
        .contains("CIRCUIT_BROKEN"));
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 7);
    assert_eq!(events[3]["event_type"], json!("error"));
    assert_eq!(events[4]["event_type"], json!("sim"));
    assert_eq!(events[5]["event_type"], json!("error"));
    assert_eq!(events[6]["event_type"], json!("circuit_break"));
    assert_eq!(events[6]["payload"]["reason"], json!("consecutive_errors"));
    assert_eq!(events[6]["payload"]["count"], json!(5));
    let (_, status_value) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status_value["state"]["status"], json!("CIRCUIT_BROKEN"));
}

#[tokio::test]
async fn end_resets_sim_calls_only_when_turn_advances() {
    let (_state, directory) = test_state();
    let mut session = make_session(&directory, 2);
    session.sim_calls = 5;
    session.sim_calls_this_turn = 5;
    let act_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1}
    })
    .to_string();
    let response = handle_act(&mut session, act_body.as_bytes());
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(session.state.status, GameStatus::Playing);
    assert_eq!(session.sim_calls_this_turn, 5);
    assert_eq!(session.sim_calls, 5);
    let response = handle_end(&mut session, b"");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(session.state.status, GameStatus::Playing);
    assert_eq!(session.state.turn, 2);
    assert_eq!(session.state.max_turns, 2);
    assert_eq!(session.sim_calls_this_turn, 0);
    let events = read_events(&directory, &session.session_id);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event_type"], json!("act"));
    assert_eq!(events[1]["event_type"], json!("end"));
    assert_eq!(events[1]["payload"]["outcome"], json!("PLAYING"));
    assert_eq!(events[1]["board_snapshot"]["turn"], json!(2));
}

#[tokio::test]
async fn max_turns_guard_breaks_circuit_without_error_event() {
    let (state, directory) = test_state();
    let mut session = make_session(&directory, 2);
    session.state.turn = 3;
    let session_id = session.session_id.clone();
    let token = session.token.clone();
    {
        let mut sessions = state.sessions.lock().expect("sessions");
        sessions.insert(session_id.clone(), Arc::new(Mutex::new(session)));
    }
    let mut headers = HeaderMap::new();
    headers.insert(
        "x-session-id",
        HeaderValue::from_str(&session_id).expect("header"),
    );
    headers.insert(
        "x-session-token",
        HeaderValue::from_str(&token).expect("header"),
    );
    let state_for_check = state.clone();
    let response = handle_action(state, headers, Bytes::from_static(b"{}"), Endpoint::Sim);
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body");
    let value: Value = serde_json::from_slice(&body).expect("json");
    assert_eq!(value["event_seq"], json!(1));
    assert_eq!(value["circuit_broken"], json!(true));
    assert_eq!(value["status"], json!("CIRCUIT_BROKEN"));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("exceeds max_turns"));
    assert!(error.contains("CIRCUIT_BROKEN"));
    assert!(error.ends_with("[event_seq=1]"));
    let stored = state_for_check
        .sessions
        .lock()
        .expect("sessions")
        .get(&session_id)
        .cloned()
        .expect("session exists");
    let stored = stored.lock().expect("session lock");
    assert_eq!(stored.state.status, GameStatus::CircuitBroken);
    assert_eq!(stored.event_seq, 1);
    assert_eq!(stored.illegal_calls, 0);
    assert_eq!(stored.consecutive_errors, 0);
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event_type"], json!("circuit_break"));
    assert_eq!(events[0]["payload"]["reason"], json!("max_turns_exceeded"));
    assert_eq!(events[0]["payload"]["turn"], json!(3));
    assert_eq!(events[0]["payload"]["max_turns"], json!(2));
    assert_eq!(events[0]["tags"], json!([]));
    assert_eq!(
        events[0]["board_snapshot"]["status"],
        json!("CIRCUIT_BROKEN")
    );
}
