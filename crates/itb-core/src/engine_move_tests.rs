use crate::engine::{attackable_tiles, building_threat_count, building_threat_ids, reachable_tiles};
use crate::model::{
    AttackKind, BattlePhase, Coord, CoreError, Direction, EnemyKind, GameState, GameStatus,
    HazardEvent, Intent, OpeningEnemy, OpeningSkipReason, OpeningStepOutcome, Tag, Terrain,
    TideAxis, TileStatus, UnitStatus, UnitTrait, WeaponKind, OPENING_REPORT_VERSION,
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
        Coord::new(0, 2),
        Coord::new(1, 1),
        Coord::new(1, 2),
        Coord::new(1, 3),
        Coord::new(2, 0),
        Coord::new(2, 1),
        Coord::new(2, 2),
        Coord::new(3, 0),
        Coord::new(3, 1),
        Coord::new(4, 0),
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
    assert_eq!(mountain.state.terrain[0][1], Terrain::Mountain);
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
    find_unit_mut(&mut state, "bug_1").pos = Coord::new(2, 3);
    state
        .webbed_by
        .insert("mech_a".to_string(), BTreeSet::from(["bug_1".to_string()]));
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
            move_to: None,
            attack: true,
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
    let deployed = deploy_with_opening_ok(&state, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    let pre_ai = find_unit(&deployed.opening.state_before_opening, "bug_ai");
    assert_eq!(pre_ai.pos, Coord::new(3, 3));
    assert_eq!(
        pre_ai.intent,
        Some(crate::model::Intent {
            order: 6,
            kind: crate::model::AttackKind::Melee,
            damage: 2,
            dir: crate::model::Direction::North,
            target: None,
            push: false,
            move_to: Some(Coord::new(3, 2)),
            attack: false,
        })
    );
    let outcome = &deployed.outcome;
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
            move_to: None,
            attack: true,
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
            move_to: None,
            attack: false,
        })
    );
    let after_opening_ai = find_unit(&deployed.opening.state_after_opening, "bug_ai");
    assert_eq!(after_opening_ai.pos, Coord::new(3, 2));
    assert_eq!(
        after_opening_ai.intent.as_ref().map(|intent| intent.order),
        Some(6)
    );
    let last_resolved = deployed
        .opening
        .steps
        .iter()
        .filter_map(|step| match &step.outcome {
            OpeningStepOutcome::Resolved { state_after } => Some(state_after),
            OpeningStepOutcome::Skipped { .. } => None,
        })
        .last()
        .expect("opening should record a resolved step");
    assert_eq!(&deployed.opening.state_after_opening, last_resolved);
    assert_eq!(deployed.opening.state_after_opening, deployed.outcome.state);
    assert_eq!(
        find_unit(&deployed.opening.state_after_opening, "bug_s").pos,
        Coord::new(5, 0)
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
    assert_eq!(waiting.phase, BattlePhase::Deploying);
    assert!(waiting.active_spawns.is_empty());
    assert!(waiting.pending_hazards.is_empty());
    let deployed = deploy_ok(&waiting, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    assert_eq!(deployed.state.phase, BattlePhase::Combat);
    assert_eq!(deployed.state.active_spawns.len(), 1);
    assert_eq!(deployed.state.active_spawns[0].id, "spawn_t2_2_2");
    assert_eq!(find_unit(&deployed.state, "bug_ai").intent.as_ref().map(|intent| intent.order), Some(1));
}

#[test]
fn webbed_ai_enemy_stays_put_and_aims_while_unwebbed_control_moves() {
    let mut webbed_state = game_from_level(level_value(
        empty_rows(),
        (1, 2),
        (5, 5),
        vec![ai_enemy("bug", 2, (2, 2), "melee_bug", 1, 2)],
        1,
        5,
    ));
    {
        let bug = find_unit_mut(&mut webbed_state, "bug");
        bug.pos = Coord::new(2, 2);
        bug.statuses.insert(UnitStatus::Webbed);
        bug.intent = None;
    }
    super::refresh_intents_for_turn(&mut webbed_state, 1);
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
            move_to: None,
            attack: true,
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
            move_to: None,
            attack: true,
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

fn cannon_ray_tiles_from_corner() -> Vec<Coord> {
    vec![
        Coord::new(0, 1),
        Coord::new(0, 2),
        Coord::new(0, 3),
        Coord::new(0, 4),
        Coord::new(0, 5),
        Coord::new(1, 0),
        Coord::new(2, 0),
        Coord::new(3, 0),
        Coord::new(4, 0),
        Coord::new(5, 0),
    ]
}

#[test]
fn cannon_hits_first_unit_pushes_and_stops_without_penetration() {
    let state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "cannon"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![
            enemy(
                "bug_1",
                3,
                (2, 0),
                json!([intent(1, "melee", 1, "north")]),
            ),
            enemy(
                "bug_2",
                2,
                (4, 0),
                json!([intent(2, "melee", 1, "north")]),
            ),
        ],
    );
    assert_eq!(
        attackable_tiles(&state, "mech_a").unwrap(),
        cannon_ray_tiles_from_corner()
    );
    let err = act(&state, "mech_a", None, Some(Coord::new(1, 1))).unwrap_err();
    assert!(matches!(err, CoreError::InvalidAttack(_)));
    assert!(err.to_string().contains("(Cannon)"));
    assert!(err.to_string().contains("Valid attack tiles"));

    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(4, 0)));
    let bug_1 = find_unit(&outcome.state, "bug_1");
    assert_eq!(bug_1.hp, 2);
    assert_eq!(bug_1.pos, Coord::new(3, 0));
    let bug_2 = find_unit(&outcome.state, "bug_2");
    assert_eq!((bug_2.hp, bug_2.pos), (2, Coord::new(4, 0)));
    assert!(outcome.state.displaced_by["bug_1"].contains("mech_a"));
    assert!(!outcome.state.displaced_by.contains_key("bug_2"));
    assert!(find_unit(&outcome.state, "mech_a").acted);
}

