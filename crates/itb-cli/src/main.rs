mod cli;
mod client;
mod coord;
mod render;

use std::collections::BTreeMap;
use std::io::Write;

use anyhow::{anyhow, bail};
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
            repair,
            json,
        } => {
            let move_to = parse_optional_coordinate(r#move)?;
            let attack = parse_optional_coordinate(attack)?;
            Ok((
                Request::Sim {
                    unit_id,
                    move_to,
                    attack,
                    repair,
                },
                json,
            ))
        }
        Command::Act {
            unit_id,
            r#move,
            attack,
            thought,
            repair,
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
                    repair,
                },
                json,
            ))
        }
        Command::Undo { unit_id, json } => Ok((Request::Undo { unit_id }, json)),
        Command::Deploy {
            pos,
            thought,
            json,
        } => {
            let placements = parse_placements(&pos)?;
            Ok((
                Request::Deploy {
                    placements,
                    thought,
                },
                json,
            ))
        }
        Command::End { thought, json } => Ok((Request::End { thought }, json)),
    }
}

fn parse_placements(raw_positions: &[String]) -> anyhow::Result<BTreeMap<String, Coord>> {
    let mut placements = BTreeMap::new();
    for raw in raw_positions {
        let (unit_id, coord) = parse_placement(raw)?;
        if placements.insert(unit_id.clone(), coord).is_some() {
            bail!("duplicate --pos for unit id {unit_id:?}");
        }
    }
    Ok(placements)
}

