mod diff;
mod events;
mod score;
mod text;

use anyhow::{Context, Result};
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use clap::Parser;
use diff::compute_diff;
use events::{append_events, build_event};
use itb_core::{
    apply_act, apply_deploy_with_opening, apply_end_with_resolution, apply_undo_move,
    builtin_levels, format_compact_state, new_game, parse_level, ActRequest, Coord, DeployOutcome,
    EndEnemyOutcome, EndResolution, EndSpawnOutcome, EndStep, GameState, GameStatus, Level,
    OpeningReport, OpeningStepOutcome,
};
use score::score_json;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use uuid::Uuid;

#[derive(Debug, Parser)]
#[command(
    name = "itb-daemon",
    version,
    about = "Local HTTP daemon for the itb tactical sandbox"
)]
struct Cli {
    #[arg(long, default_value = "127.0.0.1:8765")]
    bind: String,
    #[arg(long, default_value = "./itb-data")]
    data_dir: PathBuf,
    #[arg(long)]
    levels_dir: Option<PathBuf>,
}

struct AppState {
    data_dir: PathBuf,
    levels: BTreeMap<String, Level>,
    sessions: Mutex<HashMap<String, Arc<Mutex<Session>>>>,
}

struct Session {
    session_id: String,
    token: String,
    level_id: String,
    mechs_total: u32,
    model_name: String,
    seed: i64,
    state: GameState,
    event_seq: u64,
    consecutive_errors: u32,
    illegal_calls: u32,
    sim_calls: u32,
    sim_calls_this_turn: u32,
    log_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Endpoint {
    Sim,
    Act,
    End,
    Undo,
    Deploy,
}

impl Endpoint {
    fn as_str(self) -> &'static str {
        match self {
            Endpoint::Sim => "sim",
            Endpoint::Act => "act",
            Endpoint::End => "end",
            Endpoint::Undo => "undo",
            Endpoint::Deploy => "deploy",
        }
    }
}

#[derive(Debug, Deserialize)]
struct CreateBody {
    level_id: String,
    model_name: String,
    seed: i64,
}

#[derive(Debug, Deserialize)]
struct SimBody {
    unit_id: String,
    #[serde(rename = "move", default)]
    move_to: Option<Coord>,
    #[serde(default)]
    attack: Option<Coord>,
    #[serde(default)]
    repair: bool,
}

