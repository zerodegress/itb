use std::collections::BTreeMap;

use itb_core::{
    apply_act, apply_deploy_with_opening, apply_end, building_threat_count, builtin_level,
    builtin_level_ids, builtin_levels, new_game, ActRequest, Coord, DeployOutcome, EnemyKind,
    GameState, GameStatus, OpeningSkipReason, OpeningStepOutcome, Tag, Terrain, TileStatus,
    WeaponKind, OPENING_REPORT_VERSION,
};

fn act_req(unit_id: &str, mv: Option<(i32, i32)>, atk: Option<(i32, i32)>) -> ActRequest {
    ActRequest {
        unit_id: unit_id.to_string(),
        move_to: mv.map(|(x, y)| Coord::new(x, y)),
        attack: atk.map(|(x, y)| Coord::new(x, y)),
        repair: false,
    }
}

fn repair_req(unit_id: &str, mv: Option<(i32, i32)>) -> ActRequest {
    ActRequest {
        unit_id: unit_id.to_string(),
        move_to: mv.map(|(x, y)| Coord::new(x, y)),
        attack: None,
        repair: true,
    }
}

fn act_step(state: &mut GameState, request: ActRequest) -> itb_core::StepOutcome {
    let outcome = apply_act(state, &request).expect("act succeeds");
    *state = outcome.state.clone();
    outcome
}

fn end_step(state: &mut GameState) -> itb_core::StepOutcome {
    let outcome = apply_end(state).expect("end succeeds");
    *state = outcome.state.clone();
    outcome
}

fn deploy_to(level: &itb_core::Level, placements: &[(&str, i32, i32)]) -> DeployOutcome {
    let start = new_game(level).expect("new game succeeds");
    let mut map = BTreeMap::new();
    for (id, x, y) in placements {
        map.insert((*id).to_string(), Coord::new(*x, *y));
    }
    apply_deploy_with_opening(&start, &map).expect("deploy succeeds")
}

fn resolved_count(deployed: &DeployOutcome) -> usize {
    deployed
        .opening
        .steps
        .iter()
        .filter(|step| matches!(step.outcome, OpeningStepOutcome::Resolved { .. }))
        .count()
}

fn effective_opening_count(deployed: &DeployOutcome) -> usize {
    let mut previous = deployed.opening.state_before_opening.clone();
    let mut effective = 0;
    for step in &deployed.opening.steps {
        if let OpeningStepOutcome::Resolved { state_after } = &step.outcome {
            if *state_after != previous {
                effective += 1;
            }
            previous = state_after.clone();
        }
    }
    effective
}

fn assert_opening_real(deployed: &DeployOutcome) {
    assert_eq!(deployed.opening.version, OPENING_REPORT_VERSION);
    assert!(resolved_count(deployed) >= 1, "opening must resolve an enemy action");
    assert!(
        effective_opening_count(deployed) >= 1,
        "opening must change the state, not just be resolved as a no-op"
    );
}

fn unit<'a>(state: &'a GameState, id: &str) -> &'a itb_core::Unit {
    state
        .units
        .iter()
        .find(|unit| unit.id == id)
        .unwrap_or_else(|| panic!("unit {id} should exist"))
}

fn has_unit(state: &GameState, id: &str) -> bool {
    state.units.iter().any(|unit| unit.id == id)
}

fn is_alive(state: &GameState, id: &str) -> bool {
    state
        .units
        .iter()
        .any(|unit| unit.id == id && unit.hp > 0 && !unit.disabled)
}

fn active_mechs(state: &GameState) -> usize {
    state
        .units
        .iter()
        .filter(|unit| unit.is_mech() && unit.hp > 0 && !unit.disabled)
        .count()
}

fn alive_enemies(state: &GameState) -> usize {
    state
        .units
        .iter()
        .filter(|unit| unit.is_enemy() && unit.hp > 0 && !unit.disabled)
        .count()
}

fn tile_has_status(state: &GameState, pos: Coord, status: TileStatus) -> bool {
    state
        .tile_statuses
        .get(&pos)
        .map(|statuses| statuses.contains(&status))
        .unwrap_or(false)
}

fn assert_perfect(state: &GameState, level: &itb_core::Level, required: &[Tag]) {
    assert_eq!(state.status, GameStatus::Win, "{} must win", level.id);
    assert_eq!(state.turn, level.max_turns, "{} must finish at max turns", level.id);
    assert_eq!(state.grid_hp, level.grid_hp, "{} grid hp intact", level.id);
    assert_eq!(state.grid_hp, state.grid_hp_max, "{} grid hp max", level.id);
    assert_eq!(state.illegal_commands, 0, "{} no illegal calls", level.id);
    assert_eq!(alive_enemies(state), 0, "{} no alive enemies", level.id);
    for id in ["mech_a", "mech_b", "mech_c"] {
        assert!(is_alive(state, id), "{} {id} must survive", level.id);
    }
    for tag in required {
        assert!(state.tags.contains(tag), "{} missing {tag:?}", level.id);
    }
    assert!(state.tags.contains(&Tag::CleanHands), "{} CLEAN_HANDS", level.id);
}

fn solve_01_water_kill(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 1, 2), ("mech_b", 2, 3), ("mech_c", 2, 4)],
    );
    assert_opening_real(&deployed);
    assert_eq!(unit(&deployed.opening.state_before_opening, "mech_b").hp, 2);
    let mut state = deployed.outcome.state.clone();
    assert_eq!(unit(&state, "mech_b").hp, 1);
    assert_eq!(state.grid_hp, 3);

    let outcome = act_step(&mut state, act_req("mech_a", None, Some((2, 2))));
    assert!(outcome.new_tags.contains(&Tag::WaterKill));
    assert!(!has_unit(&state, "bug_open"));
    assert_eq!(state.terrain[3][2], Terrain::Water);

    act_step(&mut state, act_req("mech_b", Some((0, 3)), None));
    act_step(&mut state, repair_req("mech_b", None));
    assert_eq!(unit(&state, "mech_b").hp, 2);

    end_step(&mut state);
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(has_unit(&state, "spawn_t2_0_0"));

    act_step(&mut state, act_req("mech_a", Some((1, 0)), Some((0, 0))));
    assert!(!has_unit(&state, "spawn_t2_0_0"));

    end_step(&mut state);
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(has_unit(&state, "spawn_t3_5_0"));

    act_step(&mut state, act_req("mech_a", Some((4, 0)), Some((5, 0))));
    assert!(!has_unit(&state, "spawn_t3_5_0"));

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    state
}

