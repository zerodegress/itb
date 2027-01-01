use super::*;
use axum::body::{to_bytes, Body};
use axum::http::{HeaderValue, Method, Request};
use serde_json::{json, Value};
use tower::ServiceExt;

fn test_state() -> (Arc<AppState>, tempfile::TempDir) {
    let directory = tempfile::tempdir().expect("temp dir");
    let mut levels = load_level_catalog(None).expect("builtin levels load");
    let legacy = crate::legacy_water_kill_level();
    levels.insert(legacy.id.clone(), legacy);
    let state = Arc::new(AppState {
        data_dir: directory.path().to_path_buf(),
        levels,
        sessions: Mutex::new(HashMap::new()),
    });
    (state, directory)
}

fn test_state_with_level(level_json: &str) -> (Arc<AppState>, tempfile::TempDir) {
    let directory = tempfile::tempdir().expect("temp dir");
    let mut levels = load_level_catalog(None).expect("builtin levels load");
    let level = itb_core::parse_level(level_json).expect("custom test level parses");
    levels.insert(level.id.clone(), level);
    let state = Arc::new(AppState {
        data_dir: directory.path().to_path_buf(),
        levels,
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
    let context = format!("{method} {uri}");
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
    assert_sanitized(&value, &context);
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
        .map(|line| {
            let event: Value = serde_json::from_str(line).expect("event line");
            assert_sanitized(&event, "engine_events.jsonl");
            event
        })
        .collect()
}

fn assert_sanitized(value: &Value, context: &str) {
    match value {
        Value::Object(object) => {
            for forbidden in ["spawn_schedule", "hazards", "intent_schedule"] {
                assert!(
                    !object.contains_key(forbidden),
                    "{context}: leaked state key {forbidden}: {value}"
                );
            }
            if let Some(spawns) = object.get("active_spawns") {
                let spawns = spawns
                    .as_array()
                    .unwrap_or_else(|| panic!("{context}: active_spawns must be an array: {value}"));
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
                assert_sanitized(nested, context);
            }
        }
        Value::Array(items) => {
            for item in items {
                assert_sanitized(item, context);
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
    let spawns = state["active_spawns"]
        .as_array()
        .unwrap_or_else(|| panic!("{context}: active_spawns must be an array: {state}"));
    for spawn in spawns {
        let entry = spawn
            .as_object()
            .unwrap_or_else(|| panic!("{context}: active_spawns item must be an object: {state}"));
        let mut keys: Vec<&str> = entry.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec!["pos", "turn"],
            "{context}: active_spawns items must contain only turn and pos: {state}"
        );
    }
    assert_sanitized(state, context);
}

fn make_session(directory: &tempfile::TempDir, max_turns: u32) -> Session {
    let level = crate::legacy_water_kill_level();
    let mut state = new_game(&level).expect("state builds");
    state.max_turns = max_turns;
    let mechs_total = state.units.iter().filter(|unit| unit.is_mech()).count() as u32;
    let session_id = "sess_test_reset".to_string();
    let session_dir = directory.path().join(&session_id);
    std::fs::create_dir_all(&session_dir).expect("session dir");
    let log_path = session_dir.join("engine_events.jsonl");
    std::fs::File::create(&log_path).expect("log file");
    Session {
        session_id,
        token: "a".repeat(64),
        level_id: "01_water_kill".to_string(),
        mechs_total,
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
    assert_eq!(value["resolution"]["version"], json!(1));
    assert_eq!(value["resolution"]["steps"], json!([]));
    assert_state_sanitized(
        &value["resolution"]["state_before_resolution"],
        "end resolution before state",
    );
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
    assert_eq!(events[1]["payload"]["resolution"], value["resolution"]);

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
async fn end_response_and_event_report_authoritative_steps() {
    let (state, directory) = test_state_with_level(END_RESOLUTION_LEVEL);
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "test_end_resolution").await;
    let headers = auth(&session_id, &token);
    let (status, before) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_state_sanitized(&before["state"], "end resolution before status");

    let (status, value) = send(&router, Method::POST, "/api/v1/end", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(1));
    let resolution = &value["resolution"];
    assert_eq!(resolution["version"], json!(1));
    assert_eq!(resolution["state_before_resolution"], before["state"]);
    assert_state_sanitized(
        &resolution["state_before_resolution"],
        "end resolution before resolution",
    );
    let steps = resolution["steps"].as_array().expect("resolution steps");
    assert_eq!(steps.len(), 5, "{steps:#?}");
    for (index, step) in steps.iter().enumerate() {
        let expected_kind = match index {
            0 => "hazard",
            1 => "enemy",
            2 | 3 | 4 => "spawn",
            _ => unreachable!(),
        };
        assert_eq!(step["kind"], json!(expected_kind), "step {index}");
        assert!(step["diff"].is_object(), "step {index} needs a diff");
        assert_state_sanitized(
            &step["state_after"],
            &format!("end resolution step {index} state_after"),
        );
    }

    let hazard = &steps[0];
    assert_eq!(hazard["result"], json!("resolved"));
    assert_eq!(hazard["hazard"]["kind"], json!("airstrike"));
    assert_eq!(hazard["diff"]["deaths"][0]["unit_id"], json!("bug_dead"));
    assert_eq!(hazard["diff"]["damage"][0]["unit_id"], json!("bug_dead"));
    assert_eq!(hazard["diff"]["damage"][0]["damage"], json!(1));
    assert!(hazard["state_after"]["units"]
        .as_array()
        .expect("units")
        .iter()
        .all(|unit| unit["id"] != "bug_dead"));

    let enemy = &steps[1];
    assert_eq!(enemy["actor_id"], json!("bug_spit"));
    assert_eq!(enemy["result"], json!("resolved"));
    assert_eq!(enemy["intent"]["kind"], json!("projectile"));
    assert_eq!(enemy["diff"]["damage"][0]["unit_id"], json!("mech_a"));
    assert_eq!(enemy["diff"]["damage"][0]["damage"], json!(1));
    assert_eq!(state_unit(&enemy["state_after"], "mech_a")["hp"], json!(2));
    assert_eq!(state_unit(&enemy["state_after"], "bug_spit")["hp"], json!(2));

    let blocked_enemy = &steps[2];
    assert_eq!(blocked_enemy["unit_id"], json!("spawn_t2_0_3"));
    assert_eq!(blocked_enemy["pos"], json!({"x": 0, "y": 3}));
    assert_eq!(blocked_enemy["result"], json!("blocked"));
    assert_eq!(blocked_enemy["occupant_id"], json!("bug_spit"));
    assert_eq!(blocked_enemy["diff"]["damage"][0]["unit_id"], json!("bug_spit"));
    assert_eq!(blocked_enemy["diff"]["damage"][0]["hp_before"], json!(2));
    assert_eq!(blocked_enemy["diff"]["damage"][0]["hp_after"], json!(1));
    assert_eq!(blocked_enemy["diff"]["deaths"], json!([]));
    assert_eq!(state_unit(&blocked_enemy["state_after"], "bug_spit")["hp"], json!(1));
    assert!(blocked_enemy["state_after"]["units"]
        .as_array()
        .expect("units")
        .iter()
        .all(|unit| unit["id"] != "spawn_t2_0_3"));

    let spawned = &steps[3];
    assert_eq!(spawned["unit_id"], json!("spawn_t2_0_5"));
    assert_eq!(spawned["result"], json!("spawned"));
    assert_eq!(spawned["enemy_kind"], json!("melee_bug"));
    assert_eq!(spawned["diff"]["spawned_units"][0]["unit_id"], json!("spawn_t2_0_5"));
    assert_eq!(state_unit(&spawned["state_after"], "spawn_t2_0_5")["pos"], json!({"x": 0, "y": 5}));
    assert_eq!(state_unit(&spawned["state_after"], "spawn_t2_0_5")["intent"], Value::Null);

    let blocked_mech = &steps[4];
    assert_eq!(blocked_mech["unit_id"], json!("spawn_t2_5_5"));
    assert_eq!(blocked_mech["result"], json!("blocked"));
    assert_eq!(blocked_mech["occupant_id"], json!("mech_b"));
    assert_eq!(blocked_mech["diff"]["damage"][0]["unit_id"], json!("mech_b"));
    assert_eq!(state_unit(&blocked_mech["state_after"], "mech_b")["hp"], json!(1));
    assert!(blocked_mech["diff"]["tags"].is_array());

    assert_eq!(value["state"]["turn"], json!(2));
    assert_eq!(value["state"]["status"], json!("PLAYING"));
    assert!(value["new_tags"].as_array().expect("tags").contains(&json!("SPAWN_BLOCK")));
    let spawned_final = state_unit(&value["state"], "spawn_t2_0_5");
    assert!(spawned_final["intent"].is_object());
    assert!(value["state"]["active_spawns"]
        .as_array()
        .expect("active spawns")
        .iter()
        .all(|spawn| spawn.as_object().expect("spawn").len() == 2));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event_type"], json!("end"));
    assert_eq!(events[0]["payload"]["resolution"], value["resolution"]);
    assert_eq!(events[0]["payload"]["outcome"], json!("PLAYING"));
    assert_eq!(events[0]["board_snapshot"], value["state"]);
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
    assert_sanitized(&value, "max turns circuit break");
    assert_state_sanitized(&value["state"], "max turns circuit break state");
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

const DEPLOY_LEVEL: &str = r#"{
  "id": "test_deploy",
  "name": "Deploy Test",
  "max_turns": 2,
  "grid_hp": 3,
  "terrain": ["......", "......", "......", "......", "......", "......"],
  "mech_a": {"x": 0, "y": 5},
  "mech_b": {"x": 1, "y": 5},
  "enemies": [
    {
      "id": "bug_1",
      "hp": 2,
      "pos": {"x": 4, "y": 4},
      "intents": [
        {"order": 1, "kind": "melee", "damage": 1, "dir": "west"},
        {"order": 1, "kind": "melee", "damage": 1, "dir": "west"}
      ]
    }
  ],
  "deploy_zone": [{"x": 1, "y": 1}, {"x": 2, "y": 1}, {"x": 3, "y": 1}]
}"#;

const END_RESOLUTION_LEVEL: &str = r#"{
  "id": "test_end_resolution",
  "name": "End Resolution Test",
  "max_turns": 2,
  "grid_hp": 5,
  "terrain": ["......", "......", "......", "......", "......", "......"],
  "mech_a": {"x": 3, "y": 3},
  "mech_b": {"x": 5, "y": 5},
  "enemies": [
    {
      "id": "bug_dead",
      "hp": 1,
      "pos": {"x": 1, "y": 1},
      "intents": [
        {"order": 1, "kind": "melee", "damage": 1, "dir": "east"},
        {"order": 1, "kind": "melee", "damage": 1, "dir": "east"}
      ]
    },
    {
      "id": "bug_spit",
      "hp": 2,
      "pos": {"x": 0, "y": 3},
      "intents": [
        {"order": 2, "kind": "projectile", "damage": 1, "dir": "east"},
        {"order": 2, "kind": "projectile", "damage": 1, "dir": "east"}
      ]
    }
  ],
  "hazards": [{
    "kind": "airstrike",
    "turn": 1,
    "targets": [{"x": 1, "y": 1}]
  }],
  "spawn_schedule": [
    {"turn": 2, "pos": {"x": 0, "y": 3}},
    {"turn": 2, "pos": {"x": 5, "y": 5}},
    {"turn": 2, "pos": {"x": 0, "y": 5}}
  ]
}"#;

const OPENING_LEVEL: &str = r#"{
  "id": "test_opening",
  "name": "Opening Test",
  "max_turns": 2,
  "grid_hp": 5,
  "terrain": ["......", "......", "......", "......", "......", "......"],
  "mech_a": {"x": 0, "y": 5},
  "mech_b": {"x": 1, "y": 5},
  "enemies": [
    {
      "id": "bug_killer",
      "hp": 2,
      "pos": {"x": 0, "y": 2},
      "intents": [
        {"order": 1, "kind": "melee", "damage": 1, "dir": "east"},
        {"order": 1, "kind": "melee", "damage": 1, "dir": "east"}
      ]
    },
    {
      "id": "bug_victim",
      "hp": 1,
      "pos": {"x": 1, "y": 2},
      "intents": [
        {"order": 2, "kind": "melee", "damage": 1, "dir": "north"},
        {"order": 2, "kind": "melee", "damage": 1, "dir": "north"}
      ]
    },
    {
      "id": "bug_attacker",
      "hp": 2,
      "pos": {"x": 2, "y": 2},
      "intents": [
        {"order": 3, "kind": "melee", "damage": 1, "dir": "north"},
        {"order": 3, "kind": "melee", "damage": 1, "dir": "north"}
      ]
    },
    {
      "id": "bug_frozen",
      "hp": 2,
      "pos": {"x": 5, "y": 5},
      "statuses": ["Frozen"],
      "intents": [
        {"order": 4, "kind": "melee", "damage": 1, "dir": "north"},
        {"order": 4, "kind": "melee", "damage": 1, "dir": "north"}
      ]
    }
  ],
  "deploy_zone": [{"x": 1, "y": 1}, {"x": 2, "y": 1}]
}"#;

const OPENING_LOSE_LEVEL: &str = r#"{
  "id": "test_opening_lose",
  "name": "Opening Lose",
  "max_turns": 1,
  "grid_hp": 5,
  "terrain": ["......", "......", "......", "......", "......", "......"],
  "mech_a": {"x": 0, "y": 5},
  "mech_b": {"x": 1, "y": 5},
  "enemies": [
    {
      "id": "bug_a",
      "hp": 2,
      "pos": {"x": 1, "y": 2},
      "intents": [{"order": 1, "kind": "melee", "damage": 3, "dir": "north"}]
    },
    {
      "id": "bug_b",
      "hp": 2,
      "pos": {"x": 2, "y": 2},
      "intents": [{"order": 2, "kind": "melee", "damage": 2, "dir": "north"}]
    }
  ],
  "deploy_zone": [{"x": 1, "y": 1}, {"x": 2, "y": 1}]
}"#;

const OPENING_AI_LEVEL: &str = r#"{
  "id": "test_opening_ai",
  "name": "Opening AI Refresh",
  "max_turns": 1,
  "grid_hp": 5,
  "terrain": ["......", "......", "......", "......", "......", "......"],
  "mech_a": {"x": 4, "y": 4},
  "mech_b": {"x": 5, "y": 5},
  "enemies": [
    {
      "id": "bug_s",
      "hp": 2,
      "pos": {"x": 5, "y": 0},
      "enemy_kind": "spitter",
      "base_damage": 9,
      "move_range": 3,
      "intents": [{"order": 5, "kind": "melee", "damage": 1, "dir": "north"}]
    },
    {
      "id": "bug_ai",
      "hp": 2,
      "pos": {"x": 3, "y": 3},
      "enemy_kind": "melee_bug",
      "base_damage": 2,
      "move_range": 1
    }
  ],
  "deploy_zone": [{"x": 0, "y": 0}, {"x": 1, "y": 0}]
}"#;

fn opening_state() -> GameState {
    let level = itb_core::parse_level(OPENING_LEVEL).expect("opening level parses");
    new_game(&level).expect("opening state builds")
}

fn opening_lose_state() -> GameState {
    let level = itb_core::parse_level(OPENING_LOSE_LEVEL).expect("lose level parses");
    new_game(&level).expect("lose state builds")
}

fn opening_ai_state() -> GameState {
    let level = itb_core::parse_level(OPENING_AI_LEVEL).expect("ai level parses");
    new_game(&level).expect("ai state builds")
}

fn deploying_state() -> GameState {
    let level = itb_core::parse_level(DEPLOY_LEVEL).expect("deploy level parses");
    new_game(&level).expect("deploy state builds")
}

fn damaged_mech_state() -> GameState {
    let level = crate::legacy_water_kill_level();
    let mut state = new_game(&level).expect("state builds");
    let mech = state
        .units
        .iter_mut()
        .find(|unit| unit.id == "mech_a")
        .expect("mech_a present");
    mech.hp = 1;
    mech.statuses.insert(itb_core::UnitStatus::OnFire);
    mech.statuses.insert(itb_core::UnitStatus::Acid);
    mech.statuses.insert(itb_core::UnitStatus::Frozen);
    state
}

fn session_from_state(
    directory: &tempfile::TempDir,
    session_id: &str,
    level_id: &str,
    state: GameState,
) -> Session {
    let session_dir = directory.path().join(session_id);
    std::fs::create_dir_all(&session_dir).expect("session dir");
    let log_path = session_dir.join("engine_events.jsonl");
    std::fs::File::create(&log_path).expect("log file");
    let mechs_total = state.units.iter().filter(|unit| unit.is_mech()).count() as u32;
    Session {
        session_id: session_id.to_string(),
        token: "b".repeat(64),
        level_id: level_id.to_string(),
        mechs_total,
        model_name: "test-model".to_string(),
        seed: 7,
        state,
        event_seq: 0,
        consecutive_errors: 0,
        illegal_calls: 0,
        sim_calls: 0,
        sim_calls_this_turn: 0,
        log_path,
    }
}

fn register_session(app: &AppState, session: Session) -> (String, String) {
    let session_id = session.session_id.clone();
    let token = session.token.clone();
    let mut sessions = app.sessions.lock().expect("sessions");
    sessions.insert(session_id.clone(), Arc::new(Mutex::new(session)));
    (session_id, token)
}

fn register_deploy_session(
    app: &AppState,
    directory: &tempfile::TempDir,
    session_id: &str,
) -> (String, String) {
    let session = session_from_state(directory, session_id, "test_deploy", deploying_state());
    register_session(app, session)
}

fn with_session_mut(app: &AppState, session_id: &str, update: impl FnOnce(&mut Session)) {
    let session_arc = {
        let sessions = app.sessions.lock().expect("sessions");
        sessions.get(session_id).expect("session exists").clone()
    };
    let mut session = session_arc.lock().expect("session lock");
    update(&mut session);
}

fn session_counters(app: &AppState, session_id: &str) -> (u64, u32, u32, u32, u32) {
    let session_arc = {
        let sessions = app.sessions.lock().expect("sessions");
        sessions.get(session_id).expect("session exists").clone()
    };
    let session = session_arc.lock().expect("session lock");
    (
        session.event_seq,
        session.consecutive_errors,
        session.illegal_calls,
        session.sim_calls,
        session.sim_calls_this_turn,
    )
}

fn state_unit<'a>(state: &'a Value, unit_id: &str) -> &'a Value {
    state["units"]
        .as_array()
        .expect("units")
        .iter()
        .find(|unit| unit["id"] == json!(unit_id))
        .expect("unit present")
}

