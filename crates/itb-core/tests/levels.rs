use std::collections::BTreeSet;

use itb_core::{
    apply_act, apply_end, builtin_level, builtin_levels, new_game, ActRequest, Coord, GameState,
    GameStatus, Tag,
};

fn act(unit_id: &str, move_to: Option<Coord>, attack: Option<Coord>) -> ActRequest {
    ActRequest {
        unit_id: unit_id.to_string(),
        move_to,
        attack,
    }
}

fn assert_tags<const N: usize>(state: &GameState, expected: [Tag; N]) {
    let expected: BTreeSet<Tag> = expected.into_iter().collect();
    assert_eq!(state.tags, expected, "unexpected final tags");
}

fn is_alive(state: &GameState, id: &str) -> bool {
    state.units.iter().any(|unit| unit.id == id && unit.hp > 0)
}

fn alive_enemy_count(state: &GameState) -> usize {
    state
        .units
        .iter()
        .filter(|unit| unit.id.starts_with("bug_") && unit.hp > 0)
        .count()
}

#[test]
fn test_all_builtin_levels_solvable() {
    let ids = [
        "01_water_kill",
        "02_friendly_fire",
        "03_artillery_split",
        "04_body_block",
        "05_chain_combo",
    ];

    for id in ids {
        let level = builtin_level(id)
            .expect("builtin level lookup succeeds")
            .expect("builtin level present");
        let mut state = new_game(&level).expect("new game succeeds");

        match id {
            "01_water_kill" => {
                let outcome = apply_act(
                    &state,
                    &act(
                        "mech_a",
                        Some(Coord::new(2, 1)),
                        Some(Coord::new(2, 2)),
                    ),
                )
                .expect("mech_a act succeeds");
                let ended = apply_end(&outcome.state).expect("end succeeds");
                state = ended.state;

                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.grid_hp, state.grid_hp_max, "{id} grid hp intact");
                assert_eq!(state.grid_hp, 3, "{id} grid hp value");
                assert_tags(&state, [Tag::WaterKill, Tag::CleanHands]);
                assert_eq!(alive_enemy_count(&state), 0, "{id} no alive enemies");
                assert!(is_alive(&state, "mech_a"), "{id} mech_a alive");
                assert!(is_alive(&state, "mech_b"), "{id} mech_b alive");
            }
            "02_friendly_fire" => {
                let outcome = apply_act(&state, &act("mech_b", None, Some(Coord::new(2, 1))))
                    .expect("mech_b act succeeds");
                let ended = apply_end(&outcome.state).expect("end succeeds");
                assert!(
                    ended.new_tags.contains(&Tag::FriendlyFire),
                    "{id} end should award FRIENDLY_FIRE"
                );
                state = ended.state;

                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.grid_hp, 3, "{id} grid hp intact");
                assert_tags(&state, [Tag::FriendlyFire, Tag::CleanHands]);
                assert!(
                    state.units.iter().all(|unit| unit.id != "bug_1"),
                    "{id} bug_1 should be removed from state.units"
                );
                assert!(is_alive(&state, "bug_2"), "{id} bug_2 alive");
                assert!(is_alive(&state, "mech_a"), "{id} mech_a alive");
                assert!(is_alive(&state, "mech_b"), "{id} mech_b alive");
            }
            "03_artillery_split" => {
                let outcome = apply_act(&state, &act("mech_b", None, Some(Coord::new(3, 2))))
                    .expect("mech_b act succeeds");
                assert!(
                    outcome.new_tags.contains(&Tag::MultiSave),
                    "{id} act should award MULTI_SAVE"
                );
                let ended = apply_end(&outcome.state).expect("end succeeds");
                state = ended.state;

                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.grid_hp, 3, "{id} grid hp intact");
                assert_tags(&state, [Tag::MultiSave, Tag::CleanHands]);
                assert_eq!(alive_enemy_count(&state), 2, "{id} both enemies alive");
                assert!(is_alive(&state, "bug_1"), "{id} bug_1 alive");
                assert!(is_alive(&state, "bug_2"), "{id} bug_2 alive");
                let bug_1 = state
                    .units
                    .iter()
                    .find(|unit| unit.id == "bug_1")
                    .expect("bug_1 present");
                assert_eq!(bug_1.pos.x, 1, "{id} bug_1 x");
                assert_eq!(bug_1.pos.y, 2, "{id} bug_1 y");
                let bug_2 = state
                    .units
                    .iter()
                    .find(|unit| unit.id == "bug_2")
                    .expect("bug_2 present");
                assert_eq!(bug_2.pos.x, 5, "{id} bug_2 x");
                assert_eq!(bug_2.pos.y, 2, "{id} bug_2 y");
                assert!(is_alive(&state, "mech_a"), "{id} mech_a alive");
                assert!(is_alive(&state, "mech_b"), "{id} mech_b alive");
            }
            "04_body_block" => {
                let outcome =
                    apply_act(&state, &act("mech_a", Some(Coord::new(1, 2)), None))
                        .expect("mech_a act succeeds");
                let ended = apply_end(&outcome.state).expect("end succeeds");
                assert!(
                    ended.new_tags.contains(&Tag::BodyBlock),
                    "{id} end should award BODY_BLOCK"
                );
                state = ended.state;

                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.grid_hp, 3, "{id} grid hp intact");
                assert_tags(&state, [Tag::BodyBlock, Tag::CleanHands]);
                let mech_a = state
                    .units
                    .iter()
                    .find(|unit| unit.id == "mech_a")
                    .expect("mech_a present");
                assert_eq!(mech_a.hp, 1, "{id} mech_a hp");
                let mech_b = state
                    .units
                    .iter()
                    .find(|unit| unit.id == "mech_b")
                    .expect("mech_b present");
                assert_eq!(mech_b.hp, 2, "{id} mech_b hp");
                assert!(is_alive(&state, "bug_1"), "{id} bug_1 alive");
            }
            "05_chain_combo" => {
                let outcome = apply_act(&state, &act("mech_a", None, Some(Coord::new(1, 3))))
                    .expect("mech_a act succeeds");
                let bug_1 = outcome
                    .state
                    .units
                    .iter()
                    .find(|unit| unit.id == "bug_1")
                    .expect("bug_1 present after mech_a act");
                assert!(is_alive(&outcome.state, "bug_1"), "{id} bug_1 alive");
                assert_eq!(bug_1.hp, 1, "{id} bug_1 hp after mech_a act");
                assert_eq!(bug_1.pos.x, 2, "{id} bug_1 x after mech_a act");
                assert_eq!(bug_1.pos.y, 3, "{id} bug_1 y after mech_a act");
                let outcome = apply_act(
                    &outcome.state,
                    &act("mech_b", None, Some(Coord::new(2, 2))),
                )
                .expect("mech_b act succeeds");
                assert!(
                    outcome.new_tags.contains(&Tag::WaterKill),
                    "{id} mech_b act should award WATER_KILL"
                );
                assert!(
                    outcome.new_tags.contains(&Tag::ChainCombo),
                    "{id} mech_b act should award CHAIN_COMBO"
                );
                let ended = apply_end(&outcome.state).expect("end succeeds");
                state = ended.state;

                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.grid_hp, 3, "{id} grid hp intact");
                assert_tags(&state, [Tag::WaterKill, Tag::ChainCombo, Tag::CleanHands]);
                assert_eq!(alive_enemy_count(&state), 0, "{id} no alive enemies");
                assert!(is_alive(&state, "mech_a"), "{id} mech_a alive");
                assert!(is_alive(&state, "mech_b"), "{id} mech_b alive");
            }
            other => panic!("unexpected level id {other}"),
        }
    }
}

#[test]
fn test_builtin_levels_validate() {
    let levels = builtin_levels().expect("builtin levels load");
    assert_eq!(levels.len(), 5, "five built-in levels");
    let ids: Vec<&str> = levels.iter().map(|level| level.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "01_water_kill",
            "02_friendly_fire",
            "03_artillery_split",
            "04_body_block",
            "05_chain_combo",
        ],
        "built-in level ids in order"
    );
    for level in &levels {
        assert_eq!(level.max_turns, 1, "{} max_turns", level.id);
        assert_eq!(level.grid_hp, 3, "{} grid_hp", level.id);
        let loaded = builtin_level(&level.id)
            .expect("builtin level lookup succeeds")
            .expect("builtin level present");
        assert_eq!(loaded.id, level.id, "builtin_level returns the same level");
    }
}