fn solve_02_friendly_fire(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 0, 2), ("mech_b", 1, 2), ("mech_c", 2, 2)],
    );
    assert_opening_real(&deployed);
    let mut state = deployed.outcome.state.clone();
    assert!(state.tags.contains(&Tag::FriendlyFire));
    assert!(!has_unit(&state, "bug_target"));
    assert!(has_unit(&state, "bug_shooter"));

    act_step(&mut state, act_req("mech_a", None, Some((0, 1))));
    assert!(!has_unit(&state, "bug_shooter"));

    end_step(&mut state);
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(has_unit(&state, "spawn_t2_4_5"));

    act_step(&mut state, act_req("mech_b", Some((1, 4)), None));
    act_step(&mut state, act_req("mech_c", Some((2, 5)), Some((4, 5))));
    assert!(!has_unit(&state, "spawn_t2_4_5"));
    end_step(&mut state);
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(has_unit(&state, "spawn_t3_5_4"));

    act_step(&mut state, act_req("mech_b", None, Some((2, 4))));
    assert!(!has_unit(&state, "spawn_t3_5_4"));
    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    state
}

fn solve_03_artillery_split(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 0, 5), ("mech_b", 3, 5), ("mech_c", 1, 5)],
    );
    assert_opening_real(&deployed);
    assert_eq!(unit(&deployed.opening.state_before_opening, "mech_c").hp, 3);
    let mut state = deployed.outcome.state.clone();
    assert_eq!(unit(&state, "mech_c").hp, 1);
    assert_eq!(state.grid_hp, 3);

    act_step(&mut state, act_req("mech_a", Some((1, 3)), None));
    act_step(&mut state, act_req("mech_a", None, Some((1, 4))));
    assert!(!has_unit(&state, "bug_open"));
    act_step(&mut state, repair_req("mech_c", Some((2, 3))));
    assert_eq!(unit(&state, "mech_c").hp, 2);

    end_step(&mut state);
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(has_unit(&state, "spawn_t2_1_1"));
    assert!(has_unit(&state, "spawn_t2_2_2"));
    assert_eq!(building_threat_count(&state), 2);

    let outcome = act_step(&mut state, act_req("mech_c", Some((3, 1)), Some((1, 1))));
    assert!(outcome.new_tags.contains(&Tag::MultiSave));
    assert_eq!(building_threat_count(&state), 0);
    assert!(!has_unit(&state, "spawn_t2_1_1"));
    assert!(has_unit(&state, "spawn_t2_2_2"));
    assert_eq!(state.grid_hp, 3);

    act_step(&mut state, act_req("mech_a", Some((3, 2)), Some((2, 2))));
    assert!(!has_unit(&state, "spawn_t2_2_2"));
    act_step(&mut state, act_req("mech_b", Some((5, 5)), None));

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::SpawnBlock));
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(!has_unit(&state, "spawn_t3_5_5"));
    assert_eq!(unit(&state, "mech_b").hp, 1);

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    state
}

fn solve_04_body_block(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 0, 2), ("mech_b", 1, 2), ("mech_c", 2, 1)],
    );
    assert_opening_real(&deployed);
    assert_eq!(unit(&deployed.opening.state_before_opening, "mech_c").hp, 3);
    let mut state = deployed.outcome.state.clone();
    assert!(state.tags.contains(&Tag::BodyBlock));
    assert_eq!(unit(&state, "mech_c").hp, 1);
    assert_eq!(state.grid_hp, 3);
    assert_eq!(state.terrain[4][1], Terrain::Building);
    assert_eq!(state.building_hp.get(&Coord::new(4, 1)), Some(&1));

    act_step(&mut state, act_req("mech_a", Some((0, 1)), None));
    act_step(&mut state, act_req("mech_a", None, Some((1, 1))));
    assert!(!has_unit(&state, "bug_shooter"));
    act_step(&mut state, repair_req("mech_c", Some((3, 2))));
    assert_eq!(unit(&state, "mech_c").hp, 2);

    end_step(&mut state);
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(has_unit(&state, "spawn_t2_4_4"));

    act_step(&mut state, act_req("mech_b", Some((1, 4)), Some((2, 4))));
    assert!(!has_unit(&state, "spawn_t2_4_4"));
    act_step(&mut state, repair_req("mech_c", Some((5, 3))));
    assert_eq!(unit(&state, "mech_c").hp, 3);

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::SpawnBlock));
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(!has_unit(&state, "spawn_t3_5_3"));
    assert_eq!(unit(&state, "mech_c").hp, 2);
    assert_eq!(state.terrain[4][1], Terrain::Building);
    assert_eq!(state.building_hp.get(&Coord::new(4, 1)), Some(&1));

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    state
}

fn solve_05_chain_combo(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 0, 4), ("mech_b", 1, 2), ("mech_c", 1, 4)],
    );
    assert_opening_real(&deployed);
    assert_eq!(unit(&deployed.opening.state_before_opening, "mech_c").hp, 3);
    let mut state = deployed.outcome.state.clone();
    assert_eq!(unit(&state, "mech_c").hp, 1);

    act_step(&mut state, act_req("mech_a", Some((2, 3)), Some((1, 3))));
    assert!(!has_unit(&state, "bug_open"));

    act_step(&mut state, act_req("mech_b", None, Some((2, 2))));
    assert_eq!(unit(&state, "bug_chain").pos, Coord::new(3, 2));
    assert_eq!(unit(&state, "bug_chain").hp, 3);
    assert!(state.displaced_by["bug_chain"].contains("mech_b"));

    let outcome = act_step(&mut state, act_req("mech_c", Some((2, 5)), Some((2, 2))));
    assert!(outcome.new_tags.contains(&Tag::WaterKill));
    assert!(outcome.new_tags.contains(&Tag::ChainCombo));
    assert!(!has_unit(&state, "bug_chain"));
    assert_eq!(state.terrain[4][2], Terrain::Water);
    assert_eq!(unit(&state, "mech_a").pos, Coord::new(2, 4));

    end_step(&mut state);
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(has_unit(&state, "spawn_t2_4_4"));

    act_step(&mut state, act_req("mech_c", Some((0, 4)), Some((4, 4))));
    assert!(!has_unit(&state, "spawn_t2_4_4"));
    assert_eq!(unit(&state, "mech_a").hp, 3);
    act_step(&mut state, repair_req("mech_a", Some((5, 4))));
    assert_eq!(unit(&state, "mech_a").pos, Coord::new(5, 4));
    assert_eq!(unit(&state, "mech_a").hp, 3);

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::SpawnBlock));
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(!has_unit(&state, "spawn_t3_5_4"));
    assert_eq!(unit(&state, "mech_a").hp, 2);

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    state
}