#[test]
fn cannon_hits_first_building_and_mountain_without_penetrating() {
    let state = custom_game(
        ["....B.", "......", "......", "......", "......", "......"],
        vec![
            mech_json("mech_a", (0, 0), "cannon"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![enemy(
            "bug_1",
            2,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(5, 0)));
    assert_eq!(outcome.state.grid_hp, 4);
    assert_eq!(find_unit(&outcome.state, "bug_1").hp, 2);
    assert_eq!(find_unit(&outcome.state, "bug_1").pos, Coord::new(5, 0));

    let state = custom_game(
        ["..M...", "......", "......", "......", "......", "......"],
        vec![
            mech_json("mech_a", (0, 0), "cannon"),
            mech_json("mech_b", (5, 0), "cannon"),
        ],
        vec![enemy(
            "bug_1",
            2,
            (0, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let first = act_ok(&state, "mech_a", None, Some(Coord::new(5, 0)));
    assert_eq!(first.state.terrain[2][0], Terrain::CrackedMountain);
    assert_eq!(find_unit(&first.state, "mech_b").pos, Coord::new(5, 0));
    assert_eq!(find_unit(&first.state, "mech_b").hp, 2);
    let second = act_ok(&first.state, "mech_b", None, Some(Coord::new(0, 0)));
    assert_eq!(second.state.terrain[2][0], Terrain::Plain);
    assert_eq!(find_unit(&second.state, "mech_a").pos, Coord::new(0, 0));
    assert_eq!(find_unit(&second.state, "mech_a").hp, 3);
}

#[test]
fn grapple_pulls_first_unit_adjacent_and_accepts_target_behind_blocker() {
    let state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "grapple"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![
            enemy(
                "bug_1",
                2,
                (2, 0),
                json!([intent(1, "melee", 1, "north")]),
            ),
            enemy(
                "bug_2",
                2,
                (4, 0),
                json!([intent(2, "melee", 1, "north")]),
            ),
        ],
    );
    assert_eq!(
        attackable_tiles(&state, "mech_a").unwrap(),
        cannon_ray_tiles_from_corner()
    );
    let err = act(&state, "mech_a", None, Some(Coord::new(1, 1))).unwrap_err();
    assert!(matches!(err, CoreError::InvalidAttack(_)));
    assert!(err.to_string().contains("(Grapple)"));

    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(4, 0)));
    assert_eq!(find_unit(&outcome.state, "bug_1").pos, Coord::new(1, 0));
    assert_eq!(find_unit(&outcome.state, "bug_1").hp, 2);
    assert_eq!(find_unit(&outcome.state, "bug_2").pos, Coord::new(4, 0));
    assert!(outcome.state.displaced_by["bug_1"].contains("mech_a"));
    assert!(!outcome.state.displaced_by.contains_key("bug_2"));
    let actor = find_unit(&outcome.state, "mech_a");
    assert_eq!(actor.pos, Coord::new(0, 0));
    assert!(!actor.moved);
    assert!(actor.acted);

    let clear = act_ok(&state, "mech_a", None, Some(Coord::new(0, 5)));
    assert_eq!(find_unit(&clear.state, "bug_1").pos, Coord::new(2, 0));
    assert_eq!(find_unit(&clear.state, "bug_2").pos, Coord::new(4, 0));
    assert!(clear.state.displaced_by.is_empty());
    assert!(find_unit(&clear.state, "mech_a").acted);

    let adjacent = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "grapple"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![enemy(
            "bug_1",
            2,
            (1, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let pulled = act_ok(&adjacent, "mech_a", None, Some(Coord::new(5, 0)));
    assert_eq!(find_unit(&pulled.state, "bug_1").pos, Coord::new(1, 0));
    assert!(pulled.state.displaced_by.is_empty());
}

#[test]
fn grapple_pulls_actor_next_to_first_building_or_mountain() {
    let state = custom_game(
        ["...B..", "......", "......", "......", "......", "...M.."],
        vec![
            mech_json("mech_a", (0, 0), "grapple"),
            mech_json("mech_b", (5, 5), "grapple"),
        ],
        vec![enemy(
            "bug_1",
            2,
            (0, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let building_pull = act_ok(&state, "mech_a", None, Some(Coord::new(5, 0)));
    assert_eq!(building_pull.state.grid_hp, 5);
    assert_eq!(building_pull.state.terrain[3][0], Terrain::Building);
    let actor = find_unit(&building_pull.state, "mech_a");
    assert_eq!(actor.pos, Coord::new(2, 0));
    assert!(actor.moved);
    assert_eq!(actor.move_origin, Some(Coord::new(0, 0)));
    assert!(actor.acted);
    assert!(!building_pull.state.displaced_by.contains_key("mech_a"));

    let mountain_pull = act_ok(&building_pull.state, "mech_b", None, Some(Coord::new(0, 5)));
    assert_eq!(mountain_pull.state.terrain[3][5], Terrain::Mountain);
    let actor = find_unit(&mountain_pull.state, "mech_b");
    assert_eq!(actor.pos, Coord::new(4, 5));
    assert!(actor.moved);
    assert_eq!(actor.move_origin, Some(Coord::new(5, 5)));
    assert!(actor.acted);
    assert_eq!(find_unit(&mountain_pull.state, "bug_1").pos, Coord::new(0, 5));
}

#[test]
fn pushed_units_collide_with_mountains_without_damaging_terrain() {
    for (terrain_char, expected_terrain) in [
        ('M', Terrain::Mountain),
        ('C', Terrain::CrackedMountain),
    ] {
        let row = format!("{terrain_char}.....");
        let poke_terrain: [&str; 6] = [
            "......", &row, "......", "......", "......", "......",
        ];
        let state = game(
            poke_terrain,
            (2, 1),
            (5, 5),
            vec![enemy(
                "bug_1",
                4,
                (1, 1),
                json!([intent(1, "melee", 1, "north")]),
            )],
        );
        let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
        let bug = find_unit(&outcome.state, "bug_1");
        assert_eq!(bug.hp, 1);
        assert_eq!(bug.pos, Coord::new(1, 1));
        assert_eq!(outcome.state.terrain[0][1], expected_terrain);

        let artillery_terrain: [&str; 6] = [
            "......", "......", &row, "......", "......", "......",
        ];
        let state = game(
            artillery_terrain,
            (0, 5),
            (5, 2),
            vec![enemy(
                "bug_1",
                3,
                (1, 2),
                json!([intent(1, "melee", 1, "north")]),
            )],
        );
        let outcome = act_ok(&state, "mech_b", None, Some(Coord::new(2, 2)));
        let bug = find_unit(&outcome.state, "bug_1");
        assert_eq!(bug.hp, 2);
        assert_eq!(bug.pos, Coord::new(1, 2));
        assert_eq!(outcome.state.terrain[0][2], expected_terrain);
    }
}

#[test]
fn direct_weapon_hits_still_damage_mountains() {
    for (terrain_char, expected_terrain) in [
        ('M', Terrain::CrackedMountain),
        ('C', Terrain::Plain),
    ] {
        let row = format!("{terrain_char}.....");
        let terrain: [&str; 6] = [
            "......", &row, "......", "......", "......", "......",
        ];
        let state = game(
            terrain,
            (1, 1),
            (5, 5),
            vec![enemy(
                "bug_1",
                2,
                (5, 0),
                json!([intent(1, "melee", 1, "north")]),
            )],
        );
        let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(0, 1)));
        assert_eq!(outcome.state.terrain[0][1], expected_terrain);
    }
}

#[test]
fn swap_geometry_excludes_disabled_and_acts_on_occupied_targets() {
    let mut state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (1, 1), "swap"),
            mech_json("mech_b", (4, 1), "punch"),
        ],
        vec![
            enemy(
                "bug_1",
                2,
                (3, 2),
                json!([intent(1, "melee", 1, "north")]),
            ),
            enemy(
                "bug_2",
                2,
                (4, 0),
                json!([intent(2, "melee", 1, "north")]),
            ),
            enemy(
                "bug_3",
                2,
                (1, 5),
                json!([intent(3, "melee", 1, "north")]),
            ),
            enemy(
                "bug_disabled",
                2,
                (0, 1),
                json!([intent(4, "melee", 1, "north")]),
            ),
        ],
    );
    {
        let disabled = find_unit_mut(&mut state, "bug_disabled");
        disabled.hp = 0;
        disabled.disabled = true;
    }
    assert_eq!(
        attackable_tiles(&state, "mech_a").unwrap(),
        vec![
            Coord::new(1, 5),
            Coord::new(3, 2),
            Coord::new(4, 1)
        ]
    );
    let err = act(&state, "mech_a", None, Some(Coord::new(2, 1))).unwrap_err();
    assert!(matches!(err, CoreError::InvalidAttack(_)));
    assert!(err.to_string().contains("(Swap)"));

    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(3, 2)));
    let actor = find_unit(&outcome.state, "mech_a");
    assert_eq!(actor.pos, Coord::new(3, 2));
    assert!(actor.moved);
    assert_eq!(actor.move_origin, Some(Coord::new(1, 1)));
    assert!(actor.acted);
    let bug_1 = find_unit(&outcome.state, "bug_1");
    assert_eq!(bug_1.pos, Coord::new(1, 1));
    assert_eq!(bug_1.hp, 2);
    assert!(!bug_1.moved);
    assert!(!bug_1.acted);
    assert!(outcome.state.displaced_by["bug_1"].contains("mech_a"));
    assert_eq!(find_unit(&outcome.state, "bug_2").pos, Coord::new(4, 0));
}

#[test]
fn swap_enemy_into_water_or_chasm_kills_it_with_water_kill() {
    for terrain in [
        [".W....", "......", "......", "......", "......", "......"],
        [".H....", "......", "......", "......", "......", "......"],
    ] {
        let mut mech = mech_json("mech_a", (0, 0), "swap");
        mech["traits"] = json!(["Flying"]);
        let state = custom_game(
            terrain,
            vec![mech, mech_json("mech_b", (5, 5), "punch")],
            vec![enemy(
                "bug_1",
                2,
                (1, 3),
                json!([intent(1, "melee", 1, "north")]),
            )],
        );
        let moved = act_ok(&state, "mech_a", Some(Coord::new(1, 0)), None);
        let actor = find_unit(&moved.state, "mech_a");
        assert_eq!(actor.pos, Coord::new(1, 0));
        assert!(!actor.submerged);
        let swapped = act_ok(&moved.state, "mech_a", None, Some(Coord::new(1, 3)));
        assert!(!has_unit(&swapped.state, "bug_1"));
        assert!(swapped.state.tags.contains(&Tag::WaterKill));
        assert_eq!(swapped.new_tags, vec![Tag::WaterKill]);
        let actor = find_unit(&swapped.state, "mech_a");
        assert_eq!(actor.pos, Coord::new(1, 3));
        assert!(actor.moved);
        assert_eq!(actor.move_origin, Some(Coord::new(0, 0)));
        assert!(actor.acted);
        assert!(swapped.state.displaced_by.is_empty());
    }
}

#[test]
fn swap_ally_mech_frees_it_from_webbing_and_disallows_undo() {
    let mut state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "swap"),
            mech_json("mech_b", (2, 0), "artillery"),
        ],
        vec![enemy(
            "bug_web",
            2,
            (2, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    {
        let mech_b = find_unit_mut(&mut state, "mech_b");
        mech_b.statuses.insert(UnitStatus::Webbed);
        mech_b.moved = true;
        mech_b.move_origin = Some(Coord::new(2, 0));
    }
    state
        .webbed_by
        .insert("mech_b".to_string(), BTreeSet::from(["bug_web".to_string()]));
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(2, 0)));
    let actor = find_unit(&outcome.state, "mech_a");
    assert_eq!(actor.pos, Coord::new(2, 0));
    assert!(actor.moved);
    assert_eq!(actor.move_origin, Some(Coord::new(0, 0)));
    assert!(actor.acted);
    assert!(!actor.statuses.contains(&UnitStatus::Webbed));
    let ally = find_unit(&outcome.state, "mech_b");
    assert_eq!(ally.pos, Coord::new(0, 0));
    assert!(ally.moved);
    assert_eq!(ally.move_origin, Some(Coord::new(2, 0)));
    assert!(!ally.statuses.contains(&UnitStatus::Webbed));
    assert!(outcome.state.webbed_by.is_empty());
    assert!(outcome.state.displaced_by["mech_b"].contains("mech_a"));
    let undo_err = undo(&outcome.state, "mech_b").unwrap_err();
    assert!(matches!(undo_err, CoreError::InvalidUndo(_)));
    assert!(undo_err.to_string().contains("forcibly displaced"));
}

#[test]
fn laser_penetrates_units_building_and_forest_without_pushing() {
    let state = custom_game(
        ["..B.F.", "......", "......", "......", "......", "......"],
        vec![
            mech_json("mech_a", (0, 0), "laser"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![
            enemy(
                "bug_1",
                2,
                (1, 0),
                json!([intent(1, "melee", 1, "north")]),
            ),
            enemy(
                "bug_2",
                3,
                (3, 0),
                json!([intent(2, "melee", 1, "north")]),
            ),
            enemy(
                "bug_3",
                2,
                (5, 0),
                json!([intent(3, "melee", 1, "north")]),
            ),
        ],
    );
    assert_eq!(
        attackable_tiles(&state, "mech_a").unwrap(),
        cannon_ray_tiles_from_corner()
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(5, 0)));
    assert!(!has_unit(&outcome.state, "bug_1"));
    assert!(!has_unit(&outcome.state, "bug_3"));
    let bug_2 = find_unit(&outcome.state, "bug_2");
    assert_eq!((bug_2.hp, bug_2.pos), (1, Coord::new(3, 0)));
    assert_eq!(outcome.state.grid_hp, 4);
    assert_eq!(outcome.state.terrain[4][0], Terrain::Plain);
    assert!(super::tile_has_status(
        &outcome.state,
        Coord::new(4, 0),
        TileStatus::Fire
    ));
    assert!(find_unit(&outcome.state, "mech_a").acted);
    assert!(outcome.state.displaced_by.is_empty());
}

#[test]
fn laser_stops_at_mountain_and_cracked_mountain() {
    let state = custom_game(
        ["..M...", "......", "......", "......", "......", "......"],
        vec![
            mech_json("mech_a", (0, 0), "laser"),
            mech_json("mech_b", (5, 0), "laser"),
        ],
        vec![
            enemy(
                "bug_1",
                2,
                (1, 0),
                json!([intent(1, "melee", 1, "north")]),
            ),
            enemy(
                "bug_2",
                2,
                (3, 0),
                json!([intent(2, "melee", 1, "north")]),
            ),
        ],
    );
    let first = act_ok(&state, "mech_a", None, Some(Coord::new(5, 0)));
    assert!(!has_unit(&first.state, "bug_1"));
    assert_eq!(find_unit(&first.state, "bug_2").hp, 2);
    assert_eq!(first.state.terrain[2][0], Terrain::CrackedMountain);
    assert_eq!(find_unit(&first.state, "mech_b").hp, 2);
    let second = act_ok(&first.state, "mech_b", None, Some(Coord::new(0, 0)));
    assert!(!has_unit(&second.state, "bug_2"));
    assert_eq!(second.state.terrain[2][0], Terrain::Plain);
    assert_eq!(find_unit(&second.state, "mech_a").hp, 3);
    assert_eq!(find_unit(&second.state, "mech_a").pos, Coord::new(0, 0));
}

#[test]
fn laser_collapses_cracked_and_continues_through_chasm() {
    let state = custom_game(
        ["..R...", "......", "......", "......", "......", "......"],
        vec![
            mech_json("mech_a", (0, 0), "laser"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![enemy(
            "bug_1",
            2,
            (3, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(5, 0)));
    assert_eq!(outcome.state.terrain[2][0], Terrain::Chasm);
    assert!(!has_unit(&outcome.state, "bug_1"));
    assert!(!outcome.state.tags.contains(&Tag::WaterKill));
}

#[test]
fn smoke_pulse_at_range_adds_smoke_cancels_intent_and_pushes_target() {
    let state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "smoke_pulse"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![
            enemy(
                "bug_1",
                2,
                (2, 0),
                json!([intent(1, "melee", 1, "north")]),
            ),
            enemy(
                "bug_2",
                2,
                (4, 0),
                json!([intent(2, "melee", 1, "north")]),
            ),
        ],
    );
    assert_eq!(
        attackable_tiles(&state, "mech_a").unwrap(),
        vec![
            Coord::new(0, 0),
            Coord::new(0, 1),
            Coord::new(0, 2),
            Coord::new(1, 0),
            Coord::new(2, 0)
        ]
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(2, 0)));
    assert!(super::tile_has_status(
        &outcome.state,
        Coord::new(2, 0),
        TileStatus::Smoke
    ));
    assert!(!super::tile_has_status(
        &outcome.state,
        Coord::new(3, 0),
        TileStatus::Smoke
    ));
    let bug_1 = find_unit(&outcome.state, "bug_1");
    assert_eq!(bug_1.pos, Coord::new(3, 0));
    assert_eq!(bug_1.hp, 2);
    assert_eq!(bug_1.intent, None);
    let bug_2 = find_unit(&outcome.state, "bug_2");
    assert_eq!(bug_2.pos, Coord::new(4, 0));
    assert!(bug_2.intent.is_some());
    assert!(outcome.state.displaced_by["bug_1"].contains("mech_a"));
    let actor = find_unit(&outcome.state, "mech_a");
    assert_eq!(actor.pos, Coord::new(0, 0));
    assert!(actor.acted);
    assert!(!actor.moved);
}

#[test]
fn smoke_pulse_at_self_smokes_neighbors_and_pushes_snapshotted_units_outward() {
    let state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (2, 2), "smoke_pulse"),
            mech_json("mech_b", (0, 0), "punch"),
        ],
        vec![
            enemy(
                "bug_n",
                2,
                (2, 1),
                json!([intent(1, "melee", 1, "north")]),
            ),
            enemy(
                "bug_e",
                2,
                (3, 2),
                json!([intent(2, "melee", 1, "north")]),
            ),
            enemy(
                "bug_s",
                2,
                (2, 3),
                json!([intent(3, "melee", 1, "north")]),
            ),
            enemy(
                "bug_w",
                2,
                (1, 2),
                json!([intent(4, "melee", 1, "north")]),
            ),
        ],
    );
    assert_eq!(
        attackable_tiles(&state, "mech_a").unwrap(),
        vec![
            Coord::new(0, 2),
            Coord::new(1, 2),
            Coord::new(2, 0),
            Coord::new(2, 1),
            Coord::new(2, 2),
            Coord::new(2, 3),
            Coord::new(2, 4),
            Coord::new(3, 2),
            Coord::new(4, 2)
        ]
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(2, 2)));
    for pos in [
        Coord::new(2, 2),
        Coord::new(2, 1),
        Coord::new(3, 2),
        Coord::new(2, 3),
        Coord::new(1, 2),
    ] {
        assert!(super::tile_has_status(&outcome.state, pos, TileStatus::Smoke));
    }
    for pos in [
        Coord::new(2, 0),
        Coord::new(4, 2),
        Coord::new(2, 4),
        Coord::new(0, 2),
    ] {
        assert!(!super::tile_has_status(&outcome.state, pos, TileStatus::Smoke));
    }
    for (id, expected) in [
        ("bug_n", Coord::new(2, 0)),
        ("bug_e", Coord::new(4, 2)),
        ("bug_s", Coord::new(2, 4)),
        ("bug_w", Coord::new(0, 2)),
    ] {
        let unit = find_unit(&outcome.state, id);
        assert_eq!(unit.pos, expected);
        assert_eq!(unit.intent, None);
        assert!(outcome.state.displaced_by[id].contains("mech_a"));
    }
    let actor = find_unit(&outcome.state, "mech_a");
    assert_eq!(actor.pos, Coord::new(2, 2));
    assert!(actor.acted);
    assert!(!outcome.state.displaced_by.contains_key("mech_a"));
}

#[test]
fn smoke_pulse_at_corner_skips_out_of_bounds_smoke_and_pushes() {
    let state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "smoke_pulse"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![
            enemy(
                "bug_e",
                2,
                (1, 0),
                json!([intent(1, "melee", 1, "north")]),
            ),
            enemy(
                "bug_s",
                2,
                (0, 1),
                json!([intent(2, "melee", 1, "north")]),
            ),
        ],
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(0, 0)));
    let smoked: Vec<Coord> = outcome
        .state
        .tile_statuses
        .iter()
        .filter(|(_, statuses)| statuses.contains(&TileStatus::Smoke))
        .map(|(pos, _)| *pos)
        .collect();
    assert_eq!(smoked, vec![Coord::new(0, 0), Coord::new(0, 1), Coord::new(1, 0)]);
    assert_eq!(find_unit(&outcome.state, "bug_e").pos, Coord::new(2, 0));
    assert_eq!(find_unit(&outcome.state, "bug_s").pos, Coord::new(0, 2));
    assert_eq!(find_unit(&outcome.state, "mech_a").pos, Coord::new(0, 0));
}

