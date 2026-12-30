use crate::model::{AttackKind, Coord, Direction, GameStatus, Intent, Tag};
use crate::test_support::*;
use serde_json::json;
use std::collections::BTreeSet;

#[test]
fn end_enemies_resolve_in_ascending_order_and_kill_order_2_before_it_acts() {
    let terrain = ["......", "..B...", "......", "......", "......", "......"];
    let state = game(
        terrain,
        (5, 4),
        (5, 5),
        vec![
            enemy("bug_1", 2, (0, 0), json!([intent(1, "projectile", 5, "east")])),
            enemy("bug_2", 2, (2, 0), json!([intent(2, "melee", 1, "south")])),
        ],
    );
    let before = state.clone();
    let outcome = end_ok(&state);
    assert!(!has_unit(&outcome.state, "bug_2"));
    assert_eq!(outcome.state.grid_hp, 5);
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.new_tags, vec![Tag::FriendlyFire, Tag::CleanHands]);
    assert_eq!(
        outcome.state.tags,
        BTreeSet::from([Tag::FriendlyFire, Tag::CleanHands])
    );
    assert_eq!(state, before);
}

#[test]
fn end_skips_enemy_killed_before_phase() {
    let state = game(
        empty_rows(),
        (1, 1),
        (5, 5),
        vec![
            enemy("bug_1", 1, (0, 1), json!([intent(1, "melee", 1, "east")])),
            enemy("bug_2", 2, (5, 0), json!([intent(2, "melee", 1, "north")])),
        ],
    );
    let acted = act_ok(&state, "mech_a", None, Some(Coord::new(0, 1)));
    assert!(!has_unit(&acted.state, "bug_1"));
    assert!(acted.new_tags.is_empty());
    let outcome = end_ok(&acted.state);
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 3);
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.grid_hp, 5);
}