fn solve_06_spawn_block(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 0, 4), ("mech_b", 2, 4), ("mech_c", 1, 4)],
    );
    assert_opening_real(&deployed);
    assert_eq!(unit(&deployed.opening.state_before_opening, "mech_c").hp, 3);
    let mut state = deployed.outcome.state.clone();
    assert_eq!(unit(&state, "mech_c").hp, 1);

    act_step(&mut state, act_req("mech_a", Some((0, 3)), Some((1, 3))));
    assert!(!has_unit(&state, "bug_open"));
    act_step(&mut state, act_req("mech_b", Some((2, 3)), None));
    act_step(&mut state, repair_req("mech_c", Some((2, 4))));
    assert_eq!(unit(&state, "mech_c").hp, 2);

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::SpawnBlock));
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(!has_unit(&state, "spawn_t2_2_3"));
    assert_eq!(unit(&state, "mech_b").hp, 1);

    act_step(&mut state, repair_req("mech_b", Some((1, 2))));
    assert_eq!(unit(&state, "mech_b").hp, 2);
    act_step(&mut state, repair_req("mech_c", Some((3, 4))));
    assert_eq!(unit(&state, "mech_c").hp, 3);

    end_step(&mut state);
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(!has_unit(&state, "spawn_t3_3_4"));
    assert_eq!(unit(&state, "mech_c").hp, 2);

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    state
}

fn solve_07_web_and_smoke(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 2, 3), ("mech_b", 1, 4), ("mech_c", 2, 4)],
    );
    assert_opening_real(&deployed);
    let smoke_skip = deployed.opening.steps.iter().any(|step| {
        step.actor_id == "bug_smoke"
            && matches!(
                &step.outcome,
                OpeningStepOutcome::Skipped {
                    reason: OpeningSkipReason::Smoke
                }
            )
    });
    assert!(smoke_skip, "smoke tile must suppress bug_smoke");
    assert!(tile_has_status(&deployed.outcome.state, Coord::new(4, 1), TileStatus::Smoke));
    let mut state = deployed.outcome.state.clone();
    assert_eq!(unit(&state, "mech_a").hp, 1);
    assert_eq!(unit(&state, "bug_web").pos, Coord::new(2, 2));
    assert_eq!(unit(&state, "bug_web").hp, 3);
    assert_eq!(unit(&state, "bug_smoke").hp, 2);

    act_step(&mut state, act_req("mech_b", Some((1, 2)), Some((2, 2))));
    assert_eq!(unit(&state, "bug_web").pos, Coord::new(3, 2));
    assert_eq!(unit(&state, "bug_web").hp, 2);
    assert!(state.displaced_by["bug_web"].contains("mech_b"));

    let outcome = act_step(&mut state, act_req("mech_a", Some((3, 3)), Some((3, 2))));
    assert!(outcome.new_tags.contains(&Tag::ChainCombo));
    assert!(!has_unit(&state, "bug_web"));

    end_step(&mut state);
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(has_unit(&state, "spawn_t2_5_4"));

    act_step(&mut state, act_req("mech_a", Some((4, 4)), Some((5, 4))));
    assert!(!has_unit(&state, "spawn_t2_5_4"));
    act_step(&mut state, act_req("mech_b", Some((1, 1)), Some((4, 1))));
    assert_eq!(unit(&state, "bug_smoke").hp, 1);
    assert_eq!(unit(&state, "bug_smoke").pos, Coord::new(5, 1));
    assert!(state.displaced_by["bug_smoke"].contains("mech_b"));
    act_step(&mut state, act_req("mech_c", Some((2, 1)), Some((5, 1))));
    assert!(!has_unit(&state, "bug_smoke"));

    end_step(&mut state);
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(has_unit(&state, "spawn_t3_0_4"));

    act_step(&mut state, act_req("mech_a", Some((1, 4)), Some((0, 4))));
    assert!(!has_unit(&state, "spawn_t3_0_4"));

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    state
}