#[tokio::test]
async fn undo_endpoint_success_errors_and_auth() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);
    let undo_body = json!({"unit_id": "mech_a"}).to_string();

    let (status, value) =
        send(&router, Method::POST, "/api/v1/undo", &[], &undo_body).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(value["ok"], json!(false));
    assert_eq!(value["event_seq"], json!(0));
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));

    let (status, value) = send(
        &router,
        Method::POST,
        "/api/v1/undo",
        &auth(&session_id, "wrong"),
        &undo_body,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(value["event_seq"], json!(0));
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));
    assert!(read_events(&directory, &session_id).is_empty());

    let move_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1}
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &move_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(1));
    let moved = state_unit(&value["state"], "mech_a");
    assert_eq!(moved["pos"], json!({"x": 2, "y": 1}));
    assert_eq!(moved["moved"], json!(true));
    assert_eq!(moved["acted"], json!(false));

    let unknown_body = json!({"unit_id": "nobody"}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/undo", &headers, &unknown_body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["event_seq"], json!(2));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("unknown unit: nobody"));
    assert!(error.ends_with("[event_seq=2]"));
    assert_eq!(value["state"]["illegal_commands"], json!(1));
    assert_eq!(session_counters(&state, &session_id), (2, 1, 1, 0, 0));

    let (status, value) = send(&router, Method::POST, "/api/v1/undo", &headers, &undo_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(3));
    assert_eq!(value["new_tags"], json!([]));
    assert_eq!(value["tags"], json!([]));
    assert_eq!(value["diff"]["tags"], json!([]));
    assert_eq!(
        value["diff"]["displacements"][0]["unit_id"],
        json!("mech_a")
    );
    assert_eq!(
        value["diff"]["displacements"][0]["from"],
        json!({"x": 2, "y": 1})
    );
    assert_eq!(
        value["diff"]["displacements"][0]["to"],
        json!({"x": 2, "y": 0})
    );
    let restored = state_unit(&value["state"], "mech_a");
    assert_eq!(restored["pos"], json!({"x": 2, "y": 0}));
    assert_eq!(restored["moved"], json!(false));
    assert_eq!(restored["acted"], json!(false));
    let text = value["text"].as_str().expect("text");
    assert!(text.starts_with("UNDO: mech_a"));
    assert!(text.contains("TAGS: none"));
    assert!(text.contains("DISPLACEMENTS: mech_a (mech) (2,1)->(2,0)"));
    assert!(text.ends_with("[event_seq=3]"));
    let undo_state = value["state"].clone();
    assert_eq!(session_counters(&state, &session_id), (3, 0, 1, 0, 0));

    let (status, value) = send(&router, Method::POST, "/api/v1/undo", &headers, &undo_body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["event_seq"], json!(4));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("mech_a has not moved this turn"));
    assert!(error.ends_with("[event_seq=4]"));
    assert_eq!(session_counters(&state, &session_id), (4, 1, 2, 0, 0));

    let (status, value) = send(
        &router,
        Method::POST,
        "/api/v1/undo",
        &headers,
        "{\"unit_id\": 5}",
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["event_seq"], json!(5));
    let error = value["error"].as_str().expect("error");
    assert!(error.starts_with("invalid request body:"));
    assert!(error.ends_with("[event_seq=5]"));
    assert_eq!(session_counters(&state, &session_id), (5, 2, 3, 0, 0));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 5);
    assert_eq!(events[0]["event_type"], json!("act"));
    assert_eq!(events[0]["event_seq"], json!(1));
    assert_eq!(events[1]["event_type"], json!("error"));
    assert_eq!(events[1]["event_seq"], json!(2));
    assert_eq!(events[1]["payload"]["endpoint"], json!("undo"));
    assert!(events[1]["payload"]["message"]
        .as_str()
        .expect("message")
        .contains("unknown unit: nobody"));
    assert_eq!(events[1]["tags"], json!([]));
    assert!(events[1].get("board_snapshot").is_none());
    assert_eq!(events[2]["event_type"], json!("undo"));
    assert_eq!(events[2]["event_seq"], json!(3));
    assert_eq!(events[2]["tags"], json!([]));
    assert_eq!(events[2]["payload"]["unit_id"], json!("mech_a"));
    assert_eq!(events[2]["payload"]["new_tags"], json!([]));
    assert_eq!(
        events[2]["payload"]["diff"]["displacements"][0]["from"],
        json!({"x": 2, "y": 1})
    );
    assert_eq!(events[2]["board_snapshot"], undo_state);
    assert_eq!(events[3]["event_type"], json!("error"));
    assert_eq!(events[3]["payload"]["endpoint"], json!("undo"));
    assert!(events[3]["payload"]["message"]
        .as_str()
        .expect("message")
        .contains("has not moved this turn"));
    assert_eq!(events[4]["event_type"], json!("error"));
    assert!(events[4]["payload"]["message"]
        .as_str()
        .expect("message")
        .starts_with("invalid request body:"));

    let (status, value) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(5));
    assert_eq!(value["state"]["status"], json!("PLAYING"));
    assert_eq!(value["state"]["illegal_commands"], json!(3));
    assert_eq!(state_unit(&value["state"], "mech_a")["pos"], json!({"x": 2, "y": 0}));
}