#[derive(Debug, Deserialize)]
struct ActBody {
    unit_id: String,
    #[serde(rename = "move", default)]
    move_to: Option<Coord>,
    #[serde(default)]
    attack: Option<Coord>,
    #[serde(default)]
    repair: bool,
    #[serde(default)]
    thought: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UndoBody {
    unit_id: String,
}

#[derive(Debug, Deserialize)]
struct DeployBody {
    placements: BTreeMap<String, Coord>,
    #[serde(default)]
    thought: Option<String>,
}

#[derive(Debug, Deserialize)]
struct EndBody {
    #[serde(default)]
    thought: Option<String>,
}

fn external_level_paths(dir: &std::path::Path) -> Result<Vec<PathBuf>> {
    let metadata = std::fs::metadata(dir)
        .with_context(|| format!("failed to read levels directory {}", dir.display()))?;
    if !metadata.is_dir() {
        anyhow::bail!("levels path {} is not a directory", dir.display());
    }
    let entries = std::fs::read_dir(dir)
        .with_context(|| format!("failed to read levels directory {}", dir.display()))?;
    let mut paths = Vec::new();
    for entry in entries {
        let entry = entry
            .with_context(|| format!("failed to read entry in levels directory {}", dir.display()))?;
        let file_type = entry
            .file_type()
            .with_context(|| format!("failed to inspect entry in levels directory {}", dir.display()))?;
        if !file_type.is_file() {
            continue;
        }
        let path = entry.path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        paths.push(path);
    }
    paths.sort_by(|left, right| left.file_name().cmp(&right.file_name()));
    Ok(paths)
}

fn load_level_catalog(levels_dir: Option<&std::path::Path>) -> Result<BTreeMap<String, Level>> {
    let mut catalog = BTreeMap::new();
    for level in builtin_levels().context("failed to load builtin levels")? {
        let level_id = level.id.clone();
        if catalog.insert(level_id.clone(), level).is_some() {
            anyhow::bail!("duplicate level id {level_id} among builtin levels");
        }
    }
    let Some(dir) = levels_dir else {
        return Ok(catalog);
    };
    for path in external_level_paths(dir)? {
        let source = std::fs::read_to_string(&path)
            .with_context(|| format!("failed to read level file {}", path.display()))?;
        let level = parse_level(&source)
            .with_context(|| format!("failed to load level file {}", path.display()))?;
        let level_id = level.id.clone();
        if catalog.contains_key(&level_id) {
            anyhow::bail!(
                "duplicate level id {level_id} in level file {}: a level with this id is already loaded",
                path.display()
            );
        }
        catalog.insert(level_id, level);
    }
    Ok(catalog)
}

#[tokio::main]
async fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("itb-daemon: {error:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

async fn run(cli: Cli) -> Result<()> {
    let catalog = load_level_catalog(cli.levels_dir.as_deref())?;
    std::fs::create_dir_all(&cli.data_dir)
        .with_context(|| format!("failed to create data directory {}", cli.data_dir.display()))?;
    let listener = tokio::net::TcpListener::bind(&cli.bind)
        .await
        .with_context(|| format!("failed to bind address {}", cli.bind))?;
    let local_addr = listener
        .local_addr()
        .context("failed to read listening address")?;
    let state = Arc::new(AppState {
        data_dir: cli.data_dir.clone(),
        levels: catalog,
        sessions: Mutex::new(HashMap::new()),
    });
    let app = build_router(state);
    {
        let mut stdout = std::io::stdout().lock();
        writeln!(
            stdout,
            "itb-daemon listening on http://{local_addr} (data dir: {})",
            cli.data_dir.display()
        )
        .context("failed to write startup line")?;
        stdout.flush().context("failed to flush startup line")?;
    }
    axum::serve(listener, app).await.context("server error")?;
    Ok(())
}

fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/api/v1/sessions", post(create_session))
        .route("/api/v1/status", get(get_status))
        .route("/api/v1/sim", post(post_sim))
        .route("/api/v1/act", post(post_act))
        .route("/api/v1/end", post(post_end))
        .route("/api/v1/undo", post(post_undo))
        .route("/api/v1/deploy", post(post_deploy))
        .route("/api/v1/sessions/{id}/score", get(get_score))
        .fallback(route_not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(DefaultBodyLimit::disable())
        .with_state(state)
}

fn json_response(status: StatusCode, value: Value) -> Response {
    match serde_json::to_vec(&value) {
        Ok(bytes) => (status, [(header::CONTENT_TYPE, "application/json")], bytes).into_response(),
        Err(_) => {
            let fallback = br#"{"ok":false,"error":"failed to serialize response [event_seq=0]"}"#;
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                [(header::CONTENT_TYPE, "application/json")],
                fallback.to_vec(),
            )
                .into_response()
        }
    }
}

pub fn public_state_json(state: &GameState) -> Value {
    let mut value = serde_json::to_value(state).expect("game state serializes");
    if let Some(object) = value.as_object_mut() {
        object.remove("spawn_schedule");
        object.remove("hazards");
        object.remove("intent_schedule");
        if let Some(spawns) = object.get_mut("active_spawns").and_then(Value::as_array_mut) {
            let sanitized: Vec<Value> = spawns
                .iter()
                .map(|spawn| {
                    json!({
                        "turn": spawn.get("turn").cloned().unwrap_or(Value::Null),
                        "pos": spawn.get("pos").cloned().unwrap_or(Value::Null),
                    })
                })
                .collect();
            *spawns = sanitized;
        }
    }
    value
}

fn bad_request(message: &str, event_seq: u64) -> Response {
    json_response(
        StatusCode::BAD_REQUEST,
        json!({
            "ok": false,
            "event_seq": event_seq,
            "error": format!("{message} [event_seq={event_seq}]"),
        }),
    )
}

fn unauthorized(event_seq: u64) -> Response {
    json_response(
        StatusCode::UNAUTHORIZED,
        json!({
            "ok": false,
            "event_seq": event_seq,
            "error": format!("invalid or missing session credentials [event_seq={event_seq}]"),
        }),
    )
}

fn internal_error(message: &str, event_seq: u64) -> Response {
    json_response(
        StatusCode::INTERNAL_SERVER_ERROR,
        json!({
            "ok": false,
            "event_seq": event_seq,
            "error": format!("{message} [event_seq={event_seq}]"),
        }),
    )
}

fn read_credentials(headers: &HeaderMap) -> Option<(String, String)> {
    let session_id = headers
        .get("x-session-id")?
        .to_str()
        .ok()?
        .trim()
        .to_string();
    let token = headers
        .get("x-session-token")?
        .to_str()
        .ok()?
        .trim()
        .to_string();
    if session_id.is_empty() || token.is_empty() {
        return None;
    }
    Some((session_id, token))
}

fn lookup_session(
    state: &AppState,
    session_id: &str,
) -> Result<Option<Arc<Mutex<Session>>>, String> {
    let sessions = state
        .sessions
        .lock()
        .map_err(|_| "session map lock poisoned".to_string())?;
    Ok(sessions.get(session_id).cloned())
}

fn raw_body_preview(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    let mut preview: String = text.chars().take(2048).collect();
    if text.chars().count() > 2048 {
        preview.push_str("...");
    }
    preview
}

async fn create_session(State(state): State<Arc<AppState>>, body: Bytes) -> Response {
    handle_create_session(&state, &body)
}

async fn get_status(State(state): State<Arc<AppState>>, headers: HeaderMap) -> Response {
    handle_status(&state, &headers)
}

async fn post_sim(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    handle_action(state, headers, body, Endpoint::Sim)
}

async fn post_act(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    handle_action(state, headers, body, Endpoint::Act)
}

async fn post_end(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    handle_action(state, headers, body, Endpoint::End)
}

async fn post_undo(State(state): State<Arc<AppState>>, headers: HeaderMap, body: Bytes) -> Response {
    handle_action(state, headers, body, Endpoint::Undo)
}

async fn post_deploy(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    handle_action(state, headers, body, Endpoint::Deploy)
}

async fn get_score(State(state): State<Arc<AppState>>, Path(session_id): Path<String>) -> Response {
    handle_score(&state, &session_id)
}

async fn route_not_found() -> Response {
    json_response(
        StatusCode::NOT_FOUND,
        json!({"ok": false, "event_seq": 0, "error": "not found [event_seq=0]"} ),
    )
}

async fn method_not_allowed() -> Response {
    json_response(
        StatusCode::METHOD_NOT_ALLOWED,
        json!({"ok": false, "event_seq": 0, "error": "method not allowed [event_seq=0]"} ),
    )
}

fn handle_create_session(state: &AppState, body: &[u8]) -> Response {
    let request: CreateBody = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => {
            return bad_request(&format!("invalid request body: {error}"), 0);
        }
    };
    if request.model_name.trim().is_empty() {
        return bad_request("model_name must not be empty", 0);
    }
    let Some(level) = state.levels.get(&request.level_id) else {
        let available: Vec<String> = state.levels.keys().cloned().collect();
        return bad_request(
            &format!(
                "unknown level: {} (available: {})",
                request.level_id,
                available.join(", ")
            ),
            0,
        );
    };
    let mechs_total = level.effective_mechs().len() as u32;
    let game_state = match new_game(level) {
        Ok(game_state) => game_state,
        Err(error) => {
            return internal_error(&format!("failed to start level: {error}"), 0);
        }
    };
    let session_id = format!("sess_{}", Uuid::new_v4().simple());
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let session_dir = state.data_dir.join(&session_id);
    let log_path = session_dir.join("engine_events.jsonl");
    if let Err(error) = std::fs::create_dir_all(&session_dir) {
        return internal_error(&format!("failed to create session directory: {error}"), 0);
    }
    if let Err(error) = std::fs::File::create(&log_path) {
        return internal_error(&format!("failed to create event log: {error}"), 0);
    }
    let session = Session {
        session_id: session_id.clone(),
        token: token.clone(),
        level_id: request.level_id.clone(),
        mechs_total,
        model_name: request.model_name.clone(),
        seed: request.seed,
        state: game_state,
        event_seq: 0,
        consecutive_errors: 0,
        illegal_calls: 0,
        sim_calls: 0,
        sim_calls_this_turn: 0,
        log_path,
    };
    let text = format!(
        "Session created for level {}. Send X-Session-Id and X-Session-Token. [event_seq=0]",
        session.level_id
    );
    let response = json!({
        "ok": true,
        "session_id": &session.session_id,
        "token": &session.token,
        "level_id": &session.level_id,
        "model_name": &session.model_name,
        "seed": session.seed,
        "event_seq": 0,
        "state": public_state_json(&session.state),
        "text": text,
    });
    {
        let mut sessions = match state.sessions.lock() {
            Ok(sessions) => sessions,
            Err(_) => return internal_error("session map lock poisoned", 0),
        };
        sessions.insert(session_id, Arc::new(Mutex::new(session)));
    }
    json_response(StatusCode::OK, response)
}

