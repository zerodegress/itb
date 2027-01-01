use crate::model::{
    AttackKind, Coord, Direction, EndEnemyOutcome, EndSpawnOutcome, EndStep, GameStatus,
    HazardEvent, Intent, OpeningSkipReason, SpawnSkipReason, Tag, Terrain, TideAxis, TileStatus,
    UnitStatus, UnitTrait,
};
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
            target: None,
            push: false,
            move_to: None,
            attack: true,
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

#[test]
fn new_game_executes_ai_melee_move_and_end_only_attacks() {
    let state = game_full(
        empty_rows(),
        (2, 2),
        (5, 5),
        vec![ai_enemy("bug_1", 3, (4, 2), "melee_bug", 2, 2)],
        1,
        5,
    );
    let bug = find_unit(&state, "bug_1");
    assert_eq!(bug.pos, Coord::new(3, 2));
    assert_eq!(
        bug.intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Melee,
            damage: 2,
            dir: Direction::West,
            target: None,
            push: false,
            move_to: None,
            attack: true,
        })
    );
    assert_eq!(state.turn, 1);
    assert_eq!(find_unit(&state, "mech_a").hp, 3);
    let outcome = end_ok(&state);
    let moved = find_unit(&outcome.state, "bug_1");
    assert_eq!(moved.pos, Coord::new(3, 2));
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 1);
}

#[test]
fn new_game_ai_pure_order_ties_and_spitter_los() {
    let state = game_full(
        empty_rows(),
        (0, 1),
        (4, 4),
        vec![
            ai_enemy("bug_b", 2, (5, 5), "melee_bug", 1, 0),
            ai_enemy("bug_a", 2, (0, 0), "spitter", 2, 0),
        ],
        1,
        5,
    );
    let bug_b = find_unit(&state, "bug_b");
    assert_eq!(bug_b.pos, Coord::new(5, 5));
    assert_eq!(
        bug_b.intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Melee,
            damage: 1,
            dir: Direction::North,
            target: None,
            push: false,
            move_to: None,
            attack: false,
        })
    );
    let bug_a = find_unit(&state, "bug_a");
    assert_eq!(bug_a.pos, Coord::new(0, 0));
    assert_eq!(
        bug_a.intent,
        Some(Intent {
            order: 2,
            kind: AttackKind::Projectile,
            damage: 2,
            dir: Direction::South,
            target: None,
            push: false,
            move_to: None,
            attack: true,
        })
    );
}

#[test]
fn new_game_ai_executes_move_to_best_landing() {
    let state = game_full(
        empty_rows(),
        (2, 2),
        (5, 5),
        vec![ai_enemy("bug", 2, (0, 0), "melee_bug", 1, 2)],
        1,
        5,
    );
    let bug = find_unit(&state, "bug");
    assert_eq!(bug.pos, Coord::new(2, 0));
    assert_eq!(
        bug.intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Melee,
            damage: 1,
            dir: Direction::South,
            target: None,
            push: false,
            move_to: None,
            attack: false,
        })
    );
}

#[test]
fn new_game_ai_prefers_building_over_mech_and_avoids_friendly_fire() {
    let building_state = game_full(
        [".B....", "......", "......", "......", "......", "......"],
        (0, 1),
        (5, 5),
        vec![ai_enemy("bug_build", 2, (0, 0), "melee_bug", 1, 0)],
        1,
        5,
    );
    let bug = find_unit(&building_state, "bug_build");
    assert_eq!(bug.pos, Coord::new(0, 0));
    assert_eq!(bug.intent.as_ref().map(|intent| intent.dir), Some(Direction::East));
    assert_eq!(
        bug.intent.as_ref().map(|intent| intent.damage),
        Some(1)
    );

    let friendly_state = game_full(
        empty_rows(),
        (4, 4),
        (5, 5),
        vec![
            ai_enemy("bug_main", 2, (0, 0), "melee_bug", 1, 0),
            ai_enemy("bug_other", 2, (1, 0), "melee_bug", 1, 0),
        ],
        1,
        5,
    );
    let main = find_unit(&friendly_state, "bug_main");
    assert_eq!(
        main.intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Melee,
            damage: 1,
            dir: Direction::South,
            target: None,
            push: false,
            move_to: None,
            attack: false,
        })
    );
    let other = find_unit(&friendly_state, "bug_other");
    assert_eq!(
        other.intent.as_ref().map(|intent| intent.dir),
        Some(Direction::East)
    );
    assert_eq!(other.intent.as_ref().map(|intent| intent.order), Some(2));
}

#[test]
fn new_game_ai_artillery_bug_targets_sorted_with_push_and_direction() {
    let state = game_full(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![ai_enemy("bug_art", 2, (5, 0), "artillery_bug", 2, 0)],
        1,
        5,
    );
    let bug = find_unit(&state, "bug_art");
    assert_eq!(bug.pos, Coord::new(5, 0));
    assert_eq!(
        bug.intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Artillery,
            damage: 2,
            dir: Direction::West,
            target: Some(Coord::new(0, 0)),
            push: true,
            move_to: None,
            attack: true,
        })
    );
}

#[test]
fn new_game_ai_webber_webs_and_end_only_attacks() {
    let state = game_full(
        empty_rows(),
        (0, 1),
        (5, 5),
        vec![ai_enemy("bug_web", 2, (0, 0), "webber", 2, 0)],
        1,
        5,
    );
    let bug = find_unit(&state, "bug_web");
    assert_eq!(
        bug.intent,
        Some(Intent {
            order: 1,
            kind: AttackKind::Melee,
            damage: 2,
            dir: Direction::South,
            target: None,
            push: false,
            move_to: None,
            attack: true,
        })
    );
    assert_eq!(
        state.webbed_by.get("mech_a"),
        Some(&BTreeSet::from(["bug_web".to_string()]))
    );
    assert!(find_unit(&state, "mech_a").statuses.contains(&UnitStatus::Webbed));
    assert_eq!(find_unit(&state, "mech_a").hp, 3);
    let outcome = end_ok(&state);
    let state = &outcome.state;
    assert_eq!(
        state.webbed_by.get("mech_a"),
        Some(&BTreeSet::from(["bug_web".to_string()]))
    );
    assert!(find_unit(state, "mech_a").statuses.contains(&UnitStatus::Webbed));
    assert_eq!(find_unit(state, "mech_a").hp, 1);
}

#[test]
fn ai_bfs_respects_range_terrain_units_and_flying() {
    let mut state = game_full(
        ["..W...", "M.....", "......", "......", "......", "......"],
        (5, 5),
        (4, 5),
        vec![ai_enemy("bug", 2, (0, 0), "melee_bug", 1, 3)],
        1,
        5,
    );
    find_unit_mut(&mut state, "bug").pos = Coord::new(0, 0);
    let bug = find_unit(&state, "bug");
    assert_eq!(
        super::enemy_move_tiles(&state, bug),
        vec![
            Coord::new(0, 0),
            Coord::new(1, 0),
            Coord::new(1, 1),
            Coord::new(2, 1),
            Coord::new(1, 2),
        ]
    );

    let mut blocked = game_full(
        empty_rows(),
        (1, 0),
        (5, 5),
        vec![ai_enemy("bug", 2, (0, 0), "melee_bug", 1, 2)],
        1,
        5,
    );
    find_unit_mut(&mut blocked, "bug").pos = Coord::new(0, 0);
    let bug = find_unit(&blocked, "bug");
    assert_eq!(
        super::enemy_move_tiles(&blocked, bug),
        vec![
            Coord::new(0, 0),
            Coord::new(0, 1),
            Coord::new(1, 1),
            Coord::new(0, 2),
        ]
    );

    let mut flying_level = level_value(
        empty_rows(),
        (1, 0),
        (5, 5),
        vec![ai_enemy("bug", 2, (0, 0), "melee_bug", 1, 2)],
        1,
        5,
    );
    flying_level["enemies"][0]["traits"] = json!(["flying"]);
    let mut flying = game_from_level(flying_level);
    find_unit_mut(&mut flying, "bug").pos = Coord::new(0, 0);
    let bug = find_unit(&flying, "bug");
    let tiles = super::enemy_move_tiles(&flying, bug);
    assert!(tiles.contains(&Coord::new(2, 0)));
    assert!(!tiles.contains(&Coord::new(1, 0)));
}