#[tokio::test]
async fn deploying_phase_blocks_actions_and_deploy_resets_counters() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let (session_id, token) = register_deploy_session(&state, &directory, "sess_deploy_phase");
    let headers = auth(&session_id, &token);
    let deploy_auth_body =
        json!({"placements": {"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}}})
            .to_string();
    let (status, value) =
        send(&router, Method::POST, "/api/v1/deploy", &[], &deploy_auth_body).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(value["ok"], json!(false));
    assert_eq!(value["event_seq"], json!(0));
    assert!(value["error"]
        .as_str()
        .expect("error")
        .ends_with("[event_seq=0]"));
    let (status, value) = send(
        &router,
        Method::POST,
        "/api/v1/deploy",
        &auth(&session_id, "wrong"),
        &deploy_auth_body,
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(value["event_seq"], json!(0));
    assert!(read_events(&directory, &session_id).is_empty());

    let (status, value) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["state"]["phase"], json!("DEPLOYING"));
    assert_eq!(value["state"]["turn"], json!(0));

    let action_body = json!({"unit_id": "mech_a"}).to_string();
    let cases = [
        ("/api/v1/sim", action_body.as_str(), "sim"),
        ("/api/v1/act", action_body.as_str(), "act"),
        ("/api/v1/end", "", "end"),
        ("/api/v1/undo", action_body.as_str(), "undo"),
    ];
    for (index, (uri, body, endpoint)) in cases.iter().enumerate() {
        let (status, value) = send(&router, Method::POST, uri, &headers, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(value["ok"], json!(false));
        assert_eq!(value["event_seq"], json!(index as u64 + 1));
        assert_eq!(value["status"], json!("PLAYING"));
        assert!(value.get("circuit_broken").is_none());
        let error = value["error"].as_str().expect("error");
        assert!(error.contains("deployment is required before this action"));
        assert!(error.ends_with(&format!("[event_seq={}]", index + 1)));
        assert_eq!(value["state"]["phase"], json!("DEPLOYING"));
        assert_eq!(value["state"]["turn"], json!(0));
        assert_eq!(value["state"]["illegal_commands"], json!(index as u64 + 1));
        let _ = endpoint;
    }
    let mut events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 4);
    for (index, (_, _, endpoint)) in cases.iter().enumerate() {
        assert_eq!(events[index]["event_type"], json!("error"));
        assert_eq!(events[index]["event_seq"], json!(index as u64 + 1));
        assert_eq!(events[index]["payload"]["endpoint"], json!(endpoint));
        assert!(events[index]["payload"]["message"]
            .as_str()
            .expect("message")
            .contains("deployment is required before this action"));
        assert_eq!(events[index]["tags"], json!([]));
        assert!(events[index].get("board_snapshot").is_none());
    }
    assert_eq!(session_counters(&state, &session_id), (4, 4, 4, 0, 0));

    with_session_mut(&state, &session_id, |session| {
        session.sim_calls = 5;
        session.sim_calls_this_turn = 5;
    });
    let deploy_body = json!({
        "placements": {"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}},
        "thought": "hold the line"
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/deploy", &headers, &deploy_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(5));
    assert_eq!(value["state"]["phase"], json!("COMBAT"));
    assert_eq!(value["state"]["turn"], json!(1));
    assert_eq!(value["new_tags"], json!([]));
    assert_eq!(value["tags"], json!([]));
    assert_eq!(value["diff"]["tags"], json!([]));
    assert_eq!(
        value["diff"]["displacements"][0]["unit_id"],
        json!("mech_a")
    );
    assert_eq!(
        value["diff"]["displacements"][0]["from"],
        json!({"x": 0, "y": 5})
    );
    assert_eq!(
        value["diff"]["displacements"][0]["to"],
        json!({"x": 1, "y": 1})
    );
    assert_eq!(
        value["diff"]["displacements"][1]["unit_id"],
        json!("mech_b")
    );
    assert_eq!(
        value["diff"]["displacements"][1]["from"],
        json!({"x": 1, "y": 5})
    );
    assert_eq!(
        value["diff"]["displacements"][1]["to"],
        json!({"x": 2, "y": 1})
    );
    assert_eq!(
        state_unit(&value["state"], "mech_a")["pos"],
        json!({"x": 1, "y": 1})
    );
    assert_eq!(
        state_unit(&value["state"], "mech_b")["pos"],
        json!({"x": 2, "y": 1})
    );
    let text = value["text"].as_str().expect("text");
    assert!(text.starts_with("DEPLOY: mech_a -> (1,1), mech_b -> (2,1)"));
    assert!(text.contains("OPENING: bugs acted (1 resolved, 0 skipped); outcome PLAYING"));
    assert!(text.contains("OPENING_STEP: bug_1 resolved; no damage"));
    assert!(text.contains("TAGS: none"));
    assert!(text.ends_with("[event_seq=5]"));
    assert_eq!(session_counters(&state, &session_id), (5, 0, 4, 5, 0));

    events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 5);
    let deploy_event = &events[4];
    assert_eq!(deploy_event["event_type"], json!("deploy"));
    assert_eq!(deploy_event["event_seq"], json!(5));
    assert_eq!(deploy_event["tags"], json!([]));
    assert_eq!(
        deploy_event["payload"]["placements"],
        json!({"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}})
    );
    assert_eq!(deploy_event["payload"]["thought"], json!("hold the line"));
    assert_eq!(deploy_event["payload"]["new_tags"], json!([]));
    assert!(deploy_event["payload"].get("diff").is_some());
    assert_eq!(deploy_event["payload"]["opening"], value["opening"]);
    assert_eq!(value["opening"]["version"], json!(1));
    assert_eq!(value["opening"]["final_status"], json!("PLAYING"));
    let opening_steps = value["opening"]["steps"].as_array().expect("steps");
    assert_eq!(opening_steps.len(), 1);
    assert_eq!(opening_steps[0]["actor_id"], json!("bug_1"));
    assert_eq!(opening_steps[0]["result"], json!("resolved"));
    assert_eq!(opening_steps[0]["diff"]["tags"], json!([]));
    assert_eq!(value["opening"]["initial_enemies"][0]["unit_id"], json!("bug_1"));
    assert_eq!(value["opening"]["placements"][0]["unit_id"], json!("mech_a"));
    assert_eq!(value["opening"]["placements"][1]["unit_id"], json!("mech_b"));
    assert_eq!(value["opening"]["state_before_opening"]["turn"], json!(1));
    assert_eq!(value["opening"]["state_after_opening"]["phase"], json!("COMBAT"));
    assert_eq!(value["opening"]["state_after_opening"]["turn"], json!(1));
    assert_eq!(value["opening"]["state_after_opening"]["status"], json!("PLAYING"));
    assert_eq!(deploy_event["board_snapshot"], value["state"]);

    let (status, value) = send(&router, Method::POST, "/api/v1/deploy", &headers, &deploy_body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["event_seq"], json!(6));
    assert_eq!(value["state"]["phase"], json!("COMBAT"));
    assert!(value.get("circuit_broken").is_none());
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("game is not in the deploying phase"));
    assert!(error.ends_with("[event_seq=6]"));
    assert_eq!(session_counters(&state, &session_id), (6, 1, 5, 5, 0));
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 6);
    assert_eq!(events[5]["event_type"], json!("error"));
    assert_eq!(events[5]["payload"]["endpoint"], json!("deploy"));
    assert!(events[5]["payload"]["message"]
        .as_str()
        .expect("message")
        .contains("game is not in the deploying phase"));
}

#[tokio::test]
async fn deploy_invalid_placements_use_invalid_action_and_breaker() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let (session_id, token) = register_deploy_session(&state, &directory, "sess_deploy_invalid");
    let headers = auth(&session_id, &token);
    let bodies = [
        json!({}).to_string(),
        json!({"placements": {"mech_a": {"x": 1, "y": 1}}}).to_string(),
        json!({
            "placements": {
                "mech_a": {"x": 1, "y": 1},
                "mech_b": {"x": 2, "y": 1},
                "bug_1": {"x": 3, "y": 1}
            }
        })
        .to_string(),
        json!({"placements": {"mech_a": {"x": 0, "y": 0}, "mech_b": {"x": 2, "y": 1}}})
            .to_string(),
        json!({"placements": {"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 1, "y": 1}}})
            .to_string(),
    ];
    let expected = [
        "invalid request body",
        "missing deployment for mech_b",
        "unknown deployment target bug_1",
        "outside the deploy zone",
        "used more than once",
    ];
    for (index, (body, needle)) in bodies.iter().zip(expected.iter()).enumerate() {
        let (status, value) = send(&router, Method::POST, "/api/v1/deploy", &headers, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(value["ok"], json!(false));
        assert_eq!(value["state"]["phase"], json!("DEPLOYING"));
        assert_eq!(value["state"]["turn"], json!(0));
        let error = value["error"].as_str().expect("error");
        assert!(error.contains(needle), "error {error} should contain {needle}");
        if index < 4 {
            assert_eq!(value["event_seq"], json!(index as u64 + 1));
            assert!(value.get("circuit_broken").is_none());
            assert!(error.ends_with(&format!("[event_seq={}]", index + 1)));
        } else {
            assert_eq!(value["event_seq"], json!(6));
            assert_eq!(value["circuit_broken"], json!(true));
            assert_eq!(value["status"], json!("CIRCUIT_BROKEN"));
            assert!(error.contains("CIRCUIT_BROKEN"));
            assert!(error.ends_with("[event_seq=6]"));
        }
    }
    assert_eq!(session_counters(&state, &session_id), (6, 5, 5, 0, 0));
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 6);
    for (index, needle) in expected.iter().enumerate() {
        assert_eq!(events[index]["event_type"], json!("error"));
        assert_eq!(events[index]["event_seq"], json!(index as u64 + 1));
        assert_eq!(events[index]["payload"]["endpoint"], json!("deploy"));
        assert!(events[index]["payload"]["message"]
            .as_str()
            .expect("message")
            .contains(needle));
        assert_eq!(events[index]["tags"], json!([]));
        assert!(events[index].get("board_snapshot").is_none());
    }
    assert_eq!(events[5]["event_type"], json!("circuit_break"));
    assert_eq!(events[5]["payload"]["reason"], json!("consecutive_errors"));
    assert_eq!(events[5]["board_snapshot"]["status"], json!("CIRCUIT_BROKEN"));
    assert_eq!(events[5]["board_snapshot"]["phase"], json!("DEPLOYING"));
}

#[tokio::test]
async fn deploy_opening_payload_matches_event_and_per_step_diffs() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let session = session_from_state(
        &directory,
        "sess_opening_payload",
        "test_opening",
        opening_state(),
    );
    let (session_id, token) = register_session(&state, session);
    let headers = auth(&session_id, &token);
    let body = json!({
        "placements": {"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}},
        "thought": "hold the line"
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/deploy", &headers, &body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(1));
    let opening = &value["opening"];
    assert_eq!(opening["version"], json!(1));
    assert_eq!(opening["final_status"], json!("PLAYING"));
    let initial_enemies = opening["initial_enemies"]
        .as_array()
        .expect("initial enemies");
    assert_eq!(initial_enemies.len(), 4);
    assert_eq!(initial_enemies[0]["unit_id"], json!("bug_killer"));
    assert_eq!(initial_enemies[1]["unit_id"], json!("bug_victim"));
    assert_eq!(initial_enemies[1]["hp"], json!(1));
    assert_eq!(initial_enemies[3]["unit_id"], json!("bug_frozen"));
    let placements = opening["placements"].as_array().expect("placements");
    assert_eq!(placements.len(), 2);
    assert_eq!(placements[0]["unit_id"], json!("mech_a"));
    assert_eq!(placements[0]["pos"], json!({"x": 1, "y": 1}));
    assert_eq!(placements[0]["unit"]["id"], json!("mech_a"));
    assert_eq!(placements[1]["unit_id"], json!("mech_b"));
    assert_eq!(placements[1]["pos"], json!({"x": 2, "y": 1}));
    let before_opening = &opening["state_before_opening"];
    assert_eq!(before_opening["phase"], json!("COMBAT"));
    assert_eq!(before_opening["turn"], json!(1));
    assert_eq!(before_opening["status"], json!("PLAYING"));
    assert_eq!(before_opening["tags"], json!([]));
    assert_eq!(state_unit(before_opening, "bug_victim")["hp"], json!(1));
    assert_eq!(state_unit(before_opening, "mech_b")["hp"], json!(2));
    let steps = opening["steps"].as_array().expect("steps");
    assert_eq!(steps.len(), 4);
    assert_state_sanitized(&opening["state_before_opening"], "opening before");
    assert_state_sanitized(&opening["state_after_opening"], "opening after");
    for step in steps {
        if step.get("state_after").is_some() {
            assert_state_sanitized(&step["state_after"], "opening step state_after");
        }
    }

    let killer = &steps[0];
    assert_eq!(killer["actor_id"], json!("bug_killer"));
    assert_eq!(killer["result"], json!("resolved"));
    assert_eq!(killer["intent"]["kind"], json!("melee"));
    assert!(killer.get("skip_reason").is_none());
    let killer_diff = &killer["diff"];
    assert_eq!(killer_diff["tags"], json!(["FRIENDLY_FIRE"]));
    let killer_damage = killer_diff["damage"].as_array().expect("killer damage");
    assert_eq!(killer_damage.len(), 1);
    assert_eq!(killer_damage[0]["unit_id"], json!("bug_victim"));
    assert_eq!(killer_damage[0]["hp_before"], json!(1));
    assert_eq!(killer_damage[0]["hp_after"], json!(0));
    assert_eq!(killer_damage[0]["damage"], json!(1));
    assert_eq!(killer_damage[0]["killed"], json!(true));
    let killer_deaths = killer_diff["deaths"].as_array().expect("killer deaths");
    assert_eq!(killer_deaths.len(), 1);
    assert_eq!(killer_deaths[0]["unit_id"], json!("bug_victim"));
    assert_eq!(killer_deaths[0]["pos"], json!({"x": 1, "y": 2}));
    let killer_state = &killer["state_after"];
    assert_eq!(killer_state["tags"], json!(["FRIENDLY_FIRE"]));
    assert!(killer_state["units"]
        .as_array()
        .expect("killer state units")
        .iter()
        .all(|unit| unit["id"] != json!("bug_victim")));
    assert_eq!(state_unit(killer_state, "mech_b")["hp"], json!(2));

    let victim = &steps[1];
    assert_eq!(victim["actor_id"], json!("bug_victim"));
    assert_eq!(victim["result"], json!("skipped"));
    assert_eq!(victim["skip_reason"], json!("dead"));
    assert!(victim["intent"].is_null());
    assert!(victim.get("diff").is_none());
    assert!(victim.get("state_after").is_none());

    let attacker = &steps[2];
    assert_eq!(attacker["actor_id"], json!("bug_attacker"));
    assert_eq!(attacker["result"], json!("resolved"));
    assert_eq!(attacker["intent"]["kind"], json!("melee"));
    let attacker_diff = &attacker["diff"];
    assert_eq!(attacker_diff["tags"], json!([]));
    assert!(attacker_diff["deaths"]
        .as_array()
        .expect("attacker deaths")
        .is_empty());
    let attacker_damage = attacker_diff["damage"]
        .as_array()
        .expect("attacker damage");
    assert_eq!(attacker_damage.len(), 1);
    assert_eq!(attacker_damage[0]["unit_id"], json!("mech_b"));
    assert_eq!(attacker_damage[0]["hp_before"], json!(2));
    assert_eq!(attacker_damage[0]["hp_after"], json!(1));
    assert_eq!(attacker_damage[0]["damage"], json!(1));
    assert_eq!(attacker_damage[0]["from"], json!({"x": 2, "y": 1}));
    assert_eq!(attacker_damage[0]["to"], json!({"x": 2, "y": 1}));
    let attacker_state = &attacker["state_after"];
    assert_eq!(attacker_state["tags"], json!(["FRIENDLY_FIRE"]));
    assert_eq!(state_unit(attacker_state, "mech_b")["hp"], json!(1));
    assert_eq!(state_unit(attacker_state, "mech_a")["hp"], json!(3));
    assert_eq!(opening["state_after_opening"], attacker["state_after"]);
    assert_eq!(opening["state_after_opening"]["phase"], json!("COMBAT"));
    assert_eq!(opening["state_after_opening"]["turn"], json!(1));
    assert_eq!(opening["state_after_opening"]["status"], json!("PLAYING"));

    let frozen = &steps[3];
    assert_eq!(frozen["actor_id"], json!("bug_frozen"));
    assert_eq!(frozen["result"], json!("skipped"));
    assert_eq!(frozen["skip_reason"], json!("frozen"));
    assert!(frozen["intent"].is_null());
    assert!(frozen.get("diff").is_none());
    assert!(frozen.get("state_after").is_none());

    let aggregate = &value["diff"];
    let aggregate_damage = aggregate["damage"].as_array().expect("aggregate damage");
    assert_eq!(aggregate_damage.len(), 2);
    assert_eq!(aggregate_damage[0]["unit_id"], json!("mech_b"));
    assert_eq!(aggregate_damage[0]["hp_before"], json!(2));
    assert_eq!(aggregate_damage[0]["hp_after"], json!(1));
    assert_eq!(aggregate_damage[1]["unit_id"], json!("bug_victim"));
    assert_eq!(aggregate_damage[1]["hp_before"], json!(1));
    assert_eq!(aggregate_damage[1]["hp_after"], json!(0));
    let aggregate_deaths = aggregate["deaths"].as_array().expect("aggregate deaths");
    assert_eq!(aggregate_deaths.len(), 1);
    assert_eq!(aggregate_deaths[0]["unit_id"], json!("bug_victim"));
    let displacements = aggregate["displacements"]
        .as_array()
        .expect("aggregate displacements");
    assert_eq!(displacements.len(), 2);
    assert_eq!(displacements[0]["unit_id"], json!("mech_a"));
    assert_eq!(displacements[0]["from"], json!({"x": 0, "y": 5}));
    assert_eq!(displacements[0]["to"], json!({"x": 1, "y": 1}));
    assert_eq!(displacements[1]["unit_id"], json!("mech_b"));
    assert_eq!(displacements[1]["from"], json!({"x": 1, "y": 5}));
    assert_eq!(displacements[1]["to"], json!({"x": 2, "y": 1}));
    assert_eq!(aggregate["tags"], json!(["FRIENDLY_FIRE"]));
    assert_eq!(value["new_tags"], json!(["FRIENDLY_FIRE"]));
    assert_eq!(value["tags"], json!(["FRIENDLY_FIRE"]));

    assert_eq!(value["state"]["phase"], json!("COMBAT"));
    assert_eq!(value["state"]["turn"], json!(1));
    assert_eq!(value["state"]["status"], json!("PLAYING"));
    assert_eq!(value["state"]["tags"], json!(["FRIENDLY_FIRE"]));
    assert_eq!(state_unit(&value["state"], "mech_a")["hp"], json!(3));
    assert_eq!(state_unit(&value["state"], "mech_b")["hp"], json!(1));
    assert_eq!(
        state_unit(&value["state"], "mech_b")["pos"],
        json!({"x": 2, "y": 1})
    );
    assert!(value["state"]["units"]
        .as_array()
        .expect("final state units")
        .iter()
        .all(|unit| unit["id"] != json!("bug_victim")));

    let text = value["text"].as_str().expect("text");
    assert!(text.starts_with("DEPLOY: mech_a -> (1,1), mech_b -> (2,1)"));
    assert!(text.contains("OPENING: bugs acted (2 resolved, 2 skipped); outcome PLAYING"));
    assert!(text.contains(
        "OPENING_STEP: bug_killer resolved; DAMAGE: bug_victim (enemy) HP 1->0 (-1, KILLED); DEATHS: bug_victim (enemy) at (1,2)"
    ));
    assert!(text.contains("OPENING_STEP: bug_victim skipped (dead)"));
    assert!(text.contains(
        "OPENING_STEP: bug_attacker resolved; DAMAGE: mech_b (mech) HP 2->1 (-1)"
    ));
    assert!(text.contains("OPENING_STEP: bug_frozen skipped (frozen)"));
    assert!(text.ends_with("[event_seq=1]"));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 1, "expected one deploy event: {events:?}");
    let deploy_event = &events[0];
    assert_eq!(deploy_event["event_type"], json!("deploy"));
    assert_eq!(deploy_event["event_seq"], json!(1));
    assert_eq!(deploy_event["tags"], json!(["FRIENDLY_FIRE"]));
    assert_eq!(deploy_event["payload"]["opening"], value["opening"]);
    assert_eq!(deploy_event["payload"]["thought"], json!("hold the line"));
    assert_eq!(
        deploy_event["payload"]["placements"],
        json!({"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}})
    );
    assert_state_sanitized(&deploy_event["board_snapshot"], "deploy event board_snapshot");
    assert_eq!(deploy_event["board_snapshot"], value["state"]);

    let (status, repeat) = send(&router, Method::POST, "/api/v1/deploy", &headers, &body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(repeat["event_seq"], json!(2));
    assert_eq!(repeat["state"]["status"], json!("PLAYING"));
    assert_eq!(repeat["state"]["phase"], json!("COMBAT"));
    assert_eq!(repeat["state"]["turn"], json!(1));
    assert_eq!(repeat["state"]["tags"], json!(["FRIENDLY_FIRE"]));
    assert_eq!(state_unit(&repeat["state"], "mech_b")["hp"], json!(1));
    assert_eq!(state_unit(&repeat["state"], "mech_a")["hp"], json!(3));
    let error = repeat["error"].as_str().expect("error");
    assert!(error.contains("game is not in the deploying phase"));
    assert!(error.ends_with("[event_seq=2]"));
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event_type"], json!("deploy"));
    assert_eq!(events[0]["payload"]["opening"], value["opening"]);
    assert_eq!(events[1]["event_type"], json!("error"));
    assert_eq!(events[1]["event_seq"], json!(2));
    assert_eq!(events[1]["payload"]["endpoint"], json!("deploy"));
    assert!(events[1]["payload"].get("opening").is_none());
    assert!(events[1].get("board_snapshot").is_none());
    let (status, after) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after["event_seq"], json!(2));
    assert_eq!(state_unit(&after["state"], "mech_b")["hp"], json!(1));
}

#[tokio::test]
async fn deploy_opening_can_end_in_immediate_lose_and_terminal_blocks_retries() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let session = session_from_state(
        &directory,
        "sess_opening_lose",
        "test_opening_lose",
        opening_lose_state(),
    );
    let (session_id, token) = register_session(&state, session);
    let headers = auth(&session_id, &token);
    let deploy_body = json!({
        "placements": {"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}}
    })
    .to_string();
    let (status, value) = send(
        &router,
        Method::POST,
        "/api/v1/deploy",
        &headers,
        &deploy_body,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(1));
    assert_eq!(value["state"]["status"], json!("LOSE"));
    assert_eq!(value["state"]["phase"], json!("COMBAT"));
    assert_eq!(value["state"]["turn"], json!(1));
    assert_eq!(value["opening"]["version"], json!(1));
    assert_eq!(value["opening"]["final_status"], json!("LOSE"));
    let steps = value["opening"]["steps"].as_array().expect("steps");
    assert_eq!(steps.len(), 2);
    for step in steps {
        assert_eq!(step["result"], json!("resolved"));
        assert!(step.get("diff").is_some());
        assert!(step.get("state_after").is_some());
        assert!(step.get("skip_reason").is_none());
    }
    assert_eq!(value["opening"]["state_after_opening"]["status"], json!("LOSE"));
    assert_eq!(steps[1]["state_after"]["status"], json!("PLAYING"));
    assert_eq!(value["state"], value["opening"]["state_after_opening"]);
    let deaths = value["diff"]["deaths"].as_array().expect("deaths");
    assert_eq!(deaths.len(), 2);
    assert_eq!(deaths[0]["unit_id"], json!("mech_a"));
    assert_eq!(deaths[1]["unit_id"], json!("mech_b"));
    let damage = value["diff"]["damage"].as_array().expect("damage");
    assert_eq!(damage.len(), 2);
    assert_eq!(damage[0]["hp_before"], json!(3));
    assert_eq!(damage[0]["hp_after"], json!(0));
    assert_eq!(damage[1]["hp_before"], json!(2));
    assert_eq!(damage[1]["hp_after"], json!(0));
    let text = value["text"].as_str().expect("text");
    assert!(text.contains("OPENING: bugs acted (2 resolved, 0 skipped); outcome LOSE"));
    assert!(text.contains("STATUS: LOSE"));
    assert!(text.ends_with("[event_seq=1]"));
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event_type"], json!("deploy"));
    assert_eq!(events[0]["payload"]["opening"], value["opening"]);
    assert_eq!(events[0]["board_snapshot"], value["state"]);

    let before_state = value["state"].clone();
    let terminal_cases = [
        (
            "/api/v1/sim",
            json!({"unit_id": "mech_a"}).to_string(),
        ),
        ("/api/v1/act", json!({"unit_id": "mech_a"}).to_string()),
        ("/api/v1/end", String::new()),
        ("/api/v1/undo", json!({"unit_id": "mech_a"}).to_string()),
        ("/api/v1/deploy", deploy_body.clone()),
    ];
    for (uri, body) in terminal_cases.iter() {
        let (status, value) = send(&router, Method::POST, uri, &headers, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "terminal endpoint {uri}");
        assert_eq!(value["ok"], json!(false));
        assert_eq!(value["event_seq"], json!(1));
        assert_eq!(value["status"], json!("LOSE"));
        let error = value["error"].as_str().expect("error");
        assert!(error.contains("session is LOSE and cannot accept further actions"));
        assert!(error.ends_with("[event_seq=1]"));
    }
    let (status, after) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(after["event_seq"], json!(1));
    assert_eq!(after["state"], before_state);
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 1, "terminal calls must not append events");
}

#[tokio::test]
async fn deploy_opening_is_atomic_on_log_failure_and_retry() {
    let (_state, directory) = test_state();
    let mut session = session_from_state(
        &directory,
        "sess_opening_log_fail",
        "test_opening",
        opening_state(),
    );
    session.event_seq = 4;
    session.consecutive_errors = 2;
    session.illegal_calls = 1;
    session.sim_calls = 3;
    session.sim_calls_this_turn = 2;
    let before_state = session.state.clone();
    let original_log_path = session.log_path.clone();
    session.log_path = directory
        .path()
        .join("missing_opening_dir")
        .join("engine_events.jsonl");
    let body = json!({
        "placements": {"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}}
    })
    .to_string();
    let response = handle_deploy(&mut session, body.as_bytes());
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body_bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body reads");
    let value: Value = serde_json::from_slice(&body_bytes).expect("json body");
    assert_sanitized(&value, "deploy opening log failure");
    assert_eq!(value["ok"], json!(false));
    assert_eq!(value["event_seq"], json!(4));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("failed to persist event log"));
    assert!(error.ends_with("[event_seq=4]"));
    assert_eq!(session.event_seq, 4);
    assert_eq!(session.state, before_state);
    assert_eq!(session.state.phase, itb_core::BattlePhase::Deploying);
    assert_eq!(
        (
            session.consecutive_errors,
            session.illegal_calls,
            session.sim_calls,
            session.sim_calls_this_turn,
        ),
        (2, 1, 3, 2)
    );

    session.log_path = original_log_path;
    let response = handle_deploy(&mut session, body.as_bytes());
    assert_eq!(response.status(), StatusCode::OK);
    let body_bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body reads");
    let value: Value = serde_json::from_slice(&body_bytes).expect("json body");
    assert_sanitized(&value, "deploy opening retry");
    assert_state_sanitized(&value["state"], "deploy opening retry state");
    assert_state_sanitized(&value["opening"]["state_before_opening"], "deploy opening retry before");
    assert_state_sanitized(&value["opening"]["state_after_opening"], "deploy opening retry after");
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(5));
    assert_eq!(value["state"]["status"], json!("PLAYING"));
    assert_eq!(value["state"]["phase"], json!("COMBAT"));
    assert_eq!(value["state"]["turn"], json!(1));
    assert_eq!(value["new_tags"], json!(["FRIENDLY_FIRE"]));
    assert_eq!(state_unit(&value["state"], "mech_a")["hp"], json!(3));
    assert_eq!(state_unit(&value["state"], "mech_b")["hp"], json!(1));
    assert_eq!(value["opening"]["final_status"], json!("PLAYING"));
    assert_eq!(session.event_seq, 5);
    assert_eq!(session.state.phase, itb_core::BattlePhase::Combat);
    assert_eq!(
        (
            session.consecutive_errors,
            session.illegal_calls,
            session.sim_calls,
            session.sim_calls_this_turn,
        ),
        (0, 1, 3, 0)
    );
    let events = read_events(&directory, "sess_opening_log_fail");
    assert_eq!(events.len(), 1, "retry must persist exactly one deploy event");
    assert_eq!(events[0]["event_type"], json!("deploy"));
    assert_eq!(events[0]["event_seq"], json!(5));
    assert_eq!(events[0]["payload"]["opening"], value["opening"]);
    assert_eq!(events[0]["board_snapshot"], value["state"]);

    let response = handle_deploy(&mut session, body.as_bytes());
    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    let body_bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body reads");
    let value: Value = serde_json::from_slice(&body_bytes).expect("json body");
    assert_sanitized(&value, "deploy opening retry error");
    assert_state_sanitized(&value["state"], "deploy opening retry error state");
    assert_eq!(value["event_seq"], json!(6));
    assert_eq!(value["state"]["status"], json!("PLAYING"));
    assert_eq!(value["state"]["tags"], json!(["FRIENDLY_FIRE"]));
    assert_eq!(state_unit(&value["state"], "mech_a")["hp"], json!(3));
    assert_eq!(state_unit(&value["state"], "mech_b")["hp"], json!(1));
    let events = read_events(&directory, "sess_opening_log_fail");
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event_type"], json!("deploy"));
    assert_eq!(events[1]["event_type"], json!("error"));
    assert_eq!(events[1]["payload"]["endpoint"], json!("deploy"));
    assert!(events[1]["payload"].get("opening").is_none());
    assert_eq!(
        (
            session.event_seq,
            session.consecutive_errors,
            session.illegal_calls,
            session.sim_calls,
            session.sim_calls_this_turn,
        ),
        (6, 1, 2, 3, 0)
    );
}

#[tokio::test]
async fn deploy_opening_keeps_state_after_opening_distinct_from_refreshed_final_board() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let session = session_from_state(
        &directory,
        "sess_opening_ai",
        "test_opening_ai",
        opening_ai_state(),
    );
    let (session_id, token) = register_session(&state, session);
    let headers = auth(&session_id, &token);
    let body = json!({
        "placements": {"mech_a": {"x": 0, "y": 0}, "mech_b": {"x": 1, "y": 0}}
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/deploy", &headers, &body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(1));
    let opening = &value["opening"];
    assert_eq!(opening["final_status"], json!("PLAYING"));
    assert_eq!(
        state_unit(&opening["state_before_opening"], "bug_ai")["pos"],
        json!({"x": 3, "y": 3})
    );
    assert_eq!(
        state_unit(&opening["state_after_opening"], "bug_ai")["pos"],
        json!({"x": 3, "y": 2})
    );
    let steps = opening["steps"].as_array().expect("steps");
    assert_eq!(steps.len(), 2);
    let last_resolved = steps
        .iter()
        .rev()
        .find(|step| step["result"] == json!("resolved"))
        .unwrap_or_else(|| panic!("opening must have a resolved step: {opening}"));
    assert_eq!(opening["state_after_opening"], last_resolved["state_after"]);
    assert_eq!(
        state_unit(&value["state"], "bug_ai")["pos"],
        json!({"x": 3, "y": 2})
    );
    assert_ne!(value["state"], opening["state_after_opening"]);
    let ai_step = steps
        .iter()
        .find(|step| step["actor_id"] == json!("bug_ai"))
        .unwrap_or_else(|| panic!("bug_ai step missing: {opening}"));
    let step_displacements = ai_step["diff"]["displacements"]
        .as_array()
        .expect("ai step displacements");
    let step_move = step_displacements
        .iter()
        .find(|entry| entry["unit_id"] == json!("bug_ai"))
        .unwrap_or_else(|| panic!("opening step must include bug_ai move: {ai_step}"));
    assert_eq!(step_move["from"], json!({"x": 3, "y": 3}));
    assert_eq!(step_move["to"], json!({"x": 3, "y": 2}));
    let aggregate_displacements = value["diff"]["displacements"]
        .as_array()
        .expect("aggregate displacements");
    let ai_displacement = aggregate_displacements
        .iter()
        .find(|entry| entry["unit_id"] == json!("bug_ai"))
        .unwrap_or_else(|| panic!("aggregate must include AI refresh displacement: {value}"));
    assert_eq!(ai_displacement["from"], json!({"x": 3, "y": 3}));
    assert_eq!(ai_displacement["to"], json!({"x": 3, "y": 2}));
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event_type"], json!("deploy"));
    assert_eq!(events[0]["payload"]["opening"], value["opening"]);
    assert_eq!(events[0]["board_snapshot"], value["state"]);
}

const SANITIZE_LEVEL: &str = r#"{
  "id": "test_sanitize",
  "name": "Sanitize Test",
  "max_turns": 2,
  "grid_hp": 3,
  "terrain": ["......", "......", "......", "......", "......", "......"],
  "mech_a": {"x": 0, "y": 0},
  "mech_b": {"x": 1, "y": 0},
  "enemies": [
    {
      "id": "bug_1",
      "hp": 2,
      "pos": {"x": 4, "y": 4},
      "intents": [
        {"order": 1, "kind": "melee", "damage": 1, "dir": "west"},
        {"order": 1, "kind": "melee", "damage": 1, "dir": "west"}
      ]
    }
  ],
  "spawn_schedule": [
    {
      "turn": 2,
      "pos": {"x": 2, "y": 2},
      "hp": 3,
      "move_range": 4,
      "enemy_kind": "webber",
      "base_damage": 2,
      "traits": ["Leap"]
    }
  ],
  "hazards": [{"kind": "tidal_wave", "turn": 1, "axis": "row", "index": 1}]
}"#;

#[test]
fn public_state_json_strips_future_scripts_and_trims_spawns() {
    let level = itb_core::parse_level(SANITIZE_LEVEL).expect("sanitize level parses");
    let full = new_game(&level).expect("state builds");
    assert!(!full.spawn_schedule.is_empty());
    assert!(!full.hazards.is_empty());
    assert!(!full.intent_schedule.is_empty());
    assert_eq!(full.active_spawns.len(), 1);
    assert_eq!(full.active_spawns[0].id, "spawn_t2_2_2");
    assert_eq!(full.active_spawns[0].hp, 3);
    assert_eq!(full.active_spawns[0].move_range, 4);
    assert_eq!(full.active_spawns[0].base_damage, 2);
    assert_eq!(full.active_spawns[0].enemy_kind, itb_core::EnemyKind::Webber);
    assert!(full.active_spawns[0]
        .traits
        .contains(&itb_core::UnitTrait::Leap));
    let pending_hazards = serde_json::to_value(&full.pending_hazards).expect("hazards serialize");
    assert_eq!(
        pending_hazards,
        json!([{"kind": "tidal_wave", "turn": 1, "axis": "row", "index": 1}])
    );

    let public = public_state_json(&full);
    assert_state_sanitized(&public, "public_state_json");
    assert_eq!(public["turn"], json!(1));
    assert_eq!(public["phase"], json!("COMBAT"));
    assert_eq!(public["level_id"], json!("test_sanitize"));
    assert_eq!(
        public["terrain"],
        serde_json::to_value(&full.terrain).expect("terrain")
    );
    assert_eq!(
        public["units"],
        serde_json::to_value(&full.units).expect("units")
    );
    assert_eq!(public["pending_hazards"], pending_hazards);
    assert_eq!(
        public["active_spawns"],
        json!([{"turn": 2, "pos": {"x": 2, "y": 2}}])
    );
    let serialized_full = serde_json::to_value(&full).expect("full state serializes");
    assert!(serialized_full.get("spawn_schedule").is_some());
    assert!(serialized_full.get("hazards").is_some());
    assert!(serialized_full.get("intent_schedule").is_some());
    assert_eq!(
        serialized_full["active_spawns"][0]["id"],
        json!("spawn_t2_2_2")
    );
}

#[tokio::test]
async fn public_state_sanitization_holds_for_http_responses_and_events() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "09_three_mech_defense").await;
    let headers = auth(&session_id, &token);

    let (status, value) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_state_sanitized(&value["state"], "deploying status");
    assert_eq!(value["state"]["active_spawns"], json!([]));
    assert_eq!(value["state"]["pending_hazards"], json!([]));
    assert_eq!(value["state"]["turn"], json!(0));

    let deploy_body = json!({
        "placements": {
            "mech_a": {"x": 2, "y": 1},
            "mech_b": {"x": 0, "y": 5},
            "mech_c": {"x": 3, "y": 5}
        }
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/deploy", &headers, &deploy_body).await;
    assert_eq!(status, StatusCode::OK);
    let deploy_opening = value["opening"].clone();
    let deploy_state = value["state"].clone();
    assert_state_sanitized(&deploy_state, "deploy state");
    assert_eq!(
        deploy_state["active_spawns"],
        json!([
            {"turn": 2, "pos": {"x": 1, "y": 2}},
            {"turn": 2, "pos": {"x": 4, "y": 2}}
        ])
    );
    assert_eq!(
        deploy_state["pending_hazards"],
        json!([{"kind": "tidal_wave", "turn": 2, "axis": "row", "index": 2}])
    );
    for key in ["state_before_opening", "state_after_opening"] {
        let opening_state = &deploy_opening[key];
        assert_state_sanitized(opening_state, key);
        assert_eq!(opening_state["active_spawns"], json!([]), "{key}");
        assert_eq!(opening_state["pending_hazards"], json!([]), "{key}");
    }
    let opening_steps = deploy_opening["steps"].as_array().expect("opening steps");
    assert!(!opening_steps.is_empty());
    for step in opening_steps {
        if step["result"] == json!("resolved") {
            let step_state = &step["state_after"];
            assert_state_sanitized(step_state, "opening step state_after");
            assert_eq!(step_state["active_spawns"], json!([]));
            assert_eq!(step_state["pending_hazards"], json!([]));
        }
    }

    let sim_body = json!({"unit_id": "mech_a", "move": {"x": 2, "y": 0}}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/sim", &headers, &sim_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_state_sanitized(&value["state"], "sim state");
    assert_eq!(
        value["state"]["active_spawns"].as_array().map(Vec::len),
        Some(2)
    );

    let act_body = json!({"unit_id": "mech_a", "move": {"x": 2, "y": 0}}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &act_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_state_sanitized(&value["state"], "act state");

    let undo_body = json!({"unit_id": "mech_a"}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/undo", &headers, &undo_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_state_sanitized(&value["state"], "undo state");

    let (status, value) = send(&router, Method::POST, "/api/v1/end", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_state_sanitized(&value["state"], "end state");
    assert_eq!(value["state"]["turn"], json!(2));
    assert_eq!(
        value["state"]["active_spawns"],
        json!([
            {"turn": 3, "pos": {"x": 2, "y": 3}},
            {"turn": 3, "pos": {"x": 5, "y": 4}}
        ])
    );

    let bad_body = json!({"unit_id": "mech_a", "move": {"x": 2, "y": 5}}).to_string();
    for attempt in 1..=5u64 {
        let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &bad_body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_state_sanitized(&value["state"], "error state");
        if attempt < 5 {
            assert_eq!(value["event_seq"], json!(5 + attempt));
        } else {
            assert_eq!(value["event_seq"], json!(11));
            assert_eq!(value["circuit_broken"], json!(true));
            assert_eq!(value["status"], json!("CIRCUIT_BROKEN"));
            assert_eq!(
                value["state"]["active_spawns"],
                json!([
                    {"turn": 3, "pos": {"x": 2, "y": 3}},
                    {"turn": 3, "pos": {"x": 5, "y": 4}}
                ])
            );
            assert_eq!(
                value["state"]["pending_hazards"],
                json!([{"kind": "tidal_wave", "turn": 2, "axis": "row", "index": 2}])
            );
        }
    }

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 11);
    assert_eq!(events[0]["event_type"], json!("deploy"));
    assert_eq!(events[0]["payload"]["opening"], deploy_opening);
    assert_eq!(events[0]["board_snapshot"], deploy_state);
    assert_state_sanitized(&events[0]["board_snapshot"], "deploy event board_snapshot");
    assert_eq!(events[10]["event_type"], json!("circuit_break"));
    assert_state_sanitized(&events[10]["board_snapshot"], "breaker board_snapshot");
    let (_, final_status) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_state_sanitized(&final_status["state"], "final status");
    assert_eq!(events[10]["board_snapshot"], final_status["state"]);
}

#[tokio::test]
async fn terminal_sessions_reject_all_action_endpoints() {
    let (state, directory) = test_state();
    let router = build_router(state);
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);
    let act_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1},
        "attack": {"x": 2, "y": 2}
    })
    .to_string();
    let (status, _) = send(&router, Method::POST, "/api/v1/act", &headers, &act_body).await;
    assert_eq!(status, StatusCode::OK);
    let (status, value) = send(&router, Method::POST, "/api/v1/end", &headers, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["state"]["status"], json!("WIN"));
    assert_eq!(value["event_seq"], json!(2));

    let (_, before_status) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    let cases = [
        (
            "/api/v1/sim",
            json!({"unit_id": "mech_a", "move": {"x": 2, "y": 1}}).to_string(),
        ),
        ("/api/v1/act", act_body.clone()),
        ("/api/v1/end", String::new()),
        ("/api/v1/undo", json!({"unit_id": "mech_a"}).to_string()),
        (
            "/api/v1/deploy",
            json!({"placements": {"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}}})
                .to_string(),
        ),
    ];
    for (uri, body) in cases.iter() {
        let (status, value) = send(&router, Method::POST, uri, &headers, body).await;
        assert_eq!(status, StatusCode::CONFLICT);
        assert_eq!(value["ok"], json!(false));
        assert_eq!(value["event_seq"], json!(2));
        assert_eq!(value["status"], json!("WIN"));
        let error = value["error"].as_str().expect("error");
        assert!(error.contains("session is WIN and cannot accept further actions"));
        assert!(error.ends_with("[event_seq=2]"));
    }

    let (_, after_status) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(after_status["state"], before_status["state"]);
    assert_eq!(after_status["event_seq"], json!(2));
    assert_eq!(read_events(&directory, &session_id).len(), 2);
}

#[tokio::test]
async fn act_repair_heals_clears_statuses_and_rejects_attack_plus_repair() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let session = session_from_state(
        &directory,
        "sess_repair",
        "01_water_kill",
        damaged_mech_state(),
    );
    let (session_id, token) = register_session(&state, session);
    let headers = auth(&session_id, &token);

    let combo_body = json!({
        "unit_id": "mech_a",
        "attack": {"x": 2, "y": 1},
        "repair": true
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &combo_body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["event_seq"], json!(1));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("mech_a cannot combine repair and attack"));
    assert!(error.ends_with("[event_seq=1]"));
    assert_eq!(value["state"]["illegal_commands"], json!(1));
    let mech = state_unit(&value["state"], "mech_a");
    assert_eq!(mech["hp"], json!(1));
    assert_eq!(mech["statuses"], json!(["FROZEN", "ON_FIRE", "ACID"]));
    assert_eq!(session_counters(&state, &session_id), (1, 1, 1, 0, 0));

    let repair_body = json!({
        "unit_id": "mech_a",
        "repair": true,
        "thought": "patch up"
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &repair_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(2));
    assert_eq!(value["new_tags"], json!([]));
    assert_eq!(value["tags"], json!([]));
    let mech = state_unit(&value["state"], "mech_a");
    assert_eq!(mech["hp"], json!(2));
    assert_eq!(mech["statuses"], json!([]));
    assert_eq!(mech["acted"], json!(true));
    assert_eq!(mech["moved"], json!(false));
    let text = value["text"].as_str().expect("text");
    assert!(text.starts_with("ACT: mech_a repair"));
    assert!(text.contains("TAGS: none"));
    assert!(text.contains("UNIT_STATUS_CHANGES: mech_a:[FROZEN,ON_FIRE,ACID]->[]"));
    assert!(text.ends_with("[event_seq=2]"));
    assert_eq!(session_counters(&state, &session_id), (2, 0, 1, 0, 0));
    assert_eq!(
        value["diff"]["unit_status_changes"],
        json!([{
            "unit_id": "mech_a",
            "before": ["FROZEN", "ON_FIRE", "ACID"],
            "after": []
        }])
    );
    assert!(value["diff"].get("terrain_changes").is_none());
    assert!(value["diff"].get("tile_status_changes").is_none());
    assert!(value["diff"].get("spawned_units").is_none());

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event_type"], json!("error"));
    assert_eq!(events[0]["payload"]["endpoint"], json!("act"));
    assert!(events[0]["payload"]["message"]
        .as_str()
        .expect("message")
        .contains("cannot combine repair and attack"));
    assert_eq!(events[0]["tags"], json!([]));
    assert!(events[0].get("board_snapshot").is_none());
    assert_eq!(events[1]["event_type"], json!("act"));
    assert_eq!(events[1]["event_seq"], json!(2));
    assert_eq!(events[1]["tags"], json!([]));
    assert_eq!(events[1]["payload"]["repair"], json!(true));
    assert_eq!(events[1]["payload"]["thought"], json!("patch up"));
    assert_eq!(events[1]["payload"]["new_tags"], json!([]));
    assert_eq!(events[1]["payload"]["attack"], Value::Null);
    assert_eq!(
        events[1]["payload"]["diff"]["unit_status_changes"],
        value["diff"]["unit_status_changes"]
    );
    assert_eq!(events[1]["board_snapshot"], value["state"]);
}

#[tokio::test]
async fn act_repair_defaults_false_and_legacy_output_is_preserved() {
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
    let (status, value) = send(&router, Method::POST, "/api/v1/sim", &headers, &sim_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(1));
    assert_eq!(value["tags"], json!([]));
    let text = value["text"].as_str().expect("text");
    assert!(text.starts_with("SIM (not applied; real state unchanged): mech_a move to (2,1), attack (2,2)"));
    assert!(text.ends_with("[event_seq=1]"));

    let act_body = json!({
        "unit_id": "mech_a",
        "move": {"x": 2, "y": 1}
    })
    .to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/act", &headers, &act_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["event_seq"], json!(2));
    let text = value["text"].as_str().expect("text");
    assert!(text.starts_with("ACT: mech_a move to (2,1)"));
    assert!(!text.starts_with("ACT: mech_a move to (2,1), repair"));
    assert!(text.ends_with("[event_seq=2]"));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["event_type"], json!("sim"));
    assert_eq!(events[0]["payload"]["repair"], json!(false));
    assert_eq!(events[0]["tags"], json!([]));
    assert_eq!(events[1]["event_type"], json!("act"));
    assert_eq!(events[1]["payload"]["repair"], json!(false));
    assert_eq!(events[1]["payload"]["move"], json!({"x": 2, "y": 1}));
    assert_eq!(events[1]["payload"]["attack"], Value::Null);
}

#[tokio::test]
async fn repair_sim_has_no_side_effects() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let session = session_from_state(
        &directory,
        "sess_sim_repair",
        "01_water_kill",
        damaged_mech_state(),
    );
    let (session_id, token) = register_session(&state, session);
    let headers = auth(&session_id, &token);
    with_session_mut(&state, &session_id, |session| {
        session.consecutive_errors = 3;
        session.sim_calls = 2;
        session.sim_calls_this_turn = 2;
    });
    let (_, before_status) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    let original_state = before_status["state"].clone();
    assert_eq!(original_state["illegal_commands"], json!(0));

    let body = json!({"unit_id": "mech_a", "repair": true}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/sim", &headers, &body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["event_seq"], json!(1));
    assert_eq!(value["tags"], json!([]));
    assert_eq!(value["diff"]["tags"], json!([]));
    let simulated = state_unit(&value["state"], "mech_a");
    assert_eq!(simulated["hp"], json!(2));
    assert_eq!(simulated["statuses"], json!([]));
    assert_eq!(simulated["acted"], json!(true));
    assert_eq!(simulated["moved"], json!(false));
    let text = value["text"].as_str().expect("text");
    assert!(text.starts_with("SIM (not applied; real state unchanged): mech_a repair"));
    assert!(text.contains("TAGS: none (predicted)"));
    assert!(text.ends_with("[event_seq=1]"));
    assert_eq!(session_counters(&state, &session_id), (1, 3, 0, 3, 3));

    let (_, after_status) = send(&router, Method::GET, "/api/v1/status", &headers, "").await;
    assert_eq!(after_status["state"], original_state);
    assert_eq!(after_status["event_seq"], json!(1));
    let real_mech = state_unit(&after_status["state"], "mech_a");
    assert_eq!(real_mech["hp"], json!(1));
    assert_eq!(real_mech["statuses"], json!(["FROZEN", "ON_FIRE", "ACID"]));
    assert_eq!(real_mech["acted"], json!(false));

    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event_type"], json!("sim"));
    assert_eq!(events[0]["tags"], json!([]));
    assert!(events[0].get("board_snapshot").is_none());
    assert_eq!(events[0]["payload"]["repair"], json!(true));
    assert_eq!(events[0]["payload"]["unit_id"], json!("mech_a"));
    assert_eq!(events[0]["payload"]["move"], Value::Null);
    assert_eq!(events[0]["payload"]["attack"], Value::Null);
    assert!(events[0]["payload"].get("thought").is_none());
}

#[tokio::test]
async fn end_to_win_does_not_reset_sim_calls_this_turn() {
    let (_state, directory) = test_state();
    let mut session = make_session(&directory, 1);
    session.sim_calls = 4;
    session.sim_calls_this_turn = 4;
    session.consecutive_errors = 2;
    let response = handle_end(&mut session, b"");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(session.state.status, GameStatus::Win);
    assert_eq!(session.sim_calls_this_turn, 4);
    assert_eq!(session.sim_calls, 4);
    assert_eq!(session.consecutive_errors, 0);
    let events = read_events(&directory, &session.session_id);
    assert_eq!(events.len(), 1);
    assert_eq!(events[0]["event_type"], json!("end"));
    assert_eq!(events[0]["payload"]["outcome"], json!("WIN"));
    assert_eq!(events[0]["board_snapshot"]["status"], json!("WIN"));
}

#[tokio::test]
async fn undo_invalid_requests_break_circuit_on_fifth() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let (session_id, token) = create_session(&router, "01_water_kill").await;
    let headers = auth(&session_id, &token);
    let body = json!({"unit_id": "mech_a"}).to_string();
    for attempt in 1..=5u64 {
        let (status, value) = send(&router, Method::POST, "/api/v1/undo", &headers, &body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let error = value["error"].as_str().expect("error");
        assert!(error.contains("mech_a has not moved this turn"));
        if attempt < 5 {
            assert_eq!(value["event_seq"], json!(attempt));
            assert!(value.get("circuit_broken").is_none());
            assert_eq!(value["status"], json!("PLAYING"));
            assert!(error.ends_with(&format!("[event_seq={attempt}]")));
        } else {
            assert_eq!(value["event_seq"], json!(6));
            assert_eq!(value["circuit_broken"], json!(true));
            assert_eq!(value["status"], json!("CIRCUIT_BROKEN"));
            assert!(error.contains("CIRCUIT_BROKEN"));
            assert!(error.ends_with("[event_seq=6]"));
            assert_eq!(value["state"]["illegal_commands"], json!(5));
        }
    }
    assert_eq!(session_counters(&state, &session_id), (6, 5, 5, 0, 0));
    let events = read_events(&directory, &session_id);
    assert_eq!(events.len(), 6);
    for event in events.iter().take(5) {
        assert_eq!(event["event_type"], json!("error"));
        assert_eq!(event["payload"]["endpoint"], json!("undo"));
        assert!(event["payload"]["message"]
            .as_str()
            .expect("message")
            .contains("has not moved this turn"));
        assert_eq!(event["tags"], json!([]));
        assert!(event.get("board_snapshot").is_none());
    }
    assert_eq!(events[5]["event_type"], json!("circuit_break"));
    assert_eq!(events[5]["payload"]["reason"], json!("consecutive_errors"));
    assert_eq!(events[5]["payload"]["count"], json!(5));
    assert_eq!(events[5]["board_snapshot"]["status"], json!("CIRCUIT_BROKEN"));
    assert_eq!(events[5]["board_snapshot"]["illegal_commands"], json!(5));
}

#[tokio::test]
async fn max_turns_guard_applies_to_undo_and_deploy() {
    let (state, directory) = test_state();
    let router = build_router(state.clone());
    let cases = [
        (
            "sess_maxturns_undo",
            "/api/v1/undo",
            json!({"unit_id": "mech_a"}).to_string(),
        ),
        (
            "sess_maxturns_deploy",
            "/api/v1/deploy",
            json!({"placements": {"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}}})
                .to_string(),
        ),
    ];
    for (session_id, uri, body) in cases.iter() {
        let mut session = make_session(&directory, 2);
        session.session_id = session_id.to_string();
        let session_dir = directory.path().join(session_id);
        std::fs::create_dir_all(&session_dir).expect("session dir");
        session.log_path = session_dir.join("engine_events.jsonl");
        std::fs::File::create(&session.log_path).expect("log file");
        session.state.turn = 3;
        let token = session.token.clone();
        let (registered_id, _) = register_session(&state, session);
        let (status, value) =
            send(&router, Method::POST, uri, &auth(&registered_id, &token), body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(value["event_seq"], json!(1));
        assert_eq!(value["circuit_broken"], json!(true));
        assert_eq!(value["status"], json!("CIRCUIT_BROKEN"));
        let error = value["error"].as_str().expect("error");
        assert!(error.contains("exceeds max_turns"));
        assert!(error.contains("CIRCUIT_BROKEN"));
        assert!(error.ends_with("[event_seq=1]"));
        let events = read_events(&directory, &registered_id);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event_type"], json!("circuit_break"));
        assert_eq!(events[0]["payload"]["reason"], json!("max_turns_exceeded"));
        assert_eq!(
            events[0]["board_snapshot"]["status"],
            json!("CIRCUIT_BROKEN")
        );
    }
}

fn moved_session(directory: &tempfile::TempDir, session_id: &str) -> Session {
    let level = crate::legacy_water_kill_level();
    let state = new_game(&level).expect("state builds");
    let request = ActRequest {
        unit_id: "mech_a".to_string(),
        move_to: Some(Coord::new(2, 1)),
        attack: None,
        repair: false,
    };
    let moved = apply_act(&state, &request).expect("move succeeds").state;
    session_from_state(directory, session_id, "01_water_kill", moved)
}

#[tokio::test]
async fn undo_and_deploy_persist_before_memory_on_log_failure() {
    let (_state, directory) = test_state();
    let mut undo_session = moved_session(&directory, "sess_undo_log_fail");
    undo_session.event_seq = 4;
    undo_session.consecutive_errors = 2;
    undo_session.illegal_calls = 1;
    undo_session.sim_calls = 3;
    undo_session.sim_calls_this_turn = 1;
    let undo_state_before = undo_session.state.clone();
    undo_session.log_path = directory
        .path()
        .join("missing_undo_dir")
        .join("engine_events.jsonl");
    let undo_body = json!({"unit_id": "mech_a"}).to_string();
    let response = handle_undo(&mut undo_session, undo_body.as_bytes());
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body reads");
    let value: Value = serde_json::from_slice(&body).expect("json body");
    assert_sanitized(&value, "undo log failure");
    assert_eq!(value["ok"], json!(false));
    assert_eq!(value["event_seq"], json!(4));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("failed to persist event log"));
    assert!(error.ends_with("[event_seq=4]"));
    assert_eq!(undo_session.event_seq, 4);
    assert_eq!(undo_session.state, undo_state_before);
    assert_eq!(
        (
            undo_session.consecutive_errors,
            undo_session.illegal_calls,
            undo_session.sim_calls,
            undo_session.sim_calls_this_turn,
        ),
        (2, 1, 3, 1)
    );

    let mut deploy_session = session_from_state(
        &directory,
        "sess_deploy_log_fail",
        "test_deploy",
        deploying_state(),
    );
    deploy_session.event_seq = 2;
    deploy_session.consecutive_errors = 1;
    deploy_session.illegal_calls = 0;
    deploy_session.sim_calls = 4;
    deploy_session.sim_calls_this_turn = 4;
    let deploy_state_before = deploy_session.state.clone();
    deploy_session.log_path = directory
        .path()
        .join("missing_deploy_dir")
        .join("engine_events.jsonl");
    let deploy_body = json!({
        "placements": {"mech_a": {"x": 1, "y": 1}, "mech_b": {"x": 2, "y": 1}}
    })
    .to_string();
    let response = handle_deploy(&mut deploy_session, deploy_body.as_bytes());
    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    let body = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("body reads");
    let value: Value = serde_json::from_slice(&body).expect("json body");
    assert_sanitized(&value, "deploy log failure");
    assert_eq!(value["ok"], json!(false));
    assert_eq!(value["event_seq"], json!(2));
    let error = value["error"].as_str().expect("error");
    assert!(error.contains("failed to persist event log"));
    assert!(error.ends_with("[event_seq=2]"));
    assert_eq!(deploy_session.event_seq, 2);
    assert_eq!(deploy_session.state, deploy_state_before);
    assert_eq!(deploy_session.state.phase, itb_core::BattlePhase::Deploying);
    assert_eq!(
        (
            deploy_session.consecutive_errors,
            deploy_session.illegal_calls,
            deploy_session.sim_calls,
            deploy_session.sim_calls_this_turn,
        ),
        (1, 0, 4, 4)
    );
}

fn external_level_value(id: &str) -> Value {
    json!({
        "id": id,
        "name": id,
        "max_turns": 1,
        "grid_hp": 3,
        "terrain": ["......", "......", "......", "......", "......", "......"],
        "mech_a": {"x": 0, "y": 0},
        "mech_b": {"x": 1, "y": 0},
        "enemies": [
            {
                "id": "bug_1",
                "hp": 2,
                "pos": {"x": 4, "y": 4},
                "intents": [
                    {"order": 1, "kind": "melee", "damage": 1, "dir": "west"}
                ]
            }
        ]
    })
}

fn three_mech_level_value(id: &str) -> Value {
    json!({
        "id": id,
        "name": id,
        "max_turns": 1,
        "grid_hp": 3,
        "terrain": ["......", "......", "......", "......", "......", "......"],
        "mechs": [
            {"id": "mech_a", "kind": "mech_a", "pos": {"x": 0, "y": 0}},
            {"id": "mech_b", "kind": "mech_b", "pos": {"x": 1, "y": 0}},
            {"id": "mech_c", "kind": "mech_c", "pos": {"x": 2, "y": 0}}
        ],
        "enemies": [
            {
                "id": "bug_1",
                "hp": 2,
                "pos": {"x": 4, "y": 4},
                "intents": [
                    {"order": 1, "kind": "melee", "damage": 1, "dir": "west"}
                ]
            }
        ]
    })
}

fn write_level_file(dir: &std::path::Path, file_name: &str, level: &Value) {
    std::fs::write(dir.join(file_name), level.to_string()).expect("write level file");
}

#[test]
fn cli_accepts_levels_dir_flag() {
    let cli = Cli::try_parse_from(["itb-daemon", "--levels-dir", "/tmp/itb-levels"])
        .expect("cli parses");
    assert_eq!(cli.levels_dir, Some(PathBuf::from("/tmp/itb-levels")));
    assert_eq!(cli.bind, "127.0.0.1:8765");
    assert_eq!(cli.data_dir, PathBuf::from("./itb-data"));
    let cli = Cli::try_parse_from(["itb-daemon"]).expect("cli parses");
    assert!(cli.levels_dir.is_none());
}

#[test]
fn load_level_catalog_without_dir_keeps_builtins() {
    let catalog = load_level_catalog(None).expect("builtin catalog loads");
    let builtin = itb_core::builtin_levels().expect("builtin levels load");
    assert_eq!(catalog.len(), builtin.len());
    for level in &builtin {
        let loaded = catalog.get(&level.id).expect("builtin level present");
        assert_eq!(loaded, level);
    }
    let mut expected_ids: Vec<String> = builtin.iter().map(|level| level.id.clone()).collect();
    expected_ids.sort();
    let actual_ids: Vec<String> = catalog.keys().cloned().collect();
    assert_eq!(actual_ids, expected_ids);
}

#[test]
fn load_level_catalog_merges_external_json_files_sorted() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_level_file(dir.path(), "zeta.json", &external_level_value("ext_zeta"));
    write_level_file(dir.path(), "alpha.json", &external_level_value("ext_alpha"));
    std::fs::write(dir.path().join("notes.txt"), "ignored").expect("write txt");
    std::fs::create_dir(dir.path().join("nested.json")).expect("write nested dir");
    let paths = external_level_paths(dir.path()).expect("paths");
    let names: Vec<String> = paths
        .iter()
        .map(|path| {
            path.file_name()
                .expect("file name")
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert_eq!(
        names,
        vec!["alpha.json".to_string(), "zeta.json".to_string()]
    );
    let builtin_count = load_level_catalog(None).expect("builtin catalog").len();
    let catalog = load_level_catalog(Some(dir.path())).expect("catalog loads");
    assert_eq!(catalog.len(), builtin_count + 2);
    assert_eq!(catalog["ext_alpha"].id, "ext_alpha");
    assert_eq!(catalog["ext_zeta"].name, "ext_zeta");
}

#[test]
fn load_level_catalog_rejects_bad_paths_json_and_validation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let missing = dir.path().join("missing_levels");
    let error = load_level_catalog(Some(&missing)).expect_err("missing dir rejected");
    let message = format!("{error:#}");
    assert!(message.contains("failed to read levels directory"));
    assert!(message.contains("missing_levels"));

    let file = dir.path().join("levels.json");
    std::fs::write(&file, "{}").expect("write file");
    let error = load_level_catalog(Some(&file)).expect_err("file rejected");
    let message = format!("{error:#}");
    assert!(message.contains("not a directory"));
    assert!(message.contains("levels.json"));

    let json_dir = tempfile::tempdir().expect("temp dir");
    std::fs::write(json_dir.path().join("broken.json"), "{").expect("write broken");
    let error = load_level_catalog(Some(json_dir.path())).expect_err("bad json rejected");
    let message = format!("{error:#}");
    assert!(message.contains("broken.json"));
    assert!(message.contains("failed to load level file"));
    assert!(message.contains("failed to parse level JSON"));

    let invalid_dir = tempfile::tempdir().expect("temp dir");
    let mut invalid = external_level_value("invalid_level");
    invalid["enemies"] = json!([]);
    write_level_file(invalid_dir.path(), "invalid.json", &invalid);
    let error = load_level_catalog(Some(invalid_dir.path())).expect_err("invalid level rejected");
    let message = format!("{error:#}");
    assert!(message.contains("invalid.json"));
    assert!(message.contains("failed to load level file"));
    assert!(message.contains("invalid level"));
    assert!(message.contains("at least one enemy"));
}

#[test]
fn load_level_catalog_rejects_duplicate_level_ids() {
    let builtin_id = itb_core::builtin_level_ids()[0];
    let dir = tempfile::tempdir().expect("temp dir");
    write_level_file(
        dir.path(),
        "dup_builtin.json",
        &external_level_value(builtin_id),
    );
    let error = load_level_catalog(Some(dir.path())).expect_err("builtin duplicate rejected");
    let message = format!("{error:#}");
    assert!(message.contains(&format!("duplicate level id {builtin_id}")));
    assert!(message.contains("dup_builtin.json"));

    let dir = tempfile::tempdir().expect("temp dir");
    write_level_file(
        dir.path(),
        "a_first.json",
        &external_level_value("dup_external"),
    );
    write_level_file(
        dir.path(),
        "b_second.json",
        &external_level_value("dup_external"),
    );
    let error = load_level_catalog(Some(dir.path())).expect_err("external duplicate rejected");
    let message = format!("{error:#}");
    assert!(message.contains("duplicate level id dup_external"));
    assert!(message.contains("b_second.json"));
}

#[tokio::test]
async fn create_session_uses_level_catalog_and_sorted_available_ids() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_level_file(dir.path(), "zeta.json", &external_level_value("ext_zeta"));
    write_level_file(dir.path(), "alpha.json", &external_level_value("ext_alpha"));
    write_level_file(
        dir.path(),
        "three.json",
        &three_mech_level_value("ext_three"),
    );
    let catalog = load_level_catalog(Some(dir.path())).expect("catalog loads");
    let mut expected_available: Vec<String> = catalog.keys().cloned().collect();
    expected_available.sort();
    let state = Arc::new(AppState {
        data_dir: dir.path().to_path_buf(),
        levels: catalog,
        sessions: Mutex::new(HashMap::new()),
    });
    let router = build_router(state);

    let body = json!({"level_id": "missing_level", "model_name": "m", "seed": 1}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/sessions", &[], &body).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(value["ok"], json!(false));
    assert_eq!(value["event_seq"], json!(0));
    assert_eq!(
        value["error"],
        json!(format!(
            "unknown level: missing_level (available: {}) [event_seq=0]",
            expected_available.join(", ")
        ))
    );

    let body = json!({"level_id": "ext_alpha", "model_name": "m", "seed": 5}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/sessions", &[], &body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["ok"], json!(true));
    assert_eq!(value["level_id"], json!("ext_alpha"));
    assert_eq!(value["state"]["level_id"], json!("ext_alpha"));
    let session_id = value["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let (_, score) = send(
        &router,
        Method::GET,
        &format!("/api/v1/sessions/{session_id}/score"),
        &[],
        "",
    )
    .await;
    assert_eq!(score["level_id"], json!("ext_alpha"));
    assert_eq!(score["mechs_alive"], json!(2));
    assert_eq!(score["mechs_total"], json!(2));
    assert_eq!(score["total_score"], json!(40));
    assert_eq!(score["event_seq"], json!(0));

    let body = json!({"level_id": "ext_three", "model_name": "m", "seed": 6}).to_string();
    let (status, value) = send(&router, Method::POST, "/api/v1/sessions", &[], &body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(value["level_id"], json!("ext_three"));
    let session_id = value["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let (_, score) = send(
        &router,
        Method::GET,
        &format!("/api/v1/sessions/{session_id}/score"),
        &[],
        "",
    )
    .await;
    assert_eq!(score["mechs_alive"], json!(3));
    assert_eq!(score["mechs_total"], json!(3));
    assert_eq!(score["total_score"], json!(45));
}