fn handle_status(state: &AppState, headers: &HeaderMap) -> Response {
    let Some((session_id, token)) = read_credentials(headers) else {
        return unauthorized(0);
    };
    let session_arc = match lookup_session(state, &session_id) {
        Ok(Some(session_arc)) => session_arc,
        Ok(None) => return unauthorized(0),
        Err(message) => return internal_error(&message, 0),
    };
    let session = match session_arc.lock() {
        Ok(session) => session,
        Err(_) => return internal_error("session lock poisoned", 0),
    };
    if session.token != token {
        return unauthorized(session.event_seq);
    }
    let event_seq = session.event_seq;
    let text = format_compact_state(&session.state, event_seq);
    json_response(
        StatusCode::OK,
        json!({
            "ok": true,
            "event_seq": event_seq,
            "state": public_state_json(&session.state),
            "text": text,
        }),
    )
}

fn handle_score(state: &AppState, session_id: &str) -> Response {
    let session_arc = match lookup_session(state, session_id) {
        Ok(Some(session_arc)) => session_arc,
        Ok(None) => {
            return json_response(
                StatusCode::NOT_FOUND,
                json!({
                    "ok": false,
                    "event_seq": 0,
                    "error": format!("unknown session: {session_id} [event_seq=0]"),
                }),
            );
        }
        Err(message) => return internal_error(&message, 0),
    };
    let session = match session_arc.lock() {
        Ok(session) => session,
        Err(_) => return internal_error("session lock poisoned", 0),
    };
    let score = score_json(
        &session.session_id,
        &session.level_id,
        &session.model_name,
        session.seed,
        &session.state,
        session.mechs_total,
        session.event_seq,
        session.sim_calls,
        session.illegal_calls,
    );
    json_response(StatusCode::OK, score)
}

