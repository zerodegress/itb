use std::collections::BTreeMap;
use std::time::Duration;

use anyhow::{anyhow, Result};
use serde::Serialize;
use ureq::Agent;

use crate::coord::Coord;

pub const DEFAULT_API_URL: &str = "http://127.0.0.1:8765";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

type HttpResponse = ureq::http::Response<ureq::Body>;

#[derive(Debug)]
pub struct Session {
    pub base_url: String,
    pub session_id: String,
    pub token: String,
}

#[derive(Debug)]
pub struct RawResponse {
    pub status: u16,
    pub status_text: String,
    pub body: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    Status,
    Sim {
        unit_id: String,
        move_to: Option<Coord>,
        attack: Option<Coord>,
        repair: bool,
    },
    Act {
        unit_id: String,
        move_to: Option<Coord>,
        attack: Option<Coord>,
        thought: Option<String>,
        repair: bool,
    },
    Undo {
        unit_id: String,
    },
    Deploy {
        placements: BTreeMap<String, Coord>,
        thought: Option<String>,
    },
    End {
        thought: Option<String>,
    },
}

#[derive(Debug, Serialize)]
struct ActionBody<'a> {
    unit_id: &'a str,
    #[serde(rename = "move", skip_serializing_if = "Option::is_none")]
    move_to: Option<Coord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    attack: Option<Coord>,
    #[serde(skip_serializing_if = "is_false")]
    repair: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    thought: Option<&'a str>,
}

#[derive(Debug, Serialize)]
struct UndoBody<'a> {
    unit_id: &'a str,
}

#[derive(Debug, Serialize)]
struct DeployBody<'a> {
    placements: &'a BTreeMap<String, Coord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    thought: Option<&'a str>,
}

#[derive(Debug, Serialize)]
struct EndBody<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    thought: Option<&'a str>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

pub fn send_request(session: &Session, request: &Request) -> Result<RawResponse> {
    let agent = build_agent();
    let base_url = session.base_url.trim_end_matches('/');
    let mut response = match request {
        Request::Status => {
            let url = format!("{base_url}/api/v1/status");
            agent
                .get(&url)
                .header("X-Session-Id", session.session_id.as_str())
                .header("X-Session-Token", session.token.as_str())
                .call()
                .map_err(|error| transport_error(base_url, &error))?
        }
        Request::Sim {
            unit_id,
            move_to,
            attack,
            repair,
        } => {
            let body = ActionBody {
                unit_id,
                move_to: *move_to,
                attack: *attack,
                repair: *repair,
                thought: None,
            };
            post_json(&agent, base_url, "/api/v1/sim", session, &body)?
        }
        Request::Act {
            unit_id,
            move_to,
            attack,
            thought,
            repair,
        } => {
            let body = ActionBody {
                unit_id,
                move_to: *move_to,
                attack: *attack,
                repair: *repair,
                thought: thought.as_deref(),
            };
            post_json(&agent, base_url, "/api/v1/act", session, &body)?
        }
        Request::Undo { unit_id } => {
            let body = UndoBody {
                unit_id: unit_id.as_str(),
            };
            post_json(&agent, base_url, "/api/v1/undo", session, &body)?
        }
        Request::Deploy {
            placements,
            thought,
        } => {
            let body = DeployBody {
                placements,
                thought: thought.as_deref(),
            };
            post_json(&agent, base_url, "/api/v1/deploy", session, &body)?
        }
        Request::End { thought } => {
            let body = EndBody {
                thought: thought.as_deref(),
            };
            post_json(&agent, base_url, "/api/v1/end", session, &body)?
        }
    };
    let status = response.status();
    let status_text = status
        .canonical_reason()
        .unwrap_or("unknown status")
        .to_string();
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| transport_error(base_url, &error))?;
    Ok(RawResponse {
        status: status.as_u16(),
        status_text,
        body,
    })
}

fn build_agent() -> Agent {
    let config = Agent::config_builder()
        .http_status_as_error(false)
        .proxy(None)
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build();
    Agent::new_with_config(config)
}

