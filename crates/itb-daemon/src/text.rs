use crate::diff::Diff;
use itb_core::{format_compact_state, Coord, GameState, GameStatus, Side};

fn side_label(side: Side) -> &'static str {
    match side {
        Side::Mech => "mech",
        Side::Enemy => "enemy",
    }
}

fn list_or_none(items: &[String]) -> String {
    if items.is_empty() {
        "none".to_string()
    } else {
        items.join(", ")
    }
}

pub fn format_action(unit_id: &str, move_to: Option<Coord>, attack: Option<Coord>) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(target) = move_to {
        parts.push(format!("move to {target}"));
    }
    if let Some(target) = attack {
        parts.push(format!("attack {target}"));
    }
    if parts.is_empty() {
        format!("{unit_id} (no move or attack)")
    } else {
        format!("{unit_id} {}", parts.join(", "))
    }
}

pub fn format_tags(tags: &[String]) -> String {
    if tags.is_empty() {
        "none".to_string()
    } else {
        tags.join(", ")
    }
}

pub fn format_diff_lines(diff: &Diff) -> Vec<String> {
    let mut lines = Vec::new();
    if diff.grid_hp_before != diff.grid_hp_after {
        lines.push(format!(
            "GRID_HP: {} -> {}",
            diff.grid_hp_before, diff.grid_hp_after
        ));
    }
    if !diff.damage.is_empty() {
        let entries: Vec<String> = diff
            .damage
            .iter()
            .map(|entry| {
                let killed = if entry.killed { ", KILLED" } else { "" };
                format!(
                    "{} ({}) HP {}->{} (-{}{})",
                    entry.unit_id,
                    side_label(entry.side),
                    entry.hp_before,
                    entry.hp_after,
                    entry.damage,
                    killed
                )
            })
            .collect();
        lines.push(format!("DAMAGE: {}", entries.join("; ")));
    }
    if !diff.deaths.is_empty() {
        let entries: Vec<String> = diff
            .deaths
            .iter()
            .map(|entry| {
                format!(
                    "{} ({}) at {}",
                    entry.unit_id,
                    side_label(entry.side),
                    entry.pos
                )
            })
            .collect();
        lines.push(format!("DEATHS: {}", entries.join("; ")));
    }
    if !diff.displacements.is_empty() {
        let entries: Vec<String> = diff
            .displacements
            .iter()
            .map(|entry| {
                format!(
                    "{} ({}) {}->{}",
                    entry.unit_id,
                    side_label(entry.side),
                    entry.from,
                    entry.to
                )
            })
            .collect();
        lines.push(format!("DISPLACEMENTS: {}", entries.join("; ")));
    }
    if diff.threat_building_before != diff.threat_building_after
        || diff.threat_ids_before != diff.threat_ids_after
    {
        lines.push(format!(
            "BUILDING_THREATS: {} -> {} (ids: {} -> {})",
            diff.threat_building_before,
            diff.threat_building_after,
            list_or_none(&diff.threat_ids_before),
            list_or_none(&diff.threat_ids_after)
        ));
    }
    lines
}

fn push_diff_section(text: &mut String, diff: &Diff) {
    let lines = format_diff_lines(diff);
    if lines.is_empty() {
        text.push_str("\nDIFF: no board changes");
    } else {
        for line in lines {
            text.push('\n');
            text.push_str(&line);
        }
    }
}

pub fn build_sim_text(
    unit_id: &str,
    move_to: Option<Coord>,
    attack: Option<Coord>,
    diff: &Diff,
    simulated_state: &GameState,
    event_seq: u64,
) -> String {
    let mut text = format!(
        "SIM (not applied; real state unchanged): {}",
        format_action(unit_id, move_to, attack)
    );
    text.push_str(&format!("\nTAGS: {} (predicted)", format_tags(&diff.tags)));
    push_diff_section(&mut text, diff);
    text.push('\n');
    text.push_str(&format_compact_state(simulated_state, event_seq));
    text
}

pub fn build_act_text(
    unit_id: &str,
    move_to: Option<Coord>,
    attack: Option<Coord>,
    diff: &Diff,
    state: &GameState,
    event_seq: u64,
) -> String {
    let mut text = format!("ACT: {}", format_action(unit_id, move_to, attack));
    text.push_str(&format!("\nTAGS: {}", format_tags(&diff.tags)));
    push_diff_section(&mut text, diff);
    text.push('\n');
    text.push_str(&format_compact_state(state, event_seq));
    text
}

pub fn build_end_text(
    outcome: GameStatus,
    diff: &Diff,
    state: &GameState,
    event_seq: u64,
) -> String {
    let mut text = format!("END: enemies resolved; outcome {}", outcome.as_str());
    text.push_str(&format!("\nTAGS: {}", format_tags(&diff.tags)));
    push_diff_section(&mut text, diff);
    text.push('\n');
    text.push_str(&format_compact_state(state, event_seq));
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::compute_diff;
    use itb_core::{apply_act, apply_end, builtin_level, new_game, ActRequest};

    fn water_kill_level() -> itb_core::Level {
        builtin_level("01_water_kill")
            .expect("level loads")
            .expect("level exists")
    }

    fn water_kill_states() -> (GameState, GameState, Vec<String>) {
        let level = water_kill_level();
        let before = new_game(&level).expect("state builds");
        let request = ActRequest {
            unit_id: "mech_a".to_string(),
            move_to: Some(Coord::new(2, 1)),
            attack: Some(Coord::new(2, 2)),
        };
        let outcome = apply_act(&before, &request).expect("act succeeds");
        let tags: Vec<String> = outcome
            .new_tags
            .iter()
            .map(|tag| tag.as_str().to_string())
            .collect();
        (before, outcome.state, tags)
    }

    #[test]
    fn sim_text_is_anchored_and_marks_predicted_tags() {
        let (before, after, tags) = water_kill_states();
        let diff = compute_diff(&before, &after, &tags);
        let text = build_sim_text(
            "mech_a",
            Some(Coord::new(2, 1)),
            Some(Coord::new(2, 2)),
            &diff,
            &after,
            4,
        );
        assert!(text.starts_with("SIM"));
        assert!(text.contains("TAGS: WATER_KILL (predicted)"));
        assert!(text.contains("DAMAGE: bug_1"));
        assert!(text.contains("DEATHS: bug_1"));
        assert!(text.contains("BUILDING_THREATS: 1 -> 0"));
        assert!(text.ends_with("[event_seq=4]"));
        assert!(!text.ends_with('\n'));
    }

    #[test]
    fn end_text_shows_outcome_and_triggered_tags() {
        let (before, after, tags) = water_kill_states();
        let act_diff = compute_diff(&before, &after, &tags);
        let outcome = apply_end(&after).expect("end succeeds");
        let end_tags: Vec<String> = outcome
            .new_tags
            .iter()
            .map(|tag| tag.as_str().to_string())
            .collect();
        let diff = compute_diff(&after, &outcome.state, &end_tags);
        let text = build_end_text(outcome.state.status, &diff, &outcome.state, 9);
        assert!(text.starts_with("END"));
        assert!(text.contains("outcome WIN"));
        assert!(text.contains("TAGS: CLEAN_HANDS"));
        assert!(text.contains("STATUS: WIN"));
        assert!(text.ends_with("[event_seq=9]"));
        assert!(!act_diff.tags.is_empty());
    }
}