fn handle_action(
    state: Arc<AppState>,
    headers: HeaderMap,
    body: Bytes,
    endpoint: Endpoint,
) -> Response {
    let Some((session_id, token)) = read_credentials(&headers) else {
        return unauthorized(0);
    };
    let session_arc = match lookup_session(&state, &session_id) {
        Ok(Some(session_arc)) => session_arc,
        Ok(None) => return unauthorized(0),
        Err(message) => return internal_error(&message, 0),
    };
    let mut session = match session_arc.lock() {
        Ok(session) => session,
        Err(_) => return internal_error("session lock poisoned", 0),
    };
    if session.token != token {
        return unauthorized(session.event_seq);
    }
    let event_seq = session.event_seq;
    let status = session.state.status;
    if status.is_terminal() {
        return json_response(
            StatusCode::CONFLICT,
            json!({
                "ok": false,
                "event_seq": event_seq,
                "error": format!("session is {} and cannot accept further actions [event_seq={event_seq}]", status.as_str()),
                "status": status.as_str(),
            }),
        );
    }
    if session.state.turn > session.state.max_turns {
        return max_turns_circuit_break(&mut session);
    }
    if endpoint == Endpoint::Sim && session.sim_calls_this_turn >= 5 {
        return sim_limit_circuit_break(&mut session, body.as_ref());
    }
    match endpoint {
        Endpoint::Sim => handle_sim(&mut session, body.as_ref()),
        Endpoint::Act => handle_act(&mut session, body.as_ref()),
        Endpoint::End => handle_end(&mut session, body.as_ref()),
        Endpoint::Undo => handle_undo(&mut session, body.as_ref()),
        Endpoint::Deploy => handle_deploy(&mut session, body.as_ref()),
    }
}

fn max_turns_circuit_break(session: &mut Session) -> Response {
    let event_seq = session.event_seq.saturating_add(1);
    let turn = session.state.turn;
    let max_turns = session.state.max_turns;
    let message =
        format!("turn {turn} exceeds max_turns {max_turns}; session is now CIRCUIT_BROKEN");
    let mut final_state = session.state.clone();
    final_state.status = GameStatus::CircuitBroken;
    let event = build_event(
        event_seq,
        "circuit_break",
        json!({
            "reason": "max_turns_exceeded",
            "message": &message,
            "turn": turn,
            "max_turns": max_turns,
        }),
        Vec::new(),
        Some(public_state_json(&final_state)),
    );
    if let Err(error) = append_events(&session.log_path, &[event]) {
        return internal_error(
            &format!("failed to persist event log: {error}"),
            session.event_seq,
        );
    }
    session.event_seq = event_seq;
    session.state = final_state;
    json_response(
        StatusCode::BAD_REQUEST,
        json!({
            "ok": false,
            "event_seq": event_seq,
            "error": format!("{message} [event_seq={event_seq}]"),
            "status": GameStatus::CircuitBroken.as_str(),
            "circuit_broken": true,
            "state": public_state_json(&session.state),
        }),
    )
}

