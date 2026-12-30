use crate::engine::{attackable_tiles, building_threat_count, building_threat_ids, reachable_tiles};
use crate::model::{
    AttackKind, BattlePhase, Coord, CoreError, Direction, GameState, GameStatus, Intent, Tag,
    UnitStatus,
};
use crate::test_support::*;
use serde_json::json;
use std::collections::BTreeSet;

#[test]
fn reachable_tiles_blocked_by_terrain_units_and_bounds() {
    let terrain = ["......", "..B...", ".M....", "..W...", "......", "......"];
    let state = game(
        terrain,
        (2, 2),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (3, 2),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    assert_eq!(reachable_tiles(&state, "mech_a").unwrap(), Vec::<Coord>::new());
    let before = state.clone();
    let unreachable = act(&state, "mech_a", Some(Coord::new(2, 0)), None).unwrap_err();
    assert_eq!(
        unreachable.to_string(),
        "(2,0) is unreachable for mech_a. Valid reachable tiles: (none)"
    );
    let occupied = act(&state, "mech_a", Some(Coord::new(3, 2)), None).unwrap_err();
    assert!(occupied.to_string().contains("occupied by bug_1"));
    assert!(occupied.to_string().ends_with(" Valid reachable tiles: (none)"));
    let mountain = act(&state, "mech_a", Some(Coord::new(1, 2)), None).unwrap_err();
    assert!(mountain.to_string().contains("impassable terrain M"));
    let building = act(&state, "mech_a", Some(Coord::new(2, 1)), None).unwrap_err();
    assert!(building.to_string().contains("impassable terrain B"));
    let water = act(&state, "mech_a", Some(Coord::new(2, 3)), None).unwrap_err();
    assert!(water.to_string().contains("impassable terrain W"));
    let outside = act(&state, "mech_a", Some(Coord::new(6, 2)), None).unwrap_err();
    assert!(outside.to_string().contains("outside the board"));
    assert!(outside.to_string().ends_with(" Valid reachable tiles: (none)"));
    assert_eq!(state, before);
}

#[test]
fn friendly_mech_is_traversable_but_not_a_destination() {
    let state = game(
        empty_rows(),
        (0, 0),
        (1, 0),
        vec![enemy(
            "bug_1",
            3,
            (5, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let expected_a = vec![
        Coord::new(0, 1),
        Coord::new(0, 2),
        Coord::new(0, 3),
        Coord::new(1, 1),
        Coord::new(1, 2),
        Coord::new(2, 0),
        Coord::new(2, 1),
        Coord::new(3, 0),
    ];
    assert_eq!(reachable_tiles(&state, "mech_a").unwrap(), expected_a);
    assert!(!expected_a.contains(&Coord::new(1, 0)));
    let expected_b = vec![
        Coord::new(0, 1),
        Coord::new(1, 1),
        Coord::new(1, 2),
        Coord::new(2, 0),
        Coord::new(2, 1),
        Coord::new(3, 0),
    ];
    assert_eq!(reachable_tiles(&state, "mech_b").unwrap(), expected_b);
    let err = act(&state, "mech_a", Some(Coord::new(1, 0)), None).unwrap_err();
    assert!(err.to_string().contains("occupied by mech_b"));
    assert!(err.to_string().ends_with(
        " Valid reachable tiles: (0,1), (0,2), (0,3), (1,1), (1,2), (2,0), (2,1), (3,0)"
    ));
    let moved = act_ok(&state, "mech_b", Some(Coord::new(0, 1)), None).state;
    assert_eq!(find_unit(&moved, "mech_b").pos, Coord::new(0, 1));
}

#[test]
fn reachable_and_attackable_ignore_acted_flag() {
    let mut state = game(
        empty_rows(),
        (2, 2),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (0, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let before_reach = reachable_tiles(&state, "mech_a").unwrap();
    let before_attack = attackable_tiles(&state, "mech_a").unwrap();
    find_unit_mut(&mut state, "mech_a").acted = true;
    assert_eq!(reachable_tiles(&state, "mech_a").unwrap(), before_reach);
    assert_eq!(attackable_tiles(&state, "mech_a").unwrap(), before_attack);
}

#[test]
fn move_errors_report_reachable_tiles_and_categories() {
    let terrain = ["......", "......", "MMMMMM", "MMMMMM", "MMMMMM", "MMMMMM"];
    let state = game(
        terrain,
        (0, 0),
        (4, 0),
        vec![enemy(
            "bug_1",
            3,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    assert_eq!(
        reachable_tiles(&state, "mech_a").unwrap(),
        vec![
            Coord::new(0, 1),
            Coord::new(1, 0),
            Coord::new(1, 1),
            Coord::new(2, 0),
            Coord::new(2, 1),
            Coord::new(3, 0),
        ]
    );
    let suffix = " Valid reachable tiles: (0,1), (1,0), (1,1), (2,0), (2,1), (3,0)";
    let before = state.clone();
    let out_of_range = act(&state, "mech_a", Some(Coord::new(4, 1)), None).unwrap_err();
    assert_eq!(
        out_of_range.to_string(),
        format!("(4,1) is out of move range for mech_a (max 3).{suffix}")
    );
    let outside = act(&state, "mech_a", Some(Coord::new(6, 0)), None).unwrap_err();
    assert_eq!(
        outside.to_string(),
        format!("(6,0) is outside the board for mech_a.{suffix}")
    );
    let mountain = act(&state, "mech_a", Some(Coord::new(0, 2)), None).unwrap_err();
    assert!(mountain.to_string().contains("not a valid landing tile"));
    assert!(mountain.to_string().contains("impassable terrain M"));
    assert!(mountain.to_string().ends_with(suffix));
    let occupied = act(&state, "mech_a", Some(Coord::new(4, 0)), None).unwrap_err();
    assert!(occupied.to_string().contains("occupied by mech_b"));
    assert!(occupied.to_string().ends_with(suffix));
    let origin = act(&state, "mech_a", Some(Coord::new(0, 0)), None).unwrap_err();
    assert!(origin.to_string().contains("occupied by mech_a"));
    assert!(origin.to_string().ends_with(suffix));
    let enemy_tile = act(&state, "mech_a", Some(Coord::new(5, 0)), None).unwrap_err();
    assert!(enemy_tile.to_string().contains("occupied by bug_1"));
    assert_eq!(state, before);
}

#[test]
fn attack_errors_report_attackable_tiles_after_move() {
    let terrain = ["......", "......", "MMMMMM", "MMMMMM", "MMMMMM", "MMMMMM"];
    let state = game(
        terrain,
        (0, 0),
        (4, 0),
        vec![enemy(
            "bug_1",
            3,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let before = state.clone();
    let err = act(&state, "mech_a", None, Some(Coord::new(2, 0))).unwrap_err();
    assert!(err.to_string().contains("not a valid attack tile for mech_a (Punch)"));
    assert!(err.to_string().ends_with(" Valid attack tiles: (0,1), (1,0)"));
    let moved_err = act(&state, "mech_a", Some(Coord::new(2, 0)), Some(Coord::new(0, 0))).unwrap_err();
    assert!(moved_err.to_string().contains("not a valid attack tile for mech_a (Punch)"));
    assert!(moved_err.to_string().ends_with(" Valid attack tiles: (1,0), (2,1), (3,0)"));
    assert_eq!(state, before);
    assert!(!find_unit(&state, "mech_a").acted);
}

#[test]
fn act_rejects_terminal_unknown_non_mech_already_acted_and_empty() {
    let mut state = game(
        empty_rows(),
        (1, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (0, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    assert!(matches!(
        act(&state, "mech_a", None, None),
        Err(CoreError::EmptyAction(_))
    ));
    assert!(matches!(
        act(&state, "ghost", None, Some(Coord::new(1, 0))),
        Err(CoreError::UnknownUnit(_))
    ));
    assert!(matches!(
        act(&state, "bug_1", None, Some(Coord::new(0, 1))),
        Err(CoreError::NotAMech(_))
    ));
    let acted = act_ok(&state, "mech_a", None, Some(Coord::new(1, 0))).state;
    assert!(find_unit(&acted, "mech_a").acted);
    assert!(matches!(
        act(&acted, "mech_a", Some(Coord::new(1, 2)), None),
        Err(CoreError::AlreadyActed(_))
    ));
    state.status = GameStatus::Win;
    let err = act(&state, "ghost", None, Some(Coord::new(1, 0))).unwrap_err();
    assert!(matches!(err, CoreError::GameOver(GameStatus::Win)));
    assert!(matches!(
        crate::engine::apply_end(&state),
        Err(CoreError::GameOver(GameStatus::Win))
    ));
}

#[test]
fn attackable_tiles_geometry_sorting_and_errors() {
    let mut state = game(
        empty_rows(),
        (0, 5),
        (2, 0),
        vec![enemy(
            "bug_1",
            3,
            (5, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    assert_eq!(
        attackable_tiles(&state, "mech_a").unwrap(),
        vec![Coord::new(0, 4), Coord::new(1, 5)]
    );
    let expected_b = vec![
        Coord::new(0, 0),
        Coord::new(2, 2),
        Coord::new(2, 3),
        Coord::new(2, 4),
        Coord::new(4, 0),
        Coord::new(5, 0),
    ];
    assert_eq!(attackable_tiles(&state, "mech_b").unwrap(), expected_b);
    find_unit_mut(&mut state, "mech_b").acted = true;
    assert_eq!(attackable_tiles(&state, "mech_b").unwrap(), expected_b);
    assert!(matches!(
        attackable_tiles(&state, "bug_1"),
        Err(CoreError::NotAMech(_))
    ));
    assert!(matches!(
        attackable_tiles(&state, "ghost"),
        Err(CoreError::UnknownUnit(_))
    ));
    assert!(matches!(
        reachable_tiles(&state, "bug_1"),
        Err(CoreError::NotAMech(_))
    ));
}

#[test]
fn punch_push_into_edge_mountain_building_and_unit() {
    let edge_state = game(
        empty_rows(),
        (1, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (0, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let edge = act_ok(&edge_state, "mech_a", None, Some(Coord::new(0, 1)));
    let bug = find_unit(&edge.state, "bug_1");
    assert_eq!(bug.hp, 1);
    assert_eq!(bug.pos, Coord::new(0, 1));
    assert!(edge.state.tags.is_empty());
    assert!(edge.new_tags.is_empty());
    assert!(edge.state.displaced_by.is_empty());
    assert!(!edge.state.tags.contains(&Tag::WaterKill));

    let mountain_state = game(
        ["......", "M.....", "......", "......", "......", "......"],
        (2, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            4,
            (1, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let mountain = act_ok(&mountain_state, "mech_a", None, Some(Coord::new(1, 1)));
    let bug = find_unit(&mountain.state, "bug_1");
    assert_eq!(bug.hp, 1);
    assert_eq!(bug.pos, Coord::new(1, 1));
    assert_eq!(mountain.state.grid_hp, 5);
    assert!(mountain.state.tags.is_empty());
    assert!(mountain.new_tags.is_empty());
    assert!(mountain.state.displaced_by.is_empty());

    let building_state = game(
        ["......", "B.....", "......", "......", "......", "......"],
        (2, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            4,
            (1, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let building = act_ok(&building_state, "mech_a", None, Some(Coord::new(1, 1)));
    let bug = find_unit(&building.state, "bug_1");
    assert_eq!(bug.hp, 1);
    assert_eq!(bug.pos, Coord::new(1, 1));
    assert_eq!(building.state.grid_hp, 4);
    assert!(building.state.tags.is_empty());
    assert!(building.new_tags.is_empty());
    assert!(building.state.displaced_by.is_empty());

    let unit_state = game(
        empty_rows(),
        (2, 1),
        (5, 5),
        vec![
            enemy("bug_1", 4, (1, 1), json!([intent(1, "melee", 1, "north")])),
            enemy("bug_2", 2, (0, 1), json!([intent(2, "melee", 1, "north")])),
        ],
    );
    let unit = act_ok(&unit_state, "mech_a", None, Some(Coord::new(1, 1)));
    let bug_1 = find_unit(&unit.state, "bug_1");
    let bug_2 = find_unit(&unit.state, "bug_2");
    assert_eq!((bug_1.hp, bug_1.pos), (1, Coord::new(1, 1)));
    assert_eq!((bug_2.hp, bug_2.pos), (1, Coord::new(0, 1)));
    assert_eq!(unit.state.grid_hp, 5);
    assert!(unit.state.tags.is_empty());
    assert!(unit.new_tags.is_empty());
    assert!(unit.state.displaced_by.is_empty());
}

#[test]
fn push_into_water_kills_enemy_immediately() {
    let terrain = ["......", "W.....", "......", "......", "......", "......"];
    let state = game(
        terrain,
        (2, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (1, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let before = state.clone();
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert_eq!(outcome.new_tags, vec![Tag::WaterKill]);
    assert_eq!(outcome.state.tags, BTreeSet::from([Tag::WaterKill]));
    assert!(!has_unit(&outcome.state, "bug_1"));
    assert!(outcome.state.displaced_by.is_empty());
    assert_eq!(outcome.state.grid_hp, 5);
    assert!(find_unit(&outcome.state, "mech_a").acted);
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert_eq!(state, before);
}

#[test]
fn push_target_killed_by_direct_damage_is_not_pushed() {
    let terrain = ["......", "W.....", "......", "......", "......", "......"];
    let state = game(
        terrain,
        (2, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (1, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert!(!has_unit(&outcome.state, "bug_1"));
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert!(outcome.state.displaced_by.is_empty());
    assert_eq!(outcome.state.grid_hp, 5);
}

#[test]
fn surviving_enemy_is_pushed_to_plain_and_recorded_as_displaced() {
    let state = game(
        empty_rows(),
        (2, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            5,
            (1, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    let bug = find_unit(&outcome.state, "bug_1");
    assert_eq!(bug.hp, 3);
    assert_eq!(bug.pos, Coord::new(0, 1));
    assert_eq!(outcome.state.displaced_by.len(), 1);
    assert!(outcome
        .state
        .displaced_by
        .get("bug_1")
        .map(|displacers| displacers.contains("mech_a"))
        .unwrap_or(false));
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert!(!outcome.state.tags.contains(&Tag::ChainCombo));
    assert!(!outcome.state.tags.contains(&Tag::WaterKill));
}

#[test]
fn friendly_mech_pushed_into_water_dies_without_water_kill() {
    let terrain = ["......", "......", "....W.", "......", "......", "......"];
    let state = game(
        terrain,
        (3, 2),
        (0, 2),
        vec![enemy(
            "bug_1",
            3,
            (5, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = act_ok(&state, "mech_b", None, Some(Coord::new(2, 2)));
    assert!(!has_unit(&outcome.state, "mech_a"));
    assert!(has_unit(&outcome.state, "mech_b"));
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert_eq!(outcome.state.grid_hp, 5);
    assert!(outcome.state.displaced_by.is_empty());
}

#[test]
fn shockwave_four_way_pushes_neighbors_outward() {
    let state = game(
        empty_rows(),
        (0, 5),
        (5, 2),
        vec![
            enemy("bug_n", 3, (2, 1), json!([intent(1, "melee", 1, "north")])),
            enemy("bug_e", 3, (3, 2), json!([intent(2, "melee", 1, "north")])),
            enemy("bug_s", 3, (2, 3), json!([intent(3, "melee", 1, "north")])),
            enemy("bug_w", 3, (1, 2), json!([intent(4, "melee", 1, "north")])),
        ],
    );
    let outcome = act_ok(&state, "mech_b", None, Some(Coord::new(2, 2)));
    let expected = [
        ("bug_n", Coord::new(2, 0)),
        ("bug_e", Coord::new(4, 2)),
        ("bug_s", Coord::new(2, 4)),
        ("bug_w", Coord::new(0, 2)),
    ];
    for (id, pos) in expected {
        let unit = find_unit(&outcome.state, id);
        assert_eq!(unit.pos, pos);
        assert_eq!(unit.hp, 3);
        assert!(outcome
            .state
            .displaced_by
            .get(id)
            .map(|displacers| displacers.contains("mech_b"))
            .unwrap_or(false));
    }
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert_eq!(outcome.state.grid_hp, 5);
    assert!(find_unit(&outcome.state, "mech_b").acted);
}

#[test]
fn shockwave_snapshots_neighbors_after_direct_hit() {
    let state = game(
        empty_rows(),
        (0, 5),
        (5, 2),
        vec![
            enemy("bug_center", 1, (2, 2), json!([intent(1, "melee", 1, "north")])),
            enemy("bug_n", 2, (2, 1), json!([intent(2, "melee", 1, "north")])),
        ],
    );
    let outcome = act_ok(&state, "mech_b", None, Some(Coord::new(2, 2)));
    assert!(!has_unit(&outcome.state, "bug_center"));
    let bug_n = find_unit(&outcome.state, "bug_n");
    assert_eq!(bug_n.pos, Coord::new(2, 0));
    assert_eq!(bug_n.hp, 2);
    assert!(outcome.new_tags.is_empty());
}

#[test]
fn shockwave_direct_hit_center_takes_one_and_stays() {
    let state = game(
        empty_rows(),
        (0, 5),
        (5, 2),
        vec![enemy(
            "bug_center",
            3,
            (2, 2),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = act_ok(&state, "mech_b", None, Some(Coord::new(2, 2)));
    let bug = find_unit(&outcome.state, "bug_center");
    assert_eq!(bug.hp, 2);
    assert_eq!(bug.pos, Coord::new(2, 2));
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert!(outcome.state.displaced_by.is_empty());
}

#[test]
fn shockwave_push_into_occupied_tile_damages_both_without_moving() {
    let state = game(
        empty_rows(),
        (0, 5),
        (5, 2),
        vec![
            enemy("bug_a", 3, (2, 1), json!([intent(1, "melee", 1, "north")])),
            enemy("bug_b", 3, (2, 0), json!([intent(2, "melee", 1, "north")])),
        ],
    );
    let outcome = act_ok(&state, "mech_b", None, Some(Coord::new(2, 2)));
    let bug_a = find_unit(&outcome.state, "bug_a");
    let bug_b = find_unit(&outcome.state, "bug_b");
    assert_eq!((bug_a.hp, bug_a.pos), (2, Coord::new(2, 1)));
    assert_eq!((bug_b.hp, bug_b.pos), (2, Coord::new(2, 0)));
    assert!(outcome.state.displaced_by.is_empty());
    assert!(outcome.state.tags.is_empty());
}

#[test]
fn artillery_direct_hit_on_building_reduces_grid_hp() {
    let terrain = ["......", "......", "..B...", "......", "......", "......"];
    let state = game(
        terrain,
        (0, 5),
        (5, 2),
        vec![enemy(
            "bug_1",
            3,
            (0, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = act_ok(&state, "mech_b", None, Some(Coord::new(2, 2)));
    assert_eq!(outcome.state.grid_hp, 4);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
}

#[test]
fn punch_on_building_reduces_grid_hp_and_clamps_at_zero() {
    let terrain = ["......", ".B....", "......", "......", "......", "......"];
    let mut state = game(
        terrain,
        (0, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (4, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    state.grid_hp = 1;
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert_eq!(outcome.state.grid_hp, 0);
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    let mut zero = state.clone();
    zero.grid_hp = 0;
    let outcome = act_ok(&zero, "mech_a", None, Some(Coord::new(1, 1)));
    assert_eq!(outcome.state.grid_hp, 0);
    assert_eq!(outcome.state.status, GameStatus::Playing);
}

#[test]
fn mech_on_mech_damage_does_not_tag_friendly_fire() {
    let state = game(
        empty_rows(),
        (2, 1),
        (1, 1),
        vec![enemy(
            "bug_1",
            3,
            (5, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert!(!has_unit(&outcome.state, "mech_b"));
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert_eq!(outcome.state.grid_hp, 5);
    assert_eq!(outcome.state.status, GameStatus::Playing);
}

#[test]
fn building_threat_ids_sorts_by_intent_order_and_handles_projectiles() {
    let terrain = ["B...MB", "......", "......", "......", "......", "......"];
    let state = game(
        terrain,
        (2, 2),
        (4, 4),
        vec![
            enemy("bug_safe", 2, (3, 3), json!([intent(6, "melee", 1, "north")])),
            enemy("bug_blocked", 2, (5, 3), json!([intent(4, "projectile", 1, "north")])),
            enemy("bug_melee", 2, (0, 1), json!([intent(3, "melee", 1, "north")])),
            enemy("bug_proj", 2, (3, 0), json!([intent(1, "projectile", 1, "west")])),
            enemy("bug_exposed", 2, (5, 1), json!([intent(2, "melee", 1, "north")])),
        ],
    );
    assert_eq!(
        building_threat_ids(&state),
        vec![
            "bug_proj".to_string(),
            "bug_exposed".to_string(),
            "bug_melee".to_string(),
        ]
    );
    assert_eq!(building_threat_count(&state), 3);
}

#[test]
fn multi_save_when_two_threats_removed_by_shockwave() {
    let terrain = [
        "......",
        ".B....",
        "......",
        ".B....",
        "......",
        "......",
    ];
    let state = game(
        terrain,
        (0, 5),
        (5, 2),
        vec![
            enemy("bug_n", 3, (2, 1), json!([intent(1, "melee", 1, "west")])),
            enemy("bug_s", 3, (2, 3), json!([intent(2, "melee", 1, "west")])),
        ],
    );
    assert_eq!(building_threat_count(&state), 2);
    assert_eq!(
        building_threat_ids(&state),
        vec!["bug_n".to_string(), "bug_s".to_string()]
    );
    let outcome = act_ok(&state, "mech_b", None, Some(Coord::new(2, 2)));
    assert_eq!(building_threat_count(&outcome.state), 0);
    assert!(building_threat_ids(&outcome.state).is_empty());
    assert_eq!(outcome.new_tags, vec![Tag::MultiSave]);
    assert_eq!(outcome.state.tags, BTreeSet::from([Tag::MultiSave]));
    assert_eq!(find_unit(&outcome.state, "bug_n").pos, Coord::new(2, 0));
    assert_eq!(find_unit(&outcome.state, "bug_s").pos, Coord::new(2, 4));
}

#[test]
fn multi_save_not_triggered_by_single_threat_removed() {
    let terrain = [
        "......",
        ".B....",
        "......",
        ".B....",
        ".B....",
        "......",
    ];
    let state = game(
        terrain,
        (0, 5),
        (5, 2),
        vec![
            enemy("bug_n", 3, (2, 1), json!([intent(1, "melee", 1, "west")])),
            enemy("bug_s", 3, (2, 3), json!([intent(2, "melee", 1, "west")])),
        ],
    );
    assert_eq!(building_threat_count(&state), 2);
    let outcome = act_ok(&state, "mech_b", None, Some(Coord::new(2, 2)));
    assert_eq!(building_threat_count(&outcome.state), 1);
    assert_eq!(building_threat_ids(&outcome.state), vec!["bug_s".to_string()]);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert!(!outcome.state.tags.contains(&Tag::MultiSave));
}

#[test]
fn multi_save_not_triggered_by_unrelated_move() {
    let terrain = [
        "......",
        ".B....",
        "......",
        ".B....",
        "......",
        "......",
    ];
    let state = game(
        terrain,
        (0, 5),
        (5, 2),
        vec![
            enemy("bug_n", 3, (2, 1), json!([intent(1, "melee", 1, "west")])),
            enemy("bug_s", 3, (2, 3), json!([intent(2, "melee", 1, "west")])),
        ],
    );
    assert_eq!(building_threat_count(&state), 2);
    let outcome = act_ok(&state, "mech_a", Some(Coord::new(1, 5)), None);
    assert_eq!(building_threat_count(&outcome.state), 2);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert!(!outcome.state.tags.contains(&Tag::MultiSave));
}

#[test]
fn enemy_blocks_movement_paths() {
    let state = game(
        empty_rows(),
        (2, 2),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (3, 2),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let expected = vec![
        Coord::new(0, 1),
        Coord::new(0, 2),
        Coord::new(0, 3),
        Coord::new(1, 0),
        Coord::new(1, 1),
        Coord::new(1, 2),
        Coord::new(1, 3),
        Coord::new(1, 4),
        Coord::new(2, 0),
        Coord::new(2, 1),
        Coord::new(2, 3),
        Coord::new(2, 4),
        Coord::new(2, 5),
        Coord::new(3, 0),
        Coord::new(3, 1),
        Coord::new(3, 3),
        Coord::new(3, 4),
        Coord::new(4, 1),
        Coord::new(4, 3),
    ];
    let reachable = reachable_tiles(&state, "mech_a").unwrap();
    assert_eq!(reachable, expected);
    assert!(!reachable.contains(&Coord::new(3, 2)));
    assert!(!reachable.contains(&Coord::new(4, 2)));
    assert!(!reachable.contains(&Coord::new(5, 2)));
}

#[test]
fn mountain_and_building_block_movement_paths() {
    let terrain = [
        "......",
        ".MMMMM",
        ".B....",
        ".W....",
        "MMMMMM",
        "MMMMMM",
    ];
    let state = game(
        terrain,
        (0, 0),
        (4, 0),
        vec![enemy(
            "bug_1",
            3,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let expected = vec![
        Coord::new(0, 1),
        Coord::new(0, 2),
        Coord::new(0, 3),
        Coord::new(1, 0),
        Coord::new(2, 0),
        Coord::new(3, 0),
    ];
    assert_eq!(reachable_tiles(&state, "mech_a").unwrap(), expected);
    let err = act(&state, "mech_a", Some(Coord::new(1, 2)), None).unwrap_err();
    assert!(err.to_string().contains("impassable terrain B"));
    assert!(err
        .to_string()
        .ends_with(" Valid reachable tiles: (0,1), (0,2), (0,3), (1,0), (2,0), (3,0)"));
}

#[test]
fn tags_are_cumulative_and_already_present_tags_are_not_new() {
    let mut state = game(
        ["......", "W.....", "......", "......", "......", "......"],
        (2, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (1, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    state.tags.insert(Tag::WaterKill);
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert!(!has_unit(&outcome.state, "bug_1"));
    assert!(outcome.new_tags.is_empty());
    assert_eq!(outcome.state.tags, BTreeSet::from([Tag::WaterKill]));
}

#[test]
fn game_state_round_trips_through_json() {
    let state = game(
        ["......", "W.....", "......", "......", "......", "......"],
        (2, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (1, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let text = serde_json::to_string(&state).expect("state serializes");
    let parsed: GameState = serde_json::from_str(&text).expect("state deserializes");
    assert_eq!(parsed, state);
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    let round_tripped: GameState =
        serde_json::from_str(&serde_json::to_string(&outcome.state).unwrap()).unwrap();
    assert_eq!(round_tripped, outcome.state);
}

fn harmless_state() -> GameState {
    game(
        empty_rows(),
        (2, 2),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (0, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    )
}

fn deploy_state() -> GameState {
    let mut level = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    level["deploy_zone"] = json!([
        {"x": 0, "y": 0},
        {"x": 1, "y": 0},
        {"x": 2, "y": 0}
    ]);
    game_from_level(level)
}

#[test]
fn move_only_marks_moved_without_acting_and_allows_later_attack() {
    let state = harmless_state();
    let moved = act_ok(&state, "mech_a", Some(Coord::new(3, 2)), None);
    let unit = find_unit(&moved.state, "mech_a");
    assert!(unit.moved);
    assert!(!unit.acted);
    assert_eq!(unit.pos, Coord::new(3, 2));
    assert_eq!(unit.move_origin, Some(Coord::new(2, 2)));
    assert!(moved.new_tags.is_empty());
    let err = act(&moved.state, "mech_a", Some(Coord::new(4, 2)), None).unwrap_err();
    assert!(matches!(err, CoreError::AlreadyMoved(_)));
    assert!(err.to_string().contains("already moved"));
    let attacked = act_ok(&moved.state, "mech_a", None, Some(Coord::new(4, 2)));
    let unit = find_unit(&attacked.state, "mech_a");
    assert!(unit.moved);
    assert!(unit.acted);
    assert_eq!(unit.move_origin, Some(Coord::new(2, 2)));
    assert!(matches!(
        act(&attacked.state, "mech_a", None, Some(Coord::new(4, 2))),
        Err(CoreError::AlreadyActed(_))
    ));
    assert!(matches!(
        act(&attacked.state, "mech_a", Some(Coord::new(4, 2)), None),
        Err(CoreError::AlreadyActed(_))
    ));
    assert_eq!(state, harmless_state());
}

#[test]
fn attack_only_and_simultaneous_move_attack_track_action_fields() {
    let state = harmless_state();
    let attacked = act_ok(&state, "mech_a", None, Some(Coord::new(2, 1)));
    let unit = find_unit(&attacked.state, "mech_a");
    assert!(!unit.moved);
    assert!(unit.acted);
    assert_eq!(unit.move_origin, None);
    assert_eq!(unit.pos, Coord::new(2, 2));
    let combined = act_ok(
        &state,
        "mech_a",
        Some(Coord::new(3, 2)),
        Some(Coord::new(4, 2)),
    );
    let unit = find_unit(&combined.state, "mech_a");
    assert!(unit.moved);
    assert!(unit.acted);
    assert_eq!(unit.pos, Coord::new(3, 2));
    assert_eq!(unit.move_origin, Some(Coord::new(2, 2)));
    let repaired_move = act_full(
        &state,
        "mech_a",
        Some(Coord::new(3, 2)),
        None,
        true,
    )
    .expect("move and repair should succeed");
    let unit = find_unit(&repaired_move.state, "mech_a");
    assert!(unit.moved);
    assert!(unit.acted);
    assert_eq!(unit.move_origin, Some(Coord::new(2, 2)));
}

#[test]
fn repair_heals_caps_and_clears_damage_statuses() {
    let mut state = harmless_state();
    {
        let unit = find_unit_mut(&mut state, "mech_a");
        unit.hp = 1;
        unit.statuses.insert(UnitStatus::OnFire);
        unit.statuses.insert(UnitStatus::Acid);
        unit.statuses.insert(UnitStatus::Frozen);
        unit.statuses.insert(UnitStatus::Shield);
        unit.statuses.insert(UnitStatus::Webbed);
    }
    let outcome = act_full(&state, "mech_a", None, None, true).expect("repair succeeds");
    let unit = find_unit(&outcome.state, "mech_a");
    assert_eq!(unit.hp, 2);
    assert!(unit.acted);
    assert!(!unit.moved);
    assert!(!unit.statuses.contains(&UnitStatus::OnFire));
    assert!(!unit.statuses.contains(&UnitStatus::Acid));
    assert!(!unit.statuses.contains(&UnitStatus::Frozen));
    assert!(unit.statuses.contains(&UnitStatus::Shield));
    assert!(unit.statuses.contains(&UnitStatus::Webbed));
    assert!(outcome.new_tags.is_empty());

    let mut full = harmless_state();
    find_unit_mut(&mut full, "mech_a").statuses.insert(UnitStatus::OnFire);
    let healed = act_full(&full, "mech_a", None, None, true).expect("repair at full hp");
    let unit = find_unit(&healed.state, "mech_a");
    assert_eq!(unit.hp, 3);
    assert!(unit.acted);
    assert!(!unit.statuses.contains(&UnitStatus::OnFire));

    let mut after_move = harmless_state();
    find_unit_mut(&mut after_move, "mech_a").hp = 1;
    let moved = act_ok(&after_move, "mech_a", Some(Coord::new(3, 2)), None).state;
    let repaired = act_full(&moved, "mech_a", None, None, true)
        .expect("repair after move succeeds");
    let unit = find_unit(&repaired.state, "mech_a");
    assert_eq!(unit.hp, 2);
    assert!(unit.moved);
    assert!(unit.acted);
    assert_eq!(unit.move_origin, Some(Coord::new(2, 2)));
}

#[test]
fn repair_allows_frozen_and_rejects_attack_combo_submerged_and_disabled() {
    let state = harmless_state();
    let err = act_full(&state, "mech_a", None, Some(Coord::new(2, 1)), true).unwrap_err();
    assert!(matches!(err, CoreError::InvalidRepair(_)));
    assert!(err.to_string().contains("cannot combine repair and attack"));

    let mut frozen = harmless_state();
    {
        let mech = find_unit_mut(&mut frozen, "mech_a");
        mech.hp = 1;
        mech.statuses.insert(UnitStatus::Frozen);
    }
    let repaired = act_full(&frozen, "mech_a", None, None, true)
        .expect("frozen mech can repair");
    let mech = find_unit(&repaired.state, "mech_a");
    assert_eq!(mech.hp, 2);
    assert!(!mech.statuses.contains(&UnitStatus::Frozen));
    assert!(mech.acted);
    assert!(!mech.moved);
    assert!(repaired.new_tags.is_empty());

    let mut submerged = harmless_state();
    find_unit_mut(&mut submerged, "mech_a").submerged = true;
    let err = act_full(&submerged, "mech_a", None, None, true).unwrap_err();
    assert!(matches!(err, CoreError::InvalidRepair(_)));
    assert!(err.to_string().contains("submerged"));

    let mut disabled = harmless_state();
    find_unit_mut(&mut disabled, "mech_a").disabled = true;
    let err = act_full(&disabled, "mech_a", None, None, true).unwrap_err();
    assert!(matches!(err, CoreError::DisabledUnit(_)));
    assert!(err.to_string().contains("disabled"));
}

#[test]
fn smoke_blocks_attack_but_allows_move_and_repair() {
    let mut level = level_value(
        empty_rows(),
        (2, 2),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (0, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    level["tile_statuses"] = json!([{"pos": {"x": 2, "y": 2}, "statuses": ["Smoke"]}]);
    let state = game_from_level(level);
    let err = act(&state, "mech_a", None, Some(Coord::new(2, 1))).unwrap_err();
    assert!(matches!(err, CoreError::InvalidAttack(_)));
    assert!(err.to_string().contains("smoke"));
    let repaired = act_full(&state, "mech_a", None, None, true).expect("repair in smoke");
    assert!(find_unit(&repaired.state, "mech_a").acted);
    let moved = act_ok(&state, "mech_a", Some(Coord::new(3, 2)), None);
    assert_eq!(find_unit(&moved.state, "mech_a").pos, Coord::new(3, 2));
    let moved_attack = act_ok(
        &state,
        "mech_a",
        Some(Coord::new(3, 2)),
        Some(Coord::new(4, 2)),
    );
    assert!(find_unit(&moved_attack.state, "mech_a").acted);
}

#[test]
fn frozen_and_webbed_mechs_cannot_move_and_frozen_cannot_attack() {
    let mut frozen = harmless_state();
    find_unit_mut(&mut frozen, "mech_a").statuses.insert(UnitStatus::Frozen);
    let err = act(&frozen, "mech_a", Some(Coord::new(3, 2)), None).unwrap_err();
    assert!(matches!(err, CoreError::InvalidMove(_)));
    assert!(err.to_string().contains("frozen"));
    let err = act(&frozen, "mech_a", None, Some(Coord::new(2, 1))).unwrap_err();
    assert!(matches!(err, CoreError::InvalidAttack(_)));
    assert!(err.to_string().contains("frozen"));
    assert!(reachable_tiles(&frozen, "mech_a").unwrap().is_empty());

    let mut webbed = harmless_state();
    find_unit_mut(&mut webbed, "mech_a").statuses.insert(UnitStatus::Webbed);
    let err = act(&webbed, "mech_a", Some(Coord::new(3, 2)), None).unwrap_err();
    assert!(matches!(err, CoreError::InvalidMove(_)));
    assert!(err.to_string().contains("webbed"));
    assert!(reachable_tiles(&webbed, "mech_a").unwrap().is_empty());
    let attacked = act_ok(&webbed, "mech_a", None, Some(Coord::new(2, 1)));
    assert!(find_unit(&attacked.state, "mech_a").acted);
    let repaired = act_full(&webbed, "mech_a", None, None, true).expect("webbed repair");
    assert!(find_unit(&repaired.state, "mech_a").acted);
}

#[test]
fn undo_move_success_restores_position_and_flags() {
    let state = harmless_state();
    let moved = act_ok(&state, "mech_a", Some(Coord::new(3, 2)), None).state;
    let undone = undo(&moved, "mech_a").expect("undo succeeds");
    let unit = find_unit(&undone.state, "mech_a");
    assert_eq!(unit.pos, Coord::new(2, 2));
    assert!(!unit.moved);
    assert!(!unit.acted);
    assert_eq!(unit.move_origin, None);
    assert!(!unit.submerged);
    assert!(undone.new_tags.is_empty());
    assert_eq!(undone.state.tags, moved.tags);
}

#[test]
fn undo_move_failure_cases_follow_contract() {
    let state = harmless_state();
    assert!(matches!(undo(&state, "mech_a"), Err(CoreError::InvalidUndo(_))));
    assert!(undo(&state, "mech_a").unwrap_err().to_string().contains("has not moved"));
    assert!(matches!(undo(&state, "ghost"), Err(CoreError::UnknownUnit(_))));
    assert!(matches!(undo(&state, "bug_1"), Err(CoreError::NotAMech(_))));

    let moved = act_ok(&state, "mech_a", Some(Coord::new(3, 2)), None).state;
    let combined = act_ok(&moved, "mech_a", None, Some(Coord::new(4, 2))).state;
    let err = undo(&combined, "mech_a").unwrap_err();
    assert!(matches!(err, CoreError::InvalidUndo(_)));
    assert!(err.to_string().contains("already acted"));

    let mut displaced = moved.clone();
    displaced
        .displaced_by
        .entry("mech_a".to_string())
        .or_default()
        .insert("pusher".to_string());
    let err = undo(&displaced, "mech_a").unwrap_err();
    assert!(err.to_string().contains("forcibly displaced"));

    let mut occupied = moved.clone();
    find_unit_mut(&mut occupied, "mech_b").pos = Coord::new(2, 2);
    let err = undo(&occupied, "mech_a").unwrap_err();
    assert!(matches!(err, CoreError::InvalidUndo(_)));
    assert!(err.to_string().contains("origin"));
    assert!(err.to_string().contains("occupied"));

    let mut disabled = moved.clone();
    find_unit_mut(&mut disabled, "mech_a").disabled = true;
    let err = undo(&disabled, "mech_a").unwrap_err();
    assert!(matches!(err, CoreError::DisabledUnit(_)));

    let mut terminal = moved.clone();
    terminal.status = GameStatus::Win;
    assert!(matches!(undo(&terminal, "mech_a"), Err(CoreError::GameOver(GameStatus::Win))));
}

#[test]
fn undo_recomputes_submerged_and_preserves_statuses_and_tags() {
    let mut state = game_from_level({
        let mut level = level_value(
            ["......", "......", "....W.", "......", "......", "......"],
            (2, 2),
            (5, 5),
            vec![enemy(
                "bug_1",
                2,
                (0, 0),
                json!([intent(1, "melee", 1, "north")]),
            )],
            1,
            5,
        );
        level["submerged_mechs"] = json!(true);
        level["tile_statuses"] = json!([{"pos": {"x": 2, "y": 2}, "statuses": ["Fire"]}]);
        level
    });
    state.tags.insert(Tag::WaterKill);
    let moved = act_ok(&state, "mech_a", Some(Coord::new(3, 2)), None);
    let moved_unit = find_unit(&moved.state, "mech_a");
    assert!(moved_unit.acted == false);
    assert!(moved_unit.statuses.contains(&UnitStatus::OnFire) == false);
    let mut prepared = moved.state.clone();
    {
        let unit = find_unit_mut(&mut prepared, "mech_a");
        unit.pos = Coord::new(3, 2);
        unit.move_origin = Some(Coord::new(4, 2));
        unit.moved = true;
        unit.acted = false;
        unit.statuses.insert(UnitStatus::OnFire);
    }
    let undone = undo(&prepared, "mech_a").expect("undo into water");
    let unit = find_unit(&undone.state, "mech_a");
    assert_eq!(unit.pos, Coord::new(4, 2));
    assert!(unit.submerged);
    assert!(!unit.moved);
    assert!(!unit.acted);
    assert_eq!(unit.move_origin, None);
    assert!(unit.statuses.contains(&UnitStatus::OnFire));
    assert_eq!(undone.state.tags, prepared.tags);
    assert!(undone.state.tags.contains(&Tag::WaterKill));
    assert!(undone.new_tags.is_empty());
}

#[test]
fn undo_into_plain_from_water_clears_submerged() {
    let state = game_from_level({
        let mut level = level_value(
            ["......", "......", "....W.", "......", "......", "......"],
            (2, 2),
            (5, 5),
            vec![enemy(
                "bug_1",
                2,
                (0, 0),
                json!([intent(1, "melee", 1, "north")]),
            )],
            1,
            5,
        );
        level["submerged_mechs"] = json!(true);
        level
    });
    let moved = act_ok(&state, "mech_a", Some(Coord::new(4, 2)), None);
    let unit = find_unit(&moved.state, "mech_a");
    assert_eq!(unit.pos, Coord::new(4, 2));
    assert!(unit.submerged);
    let undone = undo(&moved.state, "mech_a").expect("undo out of water");
    let unit = find_unit(&undone.state, "mech_a");
    assert_eq!(unit.pos, Coord::new(2, 2));
    assert!(!unit.submerged);
}

#[test]
fn deploy_sets_combat_turn_one_and_uses_static_intents() {
    let state = deploy_state();
    assert_eq!(state.phase, BattlePhase::Deploying);
    assert_eq!(state.turn, 0);
    assert_eq!(state.deploy_zone.as_ref().map(Vec::len), Some(3));
    let mech = find_unit(&state, "mech_a");
    assert_eq!(mech.pos, Coord::new(4, 4));
    assert!(!mech.moved);
    assert!(!mech.acted);
    assert_eq!(mech.move_origin, None);
    assert_eq!(find_unit(&state, "bug_1").intent, None);
    let outcome = deploy_ok(&state, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    assert_eq!(outcome.state.phase, BattlePhase::Combat);
    assert_eq!(outcome.state.turn, 1);
    assert_eq!(find_unit(&outcome.state, "mech_a").pos, Coord::new(0, 0));
    assert_eq!(find_unit(&outcome.state, "mech_b").pos, Coord::new(1, 0));
    let mech = find_unit(&outcome.state, "mech_a");
    assert!(!mech.moved);
    assert!(!mech.acted);
    assert_eq!(mech.move_origin, None);
    assert_eq!(
        find_unit(&outcome.state, "bug_1").intent,
        Some(crate::model::Intent {
            order: 1,
            kind: crate::model::AttackKind::Melee,
            damage: 1,
            dir: crate::model::Direction::North,
            target: None,
            push: false,
        })
    );
    assert!(outcome.new_tags.is_empty());
}

#[test]
fn deploy_rejects_bad_placements_and_wrong_phase() {
    let combat = harmless_state();
    assert!(matches!(
        deploy(&combat, &[("mech_a", (2, 1)), ("mech_b", (5, 4))]),
        Err(CoreError::NotDeploying)
    ));
    let state = deploy_state();
    let missing = deploy(&state, &[("mech_a", (0, 0))]).unwrap_err();
    assert!(matches!(missing, CoreError::InvalidDeployment(_)));
    assert!(missing.to_string().contains("missing deployment"));
    let unknown = deploy(
        &state,
        &[("mech_a", (0, 0)), ("mech_b", (1, 0)), ("ghost", (2, 0))],
    )
    .unwrap_err();
    assert!(matches!(unknown, CoreError::InvalidDeployment(_)));
    assert!(unknown.to_string().contains("unknown"));
    let enemy_target = deploy(
        &state,
        &[
            ("mech_a", (0, 0)),
            ("mech_b", (1, 0)),
            ("bug_1", (2, 0)),
        ],
    )
    .unwrap_err();
    assert!(matches!(enemy_target, CoreError::InvalidDeployment(_)));
    let duplicate = deploy(&state, &[("mech_a", (0, 0)), ("mech_b", (0, 0))]).unwrap_err();
    assert!(matches!(duplicate, CoreError::InvalidDeployment(_)));
    assert!(duplicate.to_string().contains("more than once"));
    let outside = deploy(&state, &[("mech_a", (0, 0)), ("mech_b", (4, 4))]).unwrap_err();
    assert!(matches!(outside, CoreError::InvalidDeployment(_)));
    assert!(outside.to_string().contains("outside the deploy zone"));
    let mut occupied = state.clone();
    occupied
        .deploy_zone
        .as_mut()
        .expect("zone")
        .push(Coord::new(5, 0));
    let err = deploy(&occupied, &[("mech_a", (0, 0)), ("mech_b", (5, 0))]).unwrap_err();
    assert!(matches!(err, CoreError::InvalidDeployment(_)));
    assert!(err.to_string().contains("occupied by bug_1"));
}

#[test]
fn deploying_phase_rejects_act_end_and_undo() {
    let state = deploy_state();
    let err = act(&state, "mech_a", None, Some(Coord::new(1, 4))).unwrap_err();
    assert!(matches!(err, CoreError::DeploymentRequired));
    assert!(err.to_string().contains("deployment is required before"));
    assert!(matches!(
        crate::engine::apply_end(&state),
        Err(CoreError::DeploymentRequired)
    ));
    assert!(matches!(undo(&state, "mech_a"), Err(CoreError::DeploymentRequired)));
    let mut terminal = state.clone();
    terminal.status = GameStatus::Win;
    assert!(matches!(
        deploy(&terminal, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]),
        Err(CoreError::GameOver(GameStatus::Win))
    ));
    assert!(matches!(act(&terminal, "mech_a", None, Some(Coord::new(1, 4))), Err(CoreError::GameOver(GameStatus::Win))));
}

#[test]
fn deploy_mixed_static_and_ai_assigns_first_turn_intents_and_preview_spawns() {
    let mut level = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![
            {
                let mut static_enemy = enemy(
                    "bug_s",
                    2,
                    (5, 0),
                    json!([intent(5, "melee", 1, "north")]),
                );
                static_enemy["enemy_kind"] = json!("spitter");
                static_enemy["base_damage"] = json!(9);
                static_enemy["move_range"] = json!(3);
                static_enemy
            },
            ai_enemy("bug_ai", 2, (3, 3), "melee_bug", 2, 1),
        ],
        1,
        5,
    );
    level["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    let state = game_from_level(level);
    assert_eq!(state.phase, BattlePhase::Deploying);
    assert_eq!(find_unit(&state, "bug_s").intent, None);
    assert_eq!(find_unit(&state, "bug_ai").intent, None);
    let outcome = deploy_ok(&state, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    let static_unit = find_unit(&outcome.state, "bug_s");
    assert_eq!(static_unit.pos, Coord::new(5, 0));
    assert_eq!(
        static_unit.intent,
        Some(crate::model::Intent {
            order: 5,
            kind: crate::model::AttackKind::Melee,
            damage: 1,
            dir: crate::model::Direction::North,
            target: None,
            push: false,
        })
    );
    let ai_unit = find_unit(&outcome.state, "bug_ai");
    assert_eq!(ai_unit.pos, Coord::new(3, 2));
    assert_eq!(
        ai_unit.intent,
        Some(crate::model::Intent {
            order: 6,
            kind: crate::model::AttackKind::Melee,
            damage: 2,
            dir: crate::model::Direction::North,
            target: None,
            push: false,
        })
    );

    let mut with_spawn = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![ai_enemy("bug_ai", 2, (0, 5), "melee_bug", 1, 0)],
        2,
        5,
    );
    with_spawn["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    with_spawn["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 2, "y": 2}}]);
    let waiting = game_from_level(with_spawn);
    assert_eq!(waiting.active_spawns.len(), 1);
    assert_eq!(waiting.active_spawns[0].id, "spawn_t2_2_2");
    let deployed = deploy_ok(&waiting, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    assert_eq!(deployed.state.phase, BattlePhase::Combat);
    assert_eq!(deployed.state.active_spawns.len(), 1);
    assert_eq!(deployed.state.active_spawns[0].id, "spawn_t2_2_2");
    assert_eq!(find_unit(&deployed.state, "bug_ai").intent.as_ref().map(|intent| intent.order), Some(1));
}

#[test]
fn webbed_ai_enemy_stays_put_and_aims_while_unwebbed_control_moves() {
    let webbed_state = {
        let level = level_value(
            empty_rows(),
            (1, 2),
            (5, 5),
            vec![{
                let mut bug = ai_enemy("bug", 2, (2, 2), "melee_bug", 1, 2);
                bug["statuses"] = json!(["Webbed"]);
                bug
            }],
            1,
            5,
        );
        game_from_level(level)
    };
    let bug = find_unit(&webbed_state, "bug");
    assert_eq!(bug.pos, Coord::new(2, 2));
    assert_eq!(
        super::enemy_move_tiles(&webbed_state, bug),
        vec![Coord::new(2, 2)]
    );
    assert_eq!(
        bug.intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Melee,
            damage: 1,
            dir: Direction::West,
            target: None,
            push: false,
        })
    );

    let control_state = game_from_level(level_value(
        empty_rows(),
        (1, 2),
        (5, 5),
        vec![ai_enemy("bug", 2, (2, 2), "melee_bug", 1, 2)],
        1,
        5,
    ));
    let control_bug = find_unit(&control_state, "bug");
    assert_eq!(control_bug.pos, Coord::new(1, 1));
    assert!(super::enemy_move_tiles(&control_state, control_bug).len() > 1);
    assert_eq!(
        control_bug.intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Melee,
            damage: 1,
            dir: Direction::South,
            target: None,
            push: false,
        })
    );
}

#[test]
fn frozen_and_disabled_ai_enemies_do_not_move_or_receive_intents() {
    let frozen_state = game_from_level(level_value(
        empty_rows(),
        (1, 2),
        (5, 5),
        vec![{
            let mut bug = ai_enemy("bug", 2, (2, 2), "melee_bug", 1, 2);
            bug["statuses"] = json!(["Frozen"]);
            bug
        }],
        1,
        5,
    ));
    let bug = find_unit(&frozen_state, "bug");
    assert_eq!(bug.pos, Coord::new(2, 2));
    assert_eq!(bug.intent, None);
    assert!(super::enemy_move_tiles(&frozen_state, bug).is_empty());
    assert!(super::choose_ai_action(&frozen_state, "bug").is_none());

    let mut disabled_state = game_from_level(level_value(
        empty_rows(),
        (1, 2),
        (5, 5),
        vec![ai_enemy("bug", 2, (2, 2), "melee_bug", 1, 2)],
        1,
        5,
    ));
    {
        let bug = find_unit_mut(&mut disabled_state, "bug");
        bug.pos = Coord::new(2, 2);
        bug.disabled = true;
        bug.intent = None;
    }
    super::refresh_intents_for_turn(&mut disabled_state, 1);
    let bug = find_unit(&disabled_state, "bug");
    assert_eq!(bug.pos, Coord::new(2, 2));
    assert_eq!(bug.intent, None);
    assert!(super::enemy_move_tiles(&disabled_state, bug).is_empty());
    assert!(super::choose_ai_action(&disabled_state, "bug").is_none());
}