#[test]
fn legacy_static_preset_priority_and_mixed_ai_order_across_turns() {
    let mut static_enemy = enemy(
        "bug_static",
        2,
        (5, 0),
        json!([
            intent(5, "melee", 1, "north"),
            intent(1, "melee", 1, "north")
        ]),
    );
    static_enemy["enemy_kind"] = json!("spitter");
    static_enemy["base_damage"] = json!(9);
    static_enemy["move_range"] = json!(3);
    let state = game_full(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![static_enemy, ai_enemy("bug_ai", 2, (1, 0), "melee_bug", 2, 0)],
        2,
        5,
    );
    let static_unit = find_unit(&state, "bug_static");
    assert_eq!(static_unit.pos, Coord::new(5, 0));
    assert_eq!(
        static_unit.intent,
        Some(Intent {
            order: 5,
            kind: AttackKind::Melee,
            damage: 1,
            dir: Direction::North,
            target: None,
            push: false,
            move_to: None,
            attack: true,
        })
    );
    let ai_unit = find_unit(&state, "bug_ai");
    assert_eq!(
        ai_unit.intent,
        Some(Intent {
            order: 6,
            kind: AttackKind::Melee,
            damage: 2,
            dir: Direction::West,
            target: None,
            push: false,
            move_to: None,
            attack: true,
        })
    );
    let ended = end_ok(&state).state;
    assert_eq!(ended.turn, 2);
    assert_eq!(find_unit(&ended, "mech_a").hp, 1);
    assert_eq!(
        find_unit(&ended, "bug_static").intent,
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
    assert_eq!(
        find_unit(&ended, "bug_ai").intent,
        Some(Intent {
            order: 2,
            kind: AttackKind::Melee,
            damage: 2,
            dir: Direction::West,
            target: None,
            push: false,
            move_to: None,
            attack: true,
        })
    );
}

#[test]
fn frozen_and_smoke_static_enemies_are_skipped_and_clear_their_intent() {
    let mut level = level_value(
        empty_rows(),
        (1, 1),
        (5, 5),
        vec![
            {
                let mut frozen = enemy(
                    "bug_frozen",
                    2,
                    (0, 1),
                    json!([
                        intent(1, "melee", 1, "east"),
                        intent(1, "melee", 1, "east")
                    ]),
                );
                frozen["statuses"] = json!(["Frozen"]);
                frozen
            },
            enemy(
                "bug_smoke",
                2,
                (2, 1),
                json!([
                    intent(2, "melee", 1, "west"),
                    intent(2, "melee", 1, "west")
                ]),
            ),
            enemy(
                "bug_ok",
                2,
                (1, 0),
                json!([
                    intent(3, "melee", 1, "south"),
                    intent(3, "melee", 1, "south")
                ]),
            ),
        ],
        2,
        5,
    );
    level["tile_statuses"] = json!([{"pos": {"x": 2, "y": 1}, "statuses": ["Smoke"]}]);
    let state = game_from_level(level);
    assert_eq!(find_unit(&state, "bug_frozen").intent, None);
    assert_eq!(find_unit(&state, "bug_smoke").intent, None);
    assert_eq!(
        find_unit(&state, "bug_ok").intent.as_ref().map(|intent| intent.order),
        Some(3)
    );
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert_eq!(outcome.state.turn, 2);
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 2);
    assert_eq!(find_unit(&outcome.state, "mech_b").hp, 2);
    assert_eq!(find_unit(&outcome.state, "bug_frozen").intent, None);
    assert_eq!(find_unit(&outcome.state, "bug_smoke").intent, None);
    assert_eq!(
        find_unit(&outcome.state, "bug_ok").intent.as_ref().map(|intent| intent.order),
        Some(3)
    );
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
}

#[test]
fn spawn_block_damages_mech_tags_without_armor_or_acid_modifiers() {
    let mut level = level_value(
        empty_rows(),
        (2, 2),
        (5, 5),
        vec![enemy(
            "bug_far",
            2,
            (0, 0),
            json!([
                intent(1, "melee", 1, "north"),
                intent(1, "melee", 1, "north")
            ]),
        )],
        2,
        5,
    );
    level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 2, "y": 2}}]);
    let mut state = game_from_level(level);
    assert_eq!(state.active_spawns.len(), 1);
    assert_eq!(state.active_spawns[0].id, "spawn_t2_2_2");
    {
        let mech = find_unit_mut(&mut state, "mech_a");
        mech.traits.insert(UnitTrait::Armor);
        mech.statuses.insert(UnitStatus::Acid);
    }
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert_eq!(outcome.state.turn, 2);
    let mech = find_unit(&outcome.state, "mech_a");
    assert_eq!(mech.pos, Coord::new(2, 2));
    assert_eq!(mech.hp, 2);
    assert!(mech.traits.contains(&UnitTrait::Armor));
    assert!(mech.statuses.contains(&UnitStatus::Acid));
    assert!(!has_unit(&outcome.state, "spawn_t2_2_2"));
    assert!(outcome.state.tags.contains(&Tag::SpawnBlock));
    assert_eq!(outcome.new_tags, vec![Tag::SpawnBlock]);
    assert!(outcome.state.active_spawns.is_empty());
    assert!(has_unit(&outcome.state, "bug_far"));

    let shielded_state = {
        let mut level = level_value(
            empty_rows(),
            (2, 2),
            (5, 5),
            vec![enemy(
                "bug_far",
                2,
                (0, 0),
                json!([
                    intent(1, "melee", 1, "north"),
                    intent(1, "melee", 1, "north")
                ]),
            )],
            2,
            5,
        );
        level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 2, "y": 2}}]);
        game_from_level(level)
    };
    let mut shielded = shielded_state;
    find_unit_mut(&mut shielded, "mech_a").statuses.insert(UnitStatus::Shield);
    let outcome = end_ok(&shielded);
    let mech = find_unit(&outcome.state, "mech_a");
    assert_eq!(mech.hp, 3);
    assert!(!mech.statuses.contains(&UnitStatus::Shield));
    assert!(outcome.state.tags.contains(&Tag::SpawnBlock));
}

#[test]
fn spawn_block_on_enemy_occupant_damages_but_does_not_tag_spawn_block() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_guard",
            2,
            (2, 2),
            json!([
                intent(1, "melee", 1, "north"),
                intent(1, "melee", 1, "north")
            ]),
        )],
        2,
        5,
    );
    level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 2, "y": 2}}]);
    let state = game_from_level(level);
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert_eq!(outcome.state.turn, 2);
    assert_eq!(find_unit(&outcome.state, "bug_guard").hp, 1);
    assert!(!has_unit(&outcome.state, "spawn_t2_2_2"));
    assert!(!outcome.state.tags.contains(&Tag::SpawnBlock));
    assert!(outcome.new_tags.is_empty());
}

#[test]
fn spawn_emerges_with_fields_gets_ai_intent_and_previews_next_batch() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_far",
            2,
            (0, 5),
            json!([
                intent(1, "melee", 1, "north"),
                intent(1, "melee", 1, "north"),
                intent(1, "melee", 1, "north")
            ]),
        )],
        3,
        5,
    );
    level["spawn_schedule"] = json!([
        {
            "turn": 2,
            "pos": {"x": 2, "y": 2},
            "hp": 3,
            "move_range": 0,
            "enemy_kind": "spitter",
            "base_damage": 2,
            "traits": ["flying"]
        },
        {"turn": 3, "pos": {"x": 3, "y": 3}}
    ]);
    let state = game_from_level(level);
    assert_eq!(state.turn, 1);
    assert_eq!(state.active_spawns.len(), 1);
    assert_eq!(state.active_spawns[0].id, "spawn_t2_2_2");
    let first_end = end_ok(&state);
    assert_eq!(first_end.state.status, GameStatus::Playing);
    assert_eq!(first_end.state.turn, 2);
    let spawned = find_unit(&first_end.state, "spawn_t2_2_2");
    assert_eq!(spawned.side, crate::model::Side::Enemy);
    assert_eq!(spawned.kind, crate::model::UnitKind::Enemy);
    assert_eq!((spawned.hp, spawned.max_hp), (3, 3));
    assert_eq!(spawned.pos, Coord::new(2, 2));
    assert_eq!(spawned.move_range, 0);
    assert_eq!(spawned.base_damage, 2);
    assert_eq!(spawned.enemy_kind, Some(crate::model::EnemyKind::Spitter));
    assert!(spawned.traits.contains(&UnitTrait::Flying));
    assert!(spawned.statuses.is_empty());
    assert!(!spawned.moved);
    assert!(!spawned.acted);
    assert_eq!(spawned.move_origin, None);
    assert!(!spawned.submerged);
    assert!(!spawned.disabled);
    assert_eq!(
        spawned.intent,
        Some(Intent {
            order: 2,
            kind: AttackKind::Projectile,
            damage: 2,
            dir: Direction::North,
            target: None,
            push: false,
            move_to: None,
            attack: false,
        })
    );
    assert_eq!(first_end.state.active_spawns.len(), 1);
    assert_eq!(first_end.state.active_spawns[0].id, "spawn_t3_3_3");
    assert_eq!(first_end.state.active_spawns[0].pos, Coord::new(3, 3));

    let second_end = end_ok(&first_end.state);
    assert_eq!(second_end.state.status, GameStatus::Playing);
    assert_eq!(second_end.state.turn, 3);
    assert!(has_unit(&second_end.state, "spawn_t3_3_3"));
    let new_spawn = find_unit(&second_end.state, "spawn_t3_3_3");
    assert_eq!(new_spawn.enemy_kind, Some(crate::model::EnemyKind::MeleeBug));
    assert_eq!(new_spawn.base_damage, 1);
    assert_eq!(new_spawn.hp, 1);
    assert_eq!(new_spawn.intent.as_ref().map(|intent| intent.order), Some(3));
    assert_eq!(
        new_spawn.intent.as_ref().map(|intent| intent.kind),
        Some(AttackKind::Melee)
    );
    assert!(second_end.state.active_spawns.is_empty());
}