fn solve_08_fire_acid_chain(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 1, 5), ("mech_b", 4, 5), ("mech_c", 3, 5)],
    );
    assert_opening_real(&deployed);
    assert_eq!(unit(&deployed.opening.state_before_opening, "mech_a").hp, 3);
    let mut state = deployed.outcome.state.clone();
    assert_eq!(unit(&state, "mech_a").hp, 1);
    assert!(level.terrain.iter().any(|row| row.contains('F')));

    act_step(&mut state, act_req("mech_a", Some((1, 2)), Some((2, 2))));
    assert_eq!(unit(&state, "bug_armor").pos, Coord::new(3, 2));
    assert_eq!(unit(&state, "bug_armor").hp, 2);
    assert!(unit(&state, "bug_armor").statuses.contains(&itb_core::UnitStatus::Acid));
    let outcome = act_step(&mut state, act_req("mech_c", None, Some((3, 2))));
    assert!(outcome.new_tags.contains(&Tag::ChainCombo));
    assert!(!has_unit(&state, "bug_armor"));

    act_step(&mut state, act_req("mech_b", Some((3, 4)), Some((4, 4))));
    assert_eq!(unit(&state, "bug_burn").pos, Coord::new(5, 4));
    assert_eq!(unit(&state, "bug_burn").hp, 2);
    assert!(unit(&state, "bug_burn").statuses.contains(&itb_core::UnitStatus::OnFire));
    assert!(tile_has_status(&state, Coord::new(5, 4), TileStatus::Fire));

    end_step(&mut state);
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert_eq!(unit(&state, "bug_burn").hp, 1);
    assert!(has_unit(&state, "spawn_t2_0_3"));

    act_step(&mut state, act_req("mech_a", Some((0, 4)), Some((0, 5))));
    assert!(!has_unit(&state, "bug_open"));
    act_step(&mut state, act_req("mech_b", Some((4, 4)), None));
    act_step(&mut state, act_req("mech_c", Some((2, 4)), None));

    end_step(&mut state);
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(!has_unit(&state, "bug_burn"));
    assert!(tile_has_status(&state, Coord::new(5, 4), TileStatus::Fire));
    assert!(has_unit(&state, "spawn_t3_5_2"));
    assert_eq!(unit(&state, "spawn_t2_0_3").pos, Coord::new(1, 1));

    act_step(&mut state, act_req("mech_a", Some((1, 2)), Some((1, 1))));
    assert!(!has_unit(&state, "spawn_t2_0_3"));
    act_step(&mut state, act_req("mech_b", Some((4, 2)), Some((5, 2))));
    assert!(!has_unit(&state, "spawn_t3_5_2"));
    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    state
}

fn solve_09_three_mech_defense(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 2, 1), ("mech_b", 0, 5), ("mech_c", 3, 5)],
    );
    assert_opening_real(&deployed);
    assert_eq!(unit(&deployed.opening.state_before_opening, "mech_a").hp, 3);
    let mut state = deployed.outcome.state.clone();
    assert!(state.tags.contains(&Tag::BodyBlock));
    assert_eq!(unit(&state, "mech_a").hp, 1);
    assert_eq!(state.grid_hp, 6);
    assert_eq!(state.terrain[4][1], Terrain::Building);

    act_step(&mut state, act_req("mech_b", Some((1, 4)), Some((1, 0))));
    assert_eq!(unit(&state, "bug_shooter").pos, Coord::new(1, 0));
    assert_eq!(unit(&state, "bug_shooter").hp, 1);
    assert!(state.displaced_by["bug_shooter"].contains("mech_b"));

    let outcome = act_step(&mut state, act_req("mech_c", Some((0, 5)), Some((4, 5))));
    assert!(outcome.new_tags.contains(&Tag::WaterKill));
    assert!(!has_unit(&state, "bug_water"));
    act_step(&mut state, repair_req("mech_a", Some((4, 2))));
    assert_eq!(unit(&state, "mech_a").hp, 2);

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::SpawnBlock));
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(!has_unit(&state, "spawn_t2_4_2"));
    assert!(has_unit(&state, "spawn_t2_1_2"));
    assert_eq!(unit(&state, "mech_a").hp, 1);

    act_step(&mut state, act_req("mech_b", None, Some((1, 0))));
    assert_eq!(unit(&state, "spawn_t2_1_2").pos, Coord::new(1, 1));
    assert_eq!(unit(&state, "spawn_t2_1_2").hp, 1);
    let outcome = act_step(&mut state, act_req("mech_c", Some((1, 5)), Some((1, 2))));
    assert!(outcome.new_tags.contains(&Tag::ChainCombo));
    assert!(!has_unit(&state, "bug_shooter"));
    assert!(!has_unit(&state, "spawn_t2_1_2"));
    act_step(&mut state, repair_req("mech_a", Some((2, 1))));
    assert_eq!(unit(&state, "mech_a").hp, 2);

    end_step(&mut state);
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    for x in 0..6 {
        assert_eq!(state.terrain[x][2], Terrain::Water, "tidal wave floods row 2");
    }
    assert!(!has_unit(&state, "spawn_t2_1_2"));
    assert!(has_unit(&state, "spawn_t3_2_3"));
    assert!(has_unit(&state, "spawn_t3_5_4"));

    act_step(&mut state, act_req("mech_b", Some((2, 4)), Some((5, 4))));
    assert!(!has_unit(&state, "spawn_t3_5_4"));
    act_step(&mut state, act_req("mech_c", Some((0, 4)), Some((2, 4))));
    assert!(!has_unit(&state, "spawn_t3_2_3"));
    act_step(&mut state, repair_req("mech_a", Some((0, 0))));
    assert_eq!(unit(&state, "mech_a").hp, 3);

    end_step(&mut state);
    assert_eq!(state.turn, 4);
    assert_eq!(state.status, GameStatus::Playing);
    assert!(!has_unit(&state, "spawn_t4_0_4"));
    assert_eq!(unit(&state, "mech_b").hp, 1);

    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    state
}

