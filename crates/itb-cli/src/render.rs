use serde::Serialize;
use serde_json::Value;

#[derive(Debug, PartialEq, Eq)]
pub struct Output {
    pub stdout: String,
    pub stderr: String,
    pub success: bool,
}

impl Output {
    pub fn ok(stdout: String) -> Self {
        Self {
            stdout,
            stderr: String::new(),
            success: true,
        }
    }

    pub fn failure(stderr: String) -> Self {
        Self {
            stdout: String::new(),
            stderr,
            success: false,
        }
    }
}

pub fn render_response(status: u16, status_text: &str, body: &str, json_mode: bool) -> Output {
    let parsed = serde_json::from_str::<Value>(body).ok();
    let is_success_status = (200..300).contains(&status);
    let ok = parsed
        .as_ref()
        .map(|value| value.get("ok") != Some(&Value::Bool(false)))
        .unwrap_or(false);
    if is_success_status && ok {
        let text = parsed
            .as_ref()
            .and_then(|value| value.get("text"))
            .and_then(Value::as_str);
        let Some(text) = text else {
            return Output::failure("Error: invalid response from daemon\n".to_string());
        };
        let content = if json_mode { body } else { text };
        return Output::ok(format!("{content}\n"));
    }
    if json_mode {
        if parsed.is_some() {
            return Output::failure(format!("{body}\n"));
        }
        let message = format!("daemon returned HTTP {status}: {}", fallback_detail(status_text, body));
        let payload = ErrorEnvelope {
            ok: false,
            error: &message,
        };
        let encoded = serde_json::to_string(&payload)
            .unwrap_or_else(|_| "{\"ok\":false,\"error\":\"daemon returned an error\"}".to_string());
        return Output::failure(format!("{encoded}\n"));
    }
    if let Some(error) = parsed
        .as_ref()
        .and_then(|value| value.get("error"))
        .and_then(Value::as_str)
        .filter(|error| !error.trim().is_empty())
    {
        let message = if error.starts_with("Error:") {
            error.to_string()
        } else {
            format!("Error: {error}")
        };
        return Output::failure(format!("{message}\n"));
    }
    let detail = fallback_detail(status_text, body);
    Output::failure(format!("Error: daemon returned HTTP {status}: {detail}\n"))
}

#[derive(Serialize)]
struct ErrorEnvelope<'a> {
    ok: bool,
    error: &'a str,
}

fn fallback_detail(status_text: &str, body: &str) -> String {
    let trimmed = body.trim();
    if !trimmed.is_empty() {
        return truncate_chars(trimmed, 200);
    }
    let reason = status_text.trim();
    if reason.is_empty() {
        "unknown status".to_string()
    } else {
        reason.to_string()
    }
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        input.to_string()
    } else {
        let mut truncated: String = input.chars().take(max_chars).collect();
        truncated.push_str("...");
        truncated
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_success_text_and_raw_json() {
        let body = "{\"ok\":true,\"event_seq\":1,\"text\":\"state [event_seq=1]\"}";
        let text_output = render_response(200, "OK", body, false);
        assert!(text_output.success);
        assert_eq!(text_output.stdout, "state [event_seq=1]\n");
        assert!(text_output.stderr.is_empty());
        let json_output = render_response(200, "OK", body, true);
        assert!(json_output.success);
        assert_eq!(json_output.stdout, format!("{body}\n"));
        assert!(json_output.stderr.is_empty());
    }

    #[test]
    fn renders_server_error_with_prefix_and_anchor() {
        let body = "{\"ok\":false,\"error\":\"bad move [event_seq=3]\"}";
        let output = render_response(400, "Bad Request", body, false);
        assert!(!output.success);
        assert!(output.stdout.is_empty());
        assert_eq!(output.stderr, "Error: bad move [event_seq=3]\n");
    }

    #[test]
    fn does_not_double_the_error_prefix() {
        let body = "{\"ok\":false,\"error\":\"Error: already prefixed [event_seq=4]\"}";
        let output = render_response(400, "Bad Request", body, false);
        assert_eq!(output.stderr, "Error: already prefixed [event_seq=4]\n");
    }

    #[test]
    fn json_failure_prints_raw_json_body() {
        let body = "{\"ok\":false,\"error\":\"bad move [event_seq=3]\"}";
        let output = render_response(400, "Bad Request", body, true);
        assert!(!output.success);
        assert!(output.stdout.is_empty());
        assert_eq!(output.stderr, format!("{body}\n"));
    }

    #[test]
    fn non_json_failure_uses_http_fallback() {
        let output = render_response(502, "Bad Gateway", "bad gateway", false);
        assert!(!output.success);
        assert_eq!(output.stderr, "Error: daemon returned HTTP 502: bad gateway\n");
        let json_output = render_response(502, "Bad Gateway", "bad gateway", true);
        let line = json_output.stderr.trim_end();
        let parsed: Value = serde_json::from_str(line).expect("json failure envelope");
        assert_eq!(parsed.get("ok"), Some(&Value::Bool(false)));
        assert_eq!(
            parsed.get("error").and_then(Value::as_str),
            Some("daemon returned HTTP 502: bad gateway")
        );
    }

    #[test]
    fn failure_with_json_body_but_no_error_uses_body_as_detail() {
        let output = render_response(500, "Internal Server Error", "{\"ok\":false}", false);
        assert_eq!(
            output.stderr,
            "Error: daemon returned HTTP 500: {\"ok\":false}\n"
        );
    }

    #[test]
    fn missing_or_malformed_text_is_invalid_response() {
        for body in ["{\"ok\":true}", "{\"ok\":true,\"text\":5}", "not json"] {
            for json_mode in [false, true] {
                let output = render_response(200, "OK", body, json_mode);
                assert!(!output.success);
                assert!(output.stdout.is_empty());
                if body == "not json" {
                    if json_mode {
                        let parsed: Value =
                            serde_json::from_str(output.stderr.trim_end()).expect("envelope");
                        assert_eq!(parsed.get("ok"), Some(&Value::Bool(false)));
                    } else {
                        assert_eq!(output.stderr, "Error: daemon returned HTTP 200: not json\n");
                    }
                } else {
                    assert_eq!(output.stderr, "Error: invalid response from daemon\n");
                }
            }
        }
    }

    #[test]
    fn ok_false_with_2xx_is_failure() {
        let body = "{\"ok\":false,\"error\":\"nope [event_seq=5]\"}";
        let output = render_response(200, "OK", body, false);
        assert!(!output.success);
        assert_eq!(output.stderr, "Error: nope [event_seq=5]\n");
    }
}