#[test]
fn future_spawn_prevents_win_until_emergence_and_turn_limit() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            1,
            (0, 1),
            json!([
                intent(1, "melee", 1, "north"),
                intent(1, "melee", 1, "north"),
                intent(1, "melee", 1, "north")
            ]),
        )],
        3,
        5,
    );
    level["spawn_schedule"] = json!([{
        "turn": 3,
        "pos": {"x": 4, "y": 4},
        "move_range": 0
    }]);
    let state = game_from_level(level);
    assert!(state.active_spawns.is_empty());
    let killed = act_ok(&state, "mech_a", None, Some(Coord::new(0, 1)));
    assert!(!has_unit(&killed.state, "bug_1"));
    let turn1 = end_ok(&killed.state);
    assert_eq!(turn1.state.status, GameStatus::Playing);
    assert_eq!(turn1.state.turn, 2);
    assert_eq!(turn1.state.active_spawns.len(), 1);
    assert_eq!(turn1.state.active_spawns[0].id, "spawn_t3_4_4");
    assert_eq!(turn1.new_tags, Vec::<Tag>::new());
    let turn2 = end_ok(&turn1.state);
    assert_eq!(turn2.state.status, GameStatus::Playing);
    assert_eq!(turn2.state.turn, 3);
    assert!(has_unit(&turn2.state, "spawn_t3_4_4"));
    let spawned = find_unit(&turn2.state, "spawn_t3_4_4");
    assert_eq!(spawned.pos, Coord::new(4, 4));
    assert_eq!(spawned.intent.as_ref().map(|intent| intent.order), Some(1));
    assert!(turn2.state.active_spawns.is_empty());
    let turn3 = end_ok(&turn2.state);
    assert_eq!(turn3.state.status, GameStatus::Win);
    assert_eq!(turn3.state.turn, 3);
    assert_eq!(turn3.new_tags, vec![Tag::CleanHands]);
}

#[test]
fn lose_skips_turn_advance_emergence_onfire_and_ai_refresh() {
    let mut level = level_value(
        ["B.....", "......", "......", "......", "......", "......"],
        (2, 0),
        (5, 5),
        vec![enemy(
            "bug_breaker",
            2,
            (1, 0),
            json!([
                intent(1, "melee", 1, "west"),
                intent(1, "melee", 1, "west")
            ]),
        )],
        2,
        1,
    );
    level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 4, "y": 4}}]);
    level["tile_statuses"] = json!([{"pos": {"x": 2, "y": 0}, "statuses": ["Fire"]}]);
    let state = game_from_level(level);
    assert_eq!(state.active_spawns.len(), 1);
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Lose);
    assert_eq!(outcome.state.turn, 1);
    assert_eq!(outcome.state.grid_hp, 0);
    assert!(has_unit(&outcome.state, "bug_breaker"));
    assert!(!has_unit(&outcome.state, "spawn_t2_4_4"));
    assert_eq!(outcome.state.active_spawns.len(), 1);
    let mech = find_unit(&outcome.state, "mech_a");
    assert_eq!(mech.hp, 3);
    assert!(!mech.statuses.contains(&UnitStatus::OnFire));
    assert!(outcome.state.tags.is_empty());
    assert!(outcome.new_tags.is_empty());
}

#[test]
fn end_resets_mech_action_state_displaced_and_invalid_webbing() {
    let state = game_full(
        empty_rows(),
        (2, 2),
        (5, 5),
        vec![
            enemy(
                "bug_far",
                2,
                (0, 0),
                json!([
                    intent(1, "melee", 1, "north"),
                    intent(1, "melee", 1, "north")
                ]),
            ),
            enemy(
                "bug_adj",
                2,
                (5, 4),
                json!([
                    intent(2, "melee", 1, "north"),
                    intent(2, "melee", 1, "north")
                ]),
            ),
        ],
        2,
        5,
    );
    let moved_a = act_ok(&state, "mech_a", Some(Coord::new(3, 2)), None).state;
    let attacked_b = act_ok(&moved_a, "mech_b", None, Some(Coord::new(3, 5))).state;
    let mut prepared = attacked_b;
    {
        let mech_b = find_unit_mut(&mut prepared, "mech_b");
        mech_b.moved = true;
        mech_b.move_origin = Some(Coord::new(5, 5));
    }
    prepared
        .displaced_by
        .entry("mech_a".to_string())
        .or_default()
        .insert("pusher".to_string());
    find_unit_mut(&mut prepared, "mech_a")
        .statuses
        .insert(UnitStatus::Webbed);
    find_unit_mut(&mut prepared, "mech_b")
        .statuses
        .insert(UnitStatus::Webbed);
    prepared
        .webbed_by
        .entry("mech_a".to_string())
        .or_default()
        .insert("bug_far".to_string());
    prepared
        .webbed_by
        .entry("mech_b".to_string())
        .or_default()
        .insert("bug_adj".to_string());
    let outcome = end_ok(&prepared);
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert_eq!(outcome.state.turn, 2);
    for id in ["mech_a", "mech_b"] {
        let unit = find_unit(&outcome.state, id);
        assert!(!unit.moved);
        assert!(!unit.acted);
        assert_eq!(unit.move_origin, None);
    }
    assert!(outcome.state.displaced_by.is_empty());
    assert!(!find_unit(&outcome.state, "mech_a")
        .statuses
        .contains(&UnitStatus::Webbed));
    assert!(!outcome.state.webbed_by.contains_key("mech_a"));
    assert!(find_unit(&outcome.state, "mech_b")
        .statuses
        .contains(&UnitStatus::Webbed));
    assert!(outcome
        .state
        .webbed_by
        .get("mech_b")
        .map(|webbers| webbers.contains("bug_adj"))
        .unwrap_or(false));
    assert!(outcome.new_tags.is_empty());
}

#[test]
fn turn_start_onfire_ticks_and_respects_shield_flying_armor_and_acid() {
    let base = || {
        let mut level = level_value(
            empty_rows(),
            (2, 2),
            (5, 5),
            vec![enemy(
                "bug_far",
                2,
                (0, 0),
                json!([
                    intent(1, "melee", 1, "north"),
                    intent(1, "melee", 1, "north"),
                    intent(1, "melee", 1, "north")
                ]),
            )],
            3,
            5,
        );
        level["tile_statuses"] = json!([{"pos": {"x": 2, "y": 2}, "statuses": ["Fire"]}]);
        game_from_level(level)
    };
    let state = base();
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert_eq!(outcome.state.turn, 2);
    let mech = find_unit(&outcome.state, "mech_a");
    assert_eq!(mech.hp, 2);
    assert!(mech.statuses.contains(&UnitStatus::OnFire));
    assert_eq!(find_unit(&outcome.state, "mech_b").hp, 2);
    assert!(outcome.new_tags.is_empty());

    let mut armored = base();
    {
        let mech = find_unit_mut(&mut armored, "mech_a");
        mech.traits.insert(UnitTrait::Armor);
        mech.statuses.insert(UnitStatus::Acid);
    }
    let outcome = end_ok(&armored);
    let mech = find_unit(&outcome.state, "mech_a");
    assert_eq!(mech.hp, 2);
    assert!(mech.statuses.contains(&UnitStatus::OnFire));
    assert!(mech.statuses.contains(&UnitStatus::Acid));

    let mut shielded = base();
    find_unit_mut(&mut shielded, "mech_a")
        .statuses
        .insert(UnitStatus::Shield);
    let outcome = end_ok(&shielded);
    let mech = find_unit(&outcome.state, "mech_a");
    assert_eq!(mech.hp, 3);
    assert!(!mech.statuses.contains(&UnitStatus::Shield));
    assert!(mech.statuses.contains(&UnitStatus::OnFire));

    let mut flying = base();
    find_unit_mut(&mut flying, "mech_a")
        .traits
        .insert(UnitTrait::Flying);
    let outcome = end_ok(&flying);
    let mech = find_unit(&outcome.state, "mech_a");
    assert_eq!(mech.hp, 3);
    assert!(!mech.statuses.contains(&UnitStatus::OnFire));
}

#[test]
fn ai_frozen_enemy_does_not_move_or_get_intent() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![ai_enemy("bug_ai", 2, (1, 0), "melee_bug", 2, 2)],
        1,
        5,
    );
    level["enemies"][0]["statuses"] = json!(["Frozen"]);
    let state = game_from_level(level);
    let bug = find_unit(&state, "bug_ai");
    assert_eq!(bug.pos, Coord::new(1, 0));
    assert_eq!(bug.intent, None);
}

#[test]
fn enemy_artillery_damages_center_and_pushes_four_neighbors_outward() {
    let state = game_full(
        empty_rows(),
        (2, 2),
        (1, 2),
        vec![
            enemy(
                "bug_art",
                2,
                (5, 5),
                json!([{
                    "order": 1,
                    "kind": "artillery",
                    "damage": 2,
                    "dir": "west",
                    "target": {"x": 2, "y": 2},
                    "push": true
                }]),
            ),
            enemy(
                "bug_n",
                2,
                (2, 1),
                json!([intent(2, "melee", 1, "north")]),
            ),
        ],
        1,
        5,
    );
    let outcome = end_ok(&state);
    let mech_a = find_unit(&outcome.state, "mech_a");
    assert_eq!((mech_a.hp, mech_a.pos), (1, Coord::new(2, 2)));
    let mech_b = find_unit(&outcome.state, "mech_b");
    assert_eq!(mech_b.pos, Coord::new(0, 2));
    assert_eq!(mech_b.hp, 2);
    let bug_n = find_unit(&outcome.state, "bug_n");
    assert_eq!(bug_n.pos, Coord::new(2, 0));
    assert_eq!(bug_n.hp, 2);
    assert_eq!(find_unit(&outcome.state, "bug_art").pos, Coord::new(5, 5));
    assert!(outcome.state.displaced_by.is_empty());
}