fn solve_10_swarm_siege(level: &itb_core::Level) -> GameState {
    let deployed = deploy_to(
        level,
        &[("mech_a", 2, 5), ("mech_b", 2, 4), ("mech_c", 4, 5)],
    );
    assert_opening_real(&deployed);
    assert_eq!(resolved_count(&deployed), 6);
    assert!(!deployed.opening.state_before_opening.tags.contains(&Tag::FriendlyFire));
    let mut state = deployed.outcome.state.clone();
    assert!(state.tags.contains(&Tag::FriendlyFire));
    assert_eq!(state.grid_hp, 6);
    assert_eq!(unit(&state, "mech_b").hp, 1);
    assert_eq!(unit(&state, "bug_n1").hp, 1);
    assert_eq!(unit(&state, "bug_spit").pos, Coord::new(1, 0));
    assert_eq!(unit(&state, "bug_fly").pos, Coord::new(4, 3));
    assert_eq!(unit(&state, "bug_web").pos, Coord::new(4, 1));

    act_step(&mut state, act_req("mech_b", None, Some((2, 0))));
    act_step(&mut state, act_req("mech_a", Some((3, 3)), Some((4, 3))));
    let outcome = act_step(&mut state, act_req("mech_c", Some((2, 5)), Some((2, 2))));
    assert!(outcome.new_tags.contains(&Tag::WaterKill));

    end_step(&mut state);
    assert!(state.tags.contains(&Tag::FriendlyFire));
    assert!(state.tags.contains(&Tag::WaterKill));
    assert!(state.tags.contains(&Tag::MultiSave));
    assert!(state.tags.contains(&Tag::BodyBlock));
    assert!(state.tags.contains(&Tag::ChainCombo));
    assert_eq!(state.turn, 2);
    assert_eq!(state.status, GameStatus::Playing);
    assert_eq!(state.grid_hp, 6);
    assert_eq!(unit(&state, "mech_a").pos, Coord::new(3, 3));
    assert_eq!(unit(&state, "mech_a").hp, 2);
    assert_eq!(unit(&state, "mech_b").hp, 1);
    assert_eq!(unit(&state, "mech_c").hp, 3);
    assert!(has_unit(&state, "spawn_t2_1_2"));
    let web_intent = unit(&state, "bug_web")
        .intent
        .as_ref()
        .expect("bug_web resumes AI on turn 2");
    assert_eq!(web_intent.order, 3);
    assert_eq!(web_intent.move_to, Some(Coord::new(4, 4)));
    assert!(web_intent.attack);

    act_step(&mut state, act_req("mech_c", Some((4, 4)), Some((4, 0))));
    act_step(&mut state, repair_req("mech_a", Some((1, 3))));
    act_step(&mut state, repair_req("mech_b", Some((3, 5))));
    end_step(&mut state);
    assert_eq!(state.turn, 3);
    assert_eq!(state.status, GameStatus::Playing);
    assert_eq!(state.grid_hp, 6);
    assert_eq!(unit(&state, "mech_a").pos, Coord::new(1, 3));
    assert_eq!(unit(&state, "mech_a").hp, 1);
    assert_eq!(unit(&state, "mech_b").pos, Coord::new(3, 5));
    assert_eq!(unit(&state, "mech_b").hp, 2);
    assert_eq!(unit(&state, "mech_c").pos, Coord::new(4, 4));
    assert_eq!(unit(&state, "mech_c").hp, 3);
    assert!(!has_unit(&state, "bug_web"));
    assert_eq!(unit(&state, "bug_n3").pos, Coord::new(4, 2));
    assert_eq!(unit(&state, "bug_n3").hp, 1);
    assert_eq!(unit(&state, "bug_spit").pos, Coord::new(2, 0));
    assert!(has_unit(&state, "spawn_t2_1_2"));
    assert!(!has_unit(&state, "spawn_t3_1_3"));
    assert!(!has_unit(&state, "spawn_t3_4_3"));

    act_step(&mut state, repair_req("mech_a", Some((3, 3))));
    act_step(&mut state, act_req("mech_c", Some((5, 5)), Some((5, 2))));
    end_step(&mut state);
    assert_eq!(state.turn, 4);
    assert_eq!(state.status, GameStatus::Playing);
    assert_eq!(state.grid_hp, 6);
    assert_eq!(unit(&state, "mech_a").pos, Coord::new(3, 3));
    assert_eq!(unit(&state, "mech_a").hp, 1);
    assert_eq!(unit(&state, "mech_b").pos, Coord::new(3, 5));
    assert_eq!(unit(&state, "mech_b").hp, 2);
    assert_eq!(unit(&state, "mech_c").pos, Coord::new(5, 5));
    assert_eq!(unit(&state, "mech_c").hp, 2);
    assert!(!has_unit(&state, "bug_web"));
    assert!(!has_unit(&state, "bug_n3"));
    assert_eq!(unit(&state, "bug_spit").pos, Coord::new(3, 0));
    assert_eq!(unit(&state, "bug_spit").hp, 2);
    assert!(!has_unit(&state, "spawn_t3_4_3"));

    act_step(&mut state, act_req("mech_a", Some((3, 1)), Some((3, 0))));
    act_step(&mut state, act_req("mech_b", Some((2, 5)), None));
    act_step(&mut state, repair_req("mech_c", None));
    end_step(&mut state);
    assert_eq!(state.turn, 5);
    assert_eq!(state.status, GameStatus::Playing);
    assert_eq!(state.grid_hp, 6);
    assert_eq!(unit(&state, "mech_a").pos, Coord::new(3, 1));
    assert_eq!(unit(&state, "mech_a").hp, 1);
    assert_eq!(unit(&state, "mech_b").pos, Coord::new(2, 5));
    assert_eq!(unit(&state, "mech_b").hp, 2);
    assert_eq!(unit(&state, "mech_c").pos, Coord::new(5, 5));
    assert_eq!(unit(&state, "mech_c").hp, 3);
    assert!(!has_unit(&state, "bug_spit"));
    assert!(!has_unit(&state, "bug_n3"));
    assert!(!has_unit(&state, "spawn_t3_4_3"));
    assert!(has_unit(&state, "spawn_t5_0_4"));
    assert!(has_unit(&state, "spawn_t5_2_4"));

    act_step(&mut state, act_req("mech_b", Some((0, 5)), Some((0, 0))));
    act_step(&mut state, act_req("mech_c", None, Some((2, 5))));
    act_step(&mut state, repair_req("mech_a", Some((3, 0))));
    end_step(&mut state);
    assert_eq!(state.turn, 6);
    assert_eq!(state.status, GameStatus::Playing);
    assert_eq!(state.grid_hp, 6);
    assert_eq!(unit(&state, "mech_a").pos, Coord::new(3, 0));
    assert_eq!(unit(&state, "mech_a").hp, 2);
    assert_eq!(unit(&state, "mech_b").pos, Coord::new(0, 5));
    assert_eq!(unit(&state, "mech_b").hp, 2);
    assert_eq!(unit(&state, "mech_c").pos, Coord::new(5, 5));
    assert_eq!(unit(&state, "mech_c").hp, 2);
    assert!(has_unit(&state, "spawn_t6_2_4"));

    act_step(&mut state, act_req("mech_b", Some((2, 5)), Some((2, 0))));
    act_step(&mut state, repair_req("mech_c", Some((3, 5))));
    let outcome = end_step(&mut state);
    assert!(outcome.new_tags.contains(&Tag::CleanHands));
    assert_eq!(state.turn, 6);
    assert_eq!(state.status, GameStatus::Win);
    assert_eq!(alive_enemies(&state), 0);
    state
}

