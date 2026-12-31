use std::collections::{BTreeMap, BTreeSet};

use itb_core::{
    apply_act, apply_deploy, apply_end, apply_undo_move, attackable_tiles, builtin_level,
    builtin_levels, new_game, parse_level, ActRequest, AttackKind, BattlePhase, Coord, CoreError,
    Direction, EnemyKind, GameState, GameStatus, HazardEvent, Level, StepOutcome, Tag, Terrain,
    TideAxis, TileStatus, Unit, UnitStatus, UnitTrait, WeaponKind,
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

fn act_ok(state: &GameState, request: &ActRequest) -> StepOutcome {
    apply_act(state, request).expect("act succeeds")
}

fn end_ok(state: &GameState) -> StepOutcome {
    apply_end(state).expect("end succeeds")
}

fn deploy_ok(state: &GameState, placements: &[(&str, (i32, i32))]) -> StepOutcome {
    let mut map = BTreeMap::new();
    for (id, (x, y)) in placements {
        map.insert((*id).to_string(), Coord::new(*x, *y));
    }
    apply_deploy(state, &map).expect("deploy succeeds")
}

fn unit<'a>(state: &'a GameState, id: &str) -> &'a Unit {
    state
        .units
        .iter()
        .find(|unit| unit.id == id)
        .expect("unit should exist")
}

fn has_unit(state: &GameState, id: &str) -> bool {
    state.units.iter().any(|unit| unit.id == id)
}

fn tile_has_status(state: &GameState, pos: Coord, status: TileStatus) -> bool {
    state
        .tile_statuses
        .get(&pos)
        .map(|statuses| statuses.contains(&status))
        .unwrap_or(false)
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
        "06_spawn_block",
        "07_web_and_smoke",
        "08_fire_acid_chain",
        "09_three_mech_defense",
        "10_swarm_siege",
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
            "06_spawn_block" => {
                state = solve_06_spawn_block(&level, state);
                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.turn, 3, "{id} turn");
            }
            "07_web_and_smoke" => {
                state = solve_07_web_and_smoke(&level, state);
                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.turn, 2, "{id} turn");
            }
            "08_fire_acid_chain" => {
                state = solve_08_fire_acid_chain(&level, state);
                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.turn, 3, "{id} turn");
            }
            "09_three_mech_defense" => {
                state = solve_09_three_mech_defense(&level, state);
                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.turn, 4, "{id} turn");
            }
            "10_swarm_siege" => {
                state = solve_10_swarm_siege(&level, state);
                assert_eq!(state.status, GameStatus::Win, "{id} should win");
                assert_eq!(state.turn, 6, "{id} turn");
            }
            other => panic!("unexpected level id {other}"),
        }
    }
}