#[test]
fn enemy_artillery_hits_building_and_tags_friendly_fire_on_enemy_center() {
    let building_state = game_full(
        ["..B...", "......", "......", "......", "......", "......"],
        (0, 0),
        (0, 5),
        vec![enemy(
            "bug_art",
            2,
            (5, 5),
            json!([{
                "order": 1,
                "kind": "artillery",
                "damage": 1,
                "dir": "east",
                "target": {"x": 2, "y": 0},
                "push": false
            }]),
        )],
        1,
        5,
    );
    let building = end_ok(&building_state);
    assert_eq!(building.state.grid_hp, 4);
    assert!(!building.state.tags.contains(&Tag::FriendlyFire));
    assert!(building.new_tags.contains(&Tag::CleanHands));
    assert!(has_unit(&building.state, "bug_art"));

    let friendly_state = game_full(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![
            enemy(
                "bug_art",
                2,
                (5, 4),
                json!([{
                    "order": 1,
                    "kind": "artillery",
                    "damage": 2,
                    "dir": "west",
                    "target": {"x": 2, "y": 2},
                    "push": false
                }]),
            ),
            enemy(
                "bug_victim",
                3,
                (2, 2),
                json!([intent(2, "melee", 1, "north")]),
            ),
        ],
        1,
        5,
    );
    let friendly = end_ok(&friendly_state);
    let victim = find_unit(&friendly.state, "bug_victim");
    assert_eq!(victim.hp, 1);
    assert_eq!(victim.pos, Coord::new(2, 2));
    assert!(friendly.state.tags.contains(&Tag::FriendlyFire));
    assert!(friendly.new_tags.contains(&Tag::FriendlyFire));
    assert!(!friendly.state.tags.contains(&Tag::BodyBlock));
}

#[test]
fn spawn_block_damage_ignores_armor_and_acid() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (5, 4),
            json!([
                intent(1, "melee", 1, "north"),
                intent(2, "melee", 1, "north")
            ]),
        )],
        2,
        5,
    );
    level["mechs"] = json!([
        {"id": "mech_a", "pos": {"x": 0, "y": 0}, "traits": ["Armor"]},
        {"id": "mech_b", "pos": {"x": 5, "y": 5}}
    ]);
    level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 0, "y": 0}}]);
    let mut state = game_from_level(level);
    find_unit_mut(&mut state, "mech_a")
        .statuses
        .insert(UnitStatus::Acid);
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.turn, 2);
    assert_eq!(outcome.state.status, GameStatus::Playing);
    let mech = find_unit(&outcome.state, "mech_a");
    assert_eq!(mech.hp, 2);
    assert_eq!(mech.pos, Coord::new(0, 0));
    assert!(!has_unit(&outcome.state, "spawn_t2_0_0"));
    assert!(outcome.new_tags.contains(&Tag::SpawnBlock));
}

#[test]
fn webber_ai_on_smoke_tile_gets_no_intent_or_web() {
    let mut level = level_value(
        empty_rows(),
        (0, 1),
        (5, 5),
        vec![ai_enemy("bug_web", 2, (0, 0), "webber", 2, 0)],
        1,
        5,
    );
    level["tile_statuses"] = json!([{"pos": {"x": 0, "y": 0}, "statuses": ["Smoke"]}]);
    let state = game_from_level(level);
    let bug = find_unit(&state, "bug_web");
    assert_eq!(bug.intent, None);
    assert_eq!(bug.pos, Coord::new(0, 0));
    assert!(!find_unit(&state, "mech_a")
        .statuses
        .contains(&UnitStatus::Webbed));
    assert!(state.webbed_by.is_empty());
}

#[test]
fn disabled_mechs_block_enemy_movement_and_are_not_ai_mech_targets() {
    let mut state = game_from_level(level_value(
        empty_rows(),
        (1, 1),
        (5, 5),
        vec![ai_enemy("bug_ai", 2, (0, 1), "melee_bug", 1, 3)],
        1,
        5,
    ));
    {
        let wreck = find_unit_mut(&mut state, "mech_a");
        wreck.hp = 0;
        wreck.disabled = true;
    }
    let bug = find_unit(&state, "bug_ai");
    assert!(!super::enemy_move_tiles(&state, bug).contains(&Coord::new(1, 1)));
    assert_eq!(
        super::melee_hits(&state, Coord::new(0, 1), Direction::East),
        (false, false, false)
    );
    assert_eq!(super::nearest_active_mech(&state, Coord::new(0, 1)), Some(9));
}

#[test]
fn webber_ai_without_adjacent_mech_targets_building_without_webbing() {
    let state = game_full(
        ["......", "B.....", "......", "......", "......", "......"],
        (5, 5),
        (4, 5),
        vec![ai_enemy("bug_web", 2, (0, 0), "webber", 1, 0)],
        1,
        5,
    );
    let bug = find_unit(&state, "bug_web");
    let intent = bug.intent.as_ref().expect("webber should aim at building");
    assert_eq!(intent.kind, AttackKind::Melee);
    assert_eq!(intent.dir, Direction::South);
    assert_eq!(intent.damage, 1);
    assert!(state.webbed_by.is_empty());
    assert!(!find_unit(&state, "mech_a")
        .statuses
        .contains(&UnitStatus::Webbed));
    assert!(!find_unit(&state, "mech_b")
        .statuses
        .contains(&UnitStatus::Webbed));
}

#[test]
fn airstrike_damages_units_ignores_armor_acid_and_shield_frozen_block() {
    let mut level = level_value(
        empty_rows(),
        (0, 5),
        (5, 5),
        vec![
            {
                let mut bug = enemy(
                    "bug_armor",
                    5,
                    (1, 1),
                    json!([intent(1, "melee", 1, "north")]),
                );
                bug["traits"] = json!(["Armor"]);
                bug["statuses"] = json!(["Acid"]);
                bug
            },
            {
                let mut bug = enemy(
                    "bug_shield",
                    3,
                    (2, 1),
                    json!([intent(2, "melee", 1, "north")]),
                );
                bug["statuses"] = json!(["Shield"]);
                bug
            },
            {
                let mut bug = enemy(
                    "bug_frozen",
                    3,
                    (3, 1),
                    json!([intent(3, "melee", 1, "north")]),
                );
                bug["statuses"] = json!(["Frozen"]);
                bug
            },
            enemy(
                "bug_victim",
                2,
                (4, 1),
                json!([intent(4, "melee", 1, "north")]),
            ),
        ],
        1,
        5,
    );
    level["hazards"] = json!([{
        "kind": "airstrike",
        "turn": 1,
        "targets": [
            {"x": 1, "y": 1},
            {"x": 2, "y": 1},
            {"x": 3, "y": 1},
            {"x": 4, "y": 1}
        ],
        "damage": 2
    }]);
    let outcome = end_ok(&game_from_level(level));
    assert_eq!(outcome.state.status, GameStatus::Win);
    let armor = find_unit(&outcome.state, "bug_armor");
    assert_eq!(armor.hp, 3);
    assert!(armor.statuses.contains(&UnitStatus::Acid));
    let shielded = find_unit(&outcome.state, "bug_shield");
    assert_eq!(shielded.hp, 3);
    assert!(!shielded.statuses.contains(&UnitStatus::Shield));
    let frozen = find_unit(&outcome.state, "bug_frozen");
    assert_eq!(frozen.hp, 3);
    assert!(!frozen.statuses.contains(&UnitStatus::Frozen));
    assert_eq!(frozen.intent, None);
    assert!(!has_unit(&outcome.state, "bug_victim"));
    assert!(!outcome.state.tags.contains(&Tag::WaterKill));
    assert!(!outcome.state.tags.contains(&Tag::FriendlyFire));
}