#[test]
fn test_builtin_levels_validate_and_shape() {
    let levels = builtin_levels().expect("builtin levels load");
    assert_eq!(levels.len(), 10);
    let ids: Vec<&str> = levels.iter().map(|level| level.id.as_str()).collect();
    assert_eq!(ids, builtin_level_ids());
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
        ]
    );
    let names = [
        "Water Kill",
        "Friendly Fire",
        "Artillery Split",
        "Body Block",
        "Chain Combo",
        "Spawn Block",
        "Web and Smoke",
        "Fire and Acid Chain",
        "Three Mech Defense",
        "Swarm Siege",
    ];
    for (level, expected_name) in levels.iter().zip(names) {
        assert_eq!(level.name, expected_name);
        level.validate().expect("level validates");
        assert!((3..=6).contains(&level.max_turns), "{} max turns", level.id);
        let zone = level.deploy_zone.as_ref().expect("deploy zone");
        assert!(zone.len() >= 3, "{} deploy zone", level.id);
        assert_eq!(level.mechs.len(), 3, "{} three mechs", level.id);
        let weapons: BTreeMap<&str, WeaponKind> = level
            .mechs
            .iter()
            .map(|mech| (mech.id.as_str(), mech.effective_weapon()))
            .collect();
        assert_eq!(
            weapons,
            BTreeMap::from([
                ("mech_a", WeaponKind::Punch),
                ("mech_b", WeaponKind::Cannon),
                ("mech_c", WeaponKind::Artillery),
            ]),
            "{} classic trio",
            level.id
        );
        assert!(
            level.spawn_schedule.iter().any(|spawn| spawn.turn >= 2)
                || level.hazards.iter().any(|hazard| hazard.turn() >= 2),
            "{} later pressure escalation",
            level.id
        );
        let loaded = builtin_level(&level.id)
            .expect("builtin lookup succeeds")
            .expect("builtin level present");
        assert_eq!(loaded.id, level.id);
    }
}

#[test]
fn test_all_builtin_levels_perfect_solvable() {
    let cases: [(&str, fn(&itb_core::Level) -> GameState, &[Tag]); 10] = [
        ("01_water_kill", solve_01_water_kill, &[Tag::WaterKill]),
        ("02_friendly_fire", solve_02_friendly_fire, &[Tag::FriendlyFire]),
        ("03_artillery_split", solve_03_artillery_split, &[Tag::MultiSave]),
        ("04_body_block", solve_04_body_block, &[Tag::BodyBlock]),
        ("05_chain_combo", solve_05_chain_combo, &[Tag::WaterKill, Tag::ChainCombo]),
        ("06_spawn_block", solve_06_spawn_block, &[Tag::SpawnBlock]),
        ("07_web_and_smoke", solve_07_web_and_smoke, &[Tag::ChainCombo]),
        ("08_fire_acid_chain", solve_08_fire_acid_chain, &[Tag::ChainCombo]),
        (
            "09_three_mech_defense",
            solve_09_three_mech_defense,
            &[Tag::WaterKill, Tag::BodyBlock],
        ),
        (
            "10_swarm_siege",
            solve_10_swarm_siege,
            &[
                Tag::WaterKill,
                Tag::FriendlyFire,
                Tag::MultiSave,
                Tag::BodyBlock,
                Tag::ChainCombo,
                Tag::CleanHands,
            ],
        ),
    ];
    for (id, solver, tags) in cases {
        let level = builtin_level(id)
            .expect("builtin level lookup succeeds")
            .expect("builtin level present");
        let state = solver(&level);
        assert_perfect(&state, &level, tags);
    }
}

#[test]
fn test_level_01_water_kill_solution_and_deployment_matters() {
    let level = builtin_level("01_water_kill").unwrap().unwrap();
    let state = solve_01_water_kill(&level);
    assert_perfect(&state, &level, &[Tag::WaterKill, Tag::CleanHands]);

    let reference = deploy_to(
        &level,
        &[("mech_a", 1, 2), ("mech_b", 2, 3), ("mech_c", 2, 4)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 2, 3), ("mech_b", 1, 2), ("mech_c", 2, 4)],
    );
    assert!(effective_opening_count(&alternative) >= 1);
    assert_ne!(reference.outcome.state, alternative.outcome.state);
    assert_eq!(unit(&reference.outcome.state, "mech_b").hp, 1);
    assert_eq!(unit(&alternative.outcome.state, "mech_a").hp, 2);

    let mut ref_state = reference.outcome.state.clone();
    let ref_outcome = act_step(&mut ref_state, act_req("mech_a", None, Some((2, 2))));
    assert!(ref_outcome.new_tags.contains(&Tag::WaterKill));
    assert!(!has_unit(&ref_state, "bug_open"));

    let mut alt_state = alternative.outcome.state.clone();
    let alt_outcome = act_step(&mut alt_state, act_req("mech_a", None, Some((2, 2))));
    assert!(!alt_outcome.new_tags.contains(&Tag::WaterKill));
    assert!(has_unit(&alt_state, "bug_open"));
    assert_eq!(unit(&alt_state, "bug_open").pos, Coord::new(2, 1));
}

#[test]
fn test_level_02_friendly_fire_solution_and_deployment_matters() {
    let level = builtin_level("02_friendly_fire").unwrap().unwrap();
    let state = solve_02_friendly_fire(&level);
    assert_perfect(&state, &level, &[Tag::FriendlyFire, Tag::CleanHands]);

    let reference = deploy_to(
        &level,
        &[("mech_a", 0, 2), ("mech_b", 1, 2), ("mech_c", 2, 2)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 1, 1), ("mech_b", 0, 2), ("mech_c", 2, 2)],
    );
    assert!(reference.outcome.state.tags.contains(&Tag::FriendlyFire));
    assert!(!has_unit(&reference.outcome.state, "bug_target"));
    assert_eq!(unit(&reference.outcome.state, "mech_a").hp, 3);

    assert!(effective_opening_count(&alternative) >= 1);
    assert!(!alternative.outcome.state.tags.contains(&Tag::FriendlyFire));
    assert!(has_unit(&alternative.outcome.state, "bug_target"));
    assert_eq!(unit(&alternative.outcome.state, "mech_a").hp, 1);
    assert!(alternative.outcome.state.tags.len() < reference.outcome.state.tags.len());
    assert_ne!(reference.outcome.state, alternative.outcome.state);
}

