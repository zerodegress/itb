use itb_core::GameState;
use serde::Serialize;
use serde_json::Value;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Serialize)]
pub struct EventRecord {
    pub event_seq: u64,
    pub ts_ms: u64,
    pub event_type: &'static str,
    pub payload: Value,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub board_snapshot: Option<GameState>,
}

pub fn now_ms() -> u64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_millis().min(u128::from(u64::MAX)) as u64,
        Err(_) => 0,
    }
}

pub fn build_event(
    event_seq: u64,
    event_type: &'static str,
    payload: Value,
    tags: Vec<String>,
    board_snapshot: Option<GameState>,
) -> EventRecord {
    EventRecord {
        event_seq,
        ts_ms: now_ms(),
        event_type,
        payload,
        tags,
        board_snapshot,
    }
}

pub fn append_events(path: &Path, events: &[EventRecord]) -> Result<(), String> {
    let mut buffer = Vec::new();
    for event in events {
        let line = serde_json::to_string(event)
            .map_err(|error| format!("failed to serialize event: {error}"))?;
        buffer.extend_from_slice(line.as_bytes());
        buffer.push(b'\n');
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| format!("failed to open event log: {error}"))?;
    file.write_all(&buffer)
        .map_err(|error| format!("failed to write event log: {error}"))?;
    file.flush()
        .map_err(|error| format!("failed to flush event log: {error}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn event_serialization_is_compact_and_omits_missing_snapshot() {
        let event = build_event(3, "sim", json!({"unit_id": "mech_a"}), Vec::new(), None);
        let value = serde_json::to_value(&event).expect("serialize event");
        assert_eq!(value["event_seq"], json!(3));
        assert_eq!(value["event_type"], json!("sim"));
        assert_eq!(value["tags"], json!([]));
        assert!(value.get("board_snapshot").is_none());
        assert!(value["ts_ms"].is_u64());
        let line = serde_json::to_string(&event).expect("serialize line");
        assert!(!line.contains('\n'));
    }
}
