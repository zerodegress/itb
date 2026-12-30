use std::collections::{BTreeMap, BTreeSet};

use itb_core::{
    apply_act, apply_deploy, apply_end, apply_undo_move, attackable_tiles, builtin_level,
    builtin_levels, new_game, parse_level, ActRequest, AttackKind, BattlePhase, Coord, CoreError,
    Direction, GameState, GameStatus, HazardEvent, Tag, Terrain, TideAxis, TileStatus, WeaponKind,
};

fn act(unit_id: &str, move_to: Option<Coord>, attack: Option<Coord>) -> ActRequest {
    ActRequest {
        unit_id: unit_id.to_string(),
        move_to,
        attack,
        repair: false,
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

#[test]
fn test_phase_one_public_api_deploy_undo_and_spawn_preview() {
    let json = r#"{
        "id": "phase_one_test",
        "name": "Phase One Test",
        "max_turns": 2,
        "grid_hp": 3,
        "terrain": ["......", "......", "......", "......", "......", "......"],
        "mech_a": {"x": 4, "y": 4},
        "mech_b": {"x": 5, "y": 5},
        "deploy_zone": [{"x": 0, "y": 0}, {"x": 1, "y": 0}],
        "enemies": [{
            "id": "bug_ai",
            "hp": 2,
            "pos": {"x": 2, "y": 2},
            "enemy_kind": "melee_bug",
            "base_damage": 1,
            "move_range": 0
        }],
        "spawn_schedule": [{"turn": 2, "pos": {"x": 0, "y": 5}, "move_range": 0}]
    }"#;
    let level = parse_level(json).expect("phase one level parses");
    let deploying = new_game(&level).expect("new game succeeds");
    assert_eq!(deploying.phase, BattlePhase::Deploying);
    assert_eq!(deploying.turn, 0);
    assert_eq!(deploying.active_spawns.len(), 1);
    assert_eq!(deploying.active_spawns[0].id, "spawn_t2_0_5");
    assert_eq!(deploying.deploy_zone.as_ref().map(Vec::len), Some(2));
    assert_eq!(
        deploying
            .units
            .iter()
            .find(|unit| unit.id == "bug_ai")
            .and_then(|unit| unit.intent.as_ref()),
        None
    );
    let unsupported_act = ActRequest {
        unit_id: "mech_a".to_string(),
        move_to: None,
        attack: Some(Coord::new(0, 4)),
        repair: false,
    };
    assert!(matches!(
        apply_act(&deploying, &unsupported_act),
        Err(CoreError::DeploymentRequired)
    ));
    assert!(matches!(
        apply_end(&deploying),
        Err(CoreError::DeploymentRequired)
    ));
    assert!(matches!(
        apply_undo_move(&deploying, "mech_a"),
        Err(CoreError::DeploymentRequired)
    ));
    let mut placements = BTreeMap::new();
    placements.insert("mech_a".to_string(), Coord::new(0, 0));
    placements.insert("mech_b".to_string(), Coord::new(1, 0));
    let deployed = apply_deploy(&deploying, &placements).expect("deploy succeeds");
    assert_eq!(deployed.state.phase, BattlePhase::Combat);
    assert_eq!(deployed.state.turn, 1);
    assert_eq!(deployed.state.active_spawns.len(), 1);
    let bug = deployed
        .state
        .units
        .iter()
        .find(|unit| unit.id == "bug_ai")
        .expect("bug_ai present");
    assert_eq!(
        bug.intent.as_ref().map(|intent| (intent.order, intent.kind, intent.dir)),
        Some((1, AttackKind::Melee, Direction::North))
    );
    let moved = apply_act(
        &deployed.state,
        &ActRequest {
            unit_id: "mech_a".to_string(),
            move_to: Some(Coord::new(0, 1)),
            attack: None,
            repair: false,
        },
    )
    .expect("move-only succeeds");
    let mech = moved
        .state
        .units
        .iter()
        .find(|unit| unit.id == "mech_a")
        .expect("mech_a present");
    assert!(mech.moved);
    assert!(!mech.acted);
    assert_eq!(mech.move_origin, Some(Coord::new(0, 0)));
    let undone = apply_undo_move(&moved.state, "mech_a").expect("undo succeeds");
    let mech = undone
        .state
        .units
        .iter()
        .find(|unit| unit.id == "mech_a")
        .expect("mech_a present");
    assert_eq!(mech.pos, Coord::new(0, 0));
    assert!(!mech.moved);
    assert!(!mech.acted);
    assert_eq!(mech.move_origin, None);
    let ended = apply_end(&undone.state).expect("end succeeds");
    assert_eq!(ended.state.status, GameStatus::Playing);
    assert_eq!(ended.state.turn, 2);
    assert!(ended
        .state
        .units
        .iter()
        .any(|unit| unit.id == "spawn_t2_0_5"));
    assert!(ended.state.active_spawns.is_empty());
}

#[test]
fn test_phase_two_public_api_custom_mech_and_cannon() {
    let level = parse_level(
        r#"{
        "id": "phase_two_test",
        "name": "Phase Two Test",
        "max_turns": 1,
        "grid_hp": 5,
        "terrain": ["......", "......", "......", "......", "......", "......"],
        "mechs": [
            {"id": "gunner", "pos": {"x": 0, "y": 0}, "weapon": "cannon"},
            {"id": "tank_c", "pos": {"x": 5, "y": 5}}
        ],
        "enemies": [{
            "id": "bug_1",
            "hp": 3,
            "pos": {"x": 3, "y": 0},
            "intents": [{"order": 1, "kind": "melee", "damage": 1, "dir": "north"}]
        }]
    }"#,
    )
    .expect("phase two level parses");
    assert_eq!(level.mechs.len(), 2);
    assert_eq!(level.mechs[0].effective_weapon(), WeaponKind::Cannon);
    let state = new_game(&level).expect("new game succeeds");
    let gunner = state
        .units
        .iter()
        .find(|unit| unit.id == "gunner")
        .expect("gunner exists");
    assert_eq!(gunner.effective_weapon(), WeaponKind::Cannon);
    assert_eq!(gunner.weapon, Some(WeaponKind::Cannon));
    let tank = state
        .units
        .iter()
        .find(|unit| unit.id == "tank_c")
        .expect("tank_c exists");
    assert_eq!(tank.effective_weapon(), WeaponKind::Cannon);
    assert!(attackable_tiles(&state, "gunner")
        .expect("attackable tiles resolve")
        .contains(&Coord::new(3, 0)));
    let acted = apply_act(&state, &act("gunner", None, Some(Coord::new(3, 0))))
        .expect("cannon attack succeeds");
    let bug = acted
        .state
        .units
        .iter()
        .find(|unit| unit.id == "bug_1")
        .expect("bug_1 survives");
    assert_eq!((bug.hp, bug.pos), (2, Coord::new(4, 0)));
    assert!(acted.state.displaced_by["bug_1"].contains("gunner"));
}