#[test]
fn test_level_03_artillery_split_solution_and_deployment_matters() {
    let level = builtin_level("03_artillery_split").unwrap().unwrap();
    let state = solve_03_artillery_split(&level);
    assert_perfect(&state, &level, &[Tag::MultiSave, Tag::CleanHands]);

    let reference = deploy_to(
        &level,
        &[("mech_a", 0, 5), ("mech_b", 3, 5), ("mech_c", 1, 5)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 0, 5), ("mech_b", 1, 5), ("mech_c", 3, 5)],
    );
    assert_eq!(active_mechs(&reference.outcome.state), 3);
    assert_eq!(unit(&reference.outcome.state, "mech_c").hp, 1);

    assert!(effective_opening_count(&alternative) >= 1);
    assert_eq!(active_mechs(&alternative.outcome.state), 2);
    assert!(!has_unit(&alternative.outcome.state, "mech_b"));
    assert!(active_mechs(&alternative.outcome.state) < active_mechs(&reference.outcome.state));
}

#[test]
fn test_level_04_body_block_solution_and_deployment_matters() {
    let level = builtin_level("04_body_block").unwrap().unwrap();
    let state = solve_04_body_block(&level);
    assert_perfect(&state, &level, &[Tag::BodyBlock, Tag::CleanHands]);

    let reference = deploy_to(
        &level,
        &[("mech_a", 0, 2), ("mech_b", 1, 2), ("mech_c", 2, 1)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 0, 2), ("mech_b", 1, 2), ("mech_c", 2, 2)],
    );
    assert!(reference.outcome.state.tags.contains(&Tag::BodyBlock));
    assert_eq!(reference.outcome.state.grid_hp, 3);
    assert_eq!(reference.outcome.state.terrain[4][1], Terrain::Building);

    assert!(effective_opening_count(&alternative) >= 1);
    assert!(!alternative.outcome.state.tags.contains(&Tag::BodyBlock));
    assert_eq!(alternative.outcome.state.grid_hp, 2);
    assert_eq!(alternative.outcome.state.terrain[4][1], Terrain::Plain);
    assert!(!alternative.outcome.state.building_hp.contains_key(&Coord::new(4, 1)));
    assert!(alternative.outcome.state.grid_hp < reference.outcome.state.grid_hp);
}

#[test]
fn test_level_05_chain_combo_solution_and_deployment_matters() {
    let level = builtin_level("05_chain_combo").unwrap().unwrap();
    let state = solve_05_chain_combo(&level);
    assert_perfect(
        &state,
        &level,
        &[Tag::WaterKill, Tag::ChainCombo, Tag::CleanHands],
    );

    let reference = deploy_to(
        &level,
        &[("mech_a", 0, 4), ("mech_b", 1, 2), ("mech_c", 1, 4)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 0, 4), ("mech_b", 1, 4), ("mech_c", 2, 4)],
    );
    assert_eq!(active_mechs(&reference.outcome.state), 3);
    assert_eq!(unit(&reference.outcome.state, "mech_c").hp, 1);

    assert!(effective_opening_count(&alternative) >= 1);
    assert_eq!(active_mechs(&alternative.outcome.state), 2);
    assert!(!has_unit(&alternative.outcome.state, "mech_b"));
    assert!(active_mechs(&alternative.outcome.state) < active_mechs(&reference.outcome.state));
}

#[test]
fn test_level_06_spawn_block_solution_and_deployment_matters() {
    let level = builtin_level("06_spawn_block").unwrap().unwrap();
    let state = solve_06_spawn_block(&level);
    assert_perfect(&state, &level, &[Tag::SpawnBlock, Tag::CleanHands]);

    let reference = deploy_to(
        &level,
        &[("mech_a", 0, 4), ("mech_b", 2, 4), ("mech_c", 1, 4)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 0, 4), ("mech_b", 1, 4), ("mech_c", 2, 4)],
    );
    assert_eq!(active_mechs(&reference.outcome.state), 3);
    assert_eq!(unit(&reference.outcome.state, "mech_c").hp, 1);

    assert!(effective_opening_count(&alternative) >= 1);
    assert_eq!(active_mechs(&alternative.outcome.state), 2);
    assert!(!has_unit(&alternative.outcome.state, "mech_b"));
    assert!(active_mechs(&alternative.outcome.state) < active_mechs(&reference.outcome.state));
}

#[test]
fn test_level_07_web_and_smoke_solution_and_deployment_matters() {
    let level = builtin_level("07_web_and_smoke").unwrap().unwrap();
    let state = solve_07_web_and_smoke(&level);
    assert_perfect(&state, &level, &[Tag::ChainCombo, Tag::CleanHands]);

    let reference = deploy_to(
        &level,
        &[("mech_a", 2, 3), ("mech_b", 1, 4), ("mech_c", 2, 4)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 1, 4), ("mech_b", 2, 3), ("mech_c", 3, 4)],
    );
    assert_eq!(active_mechs(&reference.outcome.state), 3);
    assert_eq!(unit(&reference.outcome.state, "mech_a").hp, 1);
    assert_eq!(unit(&reference.outcome.state, "bug_web").pos, Coord::new(2, 2));

    assert!(effective_opening_count(&alternative) >= 1);
    assert_eq!(active_mechs(&alternative.outcome.state), 2);
    assert!(!has_unit(&alternative.outcome.state, "mech_b"));
    assert!(active_mechs(&alternative.outcome.state) < active_mechs(&reference.outcome.state));
}

