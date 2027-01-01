use crate::format::{format_compact_state, format_coords};
use crate::model::{
    AttackKind, BattlePhase, Coord, Direction, GameStatus, Intent, UnitStatus, UnitTrait,
};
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
        "- mech_b (Artillery, HP=1/2, Move=3) at (4,1) [READY]",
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
        "- mech_b (Artillery, HP=2, Move=3) at (5,5) [READY]",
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
        "- mech_b (Artillery, HP=2, Move=3) at (5,5) [READY]"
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
#[test]
fn format_compact_state_renders_phase_four_lines_and_unit_suffixes() {
    let mut bug_art = enemy(
        "bug_art",
        2,
        (4, 4),
        json!([
            {
                "order": 1,
                "kind": "artillery",
                "damage": 1,
                "dir": "west",
                "target": {"x": 1, "y": 0}
            },
            {
                "order": 2,
                "kind": "artillery",
                "damage": 1,
                "dir": "west",
                "target": {"x": 1, "y": 0}
            }
        ]),
    );
    bug_art["enemy_kind"] = json!("artillery_bug");
    bug_art["traits"] = json!(["Flying", "Armor"]);
    bug_art["statuses"] = json!(["Shield", "OnFire", "Acid"]);
    let mut level = level_value(
        ["WBMFRC", "H.....", ".B....", "......", "......", "......"],
        (0, 3),
        (5, 5),
        vec![bug_art],
        2,
        5,
    );
    level["building_hp"] = json!([{"pos": {"x": 1, "y": 0}, "hp": 2}]);
    level["tile_statuses"] = json!([
        {"pos": {"x": 5, "y": 3}, "statuses": ["Smoke", "Fire"]},
        {"pos": {"x": 4, "y": 3}, "statuses": ["Acid"]},
        {"pos": {"x": 2, "y": 2}, "statuses": ["Smoke"]}
    ]);
    level["spawn_schedule"] = json!([
        {"turn": 2, "pos": {"x": 4, "y": 5}, "enemy_kind": "spitter"},
        {"turn": 2, "pos": {"x": 0, "y": 4}}
    ]);
    level["hazards"] = json!([
        {
            "kind": "airstrike",
            "turn": 2,
            "targets": [{"x": 1, "y": 1}, {"x": 0, "y": 1}],
            "damage": 2
        },
        {"kind": "tidal_wave", "turn": 1, "axis": "column", "index": 2},
        {"kind": "tidal_wave", "turn": 1, "axis": "row", "index": 4},
        {
            "kind": "airstrike",
            "turn": 1,
            "targets": [{"x": 3, "y": 2}, {"x": 2, "y": 2}],
            "lethal": true
        }
    ]);
    let mut state = game_from_level(level);
    {
        let mech = find_unit_mut(&mut state, "mech_a");
        mech.acted = true;
        mech.submerged = true;
        mech.traits.insert(UnitTrait::Flying);
        mech.traits.insert(UnitTrait::Armor);
        mech.statuses.insert(UnitStatus::Shield);
        mech.statuses.insert(UnitStatus::Frozen);
        mech.statuses.insert(UnitStatus::OnFire);
        mech.statuses.insert(UnitStatus::Acid);
        mech.statuses.insert(UnitStatus::Webbed);
    }
    find_unit_mut(&mut state, "mech_b").moved = true;
    let expected = [
        "[TURN 1/2 | GRID_HP: 5/5 | STATUS: PLAYING]",
        "TERRAIN: Water=(0,0) | Mountain=(2,0) | Building=(1,0),(1,2) | Forest=(3,0) | Cracked=(4,0) | CrackedMountain=(5,0) | Chasm=(0,1)",
        "BUILDINGS_HP: (1,0)=2",
        "TILE STATUS: Smoke=(2,2),(5,3) | Fire=(5,3) | Acid=(4,3)",
        "ACTIVE BURROWS: (0,4), (4,5)",
        "HAZARD PREVIEW: turn 1 TidalWave[Column 2]; turn 1 TidalWave[Row 4]; turn 1 Airstrike[(2,2), (3,2)] Dmg=1 LETHAL; turn 2 Airstrike[(0,1), (1,1)] Dmg=2",
        "MECHS:",
        "- mech_a (Punch, HP=3, Move=3) at (0,3) [ACTED] [SUBMERGED] [Traits: Flying,Armor] [Status: SHIELD,FROZEN,ON_FIRE,ACID,WEBBED]",
        "- mech_b (Artillery, HP=2, Move=3) at (5,5) [MOVED]",
        "ENEMIES (resolve in order):",
        "1. bug_art (Artillery, HP=2, Dmg=1) at (4,4) EnemyKind=ArtilleryBug -> Intent: Artillery target (1,0) [THREAT: BUILDING!] [Traits: Flying,Armor] [Status: SHIELD,ON_FIRE,ACID]",
        "[event_seq=12]",
    ]
    .join("\n");
    assert_eq!(format_compact_state(&state, 12), expected);
}