#[test]
fn end_melee_hits_units_and_buildings_without_friendly_fire() {
    let hit_mech = game(
        empty_rows(),
        (1, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (0, 1),
            json!([intent(1, "melee", 2, "east")]),
        )],
    );
    let outcome = end_ok(&hit_mech);
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 1);
    assert_eq!(find_unit(&outcome.state, "mech_b").hp, 2);
    assert!(!outcome.state.tags.contains(&Tag::FriendlyFire));
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.status, GameStatus::Win);
    let hit_building = game(
        ["......", ".B....", "......", "......", "......", "......"],
        (5, 4),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (0, 1),
            json!([intent(1, "melee", 1, "east")]),
        )],
    );
    let outcome = end_ok(&hit_building);
    assert_eq!(outcome.state.grid_hp, 4);
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.tags, BTreeSet::from([Tag::CleanHands]));
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn end_melee_misses_off_board_and_non_building_terrain() {
    let terrain = ["......", "...WM.", "......", "......", "......", "......"];
    let state = game(
        terrain,
        (5, 4),
        (5, 5),
        vec![
            enemy("bug_1", 2, (0, 0), json!([intent(1, "melee", 1, "north")])),
            enemy("bug_2", 2, (1, 0), json!([intent(2, "melee", 1, "east")])),
            enemy("bug_3", 2, (3, 0), json!([intent(3, "melee", 1, "south")])),
            enemy("bug_4", 2, (4, 0), json!([intent(4, "melee", 1, "south")])),
        ],
    );
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.grid_hp, 5);
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 3);
    assert_eq!(find_unit(&outcome.state, "mech_b").hp, 2);
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.tags, BTreeSet::from([Tag::CleanHands]));
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn end_projectile_hits_mountain_and_clear_without_effect() {
    let terrain = ["......", "..M...", "......", "......", "......", "......"];
    let state = game(
        terrain,
        (5, 4),
        (5, 5),
        vec![
            enemy("bug_1", 2, (2, 0), json!([intent(1, "projectile", 2, "south")])),
            enemy("bug_2", 2, (0, 0), json!([intent(2, "projectile", 2, "north")])),
            enemy("bug_3", 2, (5, 0), json!([intent(3, "projectile", 2, "east")])),
        ],
    );
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.grid_hp, 5);
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 3);
    assert_eq!(find_unit(&outcome.state, "mech_b").hp, 2);
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.tags, BTreeSet::from([Tag::CleanHands]));
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn end_projectile_sees_removed_mech_and_hits_building_without_body_block() {
    let terrain = ["...B..", "......", "......", "......", "......", "......"];
    let state = game(
        terrain,
        (5, 5),
        (1, 0),
        vec![
            enemy("bug_1", 3, (1, 1), json!([intent(1, "melee", 2, "north")])),
            enemy("bug_2", 3, (0, 0), json!([intent(2, "projectile", 1, "east")])),
        ],
    );
    let outcome = end_ok(&state);
    assert!(!has_unit(&outcome.state, "mech_b"));
    assert_eq!(outcome.state.grid_hp, 4);
    assert!(!outcome.state.tags.contains(&Tag::BodyBlock));
    assert!(!outcome.state.tags.contains(&Tag::FriendlyFire));
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn end_enemy_attack_after_displacement_uses_fixed_direction_and_new_position() {
    let terrain = ["......", "......", "..B...", "......", "......", "......"];
    let state = game(
        terrain,
        (0, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            5,
            (1, 1),
            json!([intent(1, "melee", 1, "south")]),
        )],
    );
    assert_eq!(crate::engine::building_threat_count(&state), 0);
    let acted = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    let bug = find_unit(&acted.state, "bug_1");
    assert_eq!(bug.hp, 3);
    assert_eq!(bug.pos, Coord::new(2, 1));
    assert_eq!(crate::engine::building_threat_count(&acted.state), 1);
    assert!(acted.new_tags.is_empty());
    let outcome = end_ok(&acted.state);
    assert_eq!(outcome.state.grid_hp, 4);
    assert_eq!(find_unit(&outcome.state, "bug_1").pos, Coord::new(2, 1));
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn end_turn_advances_resets_and_refreshes_intents() {
    let mut state = game_full(
        empty_rows(),
        (5, 4),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (0, 0),
            json!([
                intent(1, "melee", 1, "north"),
                intent(2, "projectile", 2, "south"),
            ]),
        )],
        2,
        5,
    );
    state.record_illegal();
    let acted = act_ok(&state, "mech_a", None, Some(Coord::new(4, 4))).state;
    let mut prepared = acted;
    prepared.tags.insert(Tag::WaterKill);
    find_unit_mut(&mut prepared, "mech_b").acted = true;
    prepared
        .displaced_by
        .entry("bug_1".to_string())
        .or_default()
        .insert("mech_a".to_string());
    let before = prepared.clone();
    let outcome = end_ok(&prepared);
    assert_eq!(prepared, before);
    let next = outcome.state;
    assert_eq!(next.status, GameStatus::Playing);
    assert_eq!(next.turn, 2);
    assert_eq!(next.illegal_commands, 1);
    assert!(!find_unit(&next, "mech_a").acted);
    assert!(!find_unit(&next, "mech_b").acted);
    assert!(next.displaced_by.is_empty());
    assert_eq!(next.grid_hp, 5);
    assert_eq!(
        find_unit(&next, "bug_1").intent,
        Some(Intent {
            order: 2,
            kind: AttackKind::Projectile,
            damage: 2,
            dir: Direction::South,
        })
    );
    assert_eq!(next.tags, BTreeSet::from([Tag::WaterKill]));
    assert!(outcome.new_tags.is_empty());
}

#[test]
fn end_max_turns_survival_wins_and_does_not_advance_turn() {
    let state = game(
        empty_rows(),
        (5, 4),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (0, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.state.turn, 1);
    assert_eq!(outcome.state.grid_hp, 5);
    assert!(has_unit(&outcome.state, "bug_1"));
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.tags, BTreeSet::from([Tag::CleanHands]));
    assert!(!find_unit(&outcome.state, "mech_a").acted);
}

