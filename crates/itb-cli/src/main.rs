mod cli;
mod client;
mod coord;
mod render;

use std::io::Write;

use anyhow::anyhow;
use clap::Parser;

use crate::cli::{Cli, Command};
use crate::client::{send_request, Request, Session, DEFAULT_API_URL};
use crate::coord::{parse_coordinate, Coord};
use crate::render::{render_response, Output};

fn main() {
    let cli = Cli::parse();
    let code = match run(cli) {
        Ok(output) => emit(output),
        Err(error) => {
            eprintln!("Error: {error}");
            1
        }
    };
    if code != 0 {
        std::process::exit(code);
    }
}

fn run(cli: Cli) -> anyhow::Result<Output> {
    let Cli {
        api_url,
        session_id,
        token,
        command,
    } = cli;
    let (request, json_mode) = prepare_request(command)?;
    let session_id = non_empty(session_id).ok_or_else(|| {
        anyhow!("missing ITB_SESSION_ID; pass --session-id or set the environment variable")
    })?;
    let token = non_empty(token)
        .ok_or_else(|| anyhow!("missing ITB_TOKEN; pass --token or set the environment variable"))?;
    let session = Session {
        base_url: resolve_base_url(&api_url),
        session_id,
        token,
    };
    let response = send_request(&session, &request)?;
    Ok(render_response(
        response.status,
        &response.status_text,
        &response.body,
        json_mode,
    ))
}

fn prepare_request(command: Command) -> anyhow::Result<(Request, bool)> {
    match command {
        Command::Status { json } => Ok((Request::Status, json)),
        Command::Sim {
            unit_id,
            r#move,
            attack,
            json,
        } => {
            let move_to = parse_optional_coordinate(r#move)?;
            let attack = parse_optional_coordinate(attack)?;
            Ok((
                Request::Sim {
                    unit_id,
                    move_to,
                    attack,
                },
                json,
            ))
        }
        Command::Act {
            unit_id,
            r#move,
            attack,
            thought,
            json,
        } => {
            let move_to = parse_optional_coordinate(r#move)?;
            let attack = parse_optional_coordinate(attack)?;
            Ok((
                Request::Act {
                    unit_id,
                    move_to,
                    attack,
                    thought,
                },
                json,
            ))
        }
        Command::End { thought, json } => Ok((Request::End { thought }, json)),
    }
}

fn parse_optional_coordinate(raw: Option<String>) -> anyhow::Result<Option<Coord>> {
    raw.map(|value| parse_coordinate(&value)).transpose()
}

fn non_empty(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn resolve_base_url(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        DEFAULT_API_URL.to_string()
    } else {
        trimmed.to_string()
    }
}

fn emit(output: Output) -> i32 {
    if !output.stdout.is_empty() {
        let mut stdout = std::io::stdout().lock();
        if stdout
            .write_all(output.stdout.as_bytes())
            .and_then(|_| stdout.flush())
            .is_err()
        {
            return 1;
        }
    }
    if !output.stderr.is_empty() {
        let mut stderr = std::io::stderr().lock();
        let _ = stderr.write_all(output.stderr.as_bytes());
        let _ = stderr.flush();
    }
    if output.success {
        0
    } else {
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trims_base_url_and_falls_back_to_default() {
        assert_eq!(
            resolve_base_url("http://127.0.0.1:9000/"),
            "http://127.0.0.1:9000"
        );
        assert_eq!(
            resolve_base_url(" http://127.0.0.1:9000/// "),
            "http://127.0.0.1:9000"
        );
        assert_eq!(resolve_base_url(""), DEFAULT_API_URL);
        assert_eq!(resolve_base_url("///"), DEFAULT_API_URL);
    }

    #[test]
    fn treats_empty_credentials_as_missing() {
        assert_eq!(non_empty(None), None);
        assert_eq!(non_empty(Some(String::new())), None);
        assert_eq!(non_empty(Some("   ".to_string())), None);
        assert_eq!(
            non_empty(Some(" value ".to_string())),
            Some("value".to_string())
        );
    }
}