fn post_json<B: Serialize>(
    agent: &Agent,
    base_url: &str,
    path: &str,
    session: &Session,
    body: &B,
) -> Result<HttpResponse> {
    let encoded = serde_json::to_string(body)
        .map_err(|error| anyhow!("failed to encode request body: {error}"))?;
    let url = format!("{base_url}{path}");
    agent
        .post(&url)
        .header("X-Session-Id", session.session_id.as_str())
        .header("X-Session-Token", session.token.as_str())
        .header("Content-Type", "application/json")
        .send(encoded)
        .map_err(|error| transport_error(base_url, &error))
}

fn transport_error(base_url: &str, error: &ureq::Error) -> anyhow::Error {
    anyhow!("failed to reach itb-daemon at {base_url}: {error}")
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::thread;

    use super::*;

    fn find_header_end(data: &[u8]) -> Option<usize> {
        data.windows(4)
            .position(|window| window == b"\r\n\r\n")
            .map(|index| index + 4)
    }

    fn read_request(stream: &mut TcpStream) -> String {
        let mut data = Vec::new();
        let mut chunk = [0_u8; 4096];
        loop {
            let read = stream.read(&mut chunk).expect("read request");
            if read == 0 {
                break;
            }
            data.extend_from_slice(&chunk[..read]);
            if let Some(body_start) = find_header_end(&data) {
                let headers = String::from_utf8_lossy(&data[..body_start]).to_string();
                let content_length = headers
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.eq_ignore_ascii_case("content-length") {
                            value.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                if data.len() >= body_start + content_length {
                    break;
                }
            }
        }
        String::from_utf8_lossy(&data).to_string()
    }

    fn spawn_server(
        status_line: &'static str,
        body: &'static str,
    ) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind test listener");
        let addr = listener.local_addr().expect("listener address");
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept connection");
            let request = read_request(&mut stream);
            let response = format!(
                "HTTP/1.1 {status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream
                .write_all(response.as_bytes())
                .expect("write response");
            stream.flush().expect("flush response");
            request
        });
        (format!("http://{addr}"), handle)
    }

    fn test_session(base_url: String) -> Session {
        Session {
            base_url,
            session_id: "sess-test".to_string(),
            token: "token-value".to_string(),
        }
    }

    fn wire_parts(wire: &str) -> (&str, String, &str) {
        let (request_line, rest) = wire.split_once("\r\n").expect("request line");
        let (headers, body) = rest.split_once("\r\n\r\n").expect("header terminator");
        (request_line, headers.to_ascii_lowercase(), body)
    }

    #[test]
    fn status_get_sends_auth_headers_and_reads_json() {
        let (url, handle) =
            spawn_server("200 OK", "{\"ok\":true,\"text\":\"state [event_seq=1]\"}");
        let session = test_session(url);
        let response = send_request(&session, &Request::Status).expect("status request");
        assert_eq!(response.status, 200);
        assert_eq!(response.status_text, "OK");
        assert_eq!(response.body, "{\"ok\":true,\"text\":\"state [event_seq=1]\"}");
        let wire = handle.join().expect("server thread");
        let (request_line, headers, body) = wire_parts(&wire);
        assert_eq!(request_line, "GET /api/v1/status HTTP/1.1");
        assert!(headers.contains("x-session-id: sess-test"));
        assert!(headers.contains("x-session-token: token-value"));
        assert!(body.is_empty());
    }

    #[test]
    fn act_posts_json_body_and_keeps_non_2xx_response_raw() {
        let (url, handle) = spawn_server(
            "400 Bad Request",
            "{\"ok\":false,\"error\":\"bad [event_seq=2]\"}",
        );
        let session = test_session(url);
        let request = Request::Act {
            unit_id: "mech_a".to_string(),
            move_to: Some(Coord { x: 2, y: 1 }),
            attack: Some(Coord { x: 2, y: 2 }),
            thought: Some("punch south".to_string()),
            repair: false,
        };
        let response = send_request(&session, &request).expect("act request");
        assert_eq!(response.status, 400);
        assert_eq!(response.status_text, "Bad Request");
        assert_eq!(response.body, "{\"ok\":false,\"error\":\"bad [event_seq=2]\"}");
        let wire = handle.join().expect("server thread");
        let (request_line, headers, body) = wire_parts(&wire);
        assert_eq!(request_line, "POST /api/v1/act HTTP/1.1");
        assert!(headers.contains("content-type: application/json"));
        assert!(headers.contains("x-session-id: sess-test"));
        assert!(headers.contains("x-session-token: token-value"));
        assert_eq!(
            body,
            "{\"unit_id\":\"mech_a\",\"move\":{\"x\":2,\"y\":1},\"attack\":{\"x\":2,\"y\":2},\"thought\":\"punch south\"}"
        );
    }

    #[test]
    fn sim_omits_absent_fields_and_end_without_thought_sends_empty_object() {
        let (url, handle) = spawn_server("200 OK", "{\"ok\":true,\"text\":\"sim [event_seq=1]\"}");
        let session = test_session(url);
        let request = Request::Sim {
            unit_id: "mech_a".to_string(),
            move_to: Some(Coord { x: 1, y: 0 }),
            attack: None,
            repair: false,
        };
        send_request(&session, &request).expect("sim request");
        let wire = handle.join().expect("server thread");
        let (request_line, headers, body) = wire_parts(&wire);
        assert_eq!(request_line, "POST /api/v1/sim HTTP/1.1");
        assert!(headers.contains("content-type: application/json"));
        assert_eq!(body, "{\"unit_id\":\"mech_a\",\"move\":{\"x\":1,\"y\":0}}");

        let (url, handle) = spawn_server("200 OK", "{\"ok\":true,\"text\":\"end [event_seq=2]\"}");
        let session = test_session(url);
        send_request(&session, &Request::End { thought: None }).expect("end request");
        let wire = handle.join().expect("server thread");
        let (request_line, headers, body) = wire_parts(&wire);
        assert_eq!(request_line, "POST /api/v1/end HTTP/1.1");
        assert!(headers.contains("content-type: application/json"));
        assert_eq!(body, "{}");
    }

    #[test]
    fn action_body_without_repair_is_byte_identical_to_legacy_json() {
        let act = ActionBody {
            unit_id: "mech_a",
            move_to: Some(Coord { x: 2, y: 1 }),
            attack: Some(Coord { x: 2, y: 2 }),
            repair: false,
            thought: Some("punch south"),
        };
        assert_eq!(
            serde_json::to_string(&act).expect("serialize act"),
            "{\"unit_id\":\"mech_a\",\"move\":{\"x\":2,\"y\":1},\"attack\":{\"x\":2,\"y\":2},\"thought\":\"punch south\"}"
        );
        let sim = ActionBody {
            unit_id: "mech_a",
            move_to: Some(Coord { x: 1, y: 0 }),
            attack: None,
            repair: false,
            thought: None,
        };
        assert_eq!(
            serde_json::to_string(&sim).expect("serialize sim"),
            "{\"unit_id\":\"mech_a\",\"move\":{\"x\":1,\"y\":0}}"
        );
    }

    #[test]
    fn repair_flag_is_serialized_only_when_set() {
        let (url, handle) = spawn_server("200 OK", "{\"ok\":true,\"text\":\"act [event_seq=1]\"}");
        let session = test_session(url);
        let request = Request::Act {
            unit_id: "mech_a".to_string(),
            move_to: None,
            attack: Some(Coord { x: 2, y: 2 }),
            thought: Some("patch up".to_string()),
            repair: true,
        };
        send_request(&session, &request).expect("repair act request");
        let wire = handle.join().expect("server thread");
        let (request_line, headers, body) = wire_parts(&wire);
        assert_eq!(request_line, "POST /api/v1/act HTTP/1.1");
        assert!(headers.contains("content-type: application/json"));
        assert!(headers.contains("x-session-id: sess-test"));
        assert!(headers.contains("x-session-token: token-value"));
        assert_eq!(
            body,
            "{\"unit_id\":\"mech_a\",\"attack\":{\"x\":2,\"y\":2},\"repair\":true,\"thought\":\"patch up\"}"
        );

        let (url, handle) = spawn_server("200 OK", "{\"ok\":true,\"text\":\"sim [event_seq=2]\"}");
        let session = test_session(url);
        let request = Request::Sim {
            unit_id: "mech_b".to_string(),
            move_to: None,
            attack: None,
            repair: true,
        };
        send_request(&session, &request).expect("repair sim request");
        let wire = handle.join().expect("server thread");
        let (request_line, _headers, body) = wire_parts(&wire);
        assert_eq!(request_line, "POST /api/v1/sim HTTP/1.1");
        assert_eq!(body, "{\"unit_id\":\"mech_b\",\"repair\":true}");
    }

    #[test]
    fn undo_posts_unit_id_and_keeps_response_raw() {
        let (url, handle) = spawn_server(
            "400 Bad Request",
            "{\"ok\":false,\"error\":\"unit has not moved [event_seq=4]\"}",
        );
        let session = test_session(url);
        let request = Request::Undo {
            unit_id: "mech_b".to_string(),
        };
        let response = send_request(&session, &request).expect("undo request");
        assert_eq!(response.status, 400);
        assert_eq!(response.status_text, "Bad Request");
        assert_eq!(
            response.body,
            "{\"ok\":false,\"error\":\"unit has not moved [event_seq=4]\"}"
        );
        let wire = handle.join().expect("server thread");
        let (request_line, headers, body) = wire_parts(&wire);
        assert_eq!(request_line, "POST /api/v1/undo HTTP/1.1");
        assert!(headers.contains("content-type: application/json"));
        assert!(headers.contains("x-session-id: sess-test"));
        assert!(headers.contains("x-session-token: token-value"));
        assert_eq!(body, "{\"unit_id\":\"mech_b\"}");
    }

    #[test]
    fn deploy_posts_sorted_placements_and_optional_thought() {
        let (url, handle) = spawn_server(
            "200 OK",
            "{\"ok\":true,\"text\":\"DEPLOY: mechs placed [event_seq=1]\"}",
        );
        let session = test_session(url);
        let mut placements = BTreeMap::new();
        placements.insert("mech_b".to_string(), Coord { x: 3, y: 2 });
        placements.insert("mech_a".to_string(), Coord { x: 1, y: 2 });
        let request = Request::Deploy {
            placements: placements.clone(),
            thought: Some("hold the line".to_string()),
        };
        let response = send_request(&session, &request).expect("deploy request");
        assert_eq!(response.status, 200);
        assert_eq!(
            response.body,
            "{\"ok\":true,\"text\":\"DEPLOY: mechs placed [event_seq=1]\"}"
        );
        let wire = handle.join().expect("server thread");
        let (request_line, headers, body) = wire_parts(&wire);
        assert_eq!(request_line, "POST /api/v1/deploy HTTP/1.1");
        assert!(headers.contains("content-type: application/json"));
        assert!(headers.contains("x-session-id: sess-test"));
        assert!(headers.contains("x-session-token: token-value"));
        assert_eq!(
            body,
            "{\"placements\":{\"mech_a\":{\"x\":1,\"y\":2},\"mech_b\":{\"x\":3,\"y\":2}},\"thought\":\"hold the line\"}"
        );

        let (url, handle) = spawn_server("200 OK", "{\"ok\":true,\"text\":\"placed [event_seq=2]\"}");
        let session = test_session(url);
        let request = Request::Deploy {
            placements,
            thought: None,
        };
        send_request(&session, &request).expect("deploy without thought");
        let wire = handle.join().expect("server thread");
        let (request_line, _headers, body) = wire_parts(&wire);
        assert_eq!(request_line, "POST /api/v1/deploy HTTP/1.1");
        assert_eq!(
            body,
            "{\"placements\":{\"mech_a\":{\"x\":1,\"y\":2},\"mech_b\":{\"x\":3,\"y\":2}}}"
        );
    }

    #[test]
    fn reports_unreachable_daemon_with_base_url() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind probe listener");
        let addr = listener.local_addr().expect("probe address");
        drop(listener);
        let session = test_session(format!("http://{addr}"));
        let error = match send_request(&session, &Request::Status) {
            Ok(response) => panic!("expected network failure, got {response:?}"),
            Err(error) => error,
        };
        let message = error.to_string();
        assert!(
            message.starts_with(&format!("failed to reach itb-daemon at http://{addr}: ")),
            "unexpected error: {message}"
        );
    }
}