#[test]
fn end_lose_when_grid_hp_reaches_zero() {
    let state = game_full(
        ["......", ".B....", "......", "......", "......", "......"],
        (5, 4),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (0, 1),
            json!([intent(1, "melee", 1, "east")]),
        )],
        1,
        1,
    );
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.grid_hp, 0);
    assert_eq!(outcome.state.status, GameStatus::Lose);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert!(has_unit(&outcome.state, "mech_a"));
    assert!(has_unit(&outcome.state, "bug_1"));
}

#[test]
fn end_lose_priority_over_all_enemies_dead() {
    let terrain = [".B....", "......", "......", "......", "......", "......"];
    let state = game_full(
        terrain,
        (0, 0),
        (3, 0),
        vec![enemy(
            "bug_1",
            1,
            (5, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        1,
    );
    let punched = act_ok(&state, "mech_a", None, Some(Coord::new(1, 0)));
    assert_eq!(punched.state.grid_hp, 0);
    assert_eq!(punched.state.status, GameStatus::Playing);
    assert!(punched.new_tags.is_empty());
    let finished = act_ok(&punched.state, "mech_b", None, Some(Coord::new(5, 0)));
    assert!(!has_unit(&finished.state, "bug_1"));
    assert_eq!(finished.state.status, GameStatus::Playing);
    assert!(finished.new_tags.is_empty());
    let outcome = end_ok(&finished.state);
    assert_eq!(outcome.state.status, GameStatus::Lose);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert_eq!(outcome.state.grid_hp, 0);
}

#[test]
fn end_lose_priority_when_all_mechs_dead() {
    let mut state = game(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            3,
            (2, 2),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    state.units.retain(|unit| unit.is_enemy());
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Lose);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    let mut empty = state.clone();
    empty.units.clear();
    let outcome = end_ok(&empty);
    assert_eq!(outcome.state.status, GameStatus::Lose);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
}

#[test]
fn end_clean_hands_when_last_enemy_killed_before_end() {
    let state = game(
        empty_rows(),
        (1, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            1,
            (0, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    let before = state.clone();
    let acted = act_ok(&state, "mech_a", None, Some(Coord::new(0, 1)));
    assert!(!has_unit(&acted.state, "bug_1"));
    assert_eq!(acted.state.status, GameStatus::Playing);
    assert!(acted.state.tags.is_empty());
    assert!(acted.new_tags.is_empty());
    let outcome = end_ok(&acted.state);
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.state.turn, 1);
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.tags, BTreeSet::from([Tag::CleanHands]));
    assert_eq!(outcome.state.grid_hp, 5);
    assert_eq!(state, before);
}

#[test]
fn end_no_clean_hands_when_illegal_commands_recorded() {
    let mut state = game(
        empty_rows(),
        (1, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            1,
            (0, 1),
            json!([intent(1, "melee", 1, "north")]),
        )],
    );
    state.record_illegal();
    assert_eq!(state.illegal_commands, 1);
    let acted = act_ok(&state, "mech_a", None, Some(Coord::new(0, 1)));
    let outcome = end_ok(&acted.state);
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.state.illegal_commands, 1);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert!(!outcome.state.tags.contains(&Tag::CleanHands));
}

#[test]
fn body_block_tags_and_damages_mech_with_building_behind() {
    let terrain = ["......", "......", "B.....", "......", "......", "......"];
    let state = game(
        terrain,
        (1, 1),
        (2, 2),
        vec![enemy(
            "bug_1",
            5,
            (4, 2),
            json!([intent(1, "projectile", 2, "west")]),
        )],
    );
    let before = state.clone();
    let outcome = end_ok(&state);
    assert!(!has_unit(&outcome.state, "mech_b"));
    assert!(has_unit(&outcome.state, "mech_a"));
    assert!(has_unit(&outcome.state, "bug_1"));
    assert_eq!(outcome.state.grid_hp, 5);
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.new_tags, vec![Tag::BodyBlock, Tag::CleanHands]);
    assert_eq!(
        outcome.state.tags,
        BTreeSet::from([Tag::BodyBlock, Tag::CleanHands])
    );
    assert_eq!(state, before);
}

#[test]
fn projectile_hitting_building_directly_is_not_body_block() {
    let terrain = ["......", "......", ".B....", "......", "......", "......"];
    let state = game(
        terrain,
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            5,
            (4, 2),
            json!([intent(1, "projectile", 1, "west")]),
        )],
    );
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.grid_hp, 4);
    assert!(!outcome.state.tags.contains(&Tag::BodyBlock));
    assert!(!outcome.state.tags.contains(&Tag::FriendlyFire));
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn projectile_hitting_mech_with_mountain_behind_is_not_body_block() {
    let terrain = ["......", "......", "M.....", "......", "......", "......"];
    let state = game(
        terrain,
        (5, 5),
        (2, 2),
        vec![enemy(
            "bug_1",
            5,
            (4, 2),
            json!([intent(1, "projectile", 2, "west")]),
        )],
    );
    let outcome = end_ok(&state);
    assert!(!has_unit(&outcome.state, "mech_b"));
    assert_eq!(outcome.state.grid_hp, 5);
    assert!(!outcome.state.tags.contains(&Tag::BodyBlock));
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn projectile_hitting_enemy_first_is_not_body_block() {
    let terrain = ["......", "......", "B.....", "......", "......", "......"];
    let state = game(
        terrain,
        (5, 5),
        (2, 2),
        vec![
            enemy("bug_1", 5, (4, 2), json!([intent(1, "projectile", 2, "west")])),
            enemy("bug_2", 3, (3, 2), json!([intent(2, "melee", 1, "north")])),
        ],
    );
    let outcome = end_ok(&state);
    assert_eq!(find_unit(&outcome.state, "mech_b").hp, 2);
    let bug_2 = find_unit(&outcome.state, "bug_2");
    assert_eq!(bug_2.hp, 1);
    assert_eq!(outcome.state.grid_hp, 5);
    assert!(!outcome.state.tags.contains(&Tag::BodyBlock));
    assert_eq!(
        outcome.new_tags,
        vec![Tag::FriendlyFire, Tag::CleanHands]
    );
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn melee_hitting_mech_with_building_behind_is_not_body_block() {
    let terrain = ["......", "......", "B.....", "......", "......", "......"];
    let state = game(
        terrain,
        (5, 5),
        (2, 2),
        vec![enemy(
            "bug_1",
            5,
            (3, 2),
            json!([intent(1, "melee", 1, "west")]),
        )],
    );
    let outcome = end_ok(&state);
    assert_eq!(find_unit(&outcome.state, "mech_b").hp, 1);
    assert_eq!(outcome.state.grid_hp, 5);
    assert!(!outcome.state.tags.contains(&Tag::BodyBlock));
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn chain_combo_when_other_mech_finishes_displaced_enemy() {
    let state = game(
        empty_rows(),
        (2, 1),
        (0, 3),
        vec![enemy(
            "bug_1",
            3,
            (1, 1),
            json!([intent(1, "melee", 1, "south")]),
        )],
    );
    let first = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert_eq!(find_unit(&first.state, "bug_1").hp, 1);
    assert_eq!(find_unit(&first.state, "bug_1").pos, Coord::new(0, 1));
    assert!(first.state.tags.is_empty());
    assert!(first.new_tags.is_empty());
    let before_second = first.state.clone();
    let second = act_ok(&first.state, "mech_b", None, Some(Coord::new(0, 1)));
    assert!(!has_unit(&second.state, "bug_1"));
    assert_eq!(second.new_tags, vec![Tag::ChainCombo]);
    assert_eq!(second.state.tags, BTreeSet::from([Tag::ChainCombo]));
    assert!(second.state.displaced_by.is_empty());
    assert!(!second.state.tags.contains(&Tag::WaterKill));
    assert_eq!(first.state, before_second);
}

#[test]
fn chain_combo_when_other_mech_drowns_displaced_enemy() {
    let terrain = ["W.....", "......", "......", "......", "......", "......"];
    let state = game(
        terrain,
        (2, 1),
        (0, 4),
        vec![enemy(
            "bug_1",
            3,
            (1, 1),
            json!([intent(1, "melee", 1, "south")]),
        )],
    );
    let first = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert_eq!(find_unit(&first.state, "bug_1").pos, Coord::new(0, 1));
    assert!(first.new_tags.is_empty());
    let second = act_ok(&first.state, "mech_b", None, Some(Coord::new(0, 2)));
    assert!(!has_unit(&second.state, "bug_1"));
    assert_eq!(
        second.new_tags,
        vec![Tag::WaterKill, Tag::ChainCombo]
    );
    assert_eq!(
        second.state.tags,
        BTreeSet::from([Tag::WaterKill, Tag::ChainCombo])
    );
    assert!(second.state.displaced_by.is_empty());
    assert_eq!(second.state.grid_hp, 5);
}

#[test]
fn chain_combo_not_triggered_when_displacer_is_the_acting_mech() {
    let mut state = game(
        empty_rows(),
        (2, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            1,
            (1, 1),
            json!([intent(1, "melee", 1, "south")]),
        )],
    );
    state
        .displaced_by
        .entry("bug_1".to_string())
        .or_default()
        .insert("mech_a".to_string());
    let outcome = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert!(!has_unit(&outcome.state, "bug_1"));
    assert!(!outcome.state.tags.contains(&Tag::ChainCombo));
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
    assert!(outcome.state.displaced_by.is_empty());
}

#[test]
fn chain_combo_not_triggered_when_same_mech_finishes_enemy_next_turn() {
    let state = game_full(
        empty_rows(),
        (2, 1),
        (0, 3),
        vec![enemy(
            "bug_1",
            3,
            (1, 1),
            json!([
                intent(1, "melee", 1, "south"),
                intent(2, "melee", 1, "south"),
            ]),
        )],
        2,
        5,
    );
    let turn1 = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert!(turn1.new_tags.is_empty());
    assert_eq!(find_unit(&turn1.state, "bug_1").pos, Coord::new(0, 1));
    assert!(turn1.state.displaced_by.contains_key("bug_1"));
    let ended = end_ok(&turn1.state);
    assert_eq!(ended.state.status, GameStatus::Playing);
    assert_eq!(ended.state.turn, 2);
    assert!(ended.state.displaced_by.is_empty());
    assert!(ended.new_tags.is_empty());
    let turn2 = act_ok(
        &ended.state,
        "mech_a",
        Some(Coord::new(1, 1)),
        Some(Coord::new(0, 1)),
    );
    assert!(!has_unit(&turn2.state, "bug_1"));
    assert!(!turn2.state.tags.contains(&Tag::ChainCombo));
    assert!(turn2.new_tags.is_empty());
    assert_eq!(turn2.state.status, GameStatus::Playing);
}

#[test]
fn chain_combo_not_triggered_by_enemy_phase_friendly_fire() {
    let state = game(
        empty_rows(),
        (2, 1),
        (5, 5),
        vec![
            enemy("bug_2", 2, (0, 0), json!([intent(1, "melee", 1, "south")])),
            enemy("bug_1", 3, (1, 1), json!([intent(2, "melee", 1, "south")])),
        ],
    );
    let acted = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert_eq!(find_unit(&acted.state, "bug_1").pos, Coord::new(0, 1));
    assert_eq!(find_unit(&acted.state, "bug_1").hp, 1);
    assert!(acted.new_tags.is_empty());
    let outcome = end_ok(&acted.state);
    assert!(!has_unit(&outcome.state, "bug_1"));
    assert!(!outcome.state.tags.contains(&Tag::ChainCombo));
    assert_eq!(
        outcome.new_tags,
        vec![Tag::FriendlyFire, Tag::CleanHands]
    );
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.state.grid_hp, 5);
}

#[test]
fn chain_combo_when_other_mech_collides_displaced_enemy() {
    let state = game(
        empty_rows(),
        (2, 1),
        (0, 4),
        vec![
            enemy("bug_e", 3, (1, 1), json!([intent(1, "melee", 1, "south")])),
            enemy("bug_f", 3, (0, 0), json!([intent(2, "melee", 1, "north")])),
        ],
    );
    let first = act_ok(&state, "mech_a", None, Some(Coord::new(1, 1)));
    assert_eq!(find_unit(&first.state, "bug_e").pos, Coord::new(0, 1));
    assert_eq!(find_unit(&first.state, "bug_e").hp, 1);
    assert!(first.new_tags.is_empty());
    let second = act_ok(&first.state, "mech_b", None, Some(Coord::new(0, 2)));
    assert!(!has_unit(&second.state, "bug_e"));
    let bug_f = find_unit(&second.state, "bug_f");
    assert_eq!(bug_f.hp, 2);
    assert_eq!(bug_f.pos, Coord::new(0, 0));
    assert_eq!(second.new_tags, vec![Tag::ChainCombo]);
    assert_eq!(second.state.tags, BTreeSet::from([Tag::ChainCombo]));
    assert!(second.state.displaced_by.is_empty());
    assert_eq!(second.state.grid_hp, 5);
}

#[test]
fn projectile_hitting_mech_with_enemy_behind_is_not_body_block() {
    let terrain = ["......", "......", "B.....", "......", "......", "......"];
    let state = game(
        terrain,
        (5, 5),
        (2, 2),
        vec![
            enemy("bug_1", 5, (4, 2), json!([intent(1, "projectile", 2, "west")])),
            enemy("bug_2", 3, (1, 2), json!([intent(2, "melee", 1, "north")])),
        ],
    );
    let outcome = end_ok(&state);
    assert!(!has_unit(&outcome.state, "mech_b"));
    assert_eq!(find_unit(&outcome.state, "bug_2").hp, 3);
    assert_eq!(outcome.state.grid_hp, 5);
    assert!(!outcome.state.tags.contains(&Tag::BodyBlock));
    assert!(!outcome.state.tags.contains(&Tag::FriendlyFire));
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn end_handles_enemy_without_intent_as_no_attack() {
    let mut state = game(
        empty_rows(),
        (1, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (0, 1),
            json!([intent(1, "melee", 2, "east")]),
        )],
    );
    find_unit_mut(&mut state, "bug_1").intent = None;
    let outcome = end_ok(&state);
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 3);
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
    assert_eq!(outcome.state.grid_hp, 5);
}

#[test]
fn end_refresh_with_missing_schedule_sets_none() {
    let mut state = game_full(
        empty_rows(),
        (5, 4),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (0, 0),
            json!([
                intent(1, "melee", 1, "north"),
                intent(2, "melee", 1, "north"),
            ]),
        )],
        2,
        5,
    );
    state.intent_schedule.remove("bug_1");
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert_eq!(outcome.state.turn, 2);
    assert_eq!(find_unit(&outcome.state, "bug_1").intent, None);
    assert!(outcome.new_tags.is_empty());
    let outcome = end_ok(&outcome.state);
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.new_tags, vec![Tag::CleanHands]);
}

#[test]
fn end_continues_after_grid_hp_reaches_zero() {
    let state = game_full(
        ["B.....", "......", "......", "......", "......", "......"],
        (2, 0),
        (5, 5),
        vec![
            enemy("bug_1", 3, (1, 0), json!([intent(1, "melee", 1, "west")])),
            enemy("bug_2", 3, (2, 1), json!([intent(2, "melee", 1, "north")])),
        ],
        1,
        1,
    );
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.grid_hp, 0);
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 2);
    assert_eq!(outcome.state.status, GameStatus::Lose);
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
}