fn sim_limit_circuit_break(session: &mut Session, body: &[u8]) -> Response {
    let next_seq = session.event_seq.saturating_add(1);
    let final_seq = next_seq.saturating_add(1);
    let turn = session.state.turn;
    let message = format!(
        "sim limit reached for turn {turn}: at most 5 sim calls per turn; use act or end to advance"
    );
    let consecutive_errors = session.consecutive_errors.saturating_add(1);
    let illegal_calls = session.illegal_calls.saturating_add(1);
    let mut final_state = session.state.clone();
    final_state.record_illegal();
    final_state.status = GameStatus::CircuitBroken;
    let error_event = build_event(
        next_seq,
        "error",
        json!({
            "endpoint": Endpoint::Sim.as_str(),
            "message": &message,
            "raw_body": raw_body_preview(body),
        }),
        Vec::new(),
        None,
    );
    let break_event = build_event(
        final_seq,
        "circuit_break",
        json!({
            "reason": "sim_limit",
            "message": &message,
            "turn": turn,
            "limit": 5,
            "sim_calls_this_turn": session.sim_calls_this_turn,
            "consecutive_errors": consecutive_errors,
            "illegal_calls": illegal_calls,
        }),
        Vec::new(),
        Some(public_state_json(&final_state)),
    );
    if let Err(error) = append_events(&session.log_path, &[error_event, break_event]) {
        return internal_error(
            &format!("failed to persist event log: {error}"),
            session.event_seq,
        );
    }
    session.event_seq = final_seq;
    session.state = final_state;
    session.consecutive_errors = consecutive_errors;
    session.illegal_calls = illegal_calls;
    json_response(
        StatusCode::BAD_REQUEST,
        json!({
            "ok": false,
            "event_seq": final_seq,
            "error": format!("{message}; session is now CIRCUIT_BROKEN [event_seq={final_seq}]"),
            "status": GameStatus::CircuitBroken.as_str(),
            "circuit_broken": true,
            "state": public_state_json(&session.state),
        }),
    )
}

fn invalid_action(
    session: &mut Session,
    endpoint: Endpoint,
    message: &str,
    body: &[u8],
) -> Response {
    let next_seq = session.event_seq.saturating_add(1);
    let consecutive_errors = session.consecutive_errors.saturating_add(1);
    let illegal_calls = session.illegal_calls.saturating_add(1);
    let mut next_state = session.state.clone();
    next_state.record_illegal();
    let error_event = build_event(
        next_seq,
        "error",
        json!({
            "endpoint": endpoint.as_str(),
            "message": message,
            "raw_body": raw_body_preview(body),
        }),
        Vec::new(),
        None,
    );
    if consecutive_errors >= 5 {
        let final_seq = next_seq.saturating_add(1);
        next_state.status = GameStatus::CircuitBroken;
        let break_message = format!(
            "{consecutive_errors} consecutive errors reached; session is now CIRCUIT_BROKEN"
        );
        let break_event = build_event(
            final_seq,
            "circuit_break",
            json!({
                "reason": "consecutive_errors",
                "message": &break_message,
                "count": consecutive_errors,
                "consecutive_errors": consecutive_errors,
                "illegal_calls": illegal_calls,
            }),
            Vec::new(),
            Some(public_state_json(&next_state)),
        );
        if let Err(error) = append_events(&session.log_path, &[error_event, break_event]) {
            return internal_error(
                &format!("failed to persist event log: {error}"),
                session.event_seq,
            );
        }
        session.event_seq = final_seq;
        session.state = next_state;
        session.consecutive_errors = consecutive_errors;
        session.illegal_calls = illegal_calls;
        let status = session.state.status;
        return json_response(
            StatusCode::BAD_REQUEST,
            json!({
                "ok": false,
                "event_seq": final_seq,
                "error": format!("{message}; session is now {} [event_seq={final_seq}]", status.as_str()),
                "status": status.as_str(),
                "circuit_broken": true,
                "state": public_state_json(&session.state),
            }),
        );
    }
    if let Err(error) = append_events(&session.log_path, &[error_event]) {
        return internal_error(
            &format!("failed to persist event log: {error}"),
            session.event_seq,
        );
    }
    session.event_seq = next_seq;
    session.state = next_state;
    session.consecutive_errors = consecutive_errors;
    session.illegal_calls = illegal_calls;
    let status = session.state.status;
    json_response(
        StatusCode::BAD_REQUEST,
        json!({
            "ok": false,
            "event_seq": next_seq,
            "error": format!("{message} [event_seq={next_seq}]"),
            "status": status.as_str(),
            "state": public_state_json(&session.state),
        }),
    )
}

fn handle_sim(session: &mut Session, body: &[u8]) -> Response {
    let request: SimBody = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => {
            return invalid_action(
                session,
                Endpoint::Sim,
                &format!("invalid request body: {error}"),
                body,
            );
        }
    };
    let SimBody {
        unit_id,
        move_to,
        attack,
        repair,
    } = request;
    let core_request = ActRequest {
        unit_id: unit_id.clone(),
        move_to,
        attack,
        repair,
    };
    let outcome = match apply_act(&session.state, &core_request) {
        Ok(outcome) => outcome,
        Err(error) => {
            return invalid_action(session, Endpoint::Sim, &error.to_string(), body);
        }
    };
    let tags: Vec<String> = outcome
        .new_tags
        .iter()
        .map(|tag| tag.as_str().to_string())
        .collect();
    let diff = compute_diff(&session.state, &outcome.state, &tags);
    let event_seq = session.event_seq.saturating_add(1);
    let event = build_event(
        event_seq,
        "sim",
        json!({
            "unit_id": &unit_id,
            "move": move_to,
            "attack": attack,
            "repair": repair,
            "diff": &diff,
        }),
        Vec::new(),
        None,
    );
    if let Err(error) = append_events(&session.log_path, &[event]) {
        return internal_error(
            &format!("failed to persist event log: {error}"),
            session.event_seq,
        );
    }
    session.event_seq = event_seq;
    session.sim_calls = session.sim_calls.saturating_add(1);
    session.sim_calls_this_turn = session.sim_calls_this_turn.saturating_add(1);
    let text =
        text::build_sim_text(&unit_id, move_to, attack, repair, &diff, &outcome.state, event_seq);
    json_response(
        StatusCode::OK,
        json!({
            "ok": true,
            "event_seq": event_seq,
            "state": public_state_json(&outcome.state),
            "diff": &diff,
            "tags": [],
            "text": text,
        }),
    )
}

