use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "itb",
    version,
    about = "Thin stateless client for the itb-daemon tactical sandbox",
    after_help = "Examples:\n  ITB_SESSION_ID=... ITB_TOKEN=... itb status\n  itb act mech_a --move 2,1 --attack 2,2 --thought \"punch south\"\n  itb act mech_a --repair\n  itb undo mech_a\n  itb deploy --pos mech_a=1,2 --pos mech_b=3,2\n  itb end",
    color = clap::ColorChoice::Never,
    arg_required_else_help = true
)]
pub struct Cli {
    #[arg(
        long,
        global = true,
        env = "ITB_API_URL",
        default_value = "http://127.0.0.1:8765",
        value_name = "URL",
        hide_env_values = true,
        help = "Base URL of the itb-daemon"
    )]
    pub api_url: String,
    #[arg(
        long,
        global = true,
        env = "ITB_SESSION_ID",
        value_name = "ID",
        hide_env_values = true,
        help = "Session id for the game"
    )]
    pub session_id: Option<String>,
    #[arg(
        long,
        global = true,
        env = "ITB_TOKEN",
        value_name = "TOKEN",
        hide_env_values = true,
        help = "Session token"
    )]
    pub token: Option<String>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    #[command(
        about = "Show the current game state",
        after_help = "Examples:\n  itb status\n  itb status --json"
    )]
    Status {
        #[arg(long, help = "Print the raw JSON response")]
        json: bool,
    },
    #[command(
        about = "Simulate an action without changing the real game",
        after_help = "Examples:\n  itb sim mech_a --move 2,1\n  itb sim mech_a --attack 2,2 --json\n  itb sim mech_a --repair"
    )]
    Sim {
        #[arg(value_name = "UNIT_ID", help = "Unit to act with")]
        unit_id: String,
        #[arg(long = "move", value_name = "X,Y", allow_hyphen_values = true, help = "Target tile to move to")]
        r#move: Option<String>,
        #[arg(long = "attack", value_name = "X,Y", allow_hyphen_values = true, help = "Target tile to attack")]
        attack: Option<String>,
        #[arg(long, help = "Repair the unit instead of attacking")]
        repair: bool,
        #[arg(long, help = "Print the raw JSON response")]
        json: bool,
    },
    #[command(
        about = "Perform an action on the real game",
        after_help = "Examples:\n  itb act mech_a --move 2,1 --attack 2,2 --thought \"punch south\"\n  itb act mech_a --move 0,1 --json\n  itb act mech_a --repair --thought \"patch up\""
    )]
    Act {
        #[arg(value_name = "UNIT_ID", help = "Unit to act with")]
        unit_id: String,
        #[arg(long = "move", value_name = "X,Y", allow_hyphen_values = true, help = "Target tile to move to")]
        r#move: Option<String>,
        #[arg(long = "attack", value_name = "X,Y", allow_hyphen_values = true, help = "Target tile to attack")]
        attack: Option<String>,
        #[arg(long, help = "Repair the unit instead of attacking")]
        repair: bool,
        #[arg(long, value_name = "TEXT", help = "Short plan or reasoning for this action")]
        thought: Option<String>,
        #[arg(long, help = "Print the raw JSON response")]
        json: bool,
    },
    #[command(
        about = "Undo a move-only action and return the unit to its origin",
        after_help = "Examples:\n  itb undo mech_a\n  itb undo mech_a --json"
    )]
    Undo {
        #[arg(value_name = "UNIT_ID", help = "Unit whose last move should be undone")]
        unit_id: String,
        #[arg(long, help = "Print the raw JSON response")]
        json: bool,
    },
    #[command(
        about = "Place mechs during the deployment phase",
        after_help = "Examples:\n  itb deploy --pos mech_a=1,2 --pos mech_b=3,2\n  itb deploy --pos mech_a=1,2 --pos mech_b=3,2 --thought \"hold the line\" --json"
    )]
    Deploy {
        #[arg(
            long = "pos",
            value_name = "ID=X,Y",
            required = true,
            action = clap::ArgAction::Append,
            help = "Placement as UNIT_ID=X,Y (repeat once per unit)"
        )]
        pos: Vec<String>,
        #[arg(long, value_name = "TEXT", help = "Short plan or reasoning for this deployment")]
        thought: Option<String>,
        #[arg(long, help = "Print the raw JSON response")]
        json: bool,
    },
    #[command(
        about = "End the turn",
        after_help = "Examples:\n  itb end\n  itb end --thought \"all done\" --json"
    )]
    End {
        #[arg(
            long,
            value_name = "TEXT",
            help = "Short plan or reasoning for ending the turn"
        )]
        thought: Option<String>,
        #[arg(long, help = "Print the raw JSON response")]
        json: bool,
    },
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::ffi::OsString;
    use std::sync::Mutex;

    use clap::{CommandFactory, Parser};

    use super::*;

    const ENV_NAMES: [&str; 3] = ["ITB_API_URL", "ITB_SESSION_ID", "ITB_TOKEN"];

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvGuard {
        saved: Vec<(&'static str, Option<OsString>)>,
    }

    impl EnvGuard {
        fn new() -> Self {
            let saved = ENV_NAMES
                .iter()
                .map(|name| (*name, env::var_os(name)))
                .collect();
            for name in ENV_NAMES {
                env::remove_var(name);
            }
            Self { saved }
        }

        fn set(&self, name: &str, value: &str) {
            env::set_var(name, value);
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            for (name, value) in self.saved.drain(..) {
                match value {
                    Some(value) => env::set_var(name, value),
                    None => env::remove_var(name),
                }
            }
        }
    }

    #[test]
    fn parses_status_defaults() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _env = EnvGuard::new();
        let cli = Cli::try_parse_from(["itb", "status"]).expect("status args");
        assert_eq!(cli.api_url, "http://127.0.0.1:8765");
        assert_eq!(cli.session_id, None);
        assert_eq!(cli.token, None);
        assert!(matches!(cli.command, Command::Status { json: false }));
    }

    #[test]
    fn flags_override_env_and_work_after_subcommand() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let env_guard = EnvGuard::new();
        env_guard.set("ITB_API_URL", "http://127.0.0.1:9000");
        env_guard.set("ITB_SESSION_ID", "env-session");
        env_guard.set("ITB_TOKEN", "env-token");
        let cli = Cli::try_parse_from([
            "itb",
            "act",
            "mech_a",
            "--move",
            "2,1",
            "--attack",
            "2,2",
            "--thought",
            "punch south",
            "--api-url",
            "http://127.0.0.1:9100",
            "--session-id",
            "flag-session",
            "--token",
            "flag-token",
            "--json",
        ])
        .expect("act args");
        assert_eq!(cli.api_url, "http://127.0.0.1:9100");
        assert_eq!(cli.session_id.as_deref(), Some("flag-session"));
        assert_eq!(cli.token.as_deref(), Some("flag-token"));
        match cli.command {
            Command::Act {
                unit_id,
                r#move,
                attack,
                repair,
                thought,
                json,
            } => {
                assert_eq!(unit_id, "mech_a");
                assert_eq!(r#move.as_deref(), Some("2,1"));
                assert_eq!(attack.as_deref(), Some("2,2"));
                assert!(!repair);
                assert_eq!(thought.as_deref(), Some("punch south"));
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn global_flags_work_before_subcommand() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _env = EnvGuard::new();
        let cli = Cli::try_parse_from([
            "itb",
            "--api-url",
            "http://127.0.0.1:9200",
            "--session-id",
            "session-value",
            "--token",
            "token-value",
            "sim",
            "mech_a",
            "--move",
            "0,1",
        ])
        .expect("sim args");
        assert_eq!(cli.api_url, "http://127.0.0.1:9200");
        assert_eq!(cli.session_id.as_deref(), Some("session-value"));
        assert_eq!(cli.token.as_deref(), Some("token-value"));
        match cli.command {
            Command::Sim {
                unit_id,
                r#move,
                attack,
                repair,
                json,
            } => {
                assert_eq!(unit_id, "mech_a");
                assert_eq!(r#move.as_deref(), Some("0,1"));
                assert_eq!(attack, None);
                assert!(!repair);
                assert!(!json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn accepts_negative_coordinates() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _env = EnvGuard::new();
        let cli = Cli::try_parse_from([
            "itb", "act", "mech_a", "--move", "-1,+2", "--attack", "-2,-3",
        ])
        .expect("negative coordinate args");
        match cli.command {
            Command::Act {
                r#move, attack, ..
            } => {
                assert_eq!(r#move.as_deref(), Some("-1,+2"));
                assert_eq!(attack.as_deref(), Some("-2,-3"));
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parses_end_and_rejects_thought_for_sim() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _env = EnvGuard::new();
        let cli = Cli::try_parse_from(["itb", "end", "--thought", "all done", "--json"])
            .expect("end args");
        match cli.command {
            Command::End { thought, json } => {
                assert_eq!(thought.as_deref(), Some("all done"));
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        assert!(Cli::try_parse_from(["itb", "sim", "mech_a", "--thought", "nope"]).is_err());
    }

    #[test]
    fn parses_repair_flag_for_act_and_sim() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _env = EnvGuard::new();
        let act = Cli::try_parse_from([
            "itb", "act", "mech_a", "--repair", "--thought", "patch up",
        ])
        .expect("act repair args");
        match act.command {
            Command::Act {
                unit_id,
                r#move,
                attack,
                repair,
                thought,
                json,
            } => {
                assert_eq!(unit_id, "mech_a");
                assert_eq!(r#move, None);
                assert_eq!(attack, None);
                assert!(repair);
                assert_eq!(thought.as_deref(), Some("patch up"));
                assert!(!json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        let sim = Cli::try_parse_from(["itb", "sim", "mech_b", "--repair", "--json"])
            .expect("sim repair args");
        match sim.command {
            Command::Sim {
                unit_id,
                r#move,
                attack,
                repair,
                json,
            } => {
                assert_eq!(unit_id, "mech_b");
                assert_eq!(r#move, None);
                assert_eq!(attack, None);
                assert!(repair);
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn accepts_repair_with_attack_and_move_without_local_rejection() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _env = EnvGuard::new();
        let act = Cli::try_parse_from([
            "itb", "act", "mech_a", "--move", "1,0", "--attack", "2,2", "--repair",
        ])
        .expect("combined repair/attack parses for daemon adjudication");
        match act.command {
            Command::Act {
                r#move,
                attack,
                repair,
                ..
            } => {
                assert_eq!(r#move.as_deref(), Some("1,0"));
                assert_eq!(attack.as_deref(), Some("2,2"));
                assert!(repair);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        let sim = Cli::try_parse_from([
            "itb", "sim", "mech_a", "--attack", "2,2", "--repair",
        ])
        .expect("sim repair/attack parses for daemon adjudication");
        match sim.command {
            Command::Sim {
                attack, repair, ..
            } => {
                assert_eq!(attack.as_deref(), Some("2,2"));
                assert!(repair);
            }
            other => panic!("unexpected command: {other:?}"),
        }
    }

    #[test]
    fn parses_undo_and_repeated_deploy_positions() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _env = EnvGuard::new();
        let undo = Cli::try_parse_from(["itb", "undo", "mech_b", "--json"]).expect("undo args");
        match undo.command {
            Command::Undo { unit_id, json } => {
                assert_eq!(unit_id, "mech_b");
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        let deploy = Cli::try_parse_from([
            "itb",
            "deploy",
            "--pos",
            "mech_b=3,2",
            "--pos",
            "mech_a=1,2",
            "--thought",
            "hold the line",
            "--json",
        ])
        .expect("deploy args");
        match deploy.command {
            Command::Deploy {
                pos,
                thought,
                json,
            } => {
                assert_eq!(pos, vec!["mech_b=3,2".to_string(), "mech_a=1,2".to_string()]);
                assert_eq!(thought.as_deref(), Some("hold the line"));
                assert!(json);
            }
            other => panic!("unexpected command: {other:?}"),
        }
        assert!(Cli::try_parse_from(["itb", "deploy"]).is_err());
        assert!(
            Cli::try_parse_from(["itb", "deploy", "--pos", "mech_a=1,2", "--pos"]).is_err(),
            "a dangling --pos without value must be rejected"
        );
        assert!(
            Cli::try_parse_from(["itb", "deploy", "--pos", "mech_a=1,2"]).is_ok(),
            "a single --pos is accepted"
        );
    }

    #[test]
    fn help_lists_new_commands_and_flags() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _env = EnvGuard::new();
        let top = Cli::try_parse_from(["itb", "--help"]).expect_err("top help");
        let top_help = top.to_string();
        for needle in ["undo", "deploy", "--repair", "--pos"] {
            assert!(top_help.contains(needle), "top help must mention {needle}: {top_help}");
        }
        let act_help = Cli::try_parse_from(["itb", "act", "--help"])
            .expect_err("act help")
            .to_string();
        assert!(act_help.contains("--repair"), "act help: {act_help}");
        let sim_help = Cli::try_parse_from(["itb", "sim", "--help"])
            .expect_err("sim help")
            .to_string();
        assert!(sim_help.contains("--repair"), "sim help: {sim_help}");
        let undo_help = Cli::try_parse_from(["itb", "undo", "--help"])
            .expect_err("undo help")
            .to_string();
        assert!(undo_help.contains("UNIT_ID"), "undo help: {undo_help}");
        let deploy_help = Cli::try_parse_from(["itb", "deploy", "--help"])
            .expect_err("deploy help")
            .to_string();
        assert!(deploy_help.contains("--pos"), "deploy help: {deploy_help}");
        assert!(deploy_help.contains("ID=X,Y"), "deploy help: {deploy_help}");
    }

    #[test]
    fn help_works_without_env_and_hides_env_values() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let env_guard = EnvGuard::new();
        let help_result = Cli::try_parse_from(["itb", "--help"]);
        let error = help_result.expect_err("help exits through clap error");
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        let act_help = Cli::try_parse_from(["itb", "act", "--help"]);
        assert_eq!(
            act_help.expect_err("act help").kind(),
            clap::error::ErrorKind::DisplayHelp
        );
        env_guard.set("ITB_TOKEN", "token-value-never-shown");
        env_guard.set("ITB_SESSION_ID", "session-value-never-shown");
        let mut command = Cli::command();
        let help = command.render_help().to_string();
        assert!(help.contains("ITB_TOKEN"));
        assert!(help.contains("ITB_SESSION_ID"));
        assert!(!help.contains("token-value-never-shown"));
        assert!(!help.contains("session-value-never-shown"));
    }
}