#[test]
fn punch_damages_forest_and_destroyable_terrain() {
    let state = custom_game(
        ["......", ".F....", "......", ".M....", "......", ".R...."],
        vec![
            mech_json("mech_a", (0, 1), "punch"),
            mech_json("mech_b", (0, 3), "punch"),
            mech_json("mech_c", (0, 5), "punch"),
        ],
        vec![enemy(
            "bug_1",
            2,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let forest = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert_eq!(forest.state.terrain[1][1], Terrain::Plain);
    assert!(super::tile_has_status(
        &forest.state,
        Coord::new(1, 1),
        TileStatus::Fire
    ));
    let mountain = act_ok(&forest.state, "mech_b", None, Some(Coord::new(1, 3)));
    assert_eq!(mountain.state.terrain[1][3], Terrain::CrackedMountain);
    let cracked = act_ok(&mountain.state, "mech_c", None, Some(Coord::new(1, 5)));
    assert_eq!(cracked.state.terrain[1][5], Terrain::Chasm);
}

#[test]
fn terrain_helpers_collapse_occupants_and_water_extinguishes_fire() {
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
    state.terrain[2][2] = Terrain::Cracked;
    super::collapse_cracked(&mut state, Coord::new(2, 2), Some("mech_a"));
    assert_eq!(state.terrain[2][2], Terrain::Chasm);
    assert!(!has_unit(&state, "bug_1"));
    assert!(state.tags.contains(&Tag::WaterKill));

    let mut flying = game(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_fly",
            2,
            (2, 2),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    flying.terrain[2][2] = Terrain::Cracked;
    find_unit_mut(&mut flying, "bug_fly")
        .traits
        .insert(UnitTrait::Flying);
    super::collapse_cracked(&mut flying, Coord::new(2, 2), Some("mech_a"));
    assert_eq!(flying.terrain[2][2], Terrain::Chasm);
    assert_eq!(find_unit(&flying, "bug_fly").pos, Coord::new(2, 2));
    assert!(!flying.tags.contains(&Tag::WaterKill));

    let mut wreck = game(
        empty_rows(),
        (0, 0),
        (2, 2),
        vec![enemy(
            "bug_1",
            2,
            (5, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    wreck.terrain[2][2] = Terrain::Cracked;
    {
        let mech = find_unit_mut(&mut wreck, "mech_b");
        mech.hp = 0;
        mech.disabled = true;
    }
    super::collapse_cracked(&mut wreck, Coord::new(2, 2), Some("mech_a"));
    assert_eq!(wreck.terrain[2][2], Terrain::Chasm);
    assert!(!has_unit(&wreck, "mech_b"));

    let mut water = game(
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
    water.terrain[1][0] = Terrain::Water;
    super::add_tile_status(&mut water, Coord::new(1, 0), TileStatus::Fire);
    assert!(!water.tile_statuses.contains_key(&Coord::new(1, 0)));
    water.terrain[2][0] = Terrain::Plain;
    water
        .tile_statuses
        .insert(Coord::new(2, 0), BTreeSet::from([TileStatus::Fire]));
    super::set_terrain(&mut water, Coord::new(2, 0), Terrain::Water);
    assert_eq!(water.terrain[2][0], Terrain::Water);
    assert!(!water.tile_statuses.contains_key(&Coord::new(2, 0)));
}

#[test]
fn new_game_builds_custom_mechs_with_weapons_traits_and_defaults() {
    let state = custom_game_full(
        empty_rows(),
        vec![
            json!({"id": "puncher", "pos": {"x": 0, "y": 0}, "hp": 4, "move_range": 5, "traits": ["Armor"]}),
            json!({"id": "bomber_b", "pos": {"x": 4, "y": 5}, "traits": ["Flying"]}),
            json!({"id": "tank_c", "pos": {"x": 5, "y": 5}, "traits": ["Flying", "Armor"]}),
        ],
        vec![enemy(
            "bug_1",
            2,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    assert_eq!(state.units.len(), 4);
    let puncher = find_unit(&state, "puncher");
    assert_eq!(puncher.kind, crate::model::UnitKind::MechA);
    assert_eq!((puncher.hp, puncher.max_hp, puncher.move_range), (4, 4, 5));
    assert_eq!(puncher.effective_weapon(), WeaponKind::Punch);
    assert_eq!(puncher.weapon, None);
    assert!(puncher.traits.contains(&UnitTrait::Armor));
    let bomber = find_unit(&state, "bomber_b");
    assert_eq!(bomber.kind, crate::model::UnitKind::MechB);
    assert_eq!((bomber.hp, bomber.max_hp, bomber.move_range), (2, 2, 3));
    assert_eq!(bomber.effective_weapon(), WeaponKind::Artillery);
    assert_eq!(bomber.weapon, None);
    assert!(bomber.traits.contains(&UnitTrait::Flying));
    let tank = find_unit(&state, "tank_c");
    assert_eq!(tank.kind, crate::model::UnitKind::MechC);
    assert_eq!((tank.hp, tank.max_hp, tank.move_range), (3, 3, 3));
    assert_eq!(tank.effective_weapon(), WeaponKind::Cannon);
    assert_eq!(tank.weapon, Some(WeaponKind::Cannon));
    assert!(tank.traits.contains(&UnitTrait::Flying));
    assert!(tank.traits.contains(&UnitTrait::Armor));
    assert_eq!(find_unit(&state, "bug_1").weapon, None);
}

#[test]
fn deploy_supports_three_custom_mechs_and_zone_placements() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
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
    level["mechs"] = json!([
        {"id": "puncher", "pos": {"x": 4, "y": 4}},
        {"id": "tank_b", "pos": {"x": 4, "y": 5}},
        {"id": "tank_c", "pos": {"x": 5, "y": 5}}
    ]);
    level["deploy_zone"] = json!([
        {"x": 0, "y": 0},
        {"x": 1, "y": 0},
        {"x": 2, "y": 0}
    ]);
    let state = game_from_level(level);
    assert_eq!(state.phase, BattlePhase::Deploying);
    assert_eq!(state.turn, 0);
    assert_eq!(find_unit(&state, "bug_1").intent, None);
    let deployed = deploy_ok(
        &state,
        &[("puncher", (0, 0)), ("tank_b", (1, 0)), ("tank_c", (2, 0))],
    );
    assert_eq!(deployed.state.phase, BattlePhase::Combat);
    assert_eq!(deployed.state.turn, 1);
    for (id, expected) in [
        ("puncher", Coord::new(0, 0)),
        ("tank_b", Coord::new(1, 0)),
        ("tank_c", Coord::new(2, 0)),
    ] {
        let mech = find_unit(&deployed.state, id);
        assert_eq!(mech.pos, expected);
        assert!(!mech.moved);
        assert!(!mech.acted);
        assert_eq!(mech.move_origin, None);
    }
    assert!(find_unit(&deployed.state, "bug_1").intent.is_some());
}

#[test]
fn armor_reduces_weapon_damage_and_acid_doubles_ignoring_armor() {
    let mut armored = enemy(
        "bug_a",
        4,
        (1, 0),
        json!([intent(1, "melee", 1, "north")]),
    );
    armored["traits"] = json!(["Armor"]);
    let state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "punch"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![armored],
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 0)));
    let bug = find_unit(&outcome.state, "bug_a");
    assert_eq!(bug.hp, 3);
    assert_eq!(bug.pos, Coord::new(2, 0));

    let mut acidic = enemy(
        "bug_b",
        5,
        (1, 0),
        json!([intent(1, "melee", 1, "north")]),
    );
    acidic["traits"] = json!(["Armor"]);
    acidic["statuses"] = json!(["Acid"]);
    let state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "punch"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![acidic],
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 0)));
    let bug = find_unit(&outcome.state, "bug_b");
    assert_eq!(bug.hp, 1);
    assert_eq!(bug.pos, Coord::new(2, 0));
}

#[test]
fn collision_damage_ignores_armor_and_acid() {
    let mut armored = enemy(
        "bug_a",
        5,
        (2, 0),
        json!([intent(1, "melee", 1, "north")]),
    );
    armored["traits"] = json!(["Armor"]);
    armored["statuses"] = json!(["Acid"]);
    let state = custom_game(
        ["...B..", "......", "......", "......", "......", "......"],
        vec![
            mech_json("mech_a", (0, 0), "smoke_pulse"),
            mech_json("mech_b", (5, 5), "punch"),
        ],
        vec![armored],
    );
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(2, 0)));
    let bug = find_unit(&outcome.state, "bug_a");
    assert_eq!(bug.hp, 4);
    assert_eq!(bug.pos, Coord::new(2, 0));
    assert_eq!(outcome.state.grid_hp, 4);
    assert!(super::tile_has_status(
        &outcome.state,
        Coord::new(2, 0),
        TileStatus::Smoke
    ));
    assert_eq!(bug.intent, None);
}

#[test]
fn flying_mech_traverses_barriers_and_lands_on_water_and_chasm_safely() {
    let mut flyer = mech_json("mech_a", (0, 0), "punch");
    flyer["traits"] = json!(["Flying"]);
    flyer["move_range"] = json!(3);
    let state = custom_game(
        [".W.H..", "M.B...", "......", "......", "......", "......"],
        vec![flyer, mech_json("mech_b", (5, 5), "punch")],
        vec![enemy(
            "bug_1",
            2,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let tiles = reachable_tiles(&state, "mech_a").unwrap();
    assert!(tiles.contains(&Coord::new(1, 0)));
    assert!(tiles.contains(&Coord::new(2, 0)));
    assert!(tiles.contains(&Coord::new(3, 0)));
    assert!(tiles.contains(&Coord::new(0, 2)));
    assert!(tiles.contains(&Coord::new(1, 1)));
    assert!(!tiles.contains(&Coord::new(2, 1)));
    assert!(!tiles.contains(&Coord::new(0, 1)));

    let water = act_ok(&state, "mech_a", Some(Coord::new(1, 0)), None);
    let unit = find_unit(&water.state, "mech_a");
    assert_eq!(unit.pos, Coord::new(1, 0));
    assert!(!unit.submerged);
    assert!(water.state.tags.is_empty());
    assert!(water.new_tags.is_empty());
    let chasm = act_ok(&state, "mech_a", Some(Coord::new(3, 0)), None);
    let unit = find_unit(&chasm.state, "mech_a");
    assert_eq!(unit.pos, Coord::new(3, 0));
    assert!(!unit.submerged);
    assert!(chasm.state.tags.is_empty());
    assert!(chasm.new_tags.is_empty());
}

#[test]
fn flying_enemy_pushed_into_water_or_chasm_survives() {
    for terrain in [
        ["......", "..W...", "......", "......", "......", "......"],
        ["......", "..H...", "......", "......", "......", "......"],
    ] {
        let mut state = game(
            terrain,
            (0, 1),
            (5, 5),
            vec![enemy(
                "bug_fly",
                3,
                (1, 1),
                json!([intent(1, "melee", 1, "north")]),
            )],
        );
        find_unit_mut(&mut state, "bug_fly")
            .traits
            .insert(UnitTrait::Flying);
        let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
        let bug = find_unit(&outcome.state, "bug_fly");
        assert_eq!(bug.hp, 1);
        assert_eq!(bug.pos, Coord::new(2, 1));
        assert!(!bug.submerged);
        assert!(!outcome.state.tags.contains(&Tag::WaterKill));
        assert!(outcome.new_tags.is_empty());
    }
}

#[test]
fn submerged_mechs_flag_gates_moving_landing_and_attacking() {
    let level = level_value(
        ["......", ".W....", "......", "......", "......", "......"],
        (0, 1),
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
    let dry = game_from_level(level.clone());
    assert!(!reachable_tiles(&dry, "mech_a")
        .unwrap()
        .contains(&Coord::new(1, 1)));
    let err = act(&dry, "mech_a", Some(Coord::new(1, 1)), None).unwrap_err();
    assert!(matches!(err, CoreError::InvalidMove(_)));
    assert!(err.to_string().contains("not a valid landing tile"));

    let mut submerged_level = level;
    submerged_level["submerged_mechs"] = json!(true);
    let state = game_from_level(submerged_level);
    assert!(reachable_tiles(&state, "mech_a")
        .unwrap()
        .contains(&Coord::new(1, 1)));
    let moved = act_ok(&state, "mech_a", Some(Coord::new(1, 1)), None);
    let actor = find_unit(&moved.state, "mech_a");
    assert_eq!(actor.pos, Coord::new(1, 1));
    assert!(actor.submerged);
    assert!(actor.moved);
    assert!(!actor.acted);
    assert!(moved.new_tags.is_empty());
    let err = act(&moved.state, "mech_a", None, Some(Coord::new(0, 1))).unwrap_err();
    assert!(matches!(err, CoreError::InvalidAttack(_)));
    assert!(err.to_string().contains("submerged"));
}

#[test]
fn smoke_pulse_pushing_ally_into_water_submerges_or_kills_by_flag() {
    for flagged in [true, false] {
        let mut level = level_value(
            ["......", "..W...", "......", "......", "......", "......"],
            (0, 1),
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
        level["mechs"] = json!([
            {"id": "mech_a", "pos": {"x": 0, "y": 1}, "weapon": "smoke_pulse"},
            {"id": "mech_b", "pos": {"x": 1, "y": 1}}
        ]);
        level["submerged_mechs"] = json!(flagged);
        let state = game_from_level(level);
        let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
        assert!(!outcome.state.tags.contains(&Tag::WaterKill));
        if flagged {
            let ally = find_unit(&outcome.state, "mech_b");
            assert_eq!(ally.pos, Coord::new(2, 1));
            assert!(ally.submerged);
            assert!(outcome.state.displaced_by["mech_b"].contains("mech_a"));
        } else {
            assert!(!has_unit(&outcome.state, "mech_b"));
            assert!(!outcome.state.displaced_by.contains_key("mech_b"));
        }
        assert!(super::tile_has_status(
            &outcome.state,
            Coord::new(1, 1),
            TileStatus::Smoke
        ));
    }
}

#[test]
fn disabled_mechs_flag_creates_blocking_wreck_and_all_disabled_loses() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (1, 0),
        vec![enemy(
            "bug_1",
            2,
            (2, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    level["mechs"] = json!([
        {"id": "mech_a", "pos": {"x": 0, "y": 0}, "weapon": "cannon"},
        {"id": "mech_b", "pos": {"x": 1, "y": 0}, "hp": 1}
    ]);
    level["disabled_mechs"] = json!(true);
    let state = game_from_level(level);
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(2, 0)));
    let wreck = find_unit(&outcome.state, "mech_b");
    assert_eq!(wreck.pos, Coord::new(1, 0));
    assert_eq!(wreck.hp, 0);
    assert!(wreck.disabled);
    assert!(wreck.acted);
    assert!(!wreck.moved);
    assert_eq!(wreck.move_origin, None);
    assert!(!wreck.submerged);
    assert!(wreck.statuses.is_empty());
    assert!(wreck.intent.is_none());
    let bug = find_unit(&outcome.state, "bug_1");
    assert_eq!((bug.hp, bug.pos), (2, Coord::new(2, 0)));
    assert!(find_unit(&outcome.state, "mech_a").acted);
    let err = act(&outcome.state, "mech_b", None, Some(Coord::new(2, 0))).unwrap_err();
    assert!(matches!(err, CoreError::DisabledUnit(_)));

    let mut all_disabled = outcome.state.clone();
    {
        let mech_a = find_unit_mut(&mut all_disabled, "mech_a");
        mech_a.hp = 0;
        mech_a.disabled = true;
    }
    let ended = end_ok(&all_disabled);
    assert_eq!(ended.state.status, GameStatus::Lose);
}

#[test]
fn disabled_mechs_are_not_swap_targets_or_pushable() {
    let mut state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "swap"),
            mech_json("mech_b", (2, 0), "punch"),
        ],
        vec![enemy(
            "bug_1",
            2,
            (4, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    {
        let mech_b = find_unit_mut(&mut state, "mech_b");
        mech_b.hp = 0;
        mech_b.disabled = true;
    }
    let tiles = attackable_tiles(&state, "mech_a").unwrap();
    assert!(!tiles.contains(&Coord::new(2, 0)));
    assert!(tiles.contains(&Coord::new(4, 0)));
    let err = act(&state, "mech_a", None, Some(Coord::new(2, 0))).unwrap_err();
    assert!(matches!(err, CoreError::InvalidAttack(_)));
    assert!(err.to_string().contains("(Swap)"));

    let mut push_state = custom_game(
        empty_rows(),
        vec![
            mech_json("mech_a", (0, 0), "smoke_pulse"),
            mech_json("mech_b", (1, 0), "punch"),
        ],
        vec![enemy(
            "bug_1",
            2,
            (4, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    {
        let mech_b = find_unit_mut(&mut push_state, "mech_b");
        mech_b.hp = 0;
        mech_b.disabled = true;
    }
    let pushed = act_ok(&push_state, "mech_a", None, Some(Coord::new(1, 0)));
    let wreck = find_unit(&pushed.state, "mech_b");
    assert_eq!(wreck.pos, Coord::new(1, 0));
    assert!(wreck.disabled);
    assert_eq!(wreck.hp, 0);
    assert!(!pushed.state.displaced_by.contains_key("mech_b"));
    assert!(find_unit(&pushed.state, "mech_a").acted);
}

#[test]
fn killing_webber_immediately_clears_webbed_status_and_map() {
    let mut state = game(
        empty_rows(),
        (5, 3),
        (3, 3),
        vec![enemy(
            "bug_web",
            1,
            (4, 3),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    find_unit_mut(&mut state, "mech_b")
        .statuses
        .insert(UnitStatus::Webbed);
    state
        .webbed_by
        .insert("mech_b".to_string(), BTreeSet::from(["bug_web".to_string()]));
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(4, 3)));
    assert!(!has_unit(&outcome.state, "bug_web"));
    let ally = find_unit(&outcome.state, "mech_b");
    assert_eq!(ally.pos, Coord::new(3, 3));
    assert!(!ally.statuses.contains(&UnitStatus::Webbed));
    assert!(outcome.state.webbed_by.is_empty());
}

#[test]
fn pushing_webber_away_immediately_clears_webbed_status_and_map() {
    let mut state = game(
        empty_rows(),
        (2, 3),
        (3, 2),
        vec![enemy(
            "bug_web",
            3,
            (3, 3),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    find_unit_mut(&mut state, "mech_b")
        .statuses
        .insert(UnitStatus::Webbed);
    state
        .webbed_by
        .insert("mech_b".to_string(), BTreeSet::from(["bug_web".to_string()]));
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(3, 3)));
    let webber = find_unit(&outcome.state, "bug_web");
    assert_eq!(webber.hp, 1);
    assert_eq!(webber.pos, Coord::new(4, 3));
    assert!(outcome.state.displaced_by["bug_web"].contains("mech_a"));
    let ally = find_unit(&outcome.state, "mech_b");
    assert_eq!(ally.pos, Coord::new(3, 2));
    assert!(!ally.statuses.contains(&UnitStatus::Webbed));
    assert!(outcome.state.webbed_by.is_empty());
}

#[test]
fn buildings_initialize_default_and_configured_building_hp() {
    let mut level = level_value(
        ["......", ".BB...", "......", "......", "......", "......"],
        (0, 5),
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
    level["building_hp"] = json!([{"pos": {"x": 1, "y": 1}, "hp": 3}]);
    let state = game_from_level(level);
    assert_eq!(state.building_hp.len(), 2);
    assert_eq!(state.building_hp.get(&Coord::new(1, 1)), Some(&3));
    assert_eq!(state.building_hp.get(&Coord::new(2, 1)), Some(&1));
    assert_eq!(state.grid_hp, 5);
    let serialized = serde_json::to_value(&state).unwrap();
    assert_eq!(serialized["building_hp"], json!({"1,1": 3, "2,1": 1}));
    let round_tripped: GameState =
        serde_json::from_str(&serde_json::to_string(&state).unwrap()).unwrap();
    assert_eq!(round_tripped, state);
}

#[test]
fn building_durability_takes_two_hits_and_destruction_frees_movement_and_ray() {
    let mut level = level_value(
        ["..B...", "......", "......", "......", "......", "......"],
        (0, 0),
        (5, 0),
        vec![enemy(
            "bug_1",
            2,
            (0, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    level["mechs"] = json!([
        {"id": "mech_a", "pos": {"x": 0, "y": 0}, "weapon": "cannon"},
        {"id": "mech_b", "pos": {"x": 5, "y": 0}, "weapon": "cannon"}
    ]);
    level["building_hp"] = json!([{"pos": {"x": 2, "y": 0}, "hp": 2}]);
    let state = game_from_level(level);
    assert_eq!(state.building_hp.get(&Coord::new(2, 0)), Some(&2));

    let first = act_ok(&state, "mech_a", None, Some(Coord::new(2, 0)));
    assert_eq!(first.state.grid_hp, 4);
    assert_eq!(first.state.terrain[2][0], Terrain::Building);
    assert_eq!(first.state.building_hp.get(&Coord::new(2, 0)), Some(&1));
    assert!(!reachable_tiles(&first.state, "mech_a")
        .unwrap()
        .contains(&Coord::new(2, 0)));
    assert!(matches!(
        super::trace_ray(&first.state, Coord::new(0, 0), Direction::East, false),
        super::RayHit::Building(pos) if pos == Coord::new(2, 0)
    ));

    let second = act_ok(&first.state, "mech_b", None, Some(Coord::new(2, 0)));
    assert_eq!(second.state.grid_hp, 3);
    assert_eq!(second.state.terrain[2][0], Terrain::Plain);
    assert!(!second.state.building_hp.contains_key(&Coord::new(2, 0)));
    assert!(reachable_tiles(&second.state, "mech_a")
        .unwrap()
        .contains(&Coord::new(2, 0)));
    assert!(!matches!(
        super::trace_ray(&second.state, Coord::new(0, 0), Direction::East, false),
        super::RayHit::Building(_)
    ));
}

#[test]
fn initial_fire_tile_status_converts_forest_to_plain_with_fire() {
    let mut level = level_value(
        ["......", "..F...", "......", "......", "......", "......"],
        (0, 0),
        (5, 0),
        vec![enemy(
            "bug_1",
            2,
            (0, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    level["tile_statuses"] = json!([{"pos": {"x": 2, "y": 1}, "statuses": ["Fire"]}]);
    let state = game_from_level(level);
    assert_eq!(state.terrain[2][1], Terrain::Plain);
    assert!(super::tile_has_status(
        &state,
        Coord::new(2, 1),
        TileStatus::Fire
    ));
    let serialized = serde_json::to_value(&state).unwrap();
    assert_eq!(serialized["tile_statuses"]["2,1"], json!(["FIRE"]));
    let round_tripped: GameState =
        serde_json::from_value(serialized).expect("tile statuses round-trip");
    assert_eq!(round_tripped, state);
}

#[test]
fn shield_and_frozen_negate_every_damage_source_once() {
    let sources = [
        super::DamageSource::Weapon,
        super::DamageSource::Collision,
        super::DamageSource::Fire,
        super::DamageSource::SpawnBlock,
        super::DamageSource::Hazard,
    ];
    for source in sources {
        for status in [UnitStatus::Shield, UnitStatus::Frozen] {
            let mut state = game(
                empty_rows(),
                (0, 0),
                (5, 5),
                vec![enemy(
                    "bug_1",
                    2,
                    (4, 4),
                    json!([intent(1, "melee", 1, "north")]),
                )],
            );
            {
                let mech = find_unit_mut(&mut state, "mech_a");
                mech.statuses.insert(status);
            }
            assert!(super::apply_damage(
                &mut state,
                "mech_a",
                2,
                source,
                Some("mech_b")
            ));
            let mech = find_unit(&state, "mech_a");
            assert_eq!(mech.hp, 3);
            assert!(!mech.statuses.contains(&status));
            assert!(super::apply_damage(
                &mut state,
                "mech_a",
                2,
                source,
                Some("mech_b")
            ));
            assert_eq!(find_unit(&state, "mech_a").hp, 1);
        }
        let mut state = game(
            empty_rows(),
            (0, 0),
            (5, 5),
            vec![enemy(
                "bug_1",
                2,
                (4, 4),
                json!([intent(1, "melee", 1, "north")]),
            )],
        );
        {
            let mech = find_unit_mut(&mut state, "mech_a");
            mech.statuses.insert(UnitStatus::Shield);
            mech.statuses.insert(UnitStatus::Frozen);
        }
        assert!(super::apply_damage(
            &mut state,
            "mech_a",
            2,
            source,
            Some("mech_b")
        ));
        let mech = find_unit(&state, "mech_a");
        assert_eq!(mech.hp, 3);
        assert!(!mech.statuses.contains(&UnitStatus::Shield));
        assert!(mech.statuses.contains(&UnitStatus::Frozen));
    }
}

#[test]
fn hazards_sort_stably_preview_and_deploy_refreshes_pending_hazards() {
    let intents = json!([
        intent(1, "melee", 1, "north"),
        intent(2, "melee", 1, "north"),
        intent(3, "melee", 1, "north")
    ]);
    let hazards = json!([
        {"kind": "airstrike", "turn": 3, "targets": [{"x": 3, "y": 3}]},
        {"kind": "tidal_wave", "turn": 1, "axis": "row", "index": 1},
        {"kind": "airstrike", "turn": 1, "targets": [{"x": 2, "y": 3}]},
        {"kind": "tidal_wave", "turn": 2, "axis": "column", "index": 3}
    ]);
    let mut level = level_value(
        empty_rows(),
        (4, 4),
        (5, 4),
        vec![enemy("bug_1", 2, (2, 2), intents)],
        3,
        5,
    );
    level["hazards"] = hazards.clone();
    level["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    let state = game_from_level(level.clone());
    assert_eq!(state.phase, BattlePhase::Deploying);
    assert_eq!(state.turn, 0);
    assert_eq!(
        state.hazards.iter().map(HazardEvent::turn).collect::<Vec<_>>(),
        vec![1, 1, 2, 3]
    );
    assert!(matches!(
        &state.hazards[0],
        HazardEvent::TidalWave { axis: TideAxis::Row, index: 1, .. }
    ));
    assert!(matches!(
        &state.hazards[1],
        HazardEvent::Airstrike { targets, .. } if targets == &vec![Coord::new(2, 3)]
    ));
    assert!(matches!(
        &state.hazards[2],
        HazardEvent::TidalWave { axis: TideAxis::Column, index: 3, .. }
    ));
    assert!(state.active_spawns.is_empty());
    assert!(state.pending_hazards.is_empty());
    let deployed = deploy_ok(&state, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    assert_eq!(deployed.state.turn, 1);
    assert!(deployed.state.active_spawns.is_empty());
    assert_eq!(
        deployed
            .state
            .pending_hazards
            .iter()
            .map(HazardEvent::turn)
            .collect::<Vec<_>>(),
        vec![1, 1, 2]
    );
    assert!(matches!(
        &deployed.state.pending_hazards[0],
        HazardEvent::TidalWave { axis: TideAxis::Row, index: 1, .. }
    ));

    level.as_object_mut().unwrap().remove("deploy_zone");
    let combat = game_from_level(level);
    assert_eq!(combat.turn, 1);
    assert_eq!(
        combat.hazards.iter().map(HazardEvent::turn).collect::<Vec<_>>(),
        vec![1, 1, 2, 3]
    );
    assert_eq!(
        combat.pending_hazards.iter().map(HazardEvent::turn).collect::<Vec<_>>(),
        vec![1, 1, 2]
    );
}

#[test]
fn opening_runs_once_with_post_placement_intents_and_leaves_attacks_pending() {
    let mut level = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![ai_enemy("bug_ai", 2, (0, 1), "melee_bug", 2, 1)],
        2,
        5,
    );
    level["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    let state = game_from_level(level);
    let before = state.clone();
    assert_eq!(state.phase, BattlePhase::Deploying);
    assert_eq!(state.turn, 0);
    assert_eq!(find_unit(&state, "bug_ai").intent, None);
    let deployed = deploy_with_opening_ok(&state, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    assert_eq!(state, before);
    let opening = &deployed.opening;
    assert_eq!(opening.version, OPENING_REPORT_VERSION);
    assert_eq!(opening.version, 2);
    assert_eq!(
        opening.initial_enemies,
        vec![OpeningEnemy {
            unit_id: "bug_ai".to_string(),
            enemy_kind: Some(EnemyKind::MeleeBug),
            pos: Coord::new(0, 1),
            hp: 2,
            max_hp: 2,
        }]
    );
    let placement_ids: Vec<&str> = opening
        .placements
        .iter()
        .map(|placement| placement.unit_id.as_str())
        .collect();
    assert_eq!(placement_ids, vec!["mech_a", "mech_b"]);
    assert_eq!(opening.placements[0].pos, Coord::new(0, 0));
    assert_eq!(opening.placements[0].unit.pos, Coord::new(0, 0));
    assert!(!opening.placements[0].unit.moved);
    assert!(!opening.placements[0].unit.acted);
    assert_eq!(opening.placements[1].pos, Coord::new(1, 0));
    assert_eq!(opening.placements[1].unit.pos, Coord::new(1, 0));
    let pre = &opening.state_before_opening;
    assert_eq!(pre.turn, 1);
    assert_eq!(pre.phase, BattlePhase::Combat);
    assert_eq!(find_unit(pre, "mech_a").pos, Coord::new(0, 0));
    assert_eq!(find_unit(pre, "mech_b").pos, Coord::new(1, 0));
    let expected_intent = Intent {
        order: 1,
        kind: AttackKind::Melee,
        damage: 2,
        dir: Direction::North,
        target: None,
        push: false,
        move_to: None,
        attack: true,
    };
    assert_eq!(find_unit(pre, "bug_ai").intent, Some(expected_intent.clone()));
    assert_eq!(opening.steps.len(), 1);
    let step = &opening.steps[0];
    assert_eq!(step.actor_id, "bug_ai");
    assert_eq!(step.intent, Some(expected_intent));
    let state_after = match &step.outcome {
        OpeningStepOutcome::Resolved { state_after } => state_after.clone(),
        other => panic!("expected resolved opening step, got {other:?}"),
    };
    assert_eq!(find_unit(&state_after, "mech_a").hp, 3);
    assert_eq!(find_unit(&state_after, "mech_b").hp, 2);
    assert_eq!(opening.final_status, GameStatus::Playing);
    assert_eq!(deployed.outcome.state, state_after);
    assert_eq!(deployed.outcome.state.turn, 1);
    assert_eq!(find_unit(&deployed.outcome.state, "mech_a").hp, 3);
    assert_eq!(deployed.outcome.new_tags, Vec::<Tag>::new());
    let acted = act_ok(&deployed.outcome.state, "mech_a", None, Some(Coord::new(0, 1)));
    assert!(!has_unit(&acted.state, "bug_ai"));
}

#[test]
fn opening_defers_attacks_until_end() {
    let terrain = ["....B.", "......", "......", "......", "......", "......"];
    let mut level = level_value(
        terrain,
        (4, 4),
        (5, 5),
        vec![
            enemy("bug_1", 2, (0, 0), json!([intent(1, "projectile", 5, "east")])),
            enemy("bug_2", 2, (2, 0), json!([intent(2, "melee", 1, "south")])),
            enemy("bug_3", 2, (3, 0), json!([intent(3, "projectile", 2, "east")])),
            enemy("bug_4", 3, (1, 3), json!([intent(4, "melee", 2, "south")])),
        ],
        1,
        5,
    );
    level["deploy_zone"] = json!([{"x": 0, "y": 4}, {"x": 1, "y": 4}]);
    let state = game_from_level(level);
    let placements = [("mech_a", (0, 4)), ("mech_b", (1, 4))];
    let deployed = deploy_with_opening_ok(&state, &placements);
    let direct = deploy_ok(&state, &placements);
    assert_eq!(deployed.outcome, direct);
    assert_eq!(deployed.outcome.state, direct.state);
    assert_eq!(deployed.outcome.new_tags, direct.new_tags);
    let opening = &deployed.opening;
    let actor_ids: Vec<&str> = opening
        .steps
        .iter()
        .map(|step| step.actor_id.as_str())
        .collect();
    assert_eq!(actor_ids, vec!["bug_1", "bug_2", "bug_3", "bug_4"]);
    assert_eq!(
        opening.steps[0].intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Projectile,
            damage: 5,
            dir: Direction::East,
            target: None,
            push: false,
            move_to: None,
            attack: true,
        })
    );
    for step in &opening.steps {
        if let OpeningStepOutcome::Resolved { state_after } = &step.outcome {
            assert_eq!(state_after, &opening.state_before_opening);
        }
    }
    assert_eq!(opening.state_after_opening, opening.state_before_opening);
    assert_eq!(opening.final_status, GameStatus::Playing);
    assert_eq!(deployed.outcome.state, opening.state_after_opening);
    assert!(deployed.outcome.new_tags.is_empty());
    assert_eq!(find_unit(&deployed.outcome.state, "mech_b").hp, 2);
    assert_eq!(deployed.outcome.state.grid_hp, 5);
    assert!(has_unit(&deployed.outcome.state, "bug_2"));

    let detailed = crate::engine::apply_end_with_resolution(&deployed.outcome.state)
        .expect("end succeeds");
    let ended = &detailed.outcome;
    assert_eq!(ended.state.status, GameStatus::Win);
    assert_eq!(ended.state.turn, 1);
    assert_eq!(ended.state.phase, BattlePhase::Combat);
    assert_eq!(detailed.resolution.version, crate::model::END_RESOLUTION_VERSION);
    let steps = &detailed.resolution.steps;
    assert_eq!(steps.len(), 4, "{steps:#?}");
    let after_first = match &steps[0] {
        crate::model::EndStep::Enemy {
            actor_id,
            intent,
            outcome: crate::model::EndEnemyOutcome::Resolved { state_after },
        } => {
            assert_eq!(actor_id, "bug_1");
            assert_eq!(intent.as_ref().map(|intent| intent.damage), Some(5));
            state_after
        }
        other => panic!("expected bug_1 resolved attack, got {other:?}"),
    };
    assert!(!has_unit(after_first, "bug_2"));
    assert!(after_first.tags.contains(&Tag::FriendlyFire));
    assert_eq!(find_unit(after_first, "mech_a").hp, 3);
    assert_eq!(
        steps[1],
        crate::model::EndStep::Enemy {
            actor_id: "bug_2".to_string(),
            intent: None,
            outcome: crate::model::EndEnemyOutcome::Skipped {
                reason: OpeningSkipReason::Dead,
            },
        }
    );
    let after_third = match &steps[2] {
        crate::model::EndStep::Enemy {
            actor_id,
            outcome: crate::model::EndEnemyOutcome::Resolved { state_after },
            ..
        } => {
            assert_eq!(actor_id, "bug_3");
            state_after
        }
        other => panic!("expected bug_3 resolved attack, got {other:?}"),
    };
    assert_eq!(after_third.grid_hp, 4);
    assert_eq!(after_third.terrain[4][0], Terrain::Plain);
    assert!(!after_third.building_hp.contains_key(&Coord::new(4, 0)));
    let after_fourth = match &steps[3] {
        crate::model::EndStep::Enemy {
            actor_id,
            intent,
            outcome: crate::model::EndEnemyOutcome::Resolved { state_after },
        } => {
            assert_eq!(actor_id, "bug_4");
            assert_eq!(intent.as_ref().map(|intent| intent.damage), Some(2));
            state_after
        }
        other => panic!("expected bug_4 resolved attack, got {other:?}"),
    };
    assert!(!has_unit(after_fourth, "mech_b"));
    assert!(has_unit(after_fourth, "mech_a"));
    assert_eq!(after_fourth.grid_hp, 4);
    assert_eq!(after_fourth.status, GameStatus::Playing);
    assert_eq!(ended.state.status, GameStatus::Win);
    assert_eq!(ended.new_tags, vec![Tag::FriendlyFire, Tag::CleanHands]);
    assert_eq!(
        ended.state.tags,
        BTreeSet::from([Tag::FriendlyFire, Tag::CleanHands])
    );
}

#[test]
fn opening_refreshes_next_intents_and_apply_end_does_not_replay_opening() {
    let mut level = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![ai_enemy("bug_ai", 2, (0, 1), "melee_bug", 1, 1)],
        2,
        5,
    );
    level["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    let state = game_from_level(level);
    let deployed = deploy_with_opening_ok(&state, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    let opening = &deployed.opening;
    let opening_intent = find_unit(&opening.state_before_opening, "bug_ai")
        .intent
        .clone()
        .expect("post-placement intent");
    assert_eq!(
        (opening_intent.order, opening_intent.kind, opening_intent.damage, opening_intent.dir),
        (1, AttackKind::Melee, 1, Direction::North)
    );
    let next_intent = find_unit(&deployed.outcome.state, "bug_ai")
        .intent
        .clone()
        .expect("next phase intent");
    assert_eq!(
        (next_intent.order, next_intent.kind, next_intent.damage, next_intent.dir),
        (1, AttackKind::Melee, 1, Direction::North)
    );
    assert_eq!(next_intent, opening_intent);
    assert_eq!(opening.steps.len(), 1);
    assert_eq!(find_unit(&deployed.outcome.state, "mech_a").hp, 3);
    let ended = end_ok(&deployed.outcome.state);
    assert_eq!(find_unit(&ended.state, "mech_a").hp, 2);
    assert_eq!(ended.state.turn, 2);
    assert_eq!(ended.state.status, GameStatus::Playing);
    assert_eq!(find_unit(&ended.state, "bug_ai").pos, Coord::new(0, 1));
    assert_eq!(
        find_unit(&ended.state, "bug_ai").intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Melee,
            damage: 1,
            dir: Direction::North,
            target: None,
            push: false,
            move_to: None,
            attack: true,
        })
    );
    assert_eq!(ended.new_tags, Vec::<Tag>::new());
}

#[test]
fn opening_does_not_resolve_hazards_spawns_or_end_effects() {
    let mut level = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (5, 0),
            json!([
                intent(1, "melee", 1, "north"),
                intent(1, "melee", 1, "north")
            ]),
        )],
        2,
        5,
    );
    level["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    level["hazards"] = json!([{
        "kind": "airstrike",
        "turn": 1,
        "targets": [{"x": 0, "y": 0}],
        "damage": 2
    }]);
    level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 2, "y": 2}}]);
    level["tile_statuses"] =
        json!([{"pos": {"x": 0, "y": 0}, "statuses": ["fire", "acid"]}]);
    let mut state = game_from_level(level);
    state.illegal_commands = 2;
    let before = state.clone();
    assert_eq!(before.phase, BattlePhase::Deploying);
    assert!(before.active_spawns.is_empty());
    assert!(before.pending_hazards.is_empty());
    let deployed = deploy_with_opening_ok(&state, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    assert_eq!(state, before);
    assert!(deployed.opening.state_before_opening.active_spawns.is_empty());
    assert!(deployed.opening.state_before_opening.pending_hazards.is_empty());
    assert!(deployed.opening.state_after_opening.active_spawns.is_empty());
    assert!(deployed.opening.state_after_opening.pending_hazards.is_empty());
    let after = &deployed.outcome.state;
    assert_eq!(after.turn, 1);
    assert_eq!(after.phase, BattlePhase::Combat);
    assert_eq!(after.grid_hp, 5);
    assert_eq!(after.illegal_commands, 2);
    assert_eq!(after.hazards, before.hazards);
    assert_eq!(after.pending_hazards.len(), 1);
    assert_eq!(after.pending_hazards[0], before.hazards[0]);
    assert_eq!(after.pending_hazards[0].turn(), 1);
    assert_eq!(after.spawn_schedule, before.spawn_schedule);
    assert_eq!(after.active_spawns.len(), 1);
    assert_eq!(after.active_spawns[0].id, "spawn_t2_2_2");
    assert!(!has_unit(after, "spawn_t2_2_2"));
    assert_eq!(after.tile_statuses, before.tile_statuses);
    assert_eq!(find_unit(after, "mech_a").pos, Coord::new(0, 0));
    assert_eq!(find_unit(after, "mech_a").hp, 3);
    assert!(find_unit(after, "mech_a").statuses.is_empty());
    assert!(!find_unit(after, "mech_a").moved);
    assert!(!find_unit(after, "mech_a").acted);
    assert_eq!(find_unit(after, "mech_b").hp, 2);
    assert_eq!(deployed.opening.steps.len(), 1);
    assert!(matches!(
        deployed.opening.steps[0].outcome,
        OpeningStepOutcome::Resolved { .. }
    ));
    assert_eq!(deployed.outcome.new_tags, Vec::<Tag>::new());
}

#[test]
fn opening_defers_lose_and_win_until_end() {
    let mut loss_level = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![
            enemy(
                "bug_a",
                2,
                (0, 1),
                json!([
                    intent(1, "melee", 5, "north"),
                    intent(1, "melee", 5, "north")
                ]),
            ),
            enemy(
                "bug_b",
                2,
                (1, 1),
                json!([
                    intent(2, "melee", 5, "north"),
                    intent(2, "melee", 5, "north")
                ]),
            ),
        ],
        2,
        5,
    );
    loss_level["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    loss_level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 4, "y": 4}}]);
    loss_level["hazards"] = json!([
        {"kind": "airstrike", "turn": 1, "targets": [{"x": 5, "y": 5}]},
        {"kind": "airstrike", "turn": 2, "targets": [{"x": 5, "y": 4}]}
    ]);
    let loss_state = game_from_level(loss_level);
    assert_eq!(loss_state.phase, BattlePhase::Deploying);
    assert!(loss_state.active_spawns.is_empty());
    assert!(loss_state.pending_hazards.is_empty());
    let deployed = deploy_with_opening_ok(
        &loss_state,
        &[("mech_a", (0, 0)), ("mech_b", (1, 0))],
    );
    assert_eq!(deployed.opening.final_status, GameStatus::Playing);
    assert_eq!(deployed.outcome.state.status, GameStatus::Playing);
    assert_eq!(deployed.outcome.state.turn, 1);
    assert_eq!(deployed.opening.steps.len(), 2);
    for step in &deployed.opening.steps {
        assert!(matches!(step.outcome, OpeningStepOutcome::Resolved { .. }));
    }
    assert_eq!(find_unit(&deployed.outcome.state, "mech_a").hp, 3);
    assert_eq!(find_unit(&deployed.outcome.state, "mech_b").hp, 2);
    assert!(deployed.opening.state_after_opening.active_spawns.is_empty());
    assert!(deployed.opening.state_after_opening.pending_hazards.is_empty());
    assert_eq!(deployed.outcome.state.active_spawns.len(), 1);
    assert_eq!(deployed.outcome.state.pending_hazards.len(), 2);

    let lost = end_ok(&deployed.outcome.state);
    assert_eq!(lost.state.status, GameStatus::Lose);
    assert_eq!(lost.state.turn, 1);
    assert!(!has_unit(&lost.state, "mech_a"));
    assert!(!has_unit(&lost.state, "mech_b"));
    assert!(matches!(
        act(&lost.state, "mech_a", None, Some(Coord::new(0, 1))),
        Err(CoreError::GameOver(GameStatus::Lose))
    ));
    assert!(matches!(
        crate::engine::apply_end(&lost.state),
        Err(CoreError::GameOver(GameStatus::Lose))
    ));
    assert!(matches!(
        undo(&lost.state, "mech_a"),
        Err(CoreError::GameOver(GameStatus::Lose))
    ));

    let mut grid_level = level_value(
        ["....B.", "......", "......", "......", "......", "......"],
        (4, 4),
        (5, 5),
        vec![enemy(
            "bug_grid",
            2,
            (3, 0),
            json!([intent(1, "projectile", 1, "east")]),
        )],
        1,
        1,
    );
    grid_level["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    let grid_state = game_from_level(grid_level);
    let grid_deployed = deploy_with_opening_ok(
        &grid_state,
        &[("mech_a", (0, 0)), ("mech_b", (1, 0))],
    );
    assert_eq!(grid_deployed.outcome.state.grid_hp, 1);
    assert_eq!(grid_deployed.opening.final_status, GameStatus::Playing);
    assert!(has_unit(&grid_deployed.outcome.state, "mech_a"));
    let grid_lost = end_ok(&grid_deployed.outcome.state);
    assert_eq!(grid_lost.state.grid_hp, 0);
    assert_eq!(grid_lost.state.status, GameStatus::Lose);
    assert!(matches!(
        act(&grid_lost.state, "mech_a", None, Some(Coord::new(0, 1))),
        Err(CoreError::GameOver(GameStatus::Lose))
    ));

    let mut win_level = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![
            enemy("bug_1", 2, (0, 0), json!([intent(1, "projectile", 5, "east")])),
            enemy("bug_2", 2, (2, 0), json!([intent(2, "melee", 1, "south")])),
        ],
        1,
        5,
    );
    win_level["deploy_zone"] = json!([{"x": 0, "y": 4}, {"x": 1, "y": 4}]);
    let win_state = game_from_level(win_level);
    let win_deployed = deploy_with_opening_ok(
        &win_state,
        &[("mech_a", (0, 4)), ("mech_b", (1, 4))],
    );
    assert!(has_unit(&win_deployed.outcome.state, "bug_2"));
    assert!(has_unit(&win_deployed.outcome.state, "bug_1"));
    assert_eq!(win_deployed.opening.final_status, GameStatus::Playing);
    assert_eq!(win_deployed.outcome.state.status, GameStatus::Playing);
    assert!(win_deployed.outcome.state.tags.is_empty());
    assert_eq!(win_deployed.outcome.state.turn, 1);
    let ended = end_ok(&win_deployed.outcome.state);
    assert_eq!(ended.state.status, GameStatus::Win);
    assert_eq!(ended.state.turn, 1);
    assert_eq!(ended.new_tags, vec![Tag::FriendlyFire, Tag::CleanHands]);
}

#[test]
fn opening_records_skip_reasons_in_priority_and_deterministic_order() {
    let mut level = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![
            enemy("e_order2", 2, (4, 0), json!([intent(2, "melee", 1, "north")])),
            enemy("e_order1", 2, (5, 0), json!([intent(1, "melee", 1, "north")])),
            enemy("e_tie2", 2, (3, 0), json!([intent(3, "melee", 1, "north")])),
            enemy("e_dead", 2, (2, 2), json!([intent(4, "melee", 1, "north")])),
            enemy("e_disabled", 2, (2, 3), json!([intent(5, "melee", 1, "north")])),
            {
                let mut frozen = enemy(
                    "e_frozen",
                    2,
                    (2, 4),
                    json!([intent(6, "melee", 1, "north")]),
                );
                frozen["statuses"] = json!(["Frozen"]);
                frozen
            },
            enemy("e_smoke", 2, (2, 5), json!([intent(7, "melee", 1, "north")])),
            ai_enemy("e_nointent", 2, (3, 3), "melee_bug", 1, 0),
        ],
        1,
        5,
    );
    level["deploy_zone"] = json!([{"x": 0, "y": 5}, {"x": 1, "y": 5}]);
    level["tile_statuses"] = json!([{"pos": {"x": 2, "y": 5}, "statuses": ["smoke"]}]);
    let mut state = game_from_level(level);
    {
        let dead = find_unit_mut(&mut state, "e_dead");
        dead.hp = 0;
        dead.disabled = true;
        dead.statuses.insert(UnitStatus::Frozen);
    }
    {
        let disabled = find_unit_mut(&mut state, "e_disabled");
        disabled.disabled = true;
        disabled.statuses.insert(UnitStatus::Frozen);
    }
    {
        let no_intent = find_unit_mut(&mut state, "e_nointent");
        no_intent.enemy_kind = None;
    }
    state
        .intent_schedule
        .get_mut("e_tie2")
        .expect("tie schedule")[0]
        .order = 2;
    let deployed = deploy_with_opening_ok(&state, &[("mech_a", (0, 5)), ("mech_b", (1, 5))]);
    let steps = &deployed.opening.steps;
    let actor_ids: Vec<&str> = steps
        .iter()
        .map(|step| step.actor_id.as_str())
        .collect();
    assert_eq!(
        actor_ids,
        vec![
            "e_order1",
            "e_order2",
            "e_tie2",
            "e_dead",
            "e_disabled",
            "e_frozen",
            "e_smoke",
            "e_nointent",
        ]
    );
    for step in &steps[..3] {
        assert!(step.intent.is_some());
        assert!(matches!(
            step.outcome,
            OpeningStepOutcome::Resolved { .. }
        ));
    }
    let reasons: Vec<OpeningSkipReason> = steps[3..]
        .iter()
        .map(|step| {
            assert_eq!(step.intent, None);
            match &step.outcome {
                OpeningStepOutcome::Skipped { reason } => *reason,
                other => panic!("expected skipped opening step, got {other:?}"),
            }
        })
        .collect();
    assert_eq!(
        reasons,
        vec![
            OpeningSkipReason::Dead,
            OpeningSkipReason::Disabled,
            OpeningSkipReason::Frozen,
            OpeningSkipReason::Smoke,
            OpeningSkipReason::NoIntent,
        ]
    );
    assert_eq!(deployed.opening.final_status, GameStatus::Playing);
    assert_eq!(deployed.outcome.state.status, GameStatus::Playing);
    let value = serde_json::to_value(&deployed).expect("deploy outcome should serialize");
    let opening_json = &value["opening"];
    assert_eq!(opening_json["version"], json!(OPENING_REPORT_VERSION));
    assert_eq!(opening_json["final_status"], json!("PLAYING"));
    assert!(opening_json["state_before_opening"].is_object());
    assert!(opening_json["state_after_opening"].is_object());
    assert_eq!(opening_json["steps"][0]["outcome"]["status"], json!("resolved"));
    assert!(opening_json["steps"][0]["outcome"]["state_after"].is_object());
    assert_eq!(opening_json["steps"][3]["outcome"]["status"], json!("skipped"));
    assert_eq!(opening_json["steps"][3]["outcome"]["reason"], json!("dead"));
    assert_eq!(opening_json["steps"][4]["outcome"]["reason"], json!("disabled"));
    assert_eq!(opening_json["steps"][5]["outcome"]["reason"], json!("frozen"));
    assert_eq!(opening_json["steps"][6]["outcome"]["reason"], json!("smoke"));
    assert_eq!(opening_json["steps"][7]["outcome"]["reason"], json!("no_intent"));
    assert_eq!(opening_json["steps"][3]["intent"], serde_json::Value::Null);
    let round_trip: crate::model::DeployOutcome =
        serde_json::from_value(value).expect("deploy outcome should deserialize");
    assert_eq!(round_trip, deployed);
}

#[test]
fn non_deploy_custom_levels_keep_act_and_end_behavior_without_opening() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![
            enemy(
                "bug_1",
                2,
                (1, 0),
                json!([
                    intent(1, "melee", 1, "west"),
                    intent(1, "melee", 1, "west"),
                    intent(1, "melee", 1, "west")
                ]),
            ),
            enemy(
                "bug_2",
                2,
                (4, 4),
                json!([
                    intent(2, "melee", 1, "north"),
                    intent(2, "melee", 1, "north"),
                    intent(2, "melee", 1, "north")
                ]),
            ),
        ],
        3,
        5,
    );
    level["mechs"] = json!([
        {"id": "puncher", "pos": {"x": 0, "y": 0}, "weapon": "punch"},
        {"id": "tank_b", "pos": {"x": 5, "y": 5}, "weapon": "punch"},
    ]);
    let state = game_from_level(level);
    assert_eq!(state.phase, BattlePhase::Combat);
    assert_eq!(state.turn, 1);
    assert_eq!(
        find_unit(&state, "bug_1").intent.as_ref().map(|intent| intent.order),
        Some(1)
    );
    assert_eq!(
        find_unit(&state, "bug_2").intent.as_ref().map(|intent| intent.order),
        Some(2)
    );
    assert_eq!(find_unit(&state, "puncher").hp, 3);
    assert_eq!(find_unit(&state, "tank_b").hp, 2);
    let acted = act_ok(&state, "puncher", None, Some(Coord::new(1, 0)));
    assert!(!has_unit(&acted.state, "bug_1"));
    assert_eq!(acted.new_tags, Vec::<Tag>::new());
    let ended = end_ok(&acted.state);
    assert_eq!(ended.state.turn, 2);
    assert_eq!(ended.state.status, GameStatus::Playing);
    assert_eq!(ended.state.phase, BattlePhase::Combat);
    assert_eq!(find_unit(&ended.state, "puncher").hp, 3);
    assert_eq!(find_unit(&ended.state, "tank_b").hp, 2);
    assert_eq!(
        find_unit(&ended.state, "bug_2").intent,
        Some(Intent {
            order: 2,
            kind: AttackKind::Melee,
            damage: 1,
            dir: Direction::North,
            target: None,
            push: false,
            move_to: None,
            attack: true,
        })
    );
    assert_eq!(ended.new_tags, Vec::<Tag>::new());
    assert!(matches!(
        deploy(&state, &[("puncher", (0, 0)), ("tank_b", (1, 0))]),
        Err(CoreError::NotDeploying)
    ));
    assert!(matches!(
        deploy_with_opening(&state, &[("puncher", (0, 0)), ("tank_b", (1, 0))]),
        Err(CoreError::NotDeploying)
    ));
}

#[test]
fn deploying_new_game_has_no_previews_and_deploy_runs_start_phase() {
    let mut level = level_value(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![ai_enemy("bug_ai", 2, (3, 3), "melee_bug", 2, 1)],
        3,
        5,
    );
    level["deploy_zone"] = json!([{"x": 0, "y": 0}, {"x": 1, "y": 0}]);
    level["spawn_schedule"] = json!([
        {"turn": 2, "pos": {"x": 2, "y": 2}},
        {"turn": 3, "pos": {"x": 4, "y": 4}}
    ]);
    level["hazards"] = json!([
        {"kind": "airstrike", "turn": 1, "targets": [{"x": 5, "y": 5}]},
        {"kind": "airstrike", "turn": 2, "targets": [{"x": 5, "y": 4}]},
        {"kind": "airstrike", "turn": 3, "targets": [{"x": 5, "y": 3}]}
    ]);
    let state = game_from_level(level);
    assert_eq!(state.phase, BattlePhase::Deploying);
    assert_eq!(state.turn, 0);
    assert!(state.active_spawns.is_empty());
    assert!(state.pending_hazards.is_empty());
    let deployed = deploy_with_opening_ok(&state, &[("mech_a", (0, 0)), ("mech_b", (1, 0))]);
    assert_eq!(deployed.opening.final_status, GameStatus::Playing);
    for snapshot in [
        &deployed.opening.state_before_opening,
        &deployed.opening.state_after_opening,
    ] {
        assert!(snapshot.active_spawns.is_empty());
        assert!(snapshot.pending_hazards.is_empty());
    }
    let after = &deployed.outcome.state;
    assert_eq!(after.turn, 1);
    assert_eq!(after.phase, BattlePhase::Combat);
    assert_eq!(
        after
            .active_spawns
            .iter()
            .map(|spawn| spawn.id.as_str())
            .collect::<Vec<_>>(),
        vec!["spawn_t2_2_2"]
    );
    assert_eq!(
        after
            .pending_hazards
            .iter()
            .map(HazardEvent::turn)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_ne!(&deployed.opening.state_after_opening, after);
    let before_intent = find_unit(&deployed.opening.state_after_opening, "bug_ai")
        .intent
        .clone()
        .expect("opening intent");
    let after_intent = find_unit(after, "bug_ai")
        .intent
        .clone()
        .expect("turn start intent");
    assert_eq!(before_intent.move_to, None);
    assert_eq!(after_intent, before_intent);
    assert_eq!(find_unit(after, "bug_ai").pos, Coord::new(3, 2));
}

#[test]
fn leap_mech_traverses_barriers_and_lands_by_ground_rules() {
    let mut leaper = mech_json("mech_a", (0, 0), "punch");
    leaper["traits"] = json!(["Leap"]);
    leaper["move_range"] = json!(3);
    let state = custom_game(
        [".MB...", "W.....", "H.....", "M.....", "B.....", "......"],
        vec![leaper, mech_json("mech_b", (5, 5), "punch")],
        vec![enemy(
            "bug_block",
            2,
            (1, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let tiles = reachable_tiles(&state, "mech_a").unwrap();
    assert!(tiles.contains(&Coord::new(3, 0)));
    assert!(tiles.contains(&Coord::new(2, 1)));
    assert!(tiles.contains(&Coord::new(1, 2)));
    for blocked in [
        Coord::new(1, 0),
        Coord::new(2, 0),
        Coord::new(0, 1),
        Coord::new(0, 2),
        Coord::new(0, 3),
        Coord::new(0, 4),
        Coord::new(1, 1),
    ] {
        assert!(!tiles.contains(&blocked));
    }
    let moved = act_ok(&state, "mech_a", Some(Coord::new(3, 0)), None);
    assert_eq!(find_unit(&moved.state, "mech_a").pos, Coord::new(3, 0));
    for blocked in [
        Coord::new(1, 0),
        Coord::new(2, 0),
        Coord::new(0, 1),
        Coord::new(0, 2),
        Coord::new(0, 3),
        Coord::new(0, 4),
    ] {
        let err = act(&state, "mech_a", Some(blocked), None).unwrap_err();
        assert!(matches!(err, CoreError::InvalidMove(_)));
        assert!(err.to_string().contains("not a valid landing tile"));
    }
    let occupied = act(&state, "mech_a", Some(Coord::new(1, 1)), None).unwrap_err();
    assert!(occupied.to_string().contains("occupied by bug_block"));

    let mut submerged_level = level_value(
        ["......", "W.....", "......", "......", "......", "......"],
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_far",
            2,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    submerged_level["submerged_mechs"] = json!(true);
    submerged_level["mechs"] = json!([
        {"id": "mech_a", "pos": {"x": 0, "y": 0}, "traits": ["Leap"], "move_range": 3},
        {"id": "mech_b", "pos": {"x": 5, "y": 5}}
    ]);
    let submerged_state = game_from_level(submerged_level);
    let in_water = act_ok(&submerged_state, "mech_a", Some(Coord::new(0, 1)), None);
    let unit = find_unit(&in_water.state, "mech_a");
    assert_eq!(unit.pos, Coord::new(0, 1));
    assert!(unit.submerged);
    let mut prepared = in_water.state.clone();
    {
        let unit = find_unit_mut(&mut prepared, "mech_a");
        unit.pos = Coord::new(0, 0);
        unit.move_origin = Some(Coord::new(0, 1));
        unit.moved = true;
    }
    let undone = undo(&prepared, "mech_a").expect("undo into water");
    let unit = find_unit(&undone.state, "mech_a");
    assert_eq!(unit.pos, Coord::new(0, 1));
    assert!(unit.submerged);
}

#[test]
fn leap_units_keep_ground_water_chasm_and_collapse_semantics() {
    for terrain in [
        ["......", "..W...", "......", "......", "......", "......"],
        ["......", "..H...", "......", "......", "......", "......"],
    ] {
        let state = game(
            terrain,
            (0, 1),
            (5, 5),
            vec![{
                let mut bug = enemy(
                    "bug_leap",
                    3,
                    (1, 1),
                    json!([intent(1, "melee", 1, "north")]),
                );
                bug["traits"] = json!(["Leap"]);
                bug
            }],
        );
        let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
        assert!(!has_unit(&outcome.state, "bug_leap"));
        assert!(outcome.state.tags.contains(&Tag::WaterKill));
        assert!(outcome.new_tags.contains(&Tag::WaterKill));
    }
    let mut cracked = game(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![{
            let mut bug = enemy(
                "bug_leap",
                2,
                (2, 2),
                json!([intent(1, "melee", 1, "north")]),
            );
            bug["traits"] = json!(["Leap"]);
            bug
        }],
    );
    cracked.terrain[2][2] = Terrain::Cracked;
    super::collapse_cracked(&mut cracked, Coord::new(2, 2), Some("mech_a"));
    assert_eq!(cracked.terrain[2][2], Terrain::Chasm);
    assert!(!has_unit(&cracked, "bug_leap"));
    assert!(cracked.tags.contains(&Tag::WaterKill));

    let pushed = custom_game(
        ["......", "..W...", "......", "......", "......", "......"],
        vec![
            mech_json("mech_a", (0, 1), "smoke_pulse"),
            {
                let mut leaper = mech_json("mech_b", (1, 1), "punch");
                leaper["traits"] = json!(["Leap"]);
                leaper
            },
        ],
        vec![enemy(
            "bug_far",
            2,
            (5, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = act_ok(&pushed, "mech_a", None, Some(Coord::new(1, 1)));
    assert!(!has_unit(&outcome.state, "mech_b"));
    assert!(!outcome.state.tags.contains(&Tag::WaterKill));
    assert!(outcome.new_tags.is_empty());
}
