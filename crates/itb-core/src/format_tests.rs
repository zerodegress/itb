use crate::format::{format_compact_state, format_coords};
use crate::model::{Coord, GameStatus};
use crate::test_support::*;
use serde_json::json;

#[test]
fn format_coords_handles_empty_and_preserves_order() {
    assert_eq!(format_coords(&[]), "(none)");
    assert_eq!(
        format_coords(&[Coord::new(1, 2), Coord::new(0, 0)]),
        "(1,2), (0,0)"
    );
    assert_eq!(format_coords(&[Coord::new(5, 5)]), "(5,5)");
}

#[test]
fn format_compact_state_renders_full_layout_exactly() {
    let terrain = [
        "W...W.",
        "..M...",
        "...B..",
        ".W....",
        "......",
        "......",
    ];
    let mut state = game_full(
        terrain,
        (0, 1),
        (4, 1),
        vec![
            enemy("bug_1", 3, (0, 2), json!([intent(2, "melee", 1, "north")])),
            enemy("bug_2", 3, (4, 2), json!([intent(1, "projectile", 2, "west")])),
            enemy("bug_3", 4, (5, 5), json!([intent(3, "melee", 1, "east")])),
            enemy("bug_4", 1, (2, 4), json!([intent(4, "projectile", 1, "north")])),
            enemy("bug_5", 1, (5, 4), json!([intent(5, "projectile", 1, "south")])),
            enemy("bug_6", 2, (5, 1), json!([intent(6, "projectile", 3, "west")])),
        ],
        1,
        5,
    );
    find_unit_mut(&mut state, "mech_a").acted = true;
    find_unit_mut(&mut state, "mech_b").hp = 1;
    find_unit_mut(&mut state, "bug_2").hp = 2;
    state.grid_hp = 3;
    let expected = [
        "[TURN 1/1 | GRID_HP: 3/5 | STATUS: PLAYING]",
        "TERRAIN: Water=(0,0),(1,3),(4,0) | Mountain=(2,1) | Building=(3,2)",
        "MECHS:",
        "- mech_a (Punch, HP=3, Move=3) at (0,1) [ACTED]",
        "- mech_b (Artillery, HP=1/2, Move=2) at (4,1) [READY]",
        "ENEMIES (resolve in order):",
        "1. bug_2 (Projectile, HP=2/3, Dmg=2) at (4,2) -> Intent: West hitting Building(3,2) [THREAT: BUILDING!]",
        "2. bug_1 (Melee, HP=3, Dmg=1) at (0,2) -> Intent: North to (0,1) [THREAT: MECH!]",
        "3. bug_3 (Melee, HP=4, Dmg=1) at (5,5) -> Intent: East (off-board) [SAFE]",
        "4. bug_4 (Projectile, HP=1, Dmg=1) at (2,4) -> Intent: North blocked by Mountain(2,1) [SAFE]",
        "5. bug_5 (Projectile, HP=1, Dmg=1) at (5,4) -> Intent: South hitting bug_3 at (5,5) [THREAT: FRIENDLY!]",
        "6. bug_6 (Projectile, HP=2, Dmg=3) at (5,1) -> Intent: West hitting mech_b at (4,1) [THREAT: MECH!]",
        "[event_seq=42]",
    ]
    .join("\n");
    let rendered = format_compact_state(&state, 42);
    assert_eq!(rendered, expected);
    assert!(!rendered.ends_with('\n'));
    assert!(rendered.ends_with("[event_seq=42]"));
    assert_eq!(format_compact_state(&state, 42), rendered);
}