#[test]
fn test_builtin_levels_validate() {
    let levels = builtin_levels().expect("builtin levels load");
    assert_eq!(levels.len(), 10, "ten built-in levels");
    let ids: Vec<&str> = levels.iter().map(|level| level.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "01_water_kill",
            "02_friendly_fire",
            "03_artillery_split",
            "04_body_block",
            "05_chain_combo",
            "06_spawn_block",
            "07_web_and_smoke",
            "08_fire_acid_chain",
            "09_three_mech_defense",
            "10_swarm_siege",
        ],
        "built-in level ids in order"
    );
    for level in &levels {
        if ![
            "06_spawn_block",
            "07_web_and_smoke",
            "08_fire_acid_chain",
            "09_three_mech_defense",
            "10_swarm_siege",
        ]
        .contains(&level.id.as_str())
        {
            assert_eq!(level.max_turns, 1, "{} max_turns", level.id);
            assert_eq!(level.grid_hp, 3, "{} grid_hp", level.id);
        }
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
fn solve_06_spawn_block(level: &Level, state: GameState) -> GameState {
    assert_eq!(level.max_turns, 3, "06 max_turns");
    assert!(level.spawn_schedule.len() >= 2, "06 spawn count");
    assert!(level.spawn_schedule.iter().any(|spawn| {
        spawn.turn == 2
            && spawn.enemy_kind == EnemyKind::MeleeBug
            && spawn.base_damage >= 1
            && spawn.move_range >= 0
    }));
    assert!(level.spawn_schedule.iter().any(|spawn| {
        spawn.turn == 3
            && spawn.enemy_kind == EnemyKind::Spitter
            && spawn.base_damage >= 1
            && spawn.move_range >= 0
    }));
    assert_eq!(state.phase, BattlePhase::Combat);
    assert_eq!(state.turn, 1);
    assert_eq!(state.active_spawns.len(), 1);
    assert_eq!(state.active_spawns[0].turn, 2);
    assert_eq!(state.active_spawns[0].pos, Coord::new(2, 2));
    let moved_a = act_ok(&state, &act("mech_a", Some(Coord::new(2, 2)), None));
    let actor_a = unit(&moved_a.state, "mech_a");
    assert!(actor_a.moved);
    assert!(!actor_a.acted);
    assert_eq!(actor_a.pos, Coord::new(2, 2));
    let moved_b = act_ok(&moved_a.state, &act("mech_b", Some(Coord::new(3, 2)), None));
    let actor_b = unit(&moved_b.state, "mech_b");
    assert!(actor_b.moved);
    assert!(!actor_b.acted);
    assert_eq!(actor_b.pos, Coord::new(3, 2));
    let turn2 = end_ok(&moved_b.state);
    assert_eq!(turn2.state.status, GameStatus::Playing);
    assert_eq!(turn2.state.turn, 2);
    assert!(turn2.state.tags.contains(&Tag::SpawnBlock));
    assert!(turn2.new_tags.contains(&Tag::SpawnBlock));
    assert!(!has_unit(&turn2.state, "spawn_t2_2_2"));
    assert_eq!(unit(&turn2.state, "mech_a").hp, 2);
    assert_eq!(unit(&turn2.state, "mech_a").pos, Coord::new(2, 2));
    assert_eq!(turn2.state.active_spawns.len(), 1);
    assert_eq!(turn2.state.active_spawns[0].turn, 3);
    assert_eq!(turn2.state.active_spawns[0].pos, Coord::new(3, 2));
    let turn3 = end_ok(&turn2.state);
    assert_eq!(turn3.state.status, GameStatus::Playing);
    assert_eq!(turn3.state.turn, 3);
    assert!(!has_unit(&turn3.state, "spawn_t3_3_2"));
    assert_eq!(unit(&turn3.state, "mech_b").hp, 1);
    assert_eq!(unit(&turn3.state, "mech_b").pos, Coord::new(3, 2));
    assert!(turn3.state.active_spawns.is_empty());
    assert!(turn3.state.tags.contains(&Tag::SpawnBlock));
    let finished = end_ok(&turn3.state);
    assert_eq!(finished.state.status, GameStatus::Win);
    assert_eq!(finished.state.turn, 3);
    assert!(finished.new_tags.contains(&Tag::CleanHands));
    assert_tags(&finished.state, [Tag::SpawnBlock, Tag::CleanHands]);
    assert!(is_alive(&finished.state, "mech_a"));
    assert!(is_alive(&finished.state, "mech_b"));
    assert!(has_unit(&finished.state, "bug_guard"));
    finished.state
}

#[test]
fn test_level_06_spawn_block_solution() {
    let level = builtin_level("06_spawn_block")
        .expect("builtin level lookup succeeds")
        .expect("builtin level present");
    let state = new_game(&level).expect("new game succeeds");
    let finished = solve_06_spawn_block(&level, state);
    assert_eq!(finished.status, GameStatus::Win);
}
fn solve_07_web_and_smoke(level: &Level, state: GameState) -> GameState {
    assert_eq!(level.max_turns, 3, "07 max_turns");
    assert!(level.enemies.iter().any(|enemy| {
        enemy.enemy_kind == Some(EnemyKind::Webber) && enemy.intents.is_empty()
    }));
    assert!(level
        .effective_mechs()
        .iter()
        .any(|mech| mech.effective_weapon() == WeaponKind::SmokePulse));
    assert_eq!(unit(&state, "bug_web").enemy_kind, Some(EnemyKind::Webber));
    assert_eq!(
        unit(&state, "bug_web")
            .intent
            .as_ref()
            .map(|intent| intent.order),
        Some(1)
    );
    assert!(unit(&state, "mech_b").statuses.contains(&UnitStatus::Webbed));
    assert!(state
        .webbed_by
        .get("mech_b")
        .map(|webbers| webbers.contains("bug_web"))
        .unwrap_or(false));
    let moved = act_ok(&state, &act("mech_a", Some(Coord::new(3, 0)), None));
    let actor = unit(&moved.state, "mech_a");
    assert!(actor.moved);
    assert!(!actor.acted);
    assert_eq!(actor.pos, Coord::new(3, 0));
    assert_eq!(actor.move_origin, Some(Coord::new(0, 0)));
    assert!(unit(&moved.state, "mech_b").statuses.contains(&UnitStatus::Webbed));
    let turn2 = end_ok(&moved.state);
    assert_eq!(turn2.state.status, GameStatus::Playing);
    assert_eq!(turn2.state.turn, 2);
    assert!(unit(&turn2.state, "mech_b").statuses.contains(&UnitStatus::Webbed));
    assert!(turn2
        .state
        .webbed_by
        .get("mech_b")
        .map(|webbers| webbers.contains("bug_web"))
        .unwrap_or(false));
    let smoked = act_ok(&turn2.state, &act("mech_a", None, Some(Coord::new(3, 2))));
    assert!(tile_has_status(&smoked.state, Coord::new(3, 2), TileStatus::Smoke));
    let webber = unit(&smoked.state, "bug_web");
    assert_eq!(webber.pos, Coord::new(3, 3));
    assert_eq!(webber.intent, None);
    assert!(webber.hp > 0);
    assert!(!unit(&smoked.state, "mech_b")
        .statuses
        .contains(&UnitStatus::Webbed));
    assert!(smoked.state.webbed_by.is_empty());
    let actor = unit(&smoked.state, "mech_a");
    assert!(actor.acted);
    assert!(!actor.moved);
    assert_eq!(actor.pos, Coord::new(3, 0));
    let killed = act_ok(
        &smoked.state,
        &act("mech_b", Some(Coord::new(2, 3)), Some(Coord::new(3, 3))),
    );
    assert!(!has_unit(&killed.state, "bug_web"));
    let actor = unit(&killed.state, "mech_b");
    assert_eq!(actor.pos, Coord::new(2, 3));
    assert!(actor.moved);
    assert!(actor.acted);
    assert_eq!(alive_enemy_count(&killed.state), 0);
    let finished = end_ok(&killed.state);
    assert_eq!(finished.state.status, GameStatus::Win);
    assert_eq!(finished.state.turn, 2);
    assert!(finished.new_tags.contains(&Tag::CleanHands));
    assert_tags(&finished.state, [Tag::ChainCombo, Tag::CleanHands]);
    assert!(is_alive(&finished.state, "mech_a"));
    assert!(is_alive(&finished.state, "mech_b"));
    finished.state
}

#[test]
fn test_level_07_web_and_smoke_solution() {
    let level = builtin_level("07_web_and_smoke")
        .expect("builtin level lookup succeeds")
        .expect("builtin level present");
    let state = new_game(&level).expect("new game succeeds");
    let finished = solve_07_web_and_smoke(&level, state);
    assert_eq!(finished.status, GameStatus::Win);
}
fn solve_08_fire_acid_chain(level: &Level, state: GameState) -> GameState {
    assert_eq!(level.max_turns, 3, "08 max_turns");
    assert!(level.terrain.iter().any(|row| row.contains('F')), "08 forest");
    assert!(level.terrain.iter().any(|row| row.contains('B')), "08 building");
    assert!(level.terrain.iter().any(|row| row.contains('M')), "08 mountain");
    assert!(level.terrain.iter().any(|row| row.contains('R')), "08 cracked");
    assert!(level
        .tile_statuses
        .iter()
        .any(|config| config.statuses.contains(&TileStatus::Acid)));
    assert!(level
        .enemies
        .iter()
        .any(|enemy| enemy.traits.contains(&UnitTrait::Armor)));
    let special_weapons = level
        .effective_mechs()
        .iter()
        .map(|mech| mech.effective_weapon())
        .filter(|weapon| {
            matches!(
                weapon,
                WeaponKind::Grapple | WeaponKind::Laser | WeaponKind::Swap
            )
        })
        .collect::<BTreeSet<_>>();
    assert!(special_weapons.len() >= 2, "08 special weapons");
    assert_eq!(state.terrain[2][1], Terrain::Forest);
    assert_eq!(state.terrain[3][1], Terrain::Building);
    assert_eq!(state.terrain[4][1], Terrain::Mountain);
    assert_eq!(state.terrain[4][3], Terrain::Cracked);
    assert_eq!(unit(&state, "bug_armor").hp, 4);
    assert_eq!(unit(&state, "bug_armor").pos, Coord::new(5, 0));
    assert!(unit(&state, "bug_armor").traits.contains(&UnitTrait::Armor));
    assert!(!unit(&state, "bug_armor").statuses.contains(&UnitStatus::Acid));
    let probe = act_ok(&state, &act("mech_a", None, Some(Coord::new(5, 0))));
    assert_eq!(unit(&probe.state, "bug_armor").hp, 3, "08 armor probe");
    assert!(!unit(&probe.state, "bug_armor")
        .statuses
        .contains(&UnitStatus::Acid));
    assert_eq!(unit(&state, "bug_armor").hp, 4, "08 probe is isolated");

    let pulled = act_ok(&state, &act("mech_b", None, Some(Coord::new(5, 0))));
    let bug = unit(&pulled.state, "bug_armor");
    assert_eq!(bug.pos, Coord::new(5, 1));
    assert_eq!(bug.hp, 4);
    assert!(bug.traits.contains(&UnitTrait::Armor));
    assert!(bug.statuses.contains(&UnitStatus::Acid));
    assert!(unit(&pulled.state, "mech_b").acted);
    assert_eq!(unit(&pulled.state, "mech_b").pos, Coord::new(5, 2));

    let blocked = act_ok(
        &pulled.state,
        &act("mech_a", Some(Coord::new(0, 1)), Some(Coord::new(5, 1))),
    );
    assert_eq!(blocked.state.status, GameStatus::Playing);
    assert_eq!(blocked.state.grid_hp, 4);
    assert_eq!(blocked.state.terrain[2][1], Terrain::Plain);
    assert!(tile_has_status(&blocked.state, Coord::new(2, 1), TileStatus::Fire));
    assert_eq!(blocked.state.terrain[3][1], Terrain::Plain);
    assert!(!blocked.state.building_hp.contains_key(&Coord::new(3, 1)));
    assert_eq!(blocked.state.terrain[4][1], Terrain::CrackedMountain);
    let bug = unit(&blocked.state, "bug_armor");
    assert_eq!(bug.pos, Coord::new(5, 1), "08 mountain blocks first ray");
    assert_eq!(bug.hp, 4, "08 bug behind mountain is untouched");
    assert!(bug.statuses.contains(&UnitStatus::Acid));
    let actor = unit(&blocked.state, "mech_a");
    assert_eq!(actor.pos, Coord::new(0, 1));
    assert!(actor.moved);
    assert!(actor.acted);

    let turn2 = end_ok(&blocked.state);
    assert_eq!(turn2.state.status, GameStatus::Playing);
    assert_eq!(turn2.state.turn, 2);
    assert_eq!(unit(&turn2.state, "bug_armor").hp, 4);
    assert_eq!(turn2.state.terrain[4][1], Terrain::CrackedMountain);

    let still_blocked = act_ok(
        &turn2.state,
        &act("mech_a", None, Some(Coord::new(5, 1))),
    );
    assert_eq!(still_blocked.state.terrain[4][1], Terrain::Plain);
    let bug = unit(&still_blocked.state, "bug_armor");
    assert_eq!(bug.pos, Coord::new(5, 1));
    assert_eq!(bug.hp, 4, "08 cracked mountain still blocks second ray");
    assert!(bug.statuses.contains(&UnitStatus::Acid));
    let actor = unit(&still_blocked.state, "mech_a");
    assert!(actor.acted);
    assert!(!actor.moved);

    let turn3 = end_ok(&still_blocked.state);
    assert_eq!(turn3.state.status, GameStatus::Playing);
    assert_eq!(turn3.state.turn, 3);
    assert_eq!(unit(&turn3.state, "bug_armor").hp, 4);
    assert_eq!(turn3.state.terrain[4][1], Terrain::Plain);

    let cleared = act_ok(&turn3.state, &act("mech_a", None, Some(Coord::new(5, 1))));
    assert!(
        !has_unit(&cleared.state, "bug_armor"),
        "08 opened ray kills acid-broken armor"
    );
    assert_eq!(alive_enemy_count(&cleared.state), 0);
    let actor = unit(&cleared.state, "mech_a");
    assert_eq!(actor.pos, Coord::new(0, 1));
    assert!(actor.acted);
    assert!(!actor.moved);

    let finished = end_ok(&cleared.state);
    assert_eq!(finished.state.status, GameStatus::Win);
    assert_eq!(finished.state.turn, 3);
    assert_eq!(finished.state.grid_hp, 4);
    assert!(finished.new_tags.contains(&Tag::CleanHands));
    assert_tags(&finished.state, [Tag::CleanHands]);
    assert_eq!(finished.state.terrain[2][1], Terrain::Plain);
    assert!(tile_has_status(&finished.state, Coord::new(2, 1), TileStatus::Fire));
    assert_eq!(finished.state.terrain[3][1], Terrain::Plain);
    assert!(!finished.state.building_hp.contains_key(&Coord::new(3, 1)));
    assert_eq!(finished.state.terrain[4][1], Terrain::Plain);
    assert_eq!(finished.state.terrain[3][3], Terrain::Mountain);
    assert_eq!(finished.state.terrain[4][3], Terrain::Cracked);
    assert!(is_alive(&finished.state, "mech_a"));
    assert!(is_alive(&finished.state, "mech_b"));
    finished.state
}

#[test]
fn test_level_08_fire_acid_chain_solution() {
    let level = builtin_level("08_fire_acid_chain")
        .expect("builtin level lookup succeeds")
        .expect("builtin level present");
    let state = new_game(&level).expect("new game succeeds");
    let finished = solve_08_fire_acid_chain(&level, state);
    assert_eq!(finished.status, GameStatus::Win);
}
fn solve_09_three_mech_defense(level: &Level, state: GameState) -> GameState {
    assert_eq!(level.max_turns, 4, "09 max_turns");
    assert_eq!(level.mechs.len(), 3, "09 mech count");
    assert!(level.mechs.iter().all(|mech| mech.weapon.is_some()));
    let weapons: BTreeSet<WeaponKind> = level
        .mechs
        .iter()
        .map(|mech| mech.effective_weapon())
        .collect();
    assert_eq!(
        weapons,
        BTreeSet::from([
            WeaponKind::Punch,
            WeaponKind::Cannon,
            WeaponKind::Artillery,
        ]),
        "09 classic weapon trio"
    );
    let zone = level.deploy_zone.as_ref().expect("09 deploy zone");
    assert!(zone.len() >= 3, "09 deploy zone size");
    for pos in [Coord::new(2, 3), Coord::new(5, 4), Coord::new(0, 4)] {
        assert!(zone.contains(&pos), "09 deploy zone cell");
    }
    assert!(level
        .enemies
        .iter()
        .any(|enemy| enemy.traits.contains(&UnitTrait::Flying)));
    assert!(level
        .enemies
        .iter()
        .any(|enemy| enemy.enemy_kind == Some(EnemyKind::ArtilleryBug)));
    assert!(level.hazards.iter().any(|hazard| matches!(
        hazard,
        HazardEvent::Airstrike { turn: 4, .. }
    )));
    assert!(level.hazards.iter().any(|hazard| matches!(
        hazard,
        HazardEvent::TidalWave { turn: 1, axis: TideAxis::Row, index: 0, .. }
    )));
    assert_eq!(state.phase, BattlePhase::Deploying);
    assert_eq!(state.turn, 0);
    assert_eq!(state.max_turns, 4);
    assert_eq!(unit(&state, "mech_a").pos, Coord::new(5, 5));
    assert_eq!(unit(&state, "mech_b").pos, Coord::new(4, 5));
    assert_eq!(unit(&state, "mech_c").pos, Coord::new(3, 5));
    assert_eq!(unit(&state, "bug_art").intent, None);
    assert_eq!(state.pending_hazards.len(), 1);
    assert!(matches!(
        &state.pending_hazards[0],
        HazardEvent::TidalWave { turn: 1, axis: TideAxis::Row, index: 0, .. }
    ));
    let deployed = deploy_ok(
        &state,
        &[
            ("mech_a", (2, 3)),
            ("mech_b", (5, 4)),
            ("mech_c", (0, 4)),
        ],
    );
    assert_eq!(deployed.state.phase, BattlePhase::Combat);
    assert_eq!(deployed.state.turn, 1);
    assert_eq!(unit(&deployed.state, "mech_a").pos, Coord::new(2, 3));
    assert_eq!(unit(&deployed.state, "mech_b").pos, Coord::new(5, 4));
    assert_eq!(unit(&deployed.state, "mech_c").pos, Coord::new(0, 4));
    assert_eq!(
        unit(&deployed.state, "mech_a").effective_weapon(),
        WeaponKind::Punch
    );
    assert_eq!(
        unit(&deployed.state, "mech_b").effective_weapon(),
        WeaponKind::Cannon
    );
    assert_eq!(
        unit(&deployed.state, "mech_c").effective_weapon(),
        WeaponKind::Artillery
    );
    let artillery_intent = unit(&deployed.state, "bug_art")
        .intent
        .as_ref()
        .expect("09 artillery bug has an intent");
    assert_eq!(artillery_intent.kind, AttackKind::Artillery);
    assert_eq!(artillery_intent.target, Some(Coord::new(0, 2)));
    assert!(artillery_intent.push);
    assert_eq!(
        unit(&deployed.state, "bug_art").enemy_kind,
        Some(EnemyKind::ArtilleryBug)
    );
    assert!(unit(&deployed.state, "bug_fly")
        .traits
        .contains(&UnitTrait::Flying));
    let punched = act_ok(&deployed.state, &act("mech_a", None, Some(Coord::new(2, 2))));
    assert!(!has_unit(&punched.state, "bug_guard"));
    let cannoned = act_ok(&punched.state, &act("mech_b", None, Some(Coord::new(5, 2))));
    let artillery_bug = unit(&cannoned.state, "bug_art");
    assert_eq!(artillery_bug.hp, 2);
    assert_eq!(artillery_bug.pos, Coord::new(5, 1));
    let shelled = act_ok(&cannoned.state, &act("mech_c", None, Some(Coord::new(0, 0))));
    let flyer = unit(&shelled.state, "bug_fly");
    assert_eq!(flyer.hp, 1);
    assert_eq!(flyer.pos, Coord::new(0, 0));
    assert!(flyer.traits.contains(&UnitTrait::Flying));
    let turn2 = end_ok(&shelled.state);
    assert_eq!(turn2.state.status, GameStatus::Playing);
    assert_eq!(turn2.state.turn, 2);
    for x in 0..6 {
        assert_eq!(turn2.state.terrain[x][0], Terrain::Water);
    }
    assert!(turn2.state.tags.contains(&Tag::WaterKill));
    assert!(turn2.new_tags.contains(&Tag::WaterKill));
    assert!(!has_unit(&turn2.state, "bug_wave"));
    assert!(has_unit(&turn2.state, "bug_fly"));
    assert_eq!(unit(&turn2.state, "bug_fly").hp, 1);
    assert!(unit(&turn2.state, "bug_fly")
        .traits
        .contains(&UnitTrait::Flying));
    assert_eq!(unit(&turn2.state, "bug_art").hp, 2);
    assert_eq!(unit(&turn2.state, "bug_art").pos, Coord::new(5, 1));
    assert!(has_unit(&turn2.state, "bug_bomb"));
    assert_eq!(turn2.state.grid_hp, 6);
    let pushed_into_tide = act_ok(
        &turn2.state,
        &act("mech_b", None, Some(Coord::new(5, 1))),
    );
    assert!(!has_unit(&pushed_into_tide.state, "bug_art"));
    let flyer_down = act_ok(
        &pushed_into_tide.state,
        &act("mech_c", None, Some(Coord::new(0, 0))),
    );
    assert!(!has_unit(&flyer_down.state, "bug_fly"));
    assert!(has_unit(&flyer_down.state, "bug_bomb"));
    let turn3 = end_ok(&flyer_down.state);
    assert_eq!(turn3.state.status, GameStatus::Playing);
    assert_eq!(turn3.state.turn, 3);
    assert!(has_unit(&turn3.state, "bug_bomb"));
    assert_eq!(turn3.state.pending_hazards.len(), 1);
    assert!(matches!(
        &turn3.state.pending_hazards[0],
        HazardEvent::Airstrike { turn: 4, targets, damage: 2, .. }
            if targets == &vec![Coord::new(4, 2)]
    ));
    let turn4 = end_ok(&turn3.state);
    assert_eq!(turn4.state.status, GameStatus::Playing);
    assert_eq!(turn4.state.turn, 4);
    assert!(has_unit(&turn4.state, "bug_bomb"));
    assert_eq!(turn4.state.pending_hazards.len(), 1);
    assert!(matches!(
        &turn4.state.pending_hazards[0],
        HazardEvent::Airstrike { turn: 4, .. }
    ));
    let finished = end_ok(&turn4.state);
    assert_eq!(finished.state.status, GameStatus::Win);
    assert_eq!(finished.state.turn, 4);
    assert!(!has_unit(&finished.state, "bug_bomb"));
    assert_eq!(alive_enemy_count(&finished.state), 0);
    assert_eq!(finished.state.grid_hp, 6);
    assert!(finished.new_tags.contains(&Tag::CleanHands));
    assert_tags(&finished.state, [Tag::WaterKill, Tag::CleanHands]);
    for id in ["mech_a", "mech_b", "mech_c"] {
        assert!(is_alive(&finished.state, id));
    }
    finished.state
}

#[test]
fn test_level_09_three_mech_defense_solution() {
    let level = builtin_level("09_three_mech_defense")
        .expect("builtin level lookup succeeds")
        .expect("builtin level present");
    let state = new_game(&level).expect("new game succeeds");
    let finished = solve_09_three_mech_defense(&level, state);
    assert_eq!(finished.status, GameStatus::Win);
}
fn solve_10_swarm_siege(level: &Level, state: GameState) -> GameState {
    assert_eq!(level.max_turns, 6, "10 max_turns");
    assert_eq!(level.mechs.len(), 3, "10 mech count");
    let weapons: BTreeSet<WeaponKind> = level
        .mechs
        .iter()
        .map(|mech| mech.effective_weapon())
        .collect();
    assert_eq!(
        weapons,
        BTreeSet::from([
            WeaponKind::Punch,
            WeaponKind::Cannon,
            WeaponKind::Artillery,
        ]),
        "10 classic weapon trio"
    );
    let zone = level.deploy_zone.as_ref().expect("10 deploy zone");
    for pos in [
        Coord::new(0, 4),
        Coord::new(2, 4),
        Coord::new(4, 4),
        Coord::new(2, 5),
        Coord::new(4, 5),
    ] {
        assert!(zone.contains(&pos), "10 deploy zone cell");
    }
    assert_eq!(level.enemies.len(), 9, "10 opening swarm");
    assert!(
        level
            .enemies
            .iter()
            .all(|enemy| enemy.enemy_kind.is_some() && enemy.intents.is_empty()),
        "10 opening enemies are AI driven"
    );
    assert!(
        level
            .enemies
            .iter()
            .any(|enemy| enemy.traits.contains(&UnitTrait::Flying)),
        "10 flying opener"
    );
    assert!(level
        .enemies
        .iter()
        .any(|enemy| enemy.enemy_kind == Some(EnemyKind::Spitter)));
    assert!(level
        .enemies
        .iter()
        .any(|enemy| enemy.enemy_kind == Some(EnemyKind::Webber)));
    assert_eq!(level.spawn_schedule.len(), 14, "10 reinforcement count");
    for turn in 2..=6 {
        assert!(
            level
                .spawn_schedule
                .iter()
                .any(|spawn| spawn.turn == turn),
            "10 reinforcements on turn {turn}"
        );
    }
    assert!(level
        .spawn_schedule
        .iter()
        .any(|spawn| spawn.enemy_kind == EnemyKind::ArtilleryBug));
    assert!(level
        .spawn_schedule
        .iter()
        .any(|spawn| spawn.enemy_kind == EnemyKind::Spitter));
    assert!(level
        .spawn_schedule
        .iter()
        .any(|spawn| spawn.enemy_kind == EnemyKind::Webber));
    assert!(
        level.enemies.len() + level.spawn_schedule.len() >= 20,
        "10 large bug roster"
    );
    assert!(level.terrain.iter().any(|row| row.contains('W')), "10 water");
    assert!(level.terrain.iter().any(|row| row.contains('F')), "10 forest");
    assert_eq!(level.building_hp.len(), 3, "10 three buildings");
    assert!(
        level.building_hp.iter().all(|config| config.hp == 2),
        "10 building hp"
    );
    assert!(level.tile_statuses.iter().any(|config| {
        config.pos == Coord::new(3, 2) && config.statuses.contains(&TileStatus::Acid)
    }));
    assert!(level.hazards.iter().any(|hazard| matches!(
        hazard,
        HazardEvent::Airstrike { turn: 3, .. }
    )));
    assert!(level.hazards.iter().any(|hazard| matches!(
        hazard,
        HazardEvent::TidalWave { turn: 4, axis: TideAxis::Row, index: 3, .. }
    )));
    assert!(level.hazards.iter().any(|hazard| matches!(
        hazard,
        HazardEvent::Airstrike { turn: 5, .. }
    )));
    assert_eq!(state.phase, BattlePhase::Deploying);
    assert_eq!(state.turn, 0);
    assert_eq!(state.max_turns, 6);
    assert_eq!(state.grid_hp, 6);
    assert!(
        state
            .units
            .iter()
            .filter(|unit| unit.is_enemy())
            .all(|unit| unit.intent.is_none()),
        "10 intents dormant during deployment"
    );
    assert_eq!(state.active_spawns.len(), 3, "10 turn 2 reinforcement preview");

    let deployed = deploy_ok(
        &state,
        &[
            ("mech_a", (4, 4)),
            ("mech_b", (4, 5)),
            ("mech_c", (2, 4)),
        ],
    );
    assert_eq!(deployed.state.phase, BattlePhase::Combat);
    assert_eq!(deployed.state.turn, 1);
    assert_eq!(unit(&deployed.state, "mech_a").pos, Coord::new(4, 4));
    assert_eq!(unit(&deployed.state, "mech_b").pos, Coord::new(4, 5));
    assert_eq!(unit(&deployed.state, "mech_c").pos, Coord::new(2, 4));
    assert_eq!(
        unit(&deployed.state, "mech_a").effective_weapon(),
        WeaponKind::Punch
    );
    assert_eq!(
        unit(&deployed.state, "mech_b").effective_weapon(),
        WeaponKind::Cannon
    );
    assert_eq!(
        unit(&deployed.state, "mech_c").effective_weapon(),
        WeaponKind::Artillery
    );
    assert_eq!(
        unit(&deployed.state, "bug_spit").pos,
        Coord::new(5, 1),
        "10 spitter AI relocates on deployment"
    );
    assert_eq!(
        unit(&deployed.state, "bug_spit")
            .intent
            .as_ref()
            .map(|intent| (intent.kind, intent.dir)),
        Some((AttackKind::Projectile, Direction::South)),
        "10 spitter AI aims at the town"
    );
    assert_eq!(
        unit(&deployed.state, "bug_web").intent.as_ref().map(|intent| intent.kind),
        Some(AttackKind::Melee),
        "10 webber AI intent"
    );
    assert_eq!(
        unit(&deployed.state, "bug_spit").enemy_kind,
        Some(EnemyKind::Spitter)
    );
    assert_eq!(
        unit(&deployed.state, "bug_web").enemy_kind,
        Some(EnemyKind::Webber)
    );
    assert_eq!(deployed.state.active_spawns.len(), 3);
    assert_eq!(deployed.state.active_spawns[0].turn, 2);

    let t1a = act_ok(&deployed.state, &act("mech_c", None, Some(Coord::new(2, 1))));
    assert!(t1a.new_tags.is_empty());
    assert!(!has_unit(&t1a.state, "bug_n6"), "10 shockwave chain kills bug_n6");
    assert_eq!(unit(&t1a.state, "bug_web").hp, 1, "10 chain collision chips webber");
    assert_eq!(
        unit(&t1a.state, "bug_fly").pos,
        Coord::new(4, 1),
        "10 shockwave shifts flyer"
    );
    assert_eq!(unit(&t1a.state, "bug_n4").hp, 1, "10 shockwave center hit");

    let t1b = act_ok(
        &t1a.state,
        &act("mech_b", Some(Coord::new(4, 3)), Some(Coord::new(4, 0))),
    );
    assert!(t1b.new_tags.contains(&Tag::ChainCombo), "10 chain combo");
    assert!(!has_unit(&t1b.state, "bug_fly"), "10 cannon finishes displaced flyer");
    assert_eq!(unit(&t1b.state, "bug_n3").hp, 1, "10 cannon chip");
    assert_eq!(unit(&t1b.state, "mech_b").pos, Coord::new(4, 3));

    let t1c = act_ok(
        &t1b.state,
        &act("mech_a", Some(Coord::new(4, 1)), Some(Coord::new(5, 1))),
    );
    assert!(t1c.new_tags.is_empty());
    assert!(!has_unit(&t1c.state, "bug_spit"), "10 punch kills spitter");
    assert_eq!(unit(&t1c.state, "mech_a").pos, Coord::new(4, 1));

    let turn2 = end_ok(&t1c.state);
    assert_eq!(turn2.state.status, GameStatus::Playing);
    assert_eq!(turn2.state.turn, 2);
    assert!(turn2.new_tags.contains(&Tag::FriendlyFire), "10 AI friendly fire");
    assert_eq!(turn2.state.grid_hp, 6);
    assert!(has_unit(&turn2.state, "spawn_t2_1_2"), "10 turn 2 spawn appears");
    assert!(has_unit(&turn2.state, "spawn_t2_4_2"), "10 turn 2 spitter spawn appears");
    assert!(!has_unit(&turn2.state, "spawn_t2_2_1"), "10 occupied spawn tile denied");
    assert!(!has_unit(&turn2.state, "bug_n4"), "10 failed spawn wounds occupant");
    assert_eq!(turn2.state.active_spawns.len(), 2, "10 turn 3 preview");
    assert_eq!(
        unit(&turn2.state, "spawn_t2_4_2")
            .intent
            .as_ref()
            .map(|intent| intent.kind),
        Some(AttackKind::Projectile)
    );
    assert!(turn2.state.pending_hazards.iter().any(|hazard| matches!(
        hazard,
        HazardEvent::Airstrike { turn: 3, .. }
    )));

    let t2a = act_ok(
        &turn2.state,
        &act("mech_b", Some(Coord::new(3, 3)), Some(Coord::new(0, 3))),
    );
    assert!(t2a.new_tags.contains(&Tag::WaterKill), "10 cannon shove into water");
    assert!(t2a.new_tags.contains(&Tag::MultiSave), "10 multi save");
    assert!(!has_unit(&t2a.state, "spawn_t2_1_2"), "10 pushed spawn drowns");
    assert_eq!(unit(&t2a.state, "mech_b").pos, Coord::new(3, 3));

    let t2b = act_ok(
        &t2a.state,
        &act("mech_c", Some(Coord::new(4, 3)), Some(Coord::new(4, 0))),
    );
    assert!(t2b.new_tags.is_empty());
    assert_eq!(
        unit(&t2b.state, "mech_a").pos,
        Coord::new(4, 2),
        "10 friendly shockwave pushes mech_a"
    );
    assert_eq!(unit(&t2b.state, "mech_c").pos, Coord::new(4, 3));
    assert!(!has_unit(&t2b.state, "bug_n3"), "10 artillery shell removes bug_n3");

    let t2c = act_ok(
        &t2b.state,
        &act("mech_a", Some(Coord::new(4, 1)), Some(Coord::new(5, 1))),
    );
    assert!(t2c.new_tags.is_empty());
    assert_eq!(unit(&t2c.state, "mech_a").pos, Coord::new(4, 1));
    assert!(!has_unit(&t2c.state, "bug_n5"), "10 punch removes bug_n5");

    let turn3 = end_ok(&t2c.state);
    assert_eq!(turn3.state.status, GameStatus::Playing);
    assert_eq!(turn3.state.turn, 3);
    assert!(turn3.new_tags.contains(&Tag::BodyBlock), "10 body block");
    assert!(turn3.new_tags.contains(&Tag::SpawnBlock), "10 spawn block");
    assert_eq!(unit(&turn3.state, "mech_b").hp, 1, "10 body block absorbs hit");
    assert_eq!(unit(&turn3.state, "mech_c").hp, 2, "10 spawn blocker wounded");
    assert!(!has_unit(&turn3.state, "spawn_t3_4_3"), "10 turn 3 spawn blocked");
    assert!(has_unit(&turn3.state, "spawn_t3_1_3"), "10 turn 3 spawn appears");
    assert_eq!(unit(&turn3.state, "spawn_t3_1_3").pos, Coord::new(1, 3));
    assert_eq!(turn3.state.active_spawns.len(), 3, "10 turn 4 preview");
    assert!(turn3.state.pending_hazards.iter().any(|hazard| matches!(
        hazard,
        HazardEvent::TidalWave { turn: 4, axis: TideAxis::Row, index: 3, .. }
    )));

    let t3a = act_ok(&turn3.state, &act("mech_c", None, Some(Coord::new(0, 3))));
    assert!(t3a.new_tags.is_empty());
    assert_eq!(
        unit(&t3a.state, "spawn_t3_1_3").pos,
        Coord::new(2, 3),
        "10 shockwave shoves spawn along row 3"
    );

    let t3b = act_ok(
        &t3a.state,
        &act("mech_a", Some(Coord::new(3, 2)), Some(Coord::new(3, 1))),
    );
    assert!(t3b.new_tags.is_empty());
    assert!(!has_unit(&t3b.state, "spawn_t2_4_2"), "10 punch removes spitter");
    assert_eq!(unit(&t3b.state, "mech_a").pos, Coord::new(3, 2));

    let turn4 = end_ok(&t3b.state);
    assert_eq!(turn4.state.status, GameStatus::Playing);
    assert_eq!(turn4.state.turn, 4);
    assert!(!has_unit(&turn4.state, "bug_n2"), "10 airstrike clears bug_n2");
    assert_eq!(unit(&turn4.state, "mech_a").hp, 2, "10 airstrike catches mech_a");
    assert_eq!(turn4.state.terrain[2][2], Terrain::Plain, "10 airstrike burns forest down");
    assert!(tile_has_status(&turn4.state, Coord::new(2, 2), TileStatus::Fire));
    assert!(!has_unit(&turn4.state, "spawn_t3_1_3"), "10 spawn blocks spawn");
    assert!(!has_unit(&turn4.state, "spawn_t4_2_3"), "10 turn 4 spawn denied");
    assert!(has_unit(&turn4.state, "spawn_t4_1_2"), "10 turn 4 spawn appears");
    assert_eq!(
        unit(&turn4.state, "spawn_t4_1_2").enemy_kind,
        Some(EnemyKind::ArtilleryBug)
    );
    assert_eq!(
        unit(&turn4.state, "spawn_t4_1_2")
            .intent
            .as_ref()
            .and_then(|intent| intent.target),
        Some(Coord::new(1, 4)),
        "10 artillery bug targets a building"
    );
    assert_eq!(turn4.state.active_spawns.len(), 3, "10 turn 5 preview");

    let t4a = act_ok(
        &turn4.state,
        &act("mech_c", Some(Coord::new(2, 4)), Some(Coord::new(2, 2))),
    );
    assert!(t4a.new_tags.is_empty());
    assert!(!has_unit(&t4a.state, "spawn_t4_1_2"), "10 shockwave drowns artillery bug");
    assert_eq!(
        unit(&t4a.state, "mech_a").pos,
        Coord::new(4, 2),
        "10 shockwave moves mech_a again"
    );
    assert_eq!(unit(&t4a.state, "mech_c").pos, Coord::new(2, 4));

    let t4b = act_ok(
        &t4a.state,
        &act("mech_a", Some(Coord::new(4, 5)), Some(Coord::new(5, 5))),
    );
    assert!(t4b.new_tags.is_empty());
    assert!(!has_unit(&t4b.state, "spawn_t4_5_5"), "10 punch removes southern surprise");
    assert_eq!(unit(&t4b.state, "mech_a").pos, Coord::new(4, 5));

    let repair_b = ActRequest {
        unit_id: "mech_b".to_string(),
        move_to: Some(Coord::new(4, 2)),
        attack: None,
        repair: true,
    };
    let t4c = apply_act(&t4b.state, &repair_b).expect("mech_b repair");
    assert_eq!(unit(&t4c.state, "mech_b").hp, 2, "10 repair heals");
    assert_eq!(unit(&t4c.state, "mech_b").pos, Coord::new(4, 2));

    let turn5 = end_ok(&t4c.state);
    assert_eq!(turn5.state.status, GameStatus::Playing);
    assert_eq!(turn5.state.turn, 5);
    for x in 0..6 {
        assert_eq!(
            turn5.state.terrain[x][3],
            Terrain::Water,
            "10 tidal wave floods row 3"
        );
    }
    assert!(!has_unit(&turn5.state, "spawn_t5_2_4"), "10 spawn blocked at (2,4)");
    assert_eq!(unit(&turn5.state, "mech_c").hp, 1, "10 spawn blocker wounded");
    assert!(has_unit(&turn5.state, "spawn_t5_0_4"));
    assert!(has_unit(&turn5.state, "spawn_t5_4_4"));
    assert_eq!(turn5.state.active_spawns.len(), 3, "10 turn 6 preview");
    assert!(turn5.state.pending_hazards.iter().any(|hazard| matches!(
        hazard,
        HazardEvent::Airstrike { turn: 5, .. }
    )));

    let t5a = act_ok(
        &turn5.state,
        &act("mech_c", Some(Coord::new(3, 5)), Some(Coord::new(0, 5))),
    );
    assert!(t5a.new_tags.is_empty());
    assert!(!has_unit(&t5a.state, "spawn_t5_0_4"), "10 shockwave drowns spitter");

    let t5b = act_ok(&t5a.state, &act("mech_b", None, Some(Coord::new(0, 2))));
    assert!(t5b.new_tags.is_empty());
    assert!(!has_unit(&t5b.state, "bug_web"), "10 cannon clears lingering webber");

    let repair_a = ActRequest {
        unit_id: "mech_a".to_string(),
        move_to: Some(Coord::new(5, 5)),
        attack: None,
        repair: true,
    };
    let t5c = apply_act(&t5b.state, &repair_a).expect("mech_a repair");
    assert_eq!(unit(&t5c.state, "mech_a").hp, 3, "10 mech_a restored");
    assert_eq!(unit(&t5c.state, "mech_a").pos, Coord::new(5, 5));

    let turn6 = end_ok(&t5c.state);
    assert_eq!(turn6.state.status, GameStatus::Playing);
    assert_eq!(turn6.state.turn, 6);
    assert!(!has_unit(&turn6.state, "spawn_t5_4_4"), "10 airstrike clears turn 5 spawn");
    assert!(!has_unit(&turn6.state, "spawn_t6_5_5"), "10 spawn blocked at (5,5)");
    assert_eq!(unit(&turn6.state, "mech_a").hp, 2);
    assert!(has_unit(&turn6.state, "spawn_t6_2_4"));
    assert!(has_unit(&turn6.state, "spawn_t6_4_4"));
    assert!(turn6.state.active_spawns.is_empty(), "10 no more reinforcements");
    assert!(turn6.state.pending_hazards.is_empty());

    let t6a = act_ok(
        &turn6.state,
        &act("mech_c", Some(Coord::new(0, 5)), Some(Coord::new(2, 5))),
    );
    assert!(t6a.new_tags.is_empty());
    assert!(!has_unit(&t6a.state, "spawn_t6_2_4"), "10 final shockwave drowns spawn");

    let t6b = act_ok(
        &t6a.state,
        &act("mech_a", Some(Coord::new(4, 5)), Some(Coord::new(4, 4))),
    );
    assert!(t6b.new_tags.is_empty());
    assert!(!has_unit(&t6b.state, "spawn_t6_4_4"), "10 final punch");
    assert_eq!(alive_enemy_count(&t6b.state), 0, "10 all enemies gone");

    let finished = end_ok(&t6b.state);
    assert_eq!(finished.state.status, GameStatus::Win);
    assert_eq!(finished.state.turn, 6);
    assert_eq!(finished.state.grid_hp, 6);
    assert_eq!(finished.state.grid_hp_max, 6);
    assert_eq!(alive_enemy_count(&finished.state), 0);
    assert_eq!(finished.state.illegal_commands, 0);
    assert!(finished.new_tags.contains(&Tag::CleanHands));
    assert_tags(
        &finished.state,
        [
            Tag::WaterKill,
            Tag::FriendlyFire,
            Tag::MultiSave,
            Tag::BodyBlock,
            Tag::ChainCombo,
            Tag::CleanHands,
            Tag::SpawnBlock,
        ],
    );
    for id in ["mech_a", "mech_b", "mech_c"] {
        assert!(is_alive(&finished.state, id), "10 {id} survives");
    }
    assert_eq!(unit(&finished.state, "mech_a").hp, 2);
    assert_eq!(unit(&finished.state, "mech_b").hp, 2);
    assert_eq!(unit(&finished.state, "mech_c").hp, 1);
    finished.state
}

#[test]
fn test_level_10_swarm_siege_solution() {
    let level = builtin_level("10_swarm_siege")
        .expect("builtin level lookup succeeds")
        .expect("builtin level present");
    let state = new_game(&level).expect("new game succeeds");
    let finished = solve_10_swarm_siege(&level, state);
    assert_eq!(finished.status, GameStatus::Win);
}