fn handle_act(session: &mut Session, body: &[u8]) -> Response {
    let request: ActBody = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => {
            return invalid_action(
                session,
                Endpoint::Act,
                &format!("invalid request body: {error}"),
                body,
            );
        }
    };
    let ActBody {
        unit_id,
        move_to,
        attack,
        repair,
        thought,
    } = request;
    let core_request = ActRequest {
        unit_id: unit_id.clone(),
        move_to,
        attack,
        repair,
    };
    let outcome = match apply_act(&session.state, &core_request) {
        Ok(outcome) => outcome,
        Err(error) => {
            return invalid_action(session, Endpoint::Act, &error.to_string(), body);
        }
    };
    let tags: Vec<String> = outcome
        .new_tags
        .iter()
        .map(|tag| tag.as_str().to_string())
        .collect();
    let diff = compute_diff(&session.state, &outcome.state, &tags);
    let event_seq = session.event_seq.saturating_add(1);
    let event = build_event(
        event_seq,
        "act",
        json!({
            "unit_id": &unit_id,
            "move": move_to,
            "attack": attack,
            "repair": repair,
            "thought": &thought,
            "new_tags": &tags,
            "diff": &diff,
        }),
        tags.clone(),
        Some(public_state_json(&outcome.state)),
    );
    if let Err(error) = append_events(&session.log_path, &[event]) {
        return internal_error(
            &format!("failed to persist event log: {error}"),
            session.event_seq,
        );
    }
    session.event_seq = event_seq;
    session.state = outcome.state;
    session.consecutive_errors = 0;
    let text =
        text::build_act_text(&unit_id, move_to, attack, repair, &diff, &session.state, event_seq);
    json_response(
        StatusCode::OK,
        json!({
            "ok": true,
            "event_seq": event_seq,
            "state": public_state_json(&session.state),
            "new_tags": &tags,
            "tags": &tags,
            "diff": &diff,
            "text": text,
        }),
    )
}

fn parse_end_body(body: &[u8]) -> Result<Option<String>, String> {
    if body.iter().all(|byte| byte.is_ascii_whitespace()) {
        return Ok(None);
    }
    let parsed: EndBody =
        serde_json::from_slice(body).map_err(|error| format!("invalid request body: {error}"))?;
    Ok(parsed.thought)
}

fn handle_end(session: &mut Session, body: &[u8]) -> Response {
    let thought = match parse_end_body(body) {
        Ok(thought) => thought,
        Err(message) => return invalid_action(session, Endpoint::End, &message, body),
    };
    let detailed = match apply_end_with_resolution(&session.state) {
        Ok(outcome) => outcome,
        Err(error) => {
            return invalid_action(session, Endpoint::End, &error.to_string(), body);
        }
    };
    let outcome = detailed.outcome;
    let tags: Vec<String> = outcome
        .new_tags
        .iter()
        .map(|tag| tag.as_str().to_string())
        .collect();
    let diff = compute_diff(&session.state, &outcome.state, &tags);
    let resolution = build_end_resolution_payload(&session.state, &detailed.resolution);
    let outcome_status = outcome.state.status;
    let event_seq = session.event_seq.saturating_add(1);
    let event = build_event(
        event_seq,
        "end",
        json!({
            "thought": &thought,
            "new_tags": &tags,
            "diff": &diff,
            "resolution": &resolution,
            "outcome": outcome_status.as_str(),
        }),
        tags.clone(),
        Some(public_state_json(&outcome.state)),
    );
    if let Err(error) = append_events(&session.log_path, &[event]) {
        return internal_error(
            &format!("failed to persist event log: {error}"),
            session.event_seq,
        );
    }
    session.event_seq = event_seq;
    session.state = outcome.state;
    session.consecutive_errors = 0;
    if outcome_status == GameStatus::Playing {
        session.sim_calls_this_turn = 0;
    }
    let text = text::build_end_text(outcome_status, &diff, &session.state, event_seq);
    json_response(
        StatusCode::OK,
        json!({
            "ok": true,
            "event_seq": event_seq,
            "state": public_state_json(&session.state),
            "new_tags": &tags,
            "tags": &tags,
            "diff": &diff,
            "resolution": &resolution,
            "text": text,
        }),
    )
}

