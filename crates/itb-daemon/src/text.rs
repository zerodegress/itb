use crate::diff::Diff;
use itb_core::{
    format_compact_state, Coord, GameState, GameStatus, OpeningReport, OpeningSkipReason,
    OpeningStepOutcome, Side, Terrain, TileStatus, UnitStatus,
};
use std::collections::BTreeMap;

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

fn terrain_label(terrain: Terrain) -> String {
    match serde_json::to_value(terrain) {
        Ok(serde_json::Value::String(label)) => label,
        _ => terrain.as_char().to_string(),
    }
}

fn bracket_labels(labels: impl Iterator<Item = &'static str>) -> String {
    let items: Vec<&'static str> = labels.collect();
    format!("[{}]", items.join(","))
}

fn unit_status_labels(statuses: &[UnitStatus]) -> String {
    bracket_labels(statuses.iter().map(|status| status.as_str()))
}

fn tile_status_labels(statuses: &[TileStatus]) -> String {
    bracket_labels(statuses.iter().map(|status| status.as_str()))
}

pub fn format_action(
    unit_id: &str,
    move_to: Option<Coord>,
    attack: Option<Coord>,
    repair: bool,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(target) = move_to {
        parts.push(format!("move to {target}"));
    }
    if let Some(target) = attack {
        parts.push(format!("attack {target}"));
    }
    if repair {
        parts.push("repair".to_string());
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
    if !diff.terrain_changes.is_empty() {
        let entries: Vec<String> = diff
            .terrain_changes
            .iter()
            .map(|change| {
                format!(
                    "{}:{}->{}",
                    change.pos,
                    terrain_label(change.before),
                    terrain_label(change.after)
                )
            })
            .collect();
        lines.push(format!("TERRAIN_CHANGES: {}", entries.join("; ")));
    }
    if !diff.unit_status_changes.is_empty() {
        let entries: Vec<String> = diff
            .unit_status_changes
            .iter()
            .map(|change| {
                format!(
                    "{}:{}->{}",
                    change.unit_id,
                    unit_status_labels(&change.before),
                    unit_status_labels(&change.after)
                )
            })
            .collect();
        lines.push(format!("UNIT_STATUS_CHANGES: {}", entries.join("; ")));
    }
    if !diff.tile_status_changes.is_empty() {
        let entries: Vec<String> = diff
            .tile_status_changes
            .iter()
            .map(|change| {
                format!(
                    "{}:{}->{}",
                    change.pos,
                    tile_status_labels(&change.before),
                    tile_status_labels(&change.after)
                )
            })
            .collect();
        lines.push(format!("TILE_STATUS_CHANGES: {}", entries.join("; ")));
    }
    if !diff.spawned_units.is_empty() {
        let entries: Vec<String> = diff
            .spawned_units
            .iter()
            .map(|entry| {
                format!(
                    "{}({}) at {}",
                    entry.unit_id,
                    side_label(entry.side),
                    entry.pos
                )
            })
            .collect();
        lines.push(format!("SPAWNED: {}", entries.join("; ")));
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
    repair: bool,
    diff: &Diff,
    simulated_state: &GameState,
    event_seq: u64,
) -> String {
    let mut text = format!(
        "SIM (not applied; real state unchanged): {}",
        format_action(unit_id, move_to, attack, repair)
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
    repair: bool,
    diff: &Diff,
    state: &GameState,
    event_seq: u64,
) -> String {
    let mut text = format!("ACT: {}", format_action(unit_id, move_to, attack, repair));
    text.push_str(&format!("\nTAGS: {}", format_tags(&diff.tags)));
    push_diff_section(&mut text, diff);
    text.push('\n');
    text.push_str(&format_compact_state(state, event_seq));
    text
}

pub fn build_undo_text(
    unit_id: &str,
    diff: &Diff,
    state: &GameState,
    event_seq: u64,
) -> String {
    let mut text = format!("UNDO: {unit_id} move undone");
    text.push_str(&format!("\nTAGS: {}", format_tags(&diff.tags)));
    push_diff_section(&mut text, diff);
    text.push('\n');
    text.push_str(&format_compact_state(state, event_seq));
    text
}

fn skip_reason_label(reason: OpeningSkipReason) -> &'static str {
    match reason {
        OpeningSkipReason::Dead => "dead",
        OpeningSkipReason::Disabled => "disabled",
        OpeningSkipReason::Frozen => "frozen",
        OpeningSkipReason::Smoke => "smoke",
        OpeningSkipReason::NoIntent => "no_intent",
    }
}

fn opening_summary_lines(opening: &OpeningReport, step_diffs: &[Option<Diff>]) -> Vec<String> {
    let resolved = opening
        .steps
        .iter()
        .filter(|step| matches!(step.outcome, OpeningStepOutcome::Resolved { .. }))
        .count();
    let skipped = opening.steps.len() - resolved;
    let acted = if resolved > 0 {
        "bugs acted"
    } else {
        "no bugs acted"
    };
    let mut lines = vec![format!(
        "OPENING: {acted} ({resolved} resolved, {skipped} skipped); outcome {}",
        opening.final_status.as_str()
    )];
    for (step, diff) in opening.steps.iter().zip(step_diffs.iter()) {
        match &step.outcome {
            OpeningStepOutcome::Resolved { .. } => {
                let mut detail: Vec<String> = match diff {
                    Some(diff) => format_diff_lines(diff)
                        .into_iter()
                        .filter(|line| {
                            line.starts_with("DAMAGE:")
                                || line.starts_with("DEATHS:")
                                || line.starts_with("GRID_HP:")
                        })
                        .collect(),
                    None => Vec::new(),
                };
                if detail.is_empty() {
                    detail.push("no damage".to_string());
                }
                lines.push(format!(
                    "OPENING_STEP: {} resolved; {}",
                    step.actor_id,
                    detail.join("; ")
                ));
            }
            OpeningStepOutcome::Skipped { reason } => {
                lines.push(format!(
                    "OPENING_STEP: {} skipped ({})",
                    step.actor_id,
                    skip_reason_label(*reason)
                ));
            }
        }
    }
    lines
}

pub fn build_deploy_text(
    placements: &BTreeMap<String, Coord>,
    diff: &Diff,
    state: &GameState,
    opening: &OpeningReport,
    step_diffs: &[Option<Diff>],
    event_seq: u64,
) -> String {
    let placed: Vec<String> = placements
        .iter()
        .map(|(unit_id, pos)| format!("{unit_id} -> {pos}"))
        .collect();
    let listing = if placed.is_empty() {
        "none".to_string()
    } else {
        placed.join(", ")
    };
    let mut text = format!("DEPLOY: {listing}");
    for line in opening_summary_lines(opening, step_diffs) {
        text.push('\n');
        text.push_str(&line);
    }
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
    use itb_core::{
        apply_act, apply_deploy_with_opening, apply_end, apply_undo_move, new_game, parse_level,
        ActRequest, EnemyKind,
    };
    use std::collections::BTreeSet;

    const DEPLOY_LEVEL_FOR_TEXT: &str = r#"{
      "id": "test_deploy_text",
      "name": "Deploy Text",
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

    const OPENING_TEXT_LEVEL: &str = r#"{
      "id": "test_opening_text",
      "name": "Opening Text",
      "max_turns": 2,
      "grid_hp": 3,
      "terrain": ["......", "......", "......", "......", "......", "......"],
      "mech_a": {"x": 0, "y": 5},
      "mech_b": {"x": 1, "y": 5},
      "enemies": [
        {
          "id": "bug_biter",
          "hp": 2,
          "pos": {"x": 1, "y": 2},
          "intents": [
            {"order": 1, "kind": "melee", "damage": 1, "dir": "north"},
            {"order": 1, "kind": "melee", "damage": 1, "dir": "north"}
          ]
        },
        {
          "id": "bug_frozen",
          "hp": 2,
          "pos": {"x": 5, "y": 5},
          "statuses": ["Frozen"],
          "intents": [
            {"order": 2, "kind": "melee", "damage": 1, "dir": "north"},
            {"order": 2, "kind": "melee", "damage": 1, "dir": "north"}
          ]
        }
      ],
      "deploy_zone": [{"x": 1, "y": 1}, {"x": 2, "y": 1}]
    }"#;

    fn water_kill_level() -> itb_core::Level {
        crate::legacy_water_kill_level()
    }

    fn water_kill_states() -> (GameState, GameState, Vec<String>) {
        let level = water_kill_level();
        let before = new_game(&level).expect("state builds");
        let request = ActRequest {
            unit_id: "mech_a".to_string(),
            move_to: Some(Coord::new(2, 1)),
            attack: Some(Coord::new(2, 2)),
            repair: false,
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
            false,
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

    #[test]
    fn format_action_supports_repair_and_preserves_legacy_output() {
        assert_eq!(
            format_action("mech_a", None, None, false),
            "mech_a (no move or attack)"
        );
        assert_eq!(
            format_action("mech_a", Some(Coord::new(2, 1)), None, false),
            "mech_a move to (2,1)"
        );
        assert_eq!(
            format_action(
                "mech_a",
                Some(Coord::new(2, 1)),
                Some(Coord::new(2, 2)),
                false
            ),
            "mech_a move to (2,1), attack (2,2)"
        );
        assert_eq!(
            format_action("mech_a", None, None, true),
            "mech_a repair"
        );
        assert_eq!(
            format_action("mech_a", Some(Coord::new(2, 1)), None, true),
            "mech_a move to (2,1), repair"
        );
    }

    #[test]
    fn act_text_supports_repair_and_preserves_legacy_prefix() {
        let (before, after, tags) = water_kill_states();
        let diff = compute_diff(&before, &after, &tags);
        let legacy = build_act_text(
            "mech_a",
            Some(Coord::new(2, 1)),
            Some(Coord::new(2, 2)),
            false,
            &diff,
            &after,
            5,
        );
        assert!(legacy.starts_with("ACT: mech_a move to (2,1), attack (2,2)"));
        assert!(legacy.contains("TAGS: WATER_KILL"));
        assert!(legacy.ends_with("[event_seq=5]"));
        let repair = build_act_text("mech_a", None, None, true, &diff, &after, 5);
        assert!(repair.starts_with("ACT: mech_a repair"));
        assert!(repair.ends_with("[event_seq=5]"));
    }

    #[test]
    fn undo_text_is_anchored() {
        let level = water_kill_level();
        let before = new_game(&level).expect("state builds");
        let request = ActRequest {
            unit_id: "mech_a".to_string(),
            move_to: Some(Coord::new(2, 1)),
            attack: None,
            repair: false,
        };
        let moved = apply_act(&before, &request).expect("move succeeds").state;
        let outcome = apply_undo_move(&moved, "mech_a").expect("undo succeeds");
        let diff = compute_diff(&moved, &outcome.state, &[]);
        let text = build_undo_text("mech_a", &diff, &outcome.state, 6);
        assert!(text.starts_with("UNDO: mech_a"));
        assert!(text.contains("TAGS: none"));
        assert!(text.contains("DISPLACEMENTS: mech_a (mech) (2,1)->(2,0)"));
        assert!(text.ends_with("[event_seq=6]"));
        assert!(!text.ends_with('\n'));
    }

    #[test]
    fn deploy_text_lists_placements_and_anchor() {
        let level = parse_level(DEPLOY_LEVEL_FOR_TEXT).expect("deploy level parses");
        let before = new_game(&level).expect("state builds");
        let mut placements = BTreeMap::new();
        placements.insert("mech_a".to_string(), Coord::new(1, 1));
        placements.insert("mech_b".to_string(), Coord::new(2, 1));
        let deploy = apply_deploy_with_opening(&before, &placements).expect("deploy succeeds");
        let outcome = deploy.outcome;
        let diff = compute_diff(&before, &outcome.state, &[]);
        let (_, step_diffs) = crate::build_opening_payload(&deploy.opening);
        let text = build_deploy_text(
            &placements,
            &diff,
            &outcome.state,
            &deploy.opening,
            &step_diffs,
            3,
        );
        assert!(text.starts_with("DEPLOY: mech_a -> (1,1), mech_b -> (2,1)"));
        assert!(text.contains("OPENING: bugs acted (1 resolved, 0 skipped); outcome PLAYING"));
        assert!(text.contains("OPENING_STEP: bug_1 resolved; no damage"));
        assert!(text.contains("TAGS: none"));
        assert!(text.contains("STATUS: PLAYING"));
        assert!(text.ends_with("[event_seq=3]"));
        assert!(!text.ends_with('\n'));
    }

    #[test]
    fn deploy_text_summarizes_opening_damage_and_skipped_steps() {
        let level = parse_level(OPENING_TEXT_LEVEL).expect("opening level parses");
        let before = new_game(&level).expect("state builds");
        let mut placements = BTreeMap::new();
        placements.insert("mech_a".to_string(), Coord::new(1, 1));
        placements.insert("mech_b".to_string(), Coord::new(2, 1));
        let deploy = apply_deploy_with_opening(&before, &placements).expect("deploy succeeds");
        let outcome = deploy.outcome;
        let diff = compute_diff(&before, &outcome.state, &[]);
        let (_, step_diffs) = crate::build_opening_payload(&deploy.opening);
        let text = build_deploy_text(
            &placements,
            &diff,
            &outcome.state,
            &deploy.opening,
            &step_diffs,
            4,
        );
        assert!(text.contains("OPENING: bugs acted (1 resolved, 1 skipped); outcome PLAYING"));
        assert!(text.contains(
            "OPENING_STEP: bug_biter resolved; DAMAGE: mech_a (mech) HP 3->2 (-1)"
        ));
        assert!(text.contains("OPENING_STEP: bug_frozen skipped (frozen)"));
        assert!(text.contains("DAMAGE: mech_a (mech) HP 3->2 (-1)"));
        assert!(text.ends_with("[event_seq=4]"));
        assert!(!text.ends_with('\n'));
    }

    #[test]
    fn diff_lines_include_new_changes_after_legacy_lines() {
        let level = water_kill_level();
        let before = new_game(&level).expect("state builds");
        let mut after = before.clone();
        after.terrain[2][0] = Terrain::Forest;
        let mech = after
            .units
            .iter_mut()
            .find(|unit| unit.id == "mech_a")
            .expect("mech_a present");
        mech.statuses.insert(UnitStatus::OnFire);
        after
            .tile_statuses
            .insert(Coord::new(2, 0), BTreeSet::from([TileStatus::Smoke]));
        let mut spawned = after
            .units
            .iter()
            .find(|unit| unit.id == "bug_1")
            .expect("bug_1 present")
            .clone();
        spawned.id = "spawn_a".to_string();
        spawned.intent = None;
        spawned.enemy_kind = Some(EnemyKind::Webber);
        after.units.push(spawned);
        let diff = compute_diff(&before, &after, &[]);
        let lines = format_diff_lines(&diff);
        assert_eq!(
            lines,
            vec![
                "TERRAIN_CHANGES: (2,0):plain->forest".to_string(),
                "UNIT_STATUS_CHANGES: mech_a:[]->[ON_FIRE]".to_string(),
                "TILE_STATUS_CHANGES: (2,0):[]->[SMOKE]".to_string(),
                "SPAWNED: spawn_a(enemy) at (2,2)".to_string(),
            ]
        );
        let text = build_act_text("mech_a", None, None, true, &diff, &after, 7);
        assert!(text.contains("\nTERRAIN_CHANGES: (2,0):plain->forest"));
        assert!(text.contains("\nUNIT_STATUS_CHANGES: mech_a:[]->[ON_FIRE]"));
        assert!(text.contains("\nTILE_STATUS_CHANGES: (2,0):[]->[SMOKE]"));
        assert!(text.contains("\nSPAWNED: spawn_a(enemy) at (2,2)"));
        assert!(text.ends_with("[event_seq=7]"));
    }

    #[test]
    fn legacy_diff_lines_do_not_gain_new_change_lines() {
        let (before, after, tags) = water_kill_states();
        let diff = compute_diff(&before, &after, &tags);
        let lines = format_diff_lines(&diff);
        assert_eq!(
            lines,
            vec![
                "DAMAGE: bug_1 (enemy) HP 3->0 (-3, KILLED)".to_string(),
                "DEATHS: bug_1 (enemy) at (2,2)".to_string(),
                "DISPLACEMENTS: mech_a (mech) (2,0)->(2,1)".to_string(),
                "BUILDING_THREATS: 1 -> 0 (ids: bug_1 -> none)".to_string(),
            ]
        );
        for prefix in [
            "TERRAIN_CHANGES",
            "UNIT_STATUS_CHANGES",
            "TILE_STATUS_CHANGES",
            "SPAWNED",
        ] {
            assert!(!lines.iter().any(|line| line.starts_with(prefix)));
        }
    }
}