#[test]
fn format_compact_state_handles_empty_and_terminal_states() {
    let mut state = game(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (2, 2),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    state.units.clear();
    state.status = GameStatus::CircuitBroken;
    state.grid_hp = 0;
    state.turn = 2;
    state.max_turns = 3;
    let expected = [
        "[TURN 2/3 | GRID_HP: 0/5 | STATUS: CIRCUIT_BROKEN]",
        "TERRAIN: none",
        "MECHS:",
        "- none",
        "ENEMIES (resolve in order):",
        "- none",
        "[event_seq=0]",
    ]
    .join("\n");
    assert_eq!(format_compact_state(&state, 0), expected);
}

#[test]
fn format_compact_state_lists_enemy_without_intent_last() {
    let mut state = game(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![
            enemy("bug_1", 2, (0, 2), json!([intent(5, "melee", 1, "north")])),
            enemy("bug_2", 2, (1, 2), json!([intent(1, "melee", 1, "east")])),
        ],
    );
    find_unit_mut(&mut state, "bug_2").intent = None;
    let expected = [
        "[TURN 1/1 | GRID_HP: 5/5 | STATUS: PLAYING]",
        "TERRAIN: none",
        "MECHS:",
        "- mech_a (Punch, HP=3, Move=3) at (0,0) [READY]",
        "- mech_b (Artillery, HP=2, Move=2) at (5,5) [READY]",
        "ENEMIES (resolve in order):",
        "5. bug_1 (Melee, HP=2, Dmg=1) at (0,2) -> Intent: North to (0,1) [SAFE]",
        "0. bug_2 (Melee, HP=2, Dmg=0) at (1,2) -> Intent: none [SAFE]",
        "[event_seq=7]",
    ]
    .join("\n");
    assert_eq!(format_compact_state(&state, 7), expected);
}

#[test]
fn format_compact_state_omits_absent_terrain_categories() {
    let state = game(
        ["......", ".B....", "......", "......", "......", "......"],
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (4, 4),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let text = format_compact_state(&state, 9);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "[TURN 1/1 | GRID_HP: 5/5 | STATUS: PLAYING]");
    assert_eq!(lines[1], "TERRAIN: Building=(1,1)");
    assert!(text.ends_with("[event_seq=9]"));
}

#[test]
fn format_compact_state_renders_each_terminal_status() {
    let mut state = game(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (2, 2),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    for (status, label) in [
        (GameStatus::Win, "WIN"),
        (GameStatus::Lose, "LOSE"),
        (GameStatus::CircuitBroken, "CIRCUIT_BROKEN"),
        (GameStatus::Playing, "PLAYING"),
    ] {
        state.status = status;
        let text = format_compact_state(&state, 1);
        assert!(text.starts_with(&format!(
            "[TURN 1/1 | GRID_HP: 5/5 | STATUS: {label}]"
        )));
        assert!(text.ends_with("[event_seq=1]"));
    }
}

#[test]
fn format_compact_state_marks_moved_only_and_acted_mechs() {
    let mut state = game(
        empty_rows(),
        (2, 2),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (0, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    find_unit_mut(&mut state, "mech_a").moved = true;
    let text = format_compact_state(&state, 3);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "[TURN 1/1 | GRID_HP: 5/5 | STATUS: PLAYING]");
    assert_eq!(
        lines[3],
        "- mech_a (Punch, HP=3, Move=3) at (2,2) [MOVED]"
    );
    assert_eq!(
        lines[4],
        "- mech_b (Artillery, HP=2, Move=2) at (5,5) [READY]"
    );
    assert!(text.ends_with("[event_seq=3]"));
    find_unit_mut(&mut state, "mech_a").acted = true;
    let text = format_compact_state(&state, 3);
    assert!(text.contains("- mech_a (Punch, HP=3, Move=3) at (2,2) [ACTED]"));
}

#[test]
fn format_compact_state_uses_effective_weapon_names_for_custom_mechs() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (4, 4),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    level["mechs"] = json!([
        {"id": "tank_c", "pos": {"x": 0, "y": 0}},
        {"id": "puncher", "pos": {"x": 3, "y": 3}, "weapon": "laser"}
    ]);
    let state = game_from_level(level);
    let text = format_compact_state(&state, 5);
    assert!(text.contains("- puncher (Laser, HP=3, Move=3) at (3,3) [READY]"));
    assert!(text.contains("- tank_c (Cannon, HP=3, Move=3) at (0,0) [READY]"));
    assert!(text.find("puncher").unwrap() < text.find("tank_c").unwrap());
    assert!(text.ends_with("[event_seq=5]"));
}