#[test]
fn test_level_08_fire_acid_chain_solution_and_deployment_matters() {
    let level = builtin_level("08_fire_acid_chain").unwrap().unwrap();
    let state = solve_08_fire_acid_chain(&level);
    assert_perfect(&state, &level, &[Tag::ChainCombo, Tag::CleanHands]);

    let reference = deploy_to(
        &level,
        &[("mech_a", 1, 5), ("mech_b", 4, 5), ("mech_c", 3, 5)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 4, 5), ("mech_b", 1, 5), ("mech_c", 3, 5)],
    );
    assert_eq!(active_mechs(&reference.outcome.state), 3);
    assert_eq!(unit(&reference.outcome.state, "mech_a").hp, 1);

    assert!(effective_opening_count(&alternative) >= 1);
    assert_eq!(active_mechs(&alternative.outcome.state), 2);
    assert!(!has_unit(&alternative.outcome.state, "mech_b"));
    assert!(active_mechs(&alternative.outcome.state) < active_mechs(&reference.outcome.state));
}

#[test]
fn test_level_09_three_mech_defense_solution_and_deployment_matters() {
    let level = builtin_level("09_three_mech_defense").unwrap().unwrap();
    let state = solve_09_three_mech_defense(&level);
    assert_perfect(
        &state,
        &level,
        &[Tag::WaterKill, Tag::BodyBlock, Tag::CleanHands],
    );

    let reference = deploy_to(
        &level,
        &[("mech_a", 2, 1), ("mech_b", 0, 5), ("mech_c", 3, 5)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 4, 5), ("mech_b", 0, 5), ("mech_c", 3, 5)],
    );
    assert!(reference.outcome.state.tags.contains(&Tag::BodyBlock));
    assert_eq!(reference.outcome.state.grid_hp, 6);
    assert_eq!(reference.outcome.state.terrain[4][1], Terrain::Building);

    assert!(effective_opening_count(&alternative) >= 1);
    assert!(!alternative.outcome.state.tags.contains(&Tag::BodyBlock));
    assert_eq!(alternative.outcome.state.grid_hp, 5);
    assert_eq!(alternative.outcome.state.terrain[4][1], Terrain::Plain);
    assert!(alternative.outcome.state.grid_hp < reference.outcome.state.grid_hp);
}

#[test]
fn test_level_10_swarm_siege_solution_and_deployment_matters() {
    let level = builtin_level("10_swarm_siege").unwrap().unwrap();
    let state = solve_10_swarm_siege(&level);
    assert_perfect(
        &state,
        &level,
        &[
            Tag::WaterKill,
            Tag::FriendlyFire,
            Tag::MultiSave,
            Tag::BodyBlock,
            Tag::ChainCombo,
            Tag::CleanHands,
        ],
    );
    assert_eq!(state.grid_hp, 6);
    assert_eq!(state.building_hp.get(&Coord::new(1, 4)), Some(&2));
    assert_eq!(state.building_hp.get(&Coord::new(3, 4)), Some(&2));
    assert_eq!(state.building_hp.get(&Coord::new(5, 4)), Some(&2));
    assert_eq!(state.terrain[1][4], Terrain::Building);
    assert_eq!(state.terrain[3][4], Terrain::Building);
    assert_eq!(state.terrain[5][4], Terrain::Building);

    let reference = deploy_to(
        &level,
        &[("mech_a", 2, 5), ("mech_b", 2, 4), ("mech_c", 4, 5)],
    );
    let alternative = deploy_to(
        &level,
        &[("mech_a", 2, 5), ("mech_b", 2, 4), ("mech_c", 4, 4)],
    );
    assert!(reference.outcome.state.tags.contains(&Tag::FriendlyFire));
    assert_eq!(unit(&reference.outcome.state, "bug_web").hp, 2);
    assert_eq!(unit(&reference.outcome.state, "mech_c").hp, 3);
    assert_eq!(unit(&reference.outcome.state, "bug_n3").hp, 2);

    assert!(effective_opening_count(&alternative) >= 1);
    assert_eq!(alternative.outcome.state.tags, reference.outcome.state.tags);
    assert_eq!(unit(&alternative.outcome.state, "bug_web").hp, 2);
    assert_eq!(unit(&alternative.outcome.state, "mech_c").hp, 3);
    assert_eq!(unit(&alternative.outcome.state, "bug_n3").hp, 2);
    assert_ne!(reference.outcome.state, alternative.outcome.state);
}

#[test]
fn test_enemy_tiers_and_level_10_mobility_values() {
    let tier = |kind: EnemyKind| match kind {
        EnemyKind::Spitter => 2,
        EnemyKind::MeleeBug | EnemyKind::ArtilleryBug | EnemyKind::Webber => 3,
    };
    for level in builtin_levels().expect("builtin levels load") {
        for spawn in &level.spawn_schedule {
            assert_eq!(spawn.move_range, tier(spawn.enemy_kind), "{} spawn", level.id);
        }
        for enemy in &level.enemies {
            let Some(kind) = enemy.enemy_kind else {
                continue;
            };
            if level.id == "10_swarm_siege" && enemy.id == "bug_fly" {
                assert_eq!(enemy.move_range, 4);
            } else {
                assert_eq!(enemy.move_range, tier(kind), "{} {}", level.id, enemy.id);
            }
        }
    }
    let level = builtin_level("10_swarm_siege").unwrap().unwrap();
    let bug_fly = level
        .enemies
        .iter()
        .find(|enemy| enemy.id == "bug_fly")
        .unwrap();
    assert_eq!(bug_fly.enemy_kind, Some(EnemyKind::MeleeBug));
    assert_eq!(bug_fly.move_range, 4);
    assert!(bug_fly.traits.contains(&itb_core::UnitTrait::Flying));
    assert_eq!(bug_fly.intents.len(), 1);
    let bug_web = level
        .enemies
        .iter()
        .find(|enemy| enemy.id == "bug_web")
        .unwrap();
    assert_eq!(bug_web.enemy_kind, Some(EnemyKind::Webber));
    assert_eq!(bug_web.move_range, 3);
    assert_eq!(bug_web.intents.len(), 1);
    let bug_spit = level
        .enemies
        .iter()
        .find(|enemy| enemy.id == "bug_spit")
        .unwrap();
    assert_eq!(bug_spit.enemy_kind, Some(EnemyKind::Spitter));
    assert_eq!(bug_spit.move_range, 2);
}