fn handle_undo(session: &mut Session, body: &[u8]) -> Response {
    let request: UndoBody = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => {
            return invalid_action(
                session,
                Endpoint::Undo,
                &format!("invalid request body: {error}"),
                body,
            );
        }
    };
    let UndoBody { unit_id } = request;
    let outcome = match apply_undo_move(&session.state, &unit_id) {
        Ok(outcome) => outcome,
        Err(error) => {
            return invalid_action(session, Endpoint::Undo, &error.to_string(), body);
        }
    };
    let tags: Vec<String> = outcome
        .new_tags
        .iter()
        .map(|tag| tag.as_str().to_string())
        .collect();
    let diff = compute_diff(&session.state, &outcome.state, &tags);
    let event_seq = session.event_seq.saturating_add(1);
    let event = build_event(
        event_seq,
        "undo",
        json!({
            "unit_id": &unit_id,
            "new_tags": &tags,
            "diff": &diff,
        }),
        tags.clone(),
        Some(public_state_json(&outcome.state)),
    );
    if let Err(error) = append_events(&session.log_path, &[event]) {
        return internal_error(
            &format!("failed to persist event log: {error}"),
            session.event_seq,
        );
    }
    session.event_seq = event_seq;
    session.state = outcome.state;
    session.consecutive_errors = 0;
    let text = text::build_undo_text(&unit_id, &diff, &session.state, event_seq);
    json_response(
        StatusCode::OK,
        json!({
            "ok": true,
            "event_seq": event_seq,
            "state": public_state_json(&session.state),
            "new_tags": &tags,
            "tags": &tags,
            "diff": &diff,
            "text": text,
        }),
    )
}

fn build_opening_payload(report: &OpeningReport) -> (Value, Vec<Option<diff::Diff>>) {
    let mut effective = &report.state_before_opening;
    let mut steps = Vec::new();
    let mut step_diffs = Vec::new();
    for step in &report.steps {
        match &step.outcome {
            OpeningStepOutcome::Resolved { state_after } => {
                let new_tags: Vec<String> = state_after
                    .tags
                    .difference(&effective.tags)
                    .map(|tag| tag.as_str().to_string())
                    .collect();
                let diff = compute_diff(effective, state_after, &new_tags);
                steps.push(json!({
                    "actor_id": &step.actor_id,
                    "intent": &step.intent,
                    "result": "resolved",
                    "diff": &diff,
                    "state_after": public_state_json(state_after),
                }));
                step_diffs.push(Some(diff));
                effective = state_after;
            }
            OpeningStepOutcome::Skipped { reason } => {
                steps.push(json!({
                    "actor_id": &step.actor_id,
                    "intent": &step.intent,
                    "result": "skipped",
                    "skip_reason": reason,
                }));
                step_diffs.push(None);
            }
        }
    }
    let opening = json!({
        "version": report.version,
        "initial_enemies": &report.initial_enemies,
        "placements": &report.placements,
        "state_before_opening": public_state_json(&report.state_before_opening),
        "state_after_opening": public_state_json(&report.state_after_opening),
        "steps": steps,
        "final_status": report.final_status,
    });
    (opening, step_diffs)
}

fn step_diff(before: &GameState, after: &GameState) -> diff::Diff {
    let tags: Vec<String> = after
        .tags
        .difference(&before.tags)
        .map(|tag| tag.as_str().to_string())
        .collect();
    compute_diff(before, after, &tags)
}