#[test]
fn airstrike_lethal_bypasses_shield_frozen_and_skips_disabled_mechs() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (2, 2),
        vec![
            {
                let mut bug = enemy(
                    "bug_shield",
                    3,
                    (1, 1),
                    json!([intent(1, "melee", 1, "north")]),
                );
                bug["statuses"] = json!(["Shield"]);
                bug
            },
            {
                let mut bug = enemy(
                    "bug_frozen",
                    3,
                    (3, 1),
                    json!([intent(2, "melee", 1, "north")]),
                );
                bug["statuses"] = json!(["Frozen"]);
                bug
            },
        ],
        1,
        5,
    );
    level["hazards"] = json!([{
        "kind": "airstrike",
        "turn": 1,
        "targets": [
            {"x": 1, "y": 1},
            {"x": 2, "y": 2},
            {"x": 3, "y": 1}
        ],
        "lethal": true
    }]);
    let mut state = game_from_level(level);
    {
        let disabled = find_unit_mut(&mut state, "mech_b");
        disabled.hp = 0;
        disabled.disabled = true;
        disabled.statuses.clear();
    }
    let outcome = end_ok(&state);
    assert!(!has_unit(&outcome.state, "bug_shield"));
    assert!(!has_unit(&outcome.state, "bug_frozen"));
    let wreck = find_unit(&outcome.state, "mech_b");
    assert!(wreck.disabled);
    assert_eq!(wreck.hp, 0);
    assert_eq!(wreck.pos, Coord::new(2, 2));
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 3);
    assert!(!outcome.state.tags.contains(&Tag::WaterKill));
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn airstrike_damage_two_hits_buildings_and_other_terrain() {
    let mut level = level_value(
        ["......", ".BBMFR", "......", "......", "......", "......"],
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (0, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        7,
    );
    level["building_hp"] = json!([{"pos": {"x": 1, "y": 1}, "hp": 3}]);
    level["hazards"] = json!([{
        "kind": "airstrike",
        "turn": 1,
        "targets": [
            {"x": 1, "y": 1},
            {"x": 2, "y": 1},
            {"x": 3, "y": 1},
            {"x": 4, "y": 1},
            {"x": 5, "y": 1}
        ],
        "damage": 2
    }]);
    let outcome = end_ok(&game_from_level(level));
    assert_eq!(outcome.state.grid_hp, 3);
    assert_eq!(outcome.state.terrain[1][1], Terrain::Building);
    assert_eq!(outcome.state.building_hp.get(&Coord::new(1, 1)), Some(&1));
    assert_eq!(outcome.state.building_hp.len(), 1);
    assert_eq!(outcome.state.terrain[2][1], Terrain::Plain);
    assert!(!outcome.state.building_hp.contains_key(&Coord::new(2, 1)));
    assert_eq!(outcome.state.terrain[3][1], Terrain::Plain);
    assert_eq!(outcome.state.terrain[4][1], Terrain::Plain);
    assert!(super::tile_has_status(
        &outcome.state,
        Coord::new(4, 1),
        TileStatus::Fire
    ));
    assert_eq!(outcome.state.terrain[5][1], Terrain::Chasm);
}

#[test]
fn airstrike_processes_units_before_cracked_collapse_deterministically() {
    for (lethal, expect_water_kill) in [(true, false), (false, true)] {
        let mut level = level_value(
            empty_rows(),
            (0, 5),
            (5, 5),
            vec![{
                let mut bug = enemy(
                    "bug_1",
                    3,
                    (1, 1),
                    json!([intent(1, "melee", 1, "north")]),
                );
                bug["statuses"] = json!(["Shield"]);
                bug
            }],
            1,
            5,
        );
        level["hazards"] = json!([{
            "kind": "airstrike",
            "turn": 1,
            "targets": [{"x": 1, "y": 1}],
            "damage": 2,
            "lethal": lethal
        }]);
        let mut state = game_from_level(level);
        state.terrain[1][1] = Terrain::Cracked;
        let outcome = end_ok(&state);
        assert!(!has_unit(&outcome.state, "bug_1"));
        assert_eq!(outcome.state.terrain[1][1], Terrain::Chasm);
        assert_eq!(outcome.state.tags.contains(&Tag::WaterKill), expect_water_kill);
        assert_eq!(outcome.new_tags.contains(&Tag::WaterKill), expect_water_kill);
    }
}

#[test]
fn tidal_wave_row_sweeps_buildings_fire_enemies_and_submerges_mechs() {
    let mut level = level_value(
        ["......", "......", "B....B", "......", "......", "......"],
        (0, 0),
        (5, 5),
        vec![
            enemy(
                "bug_row",
                2,
                (1, 2),
                json!([intent(1, "melee", 1, "north")]),
            ),
            {
                let mut bug = enemy(
                    "bug_fly",
                    2,
                    (4, 2),
                    json!([intent(2, "melee", 1, "north")]),
                );
                bug["traits"] = json!(["Flying"]);
                bug["statuses"] = json!(["OnFire"]);
                bug
            },
        ],
        1,
        7,
    );
    level["mechs"] = json!([
        {"id": "mech_a", "pos": {"x": 2, "y": 2}},
        {"id": "mech_b", "pos": {"x": 3, "y": 2}, "traits": ["Flying"]}
    ]);
    level["building_hp"] = json!([{"pos": {"x": 0, "y": 2}, "hp": 2}]);
    level["tile_statuses"] = json!([
        {"pos": {"x": 1, "y": 2}, "statuses": ["Fire"]},
        {"pos": {"x": 2, "y": 2}, "statuses": ["Smoke", "Acid"]}
    ]);
    level["hazards"] = json!([{
        "kind": "tidal_wave",
        "turn": 1,
        "axis": "row",
        "index": 2
    }]);
    level["submerged_mechs"] = json!(true);
    let mut state = game_from_level(level);
    assert_eq!(state.building_hp.len(), 2);
    assert_eq!(state.building_hp.get(&Coord::new(0, 2)), Some(&2));
    find_unit_mut(&mut state, "mech_a")
        .statuses
        .insert(UnitStatus::OnFire);
    find_unit_mut(&mut state, "mech_b")
        .statuses
        .insert(UnitStatus::OnFire);

    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.state.grid_hp, 7);
    assert!(outcome.state.building_hp.is_empty());
    for x in 0..6 {
        assert_eq!(outcome.state.terrain[x as usize][2], Terrain::Water);
    }
    assert_eq!(outcome.state.terrain[0][1], Terrain::Plain);
    assert!(!has_unit(&outcome.state, "bug_row"));
    let fly = find_unit(&outcome.state, "bug_fly");
    assert_eq!(fly.hp, 2);
    assert_eq!(fly.pos, Coord::new(4, 2));
    assert!(!fly.submerged);
    assert!(!fly.statuses.contains(&UnitStatus::OnFire));
    let mech_a = find_unit(&outcome.state, "mech_a");
    assert_eq!(mech_a.pos, Coord::new(2, 2));
    assert_eq!(mech_a.hp, 3);
    assert!(mech_a.submerged);
    assert!(!mech_a.statuses.contains(&UnitStatus::OnFire));
    let mech_b = find_unit(&outcome.state, "mech_b");
    assert_eq!(mech_b.pos, Coord::new(3, 2));
    assert!(!mech_b.submerged);
    assert!(!mech_b.statuses.contains(&UnitStatus::OnFire));
    assert!(outcome.state.tags.contains(&Tag::WaterKill));
    assert!(outcome.new_tags.contains(&Tag::WaterKill));
    assert!(!super::tile_has_status(
        &outcome.state,
        Coord::new(1, 2),
        TileStatus::Fire
    ));
    let kept = outcome
        .state
        .tile_statuses
        .get(&Coord::new(2, 2))
        .expect("smoke and acid remain on water");
    assert!(kept.contains(&TileStatus::Smoke));
    assert!(kept.contains(&TileStatus::Acid));
    assert!(!kept.contains(&TileStatus::Fire));
}

#[test]
fn tidal_wave_column_kills_mechs_and_removes_disabled_wreck_while_flying_survives() {
    let mut level = level_value(
        ["..B...", "......", "......", "......", "......", "......"],
        (2, 1),
        (2, 4),
        vec![
            enemy(
                "bug_col",
                2,
                (2, 2),
                json!([intent(1, "melee", 1, "north")]),
            ),
            {
                let mut bug = enemy(
                    "bug_fly",
                    2,
                    (2, 5),
                    json!([intent(2, "melee", 1, "north")]),
                );
                bug["traits"] = json!(["Flying"]);
                bug["statuses"] = json!(["OnFire"]);
                bug
            },
        ],
        1,
        5,
    );
    level["building_hp"] = json!([{"pos": {"x": 2, "y": 0}, "hp": 3}]);
    level["hazards"] = json!([{
        "kind": "tidal_wave",
        "turn": 1,
        "axis": "column",
        "index": 2
    }]);
    let mut state = game_from_level(level);
    assert_eq!(state.building_hp.get(&Coord::new(2, 0)), Some(&3));
    {
        let wreck = find_unit_mut(&mut state, "mech_b");
        wreck.hp = 0;
        wreck.disabled = true;
        wreck.statuses.clear();
    }
    find_unit_mut(&mut state, "mech_a")
        .statuses
        .insert(UnitStatus::OnFire);

    let outcome = end_ok(&state);
    assert_eq!(outcome.state.status, GameStatus::Lose);
    assert_eq!(outcome.state.grid_hp, 5);
    assert!(outcome.state.building_hp.is_empty());
    for y in 0..6 {
        assert_eq!(outcome.state.terrain[2][y as usize], Terrain::Water);
    }
    assert_eq!(outcome.state.terrain[1][1], Terrain::Plain);
    assert_eq!(outcome.state.terrain[3][2], Terrain::Plain);
    assert!(!has_unit(&outcome.state, "mech_a"));
    assert!(!has_unit(&outcome.state, "mech_b"));
    assert!(!has_unit(&outcome.state, "bug_col"));
    let fly = find_unit(&outcome.state, "bug_fly");
    assert_eq!(fly.hp, 2);
    assert_eq!(fly.pos, Coord::new(2, 5));
    assert!(!fly.submerged);
    assert!(!fly.statuses.contains(&UnitStatus::OnFire));
    assert!(outcome.state.tags.contains(&Tag::WaterKill));
    assert!(outcome.new_tags.contains(&Tag::WaterKill));
    assert!(!outcome.state.tags.contains(&Tag::CleanHands));
}

#[test]
fn tidal_wave_removes_disabled_flying_and_walking_wrecks_before_flying_check() {
    for (axis, positions) in [
        ("row", [(0, 1), (1, 1), (2, 1)]),
        ("column", [(1, 0), (1, 1), (1, 2)]),
    ] {
        let mut level = level_value(
            empty_rows(),
            (4, 4),
            (5, 5),
            vec![enemy(
                "bug_safe",
                2,
                (5, 5),
                json!([
                    intent(1, "melee", 1, "north"),
                    intent(2, "melee", 1, "north")
                ]),
            )],
            2,
            5,
        );
        level["mechs"] = json!([
            {"id": "mech_fly_active", "pos": {"x": positions[0].0, "y": positions[0].1}, "traits": ["Flying"]},
            {"id": "mech_fly_wreck", "pos": {"x": positions[1].0, "y": positions[1].1}, "traits": ["Flying"]},
            {"id": "mech_wreck", "pos": {"x": positions[2].0, "y": positions[2].1}}
        ]);
        level["hazards"] = json!([{
            "kind": "tidal_wave",
            "turn": 1,
            "axis": axis,
            "index": 1
        }]);
        let mut state = game_from_level(level);
        {
            let active = find_unit_mut(&mut state, "mech_fly_active");
            active.statuses.insert(UnitStatus::OnFire);
            active.submerged = true;
        }
        for id in ["mech_fly_wreck", "mech_wreck"] {
            let wreck = find_unit_mut(&mut state, id);
            wreck.hp = 0;
            wreck.disabled = true;
            wreck.statuses.insert(UnitStatus::OnFire);
        }

        let outcome = end_ok(&state);
        assert_eq!(outcome.state.status, GameStatus::Playing);
        assert_eq!(outcome.state.turn, 2);
        assert!(!has_unit(&outcome.state, "mech_fly_wreck"));
        assert!(!has_unit(&outcome.state, "mech_wreck"));
        let active = find_unit(&outcome.state, "mech_fly_active");
        assert_eq!(active.hp, 3);
        assert_eq!(active.pos, Coord::new(positions[0].0, positions[0].1));
        assert!(!active.submerged);
        assert!(!active.statuses.contains(&UnitStatus::OnFire));
        assert!(has_unit(&outcome.state, "bug_safe"));
        assert!(!outcome.state.tags.contains(&Tag::WaterKill));
        if axis == "row" {
            for x in 0..6 {
                assert_eq!(outcome.state.terrain[x][1], Terrain::Water);
            }
        } else {
            for y in 0..6 {
                assert_eq!(outcome.state.terrain[1][y], Terrain::Water);
            }
        }
    }
}