#[test]
fn test_phase_three_public_api_building_hp_hazards_and_terrain() {
    let level = parse_level(
        r#"{
        "id": "phase_three_test",
        "name": "Phase Three Test",
        "max_turns": 1,
        "grid_hp": 5,
        "terrain": ["..B...", "..F...", "......", "......", "......", "......"],
        "mech_a": {"x": 0, "y": 0},
        "mech_b": {"x": 5, "y": 5},
        "enemies": [{
            "id": "bug_water",
            "hp": 2,
            "pos": {"x": 2, "y": 2},
            "intents": [{"order": 1, "kind": "melee", "damage": 1, "dir": "north"}]
        }],
        "building_hp": [{"pos": {"x": 2, "y": 0}, "hp": 2}],
        "hazards": [
            {"kind": "airstrike", "turn": 1, "targets": [{"x": 2, "y": 1}], "damage": 1},
            {"kind": "tidal_wave", "turn": 1, "axis": "row", "index": 2}
        ]
    }"#,
    )
    .expect("phase three level parses");
    let state = new_game(&level).expect("new game succeeds");
    assert_eq!(state.building_hp.get(&Coord::new(2, 0)), Some(&2));
    assert_eq!(state.hazards.len(), 2);
    assert!(matches!(
        &state.hazards[0],
        HazardEvent::Airstrike { targets, .. } if targets == &vec![Coord::new(2, 1)]
    ));
    assert!(matches!(
        &state.hazards[1],
        HazardEvent::TidalWave { axis: TideAxis::Row, index: 2, .. }
    ));
    assert_eq!(state.pending_hazards.len(), 2);

    let outcome = apply_end(&state).expect("end resolves hazards");
    assert_eq!(outcome.state.status, GameStatus::Win);
    assert_eq!(outcome.state.grid_hp, 5);
    assert_eq!(outcome.state.building_hp.get(&Coord::new(2, 0)), Some(&2));
    assert_eq!(outcome.state.terrain[2][0], Terrain::Building);
    assert_eq!(outcome.state.terrain[2][1], Terrain::Plain);
    assert_eq!(outcome.state.terrain[2][2], Terrain::Water);
    assert!(outcome
        .state
        .tile_statuses
        .get(&Coord::new(2, 1))
        .map(|statuses| statuses.contains(&TileStatus::Fire))
        .unwrap_or(false));
    assert!(outcome
        .state
        .units
        .iter()
        .all(|unit| unit.id != "bug_water"));
    assert!(outcome.state.tags.contains(&Tag::WaterKill));
    assert!(outcome.new_tags.contains(&Tag::WaterKill));
}