fn build_end_resolution_payload(before: &GameState, report: &EndResolution) -> Value {
    let mut effective = before;
    let mut steps = Vec::new();
    for step in &report.steps {
        match step {
            EndStep::Hazard {
                hazard,
                state_after,
            } => {
                let diff = step_diff(effective, state_after);
                steps.push(json!({
                    "kind": "hazard",
                    "hazard": hazard,
                    "result": "resolved",
                    "diff": &diff,
                    "state_after": public_state_json(state_after),
                }));
                effective = state_after;
            }
            EndStep::Enemy {
                actor_id,
                intent,
                outcome,
            } => match outcome {
                EndEnemyOutcome::Resolved { state_after } => {
                    let diff = step_diff(effective, state_after);
                    steps.push(json!({
                        "kind": "enemy",
                        "actor_id": actor_id,
                        "intent": intent,
                        "result": "resolved",
                        "diff": &diff,
                        "state_after": public_state_json(state_after),
                    }));
                    effective = state_after;
                }
                EndEnemyOutcome::Skipped { reason } => {
                    steps.push(json!({
                        "kind": "enemy",
                        "actor_id": actor_id,
                        "intent": intent,
                        "result": "skipped",
                        "skip_reason": reason,
                    }));
                }
            },
            EndStep::Spawn { spawn, outcome } => match outcome {
                EndSpawnOutcome::Spawned { state_after } => {
                    let diff = step_diff(effective, state_after);
                    steps.push(json!({
                        "kind": "spawn",
                        "unit_id": &spawn.id,
                        "pos": spawn.pos,
                        "enemy_kind": spawn.enemy_kind,
                        "result": "spawned",
                        "diff": &diff,
                        "state_after": public_state_json(state_after),
                    }));
                    effective = state_after;
                }
                EndSpawnOutcome::Blocked {
                    occupant_id,
                    state_after,
                } => {
                    let diff = step_diff(effective, state_after);
                    steps.push(json!({
                        "kind": "spawn",
                        "unit_id": &spawn.id,
                        "pos": spawn.pos,
                        "enemy_kind": spawn.enemy_kind,
                        "result": "blocked",
                        "occupant_id": occupant_id,
                        "diff": &diff,
                        "state_after": public_state_json(state_after),
                    }));
                    effective = state_after;
                }
                EndSpawnOutcome::Skipped { reason } => {
                    steps.push(json!({
                        "kind": "spawn",
                        "unit_id": &spawn.id,
                        "pos": spawn.pos,
                        "enemy_kind": spawn.enemy_kind,
                        "result": "skipped",
                        "skip_reason": reason,
                    }));
                }
            },
            EndStep::Burn { state_after } => {
                let diff = step_diff(effective, state_after);
                steps.push(json!({
                    "kind": "burn",
                    "result": "resolved",
                    "diff": &diff,
                    "state_after": public_state_json(state_after),
                }));
                effective = state_after;
            }
            EndStep::Start {
                actor_id,
                intent,
                state_after,
            } => {
                let diff = step_diff(effective, state_after);
                steps.push(json!({
                    "kind": "start",
                    "actor_id": actor_id,
                    "intent": intent,
                    "result": "resolved",
                    "diff": &diff,
                    "state_after": public_state_json(state_after),
                }));
                effective = state_after;
            }
        }
    }
    json!({
        "version": report.version,
        "state_before_resolution": public_state_json(before),
        "steps": steps,
    })
}

fn handle_deploy(session: &mut Session, body: &[u8]) -> Response {
    let request: DeployBody = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(error) => {
            return invalid_action(
                session,
                Endpoint::Deploy,
                &format!("invalid request body: {error}"),
                body,
            );
        }
    };
    let DeployBody {
        placements,
        thought,
    } = request;
    let deploy = match apply_deploy_with_opening(&session.state, &placements) {
        Ok(deploy) => deploy,
        Err(error) => {
            return invalid_action(session, Endpoint::Deploy, &error.to_string(), body);
        }
    };
    let DeployOutcome {
        outcome,
        opening: report,
    } = deploy;
    let (opening, step_diffs) = build_opening_payload(&report);
    let tags: Vec<String> = outcome
        .new_tags
        .iter()
        .map(|tag| tag.as_str().to_string())
        .collect();
    let diff = compute_diff(&session.state, &outcome.state, &tags);
    let event_seq = session.event_seq.saturating_add(1);
    let event = build_event(
        event_seq,
        "deploy",
        json!({
            "placements": &placements,
            "thought": &thought,
            "new_tags": &tags,
            "diff": &diff,
            "opening": &opening,
        }),
        tags.clone(),
        Some(public_state_json(&outcome.state)),
    );
    if let Err(error) = append_events(&session.log_path, &[event]) {
        return internal_error(
            &format!("failed to persist event log: {error}"),
            session.event_seq,
        );
    }
    session.event_seq = event_seq;
    session.state = outcome.state;
    session.consecutive_errors = 0;
    session.sim_calls_this_turn = 0;
    let text = text::build_deploy_text(
        &placements,
        &diff,
        &session.state,
        &report,
        &step_diffs,
        event_seq,
    );
    json_response(
        StatusCode::OK,
        json!({
            "ok": true,
            "event_seq": event_seq,
            "state": public_state_json(&session.state),
            "new_tags": &tags,
            "tags": &tags,
            "diff": &diff,
            "opening": &opening,
            "text": text,
        }),
    )
}

#[cfg(test)]
fn legacy_water_kill_level() -> Level {
    const LEGACY_WATER_KILL_LEVEL: &str = r#"{
  "id": "01_water_kill",
  "name": "Water Kill",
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
}"#;
    parse_level(LEGACY_WATER_KILL_LEVEL).expect("legacy water kill level parses")
}

#[cfg(test)]
mod tests;