#[test]
fn hazard_kills_enemy_before_attack_and_lethal_removes_all_mechs_for_lose() {
    let mut attack_level = level_value(
        empty_rows(),
        (2, 1),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (1, 1),
            json!([intent(1, "melee", 1, "east")]),
        )],
        1,
        5,
    );
    attack_level["hazards"] = json!([{
        "kind": "airstrike",
        "turn": 1,
        "targets": [{"x": 1, "y": 1}],
        "lethal": true
    }]);
    let outcome = end_ok(&game_from_level(attack_level));
    assert!(!has_unit(&outcome.state, "bug_1"));
    assert_eq!(find_unit(&outcome.state, "mech_a").hp, 3);
    assert_eq!(find_unit(&outcome.state, "mech_a").pos, Coord::new(2, 1));
    assert_eq!(outcome.state.status, GameStatus::Win);

    let mut lose_level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_1",
            2,
            (2, 2),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    lose_level["disabled_mechs"] = json!(true);
    lose_level["hazards"] = json!([{
        "kind": "airstrike",
        "turn": 1,
        "targets": [{"x": 0, "y": 0}, {"x": 5, "y": 5}],
        "lethal": true
    }]);
    let outcome = end_ok(&game_from_level(lose_level));
    assert_eq!(outcome.state.status, GameStatus::Lose);
    assert!(!has_unit(&outcome.state, "mech_a"));
    assert!(!has_unit(&outcome.state, "mech_b"));
    assert!(has_unit(&outcome.state, "bug_1"));
    assert!(!outcome.state.tags.contains(&Tag::CleanHands));
    assert!(!outcome.state.tags.contains(&Tag::WaterKill));
}

#[test]
fn end_resolution_reports_hazard_enemy_and_spawn_steps_in_order() {
    let mut level = level_value(
        empty_rows(),
        (3, 3),
        (5, 5),
        vec![
            enemy(
                "bug_dead",
                1,
                (1, 1),
                json!([
                    intent(1, "melee", 1, "east"),
                    intent(1, "melee", 1, "east")
                ]),
            ),
            enemy(
                "bug_spit",
                2,
                (0, 3),
                json!([
                    intent(2, "projectile", 1, "east"),
                    intent(2, "projectile", 1, "east")
                ]),
            ),
        ],
        2,
        5,
    );
    level["hazards"] = json!([{
        "kind": "airstrike",
        "turn": 1,
        "targets": [{"x": 1, "y": 1}]
    }]);
    level["spawn_schedule"] = json!([
        {"turn": 2, "pos": {"x": 0, "y": 3}},
        {"turn": 2, "pos": {"x": 5, "y": 5}},
        {"turn": 2, "pos": {"x": 0, "y": 5}}
    ]);
    let state = game_from_level(level);

    let detailed = super::apply_end_with_resolution(&state).expect("detailed end should succeed");
    let legacy = end_ok(&state);
    assert_eq!(detailed.outcome, legacy);
    assert_eq!(detailed.resolution.version, crate::model::END_RESOLUTION_VERSION);
    let steps = &detailed.resolution.steps;
    assert_eq!(steps.len(), 6, "{steps:#?}");

    match &steps[0] {
        EndStep::Hazard { hazard, state_after } => {
            assert_eq!(hazard.turn(), 1);
            assert!(!has_unit(state_after, "bug_dead"));
            assert_eq!(find_unit(state_after, "mech_a").hp, 3);
            assert_eq!(state_after.turn, 1);
        }
        other => panic!("expected hazard step, got {other:?}"),
    }
    match &steps[1] {
        EndStep::Enemy {
            actor_id,
            outcome: EndEnemyOutcome::Resolved { state_after },
            ..
        } => {
            assert_eq!(actor_id, "bug_spit");
            assert_eq!(find_unit(state_after, "mech_a").hp, 2);
            assert_eq!(find_unit(state_after, "bug_spit").hp, 2);
            assert!(!has_unit(state_after, "bug_dead"));
        }
        other => panic!("expected resolved enemy step, got {other:?}"),
    }
    match &steps[2] {
        EndStep::Spawn {
            spawn,
            outcome: EndSpawnOutcome::Blocked { occupant_id, state_after },
        } => {
            assert_eq!(spawn.id, "spawn_t2_0_3");
            assert_eq!(occupant_id, "bug_spit");
            assert_eq!(find_unit(state_after, "bug_spit").hp, 1);
        }
        other => panic!("expected blocked enemy-occupant spawn, got {other:?}"),
    }
    match &steps[3] {
        EndStep::Spawn {
            spawn,
            outcome: EndSpawnOutcome::Spawned { state_after },
        } => {
            assert_eq!(spawn.id, "spawn_t2_0_5");
            let spawned = find_unit(state_after, "spawn_t2_0_5");
            assert_eq!(spawned.pos, Coord::new(0, 5));
            assert_eq!(spawned.intent, None);
        }
        other => panic!("expected spawned step, got {other:?}"),
    }
    match &steps[4] {
        EndStep::Spawn {
            spawn,
            outcome: EndSpawnOutcome::Blocked { occupant_id, state_after },
        } => {
            assert_eq!(spawn.id, "spawn_t2_5_5");
            assert_eq!(occupant_id, "mech_b");
            assert_eq!(find_unit(state_after, "mech_b").hp, 1);
        }
        other => panic!("expected blocked mech-occupant spawn, got {other:?}"),
    }
    match &steps[5] {
        EndStep::Start {
            actor_id,
            intent,
            state_after,
        } => {
            assert_eq!(actor_id, "spawn_t2_0_5");
            assert_eq!(
                intent,
                &Some(Intent {
                    order: 3,
                    kind: AttackKind::Melee,
                    damage: 1,
                    dir: Direction::East,
                    target: None,
                    push: false,
                    move_to: None,
                    attack: false,
                })
            );
            assert_eq!(
                find_unit(state_after, "spawn_t2_0_5").pos,
                Coord::new(1, 3)
            );
            assert_eq!(state_after, &detailed.outcome.state);
        }
        other => panic!("expected next-turn start step, got {other:?}"),
    }
    assert!(find_unit(&detailed.outcome.state, "spawn_t2_0_5")
        .intent
        .is_some());
    assert!(!has_unit(&detailed.outcome.state, "bug_dead"));
    assert_eq!(detailed.outcome.state.turn, 2);
    assert!(detailed.outcome.state.tags.contains(&Tag::SpawnBlock));
    assert_eq!(detailed.outcome.new_tags, vec![Tag::SpawnBlock]);
    assert!(has_unit(&state, "bug_dead"));
}

#[test]
fn end_resolution_reports_start_step_when_start_only_clears_move_to() {
    let level = level_value(
        empty_rows(),
        (5, 4),
        (5, 5),
        vec![enemy(
            "bug_stay",
            2,
            (2, 2),
            json!([
                {"order": 1, "kind": "melee", "damage": 1, "dir": "south", "attack": false},
                {"order": 2, "kind": "melee", "damage": 1, "dir": "south", "attack": false, "move_to": {"x": 2, "y": 2}}
            ]),
        )],
        2,
        5,
    );
    let state = game_from_level(level);
    let detailed = super::apply_end_with_resolution(&state).expect("detailed end should succeed");
    let steps = &detailed.resolution.steps;
    assert_eq!(steps.len(), 2, "{steps:#?}");
    match &steps[1] {
        EndStep::Start {
            actor_id,
            intent,
            state_after,
        } => {
            assert_eq!(actor_id, "bug_stay");
            assert_eq!(
                intent.as_ref().map(|intent| intent.move_to),
                Some(None)
            );
            assert_eq!(find_unit(state_after, "bug_stay").pos, Coord::new(2, 2));
            assert_eq!(state_after, &detailed.outcome.state);
        }
        other => panic!("expected start step, got {other:?}"),
    }
}

#[test]
fn end_resolution_reports_skipped_enemy_reason_and_intent() {
    let level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug_frozen",
            2,
            (2, 2),
            json!([
                intent(1, "melee", 1, "east"),
                intent(1, "melee", 1, "east")
            ]),
        )],
        2,
        5,
    );
    let mut state = game_from_level(level);
    find_unit_mut(&mut state, "bug_frozen")
        .statuses
        .insert(UnitStatus::Frozen);
    let detailed = super::apply_end_with_resolution(&state).expect("detailed end should succeed");
    let (actor_id, intent, outcome) = detailed
        .resolution
        .steps
        .iter()
        .find_map(|step| match step {
            EndStep::Enemy {
                actor_id,
                intent,
                outcome,
            } => Some((actor_id, intent, outcome)),
            _ => None,
        })
        .expect("skipped enemy step");
    assert_eq!(actor_id, "bug_frozen");
    assert_eq!(intent.as_ref().map(|intent| intent.order), Some(1));
    assert!(matches!(
        outcome,
        EndEnemyOutcome::Skipped {
            reason: OpeningSkipReason::Frozen
        }
    ));
    assert_eq!(find_unit(&detailed.outcome.state, "bug_frozen").hp, 2);
}