#[test]
fn format_compact_state_renders_deploying_phase_and_marker_priority() {
    let mut bug = enemy(
        "bug_1",
        2,
        (5, 5),
        json!([intent(1, "melee", 1, "north")]),
    );
    bug["enemy_kind"] = json!("melee_bug");
    let mut level = level_value(
        empty_rows(),
        (2, 4),
        (4, 4),
        vec![bug],
        1,
        5,
    );
    level["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    let mut state = game_from_level(level);
    assert_eq!(state.phase, BattlePhase::Deploying);
    find_unit_mut(&mut state, "mech_a").acted = true;
    {
        let mech = find_unit_mut(&mut state, "mech_b");
        mech.hp = 0;
        mech.disabled = true;
    }
    let expected = [
        "[TURN 0/1 | GRID_HP: 5/5 | STATUS: PLAYING | PHASE: DEPLOYING]",
        "TERRAIN: none",
        "DEPLOY ZONE: (0,0), (1,0)",
        "MECHS:",
        "- mech_a (Punch, HP=3, Move=3) at (2,4) [DEPLOYING]",
        "- mech_b (Artillery, HP=0/2, Move=3) at (4,4) [DISABLED]",
        "ENEMIES (resolve in order):",
        "0. bug_1 (Melee, HP=2, Dmg=0) at (5,5) EnemyKind=MeleeBug -> Intent: none [SAFE]",
        "[event_seq=4]",
    ]
    .join("\n");
    assert_eq!(format_compact_state(&state, 4), expected);

    state.deploy_zone = Some(Vec::new());
    let text = format_compact_state(&state, 4);
    assert!(text.lines().any(|line| line == "DEPLOY ZONE: (none)"));
    state.deploy_zone = Some(vec![Coord::new(0, 0), Coord::new(1, 0)]);
    state.phase = BattlePhase::Combat;
    let text = format_compact_state(&state, 4);
    assert!(text.lines().all(|line| !line.starts_with("DEPLOY ZONE:")));
    assert!(text.starts_with("[TURN 0/1 | GRID_HP: 5/5 | STATUS: PLAYING]"));
}

#[test]
fn format_compact_state_describes_artillery_targets_and_labels() {
    let mut state = game(
        ["......", "......", "......", "....B.", "......", "......"],
        (1, 1),
        (5, 5),
        vec![enemy(
            "bug_art",
            2,
            (3, 3),
            json!([{
                "order": 1,
                "kind": "artillery",
                "damage": 1,
                "dir": "west",
                "target": {"x": 4, "y": 3}
            }]),
        )],
    );
    let make_intent = |target: Option<Coord>, push: bool| Intent {
        order: 1,
        kind: AttackKind::Artillery,
        damage: 1,
        dir: Direction::West,
        target,
        push,
        move_to: None,
        attack: true,
    };
    find_unit_mut(&mut state, "bug_art").intent =
        Some(make_intent(Some(Coord::new(4, 3)), false));
    let text = format_compact_state(&state, 1);
    assert!(text.contains("Intent: Artillery target (4,3) [THREAT: BUILDING!]"));

    find_unit_mut(&mut state, "bug_art").intent =
        Some(make_intent(Some(Coord::new(4, 3)), true));
    let text = format_compact_state(&state, 1);
    assert!(text.contains("Intent: Artillery target (4,3) (push) [THREAT: BUILDING!]"));

    find_unit_mut(&mut state, "bug_art").intent =
        Some(make_intent(Some(Coord::new(0, 0)), false));
    let text = format_compact_state(&state, 1);
    assert!(text.contains("Intent: Artillery target (0,0) [SAFE]"));

    find_unit_mut(&mut state, "bug_art").intent =
        Some(make_intent(Some(Coord::new(1, 1)), false));
    let text = format_compact_state(&state, 1);
    assert!(text.contains("Intent: Artillery target (1,1) [THREAT: MECH!]"));

    {
        let mech = find_unit_mut(&mut state, "mech_b");
        mech.hp = 0;
        mech.disabled = true;
    }
    find_unit_mut(&mut state, "bug_art").intent =
        Some(make_intent(Some(Coord::new(5, 5)), false));
    let text = format_compact_state(&state, 1);
    assert!(text.contains("Intent: Artillery target (5,5) [SAFE]"));

    find_unit_mut(&mut state, "bug_art").intent =
        Some(make_intent(Some(Coord::new(3, 3)), false));
    let text = format_compact_state(&state, 1);
    assert!(text.contains("Intent: Artillery target (3,3) [THREAT: FRIENDLY!]"));

    find_unit_mut(&mut state, "bug_art").intent = Some(make_intent(None, true));
    let text = format_compact_state(&state, 1);
    assert!(text.contains("Intent: Artillery (no target) [SAFE]"));
}

#[test]
fn format_compact_state_active_burrows_lists_coordinates_only() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (4, 4),
            json!([
                intent(1, "melee", 1, "north"),
                intent(1, "melee", 1, "north")
            ]),
        )],
        2,
        5,
    );
    level["spawn_schedule"] = json!([
        {"turn": 2, "pos": {"x": 4, "y": 5}, "enemy_kind": "spitter"},
        {"turn": 2, "pos": {"x": 0, "y": 4}},
        {"turn": 2, "pos": {"x": 2, "y": 3}, "enemy_kind": "webber"},
        {"turn": 2, "pos": {"x": 3, "y": 2}, "enemy_kind": "artillery_bug"}
    ]);
    let state = game_from_level(level);
    assert_eq!(state.active_spawns.len(), 4);
    let text = format_compact_state(&state, 1);
    let line = text
        .lines()
        .find(|line| line.starts_with("ACTIVE BURROWS:"))
        .expect("active burrows line");
    assert_eq!(line, "ACTIVE BURROWS: (3,2), (2,3), (0,4), (4,5)");
    for kind in ["MeleeBug", "Spitter", "ArtilleryBug", "Webber"] {
        assert!(!line.contains(kind));
        assert!(!text.contains(kind));
    }
}