fn parse_placement(raw: &str) -> anyhow::Result<(String, Coord)> {
    let Some((unit_id, coord_raw)) = raw.split_once('=') else {
        bail!("invalid --pos {raw:?}: expected \"UNIT_ID=X,Y\"");
    };
    if unit_id.is_empty() || unit_id.chars().any(char::is_whitespace) {
        bail!("invalid --pos {raw:?}: unit id must be non-empty and contain no whitespace");
    }
    let coord = parse_coordinate(coord_raw)
        .map_err(|error| anyhow!("invalid --pos {raw:?}: {error}"))?;
    Ok((unit_id.to_string(), coord))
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

    fn command(args: &[&str]) -> Command {
        Cli::try_parse_from(args).expect("cli arguments").command
    }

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

    #[test]
    fn prepares_repair_requests_for_act_and_sim() {
        let act_command = command(&[
            "itb", "act", "mech_a", "--move", "1,0", "--repair", "--thought", "patch up",
        ]);
        let (request, json_mode) = prepare_request(act_command).expect("act repair");
        assert_eq!(
            request,
            Request::Act {
                unit_id: "mech_a".to_string(),
                move_to: Some(Coord { x: 1, y: 0 }),
                attack: None,
                thought: Some("patch up".to_string()),
                repair: true,
            }
        );
        assert!(!json_mode);

        let sim_command = command(&["itb", "sim", "mech_b", "--repair", "--json"]);
        let (request, json_mode) = prepare_request(sim_command).expect("sim repair");
        assert_eq!(
            request,
            Request::Sim {
                unit_id: "mech_b".to_string(),
                move_to: None,
                attack: None,
                repair: true,
            }
        );
        assert!(json_mode);

        let act_default = command(&["itb", "act", "mech_a", "--move", "2,1"]);
        let (request, _) = prepare_request(act_default).expect("act default");
        assert_eq!(
            request,
            Request::Act {
                unit_id: "mech_a".to_string(),
                move_to: Some(Coord { x: 2, y: 1 }),
                attack: None,
                thought: None,
                repair: false,
            }
        );
    }

    #[test]
    fn prepares_repair_and_attack_for_daemon_adjudication() {
        let act_command = command(&["itb", "act", "mech_a", "--attack", "2,2", "--repair"]);
        let (request, _) = prepare_request(act_command).expect("combined act prepared");
        assert_eq!(
            request,
            Request::Act {
                unit_id: "mech_a".to_string(),
                move_to: None,
                attack: Some(Coord { x: 2, y: 2 }),
                thought: None,
                repair: true,
            }
        );
        let sim_command = command(&["itb", "sim", "mech_a", "--attack", "2,2", "--repair"]);
        let (request, _) = prepare_request(sim_command).expect("combined sim prepared");
        assert_eq!(
            request,
            Request::Sim {
                unit_id: "mech_a".to_string(),
                move_to: None,
                attack: Some(Coord { x: 2, y: 2 }),
                repair: true,
            }
        );
    }

    #[test]
    fn prepares_undo_request() {
        let undo_command = command(&["itb", "undo", "mech_a", "--json"]);
        let (request, json_mode) = prepare_request(undo_command).expect("undo");
        assert_eq!(
            request,
            Request::Undo {
                unit_id: "mech_a".to_string(),
            }
        );
        assert!(json_mode);
    }

    #[test]
    fn prepares_deploy_request_with_sorted_placements() {
        let deploy_command = command(&[
            "itb",
            "deploy",
            "--pos",
            "mech_b=3,2",
            "--pos",
            "mech_a=1,2",
            "--thought",
            "hold the line",
            "--json",
        ]);
        let (request, json_mode) = prepare_request(deploy_command).expect("deploy");
        let mut expected = BTreeMap::new();
        expected.insert("mech_a".to_string(), Coord { x: 1, y: 2 });
        expected.insert("mech_b".to_string(), Coord { x: 3, y: 2 });
        assert_eq!(
            request,
            Request::Deploy {
                placements: expected,
                thought: Some("hold the line".to_string()),
            }
        );
        assert!(json_mode);

        let no_thought = command(&[
            "itb",
            "deploy",
            "--pos",
            "mech_b=-1,+2",
            "--pos",
            "mech_a=9,9",
        ]);
        let (request, json_mode) = prepare_request(no_thought).expect("deploy without thought");
        match request {
            Request::Deploy {
                placements,
                thought,
            } => {
                let keys: Vec<&str> = placements.keys().map(String::as_str).collect();
                assert_eq!(keys, vec!["mech_a", "mech_b"]);
                assert_eq!(placements["mech_a"], Coord { x: 9, y: 9 });
                assert_eq!(placements["mech_b"], Coord { x: -1, y: 2 });
                assert_eq!(thought, None);
            }
            other => panic!("unexpected request: {other:?}"),
        }
        assert!(!json_mode);
    }

    #[test]
    fn rejects_malformed_and_duplicate_placements() {
        let cases: [(&[&str], &str); 7] = [
            (
                &["itb", "deploy", "--pos", "mech_a"],
                "expected \"UNIT_ID=X,Y\"",
            ),
            (
                &["itb", "deploy", "--pos", "=1,2"],
                "unit id must be non-empty",
            ),
            (
                &["itb", "deploy", "--pos", "mech a=1,2"],
                "unit id must be non-empty",
            ),
            (
                &["itb", "deploy", "--pos", "mech_a=x,2"],
                "invalid coordinate \"x,2\"",
            ),
            (
                &["itb", "deploy", "--pos", "mech_a=1,2,3"],
                "invalid coordinate \"1,2,3\"",
            ),
            (
                &["itb", "deploy", "--pos", "mech_a="],
                "invalid coordinate \"\"",
            ),
            (
                &[
                    "itb",
                    "deploy",
                    "--pos",
                    "mech_a=1,2",
                    "--pos",
                    "mech_a=3,4",
                ],
                "duplicate --pos for unit id \"mech_a\"",
            ),
        ];
        for (args, needle) in cases {
            let error = prepare_request(command(args))
                .expect_err(&format!("expected placement failure for {args:?}"));
            let message = error.to_string();
            assert!(
                message.contains("invalid --pos") || message.contains("duplicate --pos"),
                "unexpected error for {args:?}: {message}"
            );
            assert!(
                message.contains(needle),
                "error for {args:?} must contain {needle:?}: {message}"
            );
        }
    }
}