#[test]
fn end_resolution_marks_unstandable_spawn_as_skipped() {
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy(
            "bug",
            2,
            (3, 3),
            json!([
                intent(1, "melee", 1, "east"),
                intent(1, "melee", 1, "east")
            ]),
        )],
        2,
        5,
    );
    level["spawn_schedule"] = json!([{"turn": 2, "pos": {"x": 2, "y": 2}}]);
    let mut state = game_from_level(level);
    state.terrain[2][2] = Terrain::Water;
    let detailed = super::apply_end_with_resolution(&state).expect("detailed end should succeed");
    let spawn = detailed
        .resolution
        .steps
        .iter()
        .find_map(|step| match step {
            EndStep::Spawn {
                spawn,
                outcome:
                    EndSpawnOutcome::Skipped {
                        reason: SpawnSkipReason::NotStandable,
                    },
            } => Some(spawn),
            _ => None,
        })
        .expect("skipped spawn should be reported");
    assert_eq!(spawn.id, "spawn_t2_2_2");
    assert!(!has_unit(&detailed.outcome.state, "spawn_t2_2_2"));
    assert!(!detailed.outcome.state.tags.contains(&Tag::SpawnBlock));
}

#[test]
fn same_turn_hazards_resolve_in_stable_configured_order() {
    let mut level = level_value(
        empty_rows(),
        (0, 1),
        (5, 1),
        vec![enemy(
            "bug_1",
            2,
            (2, 0),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    level["hazards"] = json!([
        {"kind": "tidal_wave", "turn": 1, "axis": "row", "index": 0},
        {"kind": "airstrike", "turn": 1, "targets": [{"x": 2, "y": 0}], "lethal": true}
    ]);
    let outcome = end_ok(&game_from_level(level));
    assert!(!has_unit(&outcome.state, "bug_1"));
    assert!(outcome.state.tags.contains(&Tag::WaterKill));
    for x in 0..6 {
        assert_eq!(outcome.state.terrain[x as usize][0], Terrain::Water);
    }
    assert_eq!(outcome.state.grid_hp, 5);
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn pending_hazards_preview_transitions_and_terminal_retention() {
    let intents = json!([
        intent(1, "melee", 1, "north"),
        intent(2, "melee", 1, "north"),
        intent(3, "melee", 1, "north")
    ]);
    let mut level = level_value(
        empty_rows(),
        (0, 0),
        (5, 5),
        vec![enemy("bug_1", 2, (4, 4), intents)],
        3,
        5,
    );
    level["hazards"] = json!([
        {"kind": "airstrike", "turn": 3, "targets": [{"x": 3, "y": 3}], "damage": 1},
        {"kind": "tidal_wave", "turn": 1, "axis": "row", "index": 1},
        {"kind": "tidal_wave", "turn": 2, "axis": "column", "index": 3},
        {"kind": "airstrike", "turn": 1, "targets": [{"x": 2, "y": 2}], "damage": 1}
    ]);
    let state = game_from_level(level);
    assert_eq!(state.turn, 1);
    assert_eq!(state.hazards.len(), 4);
    assert_eq!(
        state.hazards.iter().map(HazardEvent::turn).collect::<Vec<_>>(),
        vec![1, 1, 2, 3]
    );
    assert_eq!(
        state.pending_hazards.iter().map(HazardEvent::turn).collect::<Vec<_>>(),
        vec![1, 1, 2]
    );
    assert!(matches!(
        &state.hazards[0],
        HazardEvent::TidalWave { axis: TideAxis::Row, index: 1, .. }
    ));
    assert!(matches!(
        &state.hazards[1],
        HazardEvent::Airstrike { targets, .. } if targets == &vec![Coord::new(2, 2)]
    ));
    assert!(matches!(
        &state.hazards[2],
        HazardEvent::TidalWave { axis: TideAxis::Column, index: 3, .. }
    ));
    assert!(matches!(
        &state.hazards[3],
        HazardEvent::Airstrike { targets, .. } if targets == &vec![Coord::new(3, 3)]
    ));

    let turn2 = end_ok(&state);
    assert_eq!(turn2.state.turn, 2);
    assert_eq!(turn2.state.status, GameStatus::Playing);
    assert_eq!(
        turn2
            .state
            .pending_hazards
            .iter()
            .map(HazardEvent::turn)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    assert!(matches!(
        &turn2.state.pending_hazards[0],
        HazardEvent::TidalWave { axis: TideAxis::Column, index: 3, .. }
    ));
    assert!(matches!(
        &turn2.state.pending_hazards[1],
        HazardEvent::Airstrike { targets, .. } if targets == &vec![Coord::new(3, 3)]
    ));
    assert_eq!(turn2.state.terrain[0][1], Terrain::Water);
    assert_eq!(turn2.state.terrain[3][0], Terrain::Plain);

    let turn3 = end_ok(&turn2.state);
    assert_eq!(turn3.state.turn, 3);
    assert_eq!(turn3.state.status, GameStatus::Playing);
    assert_eq!(
        turn3
            .state
            .pending_hazards
            .iter()
            .map(HazardEvent::turn)
            .collect::<Vec<_>>(),
        vec![3]
    );
    assert!(matches!(
        &turn3.state.pending_hazards[0],
        HazardEvent::Airstrike { targets, .. } if targets == &vec![Coord::new(3, 3)]
    ));
    for y in 0..6 {
        assert_eq!(turn3.state.terrain[3][y as usize], Terrain::Water);
    }

    let finished = end_ok(&turn3.state);
    assert_eq!(finished.state.status, GameStatus::Win);
    assert_eq!(finished.state.turn, 3);
    assert_eq!(finished.state.pending_hazards.len(), 1);
    assert!(matches!(
        &finished.state.pending_hazards[0],
        HazardEvent::Airstrike { targets, .. } if targets == &vec![Coord::new(3, 3)]
    ));
}

#[test]
fn enemy_melee_and_projectile_building_hits_decrement_and_destroy_building_hp() {
    let state = game_full(
        ["..B.B.", "......", "......", "......", "......", "......"],
        (0, 5),
        (5, 5),
        vec![
            enemy(
                "bug_melee",
                2,
                (1, 0),
                json!([intent(1, "melee", 1, "east")]),
            ),
            enemy(
                "bug_proj",
                2,
                (4, 2),
                json!([intent(2, "projectile", 1, "north")]),
            ),
        ],
        1,
        5,
    );
    assert_eq!(state.building_hp.len(), 2);
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.grid_hp, 3);
    assert_eq!(outcome.state.terrain[2][0], Terrain::Plain);
    assert_eq!(outcome.state.terrain[4][0], Terrain::Plain);
    assert!(outcome.state.building_hp.is_empty());
    assert_eq!(outcome.state.status, GameStatus::Win);
}

#[test]
fn partial_static_intents_resume_ai_on_later_turns() {
    let mut partial = ai_enemy("bug_partial", 2, (0, 0), "melee_bug", 1, 3);
    partial["intents"] = json!([{
        "order": 9,
        "kind": "melee",
        "damage": 1,
        "dir": "north",
        "attack": false
    }]);
    let state = game_full(empty_rows(), (0, 2), (5, 5), vec![partial], 2, 5);
    let bug = find_unit(&state, "bug_partial");
    assert_eq!(bug.intent.as_ref().map(|intent| intent.order), Some(9));
    assert_eq!(bug.intent.as_ref().map(|intent| intent.attack), Some(false));
    let outcome = end_ok(&state);
    assert_eq!(outcome.state.turn, 2);
    let bug = find_unit(&outcome.state, "bug_partial");
    assert_eq!(bug.pos, Coord::new(0, 1));
    let intent = bug.intent.as_ref().expect("AI intent resumes on turn 2");
    assert_eq!(intent.order, 1);
    assert_eq!(intent.dir, Direction::South);
    assert_eq!(intent.move_to, None);
    assert!(intent.attack);
    assert_eq!(intent.damage, 1);
}

#[test]
fn flying_and_webber_move_ranges_reach_new_tiles() {
    let mut flying_level = level_value(
        empty_rows(),
        (5, 5),
        (4, 5),
        vec![ai_enemy("bug_fly", 2, (0, 0), "melee_bug", 1, 4)],
        1,
        5,
    );
    flying_level["enemies"][0]["traits"] = json!(["Flying"]);
    let mut flying_state = game_from_level(flying_level.clone());
    find_unit_mut(&mut flying_state, "bug_fly").pos = Coord::new(0, 0);
    let flying_bug = find_unit(&flying_state, "bug_fly");
    let tiles = super::enemy_move_tiles(&flying_state, flying_bug);
    assert!(tiles.contains(&Coord::new(4, 0)));
    flying_level["enemies"][0]["move_range"] = json!(3);
    let mut old_flying = game_from_level(flying_level);
    find_unit_mut(&mut old_flying, "bug_fly").pos = Coord::new(0, 0);
    let old_bug = find_unit(&old_flying, "bug_fly");
    assert!(!super::enemy_move_tiles(&old_flying, old_bug).contains(&Coord::new(4, 0)));

    let mut web_level = level_value(
        empty_rows(),
        (5, 5),
        (4, 5),
        vec![ai_enemy("bug_web", 2, (0, 0), "webber", 1, 3)],
        1,
        5,
    );
    let mut web_state = game_from_level(web_level.clone());
    find_unit_mut(&mut web_state, "bug_web").pos = Coord::new(0, 0);
    let web = find_unit(&web_state, "bug_web");
    assert!(super::enemy_move_tiles(&web_state, web).contains(&Coord::new(3, 0)));
    web_level["enemies"][0]["move_range"] = json!(2);
    let mut old_web = game_from_level(web_level);
    find_unit_mut(&mut old_web, "bug_web").pos = Coord::new(0, 0);
    let old_web_bug = find_unit(&old_web, "bug_web");
    assert!(!super::enemy_move_tiles(&old_web, old_web_bug).contains(&Coord::new(3, 0)));
}

#[test]
fn leap_enemy_traverses_barriers_and_lands_by_ground_rules() {
    let mut leap_level = level_value(
        [".MB...", "W.....", "H.....", "M.....", "B.....", "......"],
        (1, 1),
        (5, 5),
        vec![ai_enemy("bug_leap", 2, (0, 0), "melee_bug", 1, 3)],
        1,
        5,
    );
    leap_level["enemies"][0]["traits"] = json!(["Leap"]);
    let mut state = game_from_level(leap_level);
    find_unit_mut(&mut state, "bug_leap").pos = Coord::new(0, 0);
    let bug = find_unit(&state, "bug_leap");
    assert_eq!(
        super::enemy_move_tiles(&state, bug),
        vec![
            Coord::new(0, 0),
            Coord::new(3, 0),
            Coord::new(2, 1),
            Coord::new(1, 2),
        ]
    );
    let mut ground = state.clone();
    find_unit_mut(&mut ground, "bug_leap")
        .traits
        .remove(&UnitTrait::Leap);
    let ground_bug = find_unit(&ground, "bug_leap");
    assert_eq!(
        super::enemy_move_tiles(&ground, ground_bug),
        vec![Coord::new(0, 0)]
    );
}

#[test]
fn leap_units_keep_ground_fire_and_tidal_semantics() {
    let mut fire_level = level_value(
        empty_rows(),
        (0, 1),
        (5, 1),
        vec![enemy(
            "bug_far",
            2,
            (5, 5),
            json!([intent(1, "melee", 1, "north")]),
        )],
        1,
        5,
    );
    fire_level["mechs"] = json!([
        {"id": "mech_leap", "pos": {"x": 0, "y": 1}, "traits": ["Leap"]},
        {"id": "mech_fly", "pos": {"x": 5, "y": 1}, "traits": ["Flying"]}
    ]);
    fire_level["tile_statuses"] = json!([
        {"pos": {"x": 1, "y": 1}, "statuses": ["Fire"]},
        {"pos": {"x": 4, "y": 1}, "statuses": ["Fire"]}
    ]);
    let fire_state = game_from_level(fire_level);
    let leap_moved = act_ok(&fire_state, "mech_leap", Some(Coord::new(1, 1)), None);
    assert!(find_unit(&leap_moved.state, "mech_leap")
        .statuses
        .contains(&UnitStatus::OnFire));
    let fly_moved = act_ok(&fire_state, "mech_fly", Some(Coord::new(4, 1)), None);
    assert!(!find_unit(&fly_moved.state, "mech_fly")
        .statuses
        .contains(&UnitStatus::OnFire));

    let mut tick_level = level_value(
        empty_rows(),
        (1, 1),
        (4, 1),
        vec![enemy(
            "bug_far",
            2,
            (5, 5),
            json!([
                intent(1, "melee", 1, "north"),
                intent(1, "melee", 1, "north")
            ]),
        )],
        2,
        5,
    );
    tick_level["mechs"] = json!([
        {"id": "mech_leap", "pos": {"x": 1, "y": 1}, "traits": ["Leap"]},
        {"id": "mech_fly", "pos": {"x": 4, "y": 1}, "traits": ["Flying"]}
    ]);
    tick_level["tile_statuses"] = json!([
        {"pos": {"x": 1, "y": 1}, "statuses": ["Fire"]},
        {"pos": {"x": 4, "y": 1}, "statuses": ["Fire"]}
    ]);
    let outcome = end_ok(&game_from_level(tick_level));
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert_eq!(outcome.state.turn, 2);
    let leap = find_unit(&outcome.state, "mech_leap");
    assert_eq!(leap.hp, 2);
    assert!(leap.statuses.contains(&UnitStatus::OnFire));
    let fly = find_unit(&outcome.state, "mech_fly");
    assert_eq!(fly.hp, 3);
    assert!(!fly.statuses.contains(&UnitStatus::OnFire));

    let mut tidal_level = level_value(
        empty_rows(),
        (1, 1),
        (4, 1),
        vec![
            {
                let mut bug = ai_enemy("bug_leap", 2, (2, 1), "melee_bug", 1, 0);
                bug["traits"] = json!(["Leap"]);
                bug
            },
            enemy(
                "bug_far",
                2,
                (5, 5),
                json!([
                    intent(1, "melee", 1, "north"),
                    intent(1, "melee", 1, "north")
                ]),
            ),
        ],
        2,
        5,
    );
    tidal_level["mechs"] = json!([
        {"id": "mech_leap", "pos": {"x": 1, "y": 1}, "traits": ["Leap"]},
        {"id": "mech_fly", "pos": {"x": 4, "y": 1}, "traits": ["Flying"]}
    ]);
    tidal_level["hazards"] = json!([{
        "kind": "tidal_wave",
        "turn": 1,
        "axis": "row",
        "index": 1
    }]);
    let outcome = end_ok(&game_from_level(tidal_level));
    assert_eq!(outcome.state.status, GameStatus::Playing);
    assert_eq!(outcome.state.turn, 2);
    assert!(!has_unit(&outcome.state, "mech_leap"));
    assert!(!has_unit(&outcome.state, "bug_leap"));
    let fly = find_unit(&outcome.state, "mech_fly");
    assert_eq!(fly.pos, Coord::new(4, 1));
    assert!(!fly.submerged);
    assert!(outcome.state.tags.contains(&Tag::WaterKill));
    for x in 0..6 {
        assert_eq!(outcome.state.terrain[x as usize][1], Terrain::Water);
    }
}

#[test]
fn combat_preview_window_keeps_only_next_spawn_and_current_next_hazard() {
    let intents = json!([
        intent(1, "melee", 1, "north"),
        intent(1, "melee", 1, "north"),
        intent(1, "melee", 1, "north"),
        intent(1, "melee", 1, "north")
    ]);
    let mut level = level_value(
        empty_rows(),
        (0, 5),
        (5, 5),
        vec![enemy("bug_far", 2, (5, 0), intents)],
        4,
        5,
    );
    level["spawn_schedule"] = json!([
        {"turn": 2, "pos": {"x": 1, "y": 1}},
        {"turn": 3, "pos": {"x": 2, "y": 2}},
        {"turn": 4, "pos": {"x": 3, "y": 3}}
    ]);
    level["hazards"] = json!([
        {"kind": "airstrike", "turn": 1, "targets": [{"x": 4, "y": 4}]},
        {"kind": "airstrike", "turn": 2, "targets": [{"x": 4, "y": 3}]},
        {"kind": "airstrike", "turn": 3, "targets": [{"x": 4, "y": 2}]},
        {"kind": "airstrike", "turn": 4, "targets": [{"x": 4, "y": 1}]}
    ]);
    let state = game_from_level(level);
    assert_eq!(state.turn, 1);
    assert_eq!(
        state
            .active_spawns
            .iter()
            .map(|spawn| spawn.id.as_str())
            .collect::<Vec<_>>(),
        vec!["spawn_t2_1_1"]
    );
    assert_eq!(
        state
            .pending_hazards
            .iter()
            .map(HazardEvent::turn)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    let turn2 = end_ok(&state);
    assert_eq!(turn2.state.turn, 2);
    assert_eq!(turn2.state.status, GameStatus::Playing);
    assert_eq!(
        turn2
            .state
            .active_spawns
            .iter()
            .map(|spawn| spawn.id.as_str())
            .collect::<Vec<_>>(),
        vec!["spawn_t3_2_2"]
    );
    assert_eq!(
        turn2
            .state
            .pending_hazards
            .iter()
            .map(HazardEvent::turn)
            .collect::<Vec<_>>(),
        vec![2, 3]
    );
    let turn3 = end_ok(&turn2.state);
    assert_eq!(turn3.state.turn, 3);
    assert_eq!(turn3.state.status, GameStatus::Playing);
    assert_eq!(
        turn3
            .state
            .active_spawns
            .iter()
            .map(|spawn| spawn.id.as_str())
            .collect::<Vec<_>>(),
        vec!["spawn_t4_3_3"]
    );
    assert_eq!(
        turn3
            .state
            .pending_hazards
            .iter()
            .map(HazardEvent::turn)
            .collect::<Vec<_>>(),
        vec![3, 4]
    );
    let turn4 = end_ok(&turn3.state);
    assert_eq!(turn4.state.turn, 4);
    assert_eq!(turn4.state.status, GameStatus::Playing);
    assert!(turn4.state.active_spawns.is_empty());
    assert_eq!(
        turn4
            .state
            .pending_hazards
            .iter()
            .map(HazardEvent::turn)
            .collect::<Vec<_>>(),
        vec![4]
    );
}
